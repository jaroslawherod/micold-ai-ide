#!/usr/bin/env python3
"""The coordinator's bot ledger (#2632). See bot-ledger.sh for the commands.

Also the shared ledger access of queue.py: `ledger_path`, `locked_update` and `write`.
"""
import datetime
import fcntl
import glob
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import schema  # noqa: E402


class Refused(Exception):
    pass


def ledger_dir():
    return os.environ.get("ORCHESTRATOR_DIR", ".orchestrator")


def ledger_path(bot):
    if bot.endswith(".yml") or "/" in bot:
        return bot
    return os.path.join(ledger_dir(), bot + ".yml")


def write(path, doc):
    errs = schema.validate("bot-ledger", doc)
    if errs:
        raise Refused("would invalidate the ledger: " + "; ".join(errs))
    fd, tmp = tempfile.mkstemp(dir=os.path.dirname(os.path.abspath(path)), prefix=".ledger-", suffix=".tmp")
    try:
        with os.fdopen(fd, "w") as f:
            f.write("\n".join(schema.dump(doc)) + "\n")
        os.chmod(tmp, os.stat(path).st_mode & 0o7777)
        os.replace(tmp, path)
    except BaseException:
        if os.path.exists(tmp):
            os.unlink(tmp)
        raise


def locked_update(path, fn):
    """Lock `<path>.lock`, parse and validate the ledger, run `fn(doc)` -> (out, changed), and
    write it back atomically when changed (refused when the result would not validate)."""
    if not os.path.isfile(path):
        raise Refused("no ledger at %s" % path)
    with open(path + ".lock", "w") as lk:
        fcntl.flock(lk, fcntl.LOCK_EX)
        try:
            doc = schema.parse(open(path).read())
        except (schema.YamlError, ValueError, OSError) as e:
            raise Refused("the ledger is not readable: %s" % e)
        errs = schema.validate("bot-ledger", doc)
        if errs:
            raise Refused("the ledger is invalid: " + "; ".join(errs))
        doc.setdefault("units", [])
        out, changed = fn(doc)
        if changed:
            write(path, doc)
    return out


class Usage(Exception):
    pass


def parse_opts(args, names):
    opts, pos = {}, []
    it = iter(args)
    for a in it:
        if a.startswith("--"):
            if a[2:] not in names:
                raise Usage("unknown option %s" % a)
            try:
                opts[a[2:]] = next(it)
            except StopIteration:
                raise Usage("%s needs a value" % a)
        else:
            pos.append(a)
    return opts, pos


def tick_time(v):
    """`last_tick` as a sortable time, None when empty or unparsable."""
    if not isinstance(v, str) or not v.strip():
        return None
    try:
        t = datetime.datetime.fromisoformat(v.strip().replace("Z", "+00:00"))
    except ValueError:
        return None
    return t if t.tzinfo else t.replace(tzinfo=datetime.timezone.utc)


def survey(path):
    """One ledger file: its name, last_tick, sort time, mtime and first fault (None when valid)."""
    bot = os.path.basename(path)[:-len(".yml")]
    tick, fault = None, None
    try:
        doc = schema.parse(open(path).read())
        if isinstance(doc, dict):
            tick = doc.get("last_tick")
        errs = schema.validate("bot-ledger", doc)
        fault = errs[0] if errs else None
    except (schema.YamlError, ValueError, OSError) as e:
        fault = "not readable: %s" % e
    tick = tick if isinstance(tick, str) and tick.strip() else None
    try:
        mtime = os.stat(path).st_mtime
    except OSError:
        mtime = 0
    return {"bot": bot, "path": path, "tick": tick, "time": tick_time(tick),
            "mtime": mtime, "fault": fault}


def ranked(d):
    rows = [survey(p) for p in glob.glob(os.path.join(d, "*.yml"))]
    rows.sort(key=lambda r: r["mtime"], reverse=True)
    rows.sort(key=lambda r: r["time"] is None)
    rows.sort(key=lambda r: r["time"] or datetime.datetime.min.replace(tzinfo=datetime.timezone.utc), reverse=True)
    return rows


def other_line(r):
    line = "other\t%s\t%s" % (r["bot"], r["tick"] or "none")
    return line + ("\tinvalid: %s" % r["fault"] if r["fault"] else "")


def cmd_select(args):
    if len(args) > 1:
        raise Usage("usage: bot-ledger.sh select [<bot>]")
    d = ledger_dir()
    rows = ranked(d)
    if not rows:
        raise Refused("no bot ledger in %s/" % d.rstrip("/"))
    if args:
        path = os.path.abspath(ledger_path(args[0]))
        top = [r for r in rows if os.path.abspath(r["path"]) == path]
        if not top:
            print("\n".join(other_line(r) for r in rows))
            raise Refused("no ledger %s" % args[0])
        top = top[0]
    else:
        top = rows[0]
    rest = [r for r in rows if r is not top]
    if top["fault"]:
        if rest:
            print("\n".join(other_line(r) for r in rest))
        raise Refused("%s invalid: %s" % (top["path"], top["fault"]))
    out = ["selected\t%s\t%s" % (top["bot"], top["tick"])]
    if not args and rest and top["time"] is not None and rest[0]["time"] == top["time"]:
        out.append("tie\t%s\t%s" % (top["bot"], rest[0]["bot"]))
    out += [other_line(r) for r in rest]
    print("\n".join(out))
    return 0


def cmd_owner(args):
    o, p = parse_opts(args, ("live-sessions", "me"))
    if len(p) != 1 or not o.get("me", "").strip() or "live-sessions" not in o:
        raise Usage('usage: bot-ledger.sh owner <bot> --live-sessions "<id ...>" --me <id>')
    me, live = o["me"].strip(), o["live-sessions"].split()
    held = []

    def apply(doc):
        owner = doc.get("owner") or ""
        if owner == me:
            return "OWN", False
        if owner and owner in live:
            held.append(owner)
            return "HELD %s" % owner, False
        doc["owner"] = me
        return "FREE", True

    print(locked_update(ledger_path(p[0]), apply))
    return 1 if held else 0


def now_utc():
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def update(bot, fn):
    """Apply `fn(doc)` to the ledger under its lock; the change is written only when it validates."""
    out = locked_update(ledger_path(bot), lambda doc: (fn(doc), True))
    if out:
        print(out)
    return 0


def cmd_restarts(args):
    if len(args) != 2:
        raise Usage("usage: bot-ledger.sh restarts <bot> <unit>")
    print(locked_update(ledger_path(args[0]), lambda doc: (
        sum(1 for e in doc.get("events", []) if e.get("event") == "restart" and e.get("unit") == args[1]), False)))
    return 0


def row_value(field, v):
    """A `row` value: text, string and enum fields stay as given; other types parse as a scalar."""
    spec = schema.load("bot-row")["fields"].get(field)
    kind = spec.get("type", "") if isinstance(spec, dict) else ""
    if kind in ("string", "text") or kind.startswith("enum:") or not v.strip():
        return v
    try:
        return schema._scalar(v)
    except (schema.YamlError, ValueError) as e:
        raise Refused("bad value for %s: %s" % (field, e))


def cmd_row(args):
    if len(args) < 3:
        raise Usage("usage: bot-ledger.sh row <bot> <unit> <field>=<value> ...")
    sets = []
    for kv in args[2:]:
        k, eq, v = kv.partition("=")
        if not eq or not k:
            raise Usage("not <field>=<value>: %s" % kv)
        if k == "unit":
            raise Refused("row cannot set unit")
        if k == "queue":
            raise Refused("row cannot set queue (queue.sh owns the order)")
        sets.append((k, row_value(k, v)))

    def apply(doc):
        rows = [u for u in doc["units"] if u.get("unit") == args[1]]
        if not rows:
            raise Refused("no unit %s" % args[1])
        rows[0].update(sets)

    return update(args[0], apply)


def done_lines(path):
    """The `tokens` and `wall` lines of a valid `done` or `plan-done` message, for its `done` event."""
    try:
        doc = schema.parse(open(path).read())
        errs = schema.validate(schema.done_kind(doc), doc)
    except (schema.YamlError, ValueError, OSError) as e:
        errs = [str(e)]
    if errs:
        raise Refused("--done: " + "; ".join(errs))
    return {k: doc[k].strip() for k in ("tokens", "wall") if doc.get(k)}


def cmd_event(args):
    o, p = parse_opts(args, ("at", "text", "pr", "cause", "done"))
    if len(p) != 3:
        raise Usage("usage: bot-ledger.sh event <bot> <event> <unit> [--at <iso>] [--text <t>] [--pr <n>] [--cause <c>] [--done <file>]")
    ev = {"at": o.get("at") or now_utc(), "event": p[1], "unit": p[2]}
    if "pr" in o:
        try:
            ev["pr"] = int(o["pr"].lstrip("#"))
        except ValueError:
            raise Refused("--pr must be a number: %s" % o["pr"])
    if "text" in o:
        ev["text"] = o["text"]
    if "cause" in o:
        ev["cause"] = o["cause"]
    if "done" in o:
        ev.update(done_lines(o["done"]))

    def apply(doc):
        if not any(u.get("unit") == p[2] for u in doc["units"]):
            raise Refused("no unit %s" % p[2])
        doc.setdefault("events", []).append(ev)

    return update(p[0], apply)


def cmd_note(args):
    if len(args) != 2:
        raise Usage("usage: bot-ledger.sh note <bot> <text>")
    note = {"date": now_utc()[:10], "text": args[1]}
    return update(args[0], lambda doc: doc.setdefault("notes", []).append(note))


def cmd_tick(args):
    if len(args) not in (1, 2):
        raise Usage("usage: bot-ledger.sh tick <bot> [<iso>]")
    at = args[1] if len(args) == 2 else now_utc()
    return update(args[0], lambda doc: doc.__setitem__("last_tick", at))


CMDS = {"select": cmd_select, "owner": cmd_owner, "restarts": cmd_restarts, "row": cmd_row,
        "event": cmd_event, "note": cmd_note, "tick": cmd_tick}


def main(argv):
    if not argv or argv[0] not in CMDS:
        print(__doc__.strip() + "\nusage: bot-ledger.sh " + "|".join(CMDS) + " ...", file=sys.stderr)
        return 2
    try:
        return CMDS[argv[0]](argv[1:])
    except Usage as e:
        print(e, file=sys.stderr)
        return 2
    except Refused as e:
        print("refused: %s" % e, file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
