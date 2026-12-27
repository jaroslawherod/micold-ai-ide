#!/usr/bin/env python3
"""The coordinator's task queue (#2591). See queue.sh for the commands."""
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from bot_ledger import Refused, ledger_path, locked_update, now_utc  # noqa: E402

LIVE = ("starting", "running", "asking")


def gh_issue(issue, *fields):
    r = subprocess.run(["gh", "issue", "view", str(issue), "--json", ",".join(fields), "-q", ".state + \"\\t\" + .title" if len(fields) == 2 else ".state"],
                       capture_output=True, text=True)
    if r.returncode != 0:
        raise Refused("cannot read issue #%s: %s" % (issue, (r.stderr or "gh failed").strip()))
    return r.stdout.rstrip("\n")


def issue_closed(issue):
    return gh_issue(issue, "state").strip().upper() == "CLOSED"


def queued(doc):
    return sorted((u for u in doc.get("units", []) if u["state"] == "queued"), key=lambda u: u["queue"])


def renumber(rows):
    for i, u in enumerate(rows, 1):
        u["queue"] = i


def find(doc, issue):
    rows = [u for u in queued(doc) if u["issue"] == issue]
    if not rows:
        raise Refused("#%d is not queued" % issue)
    return rows[0]


def reorder(doc, issue, pos):
    row = find(doc, issue)
    rows = [u for u in queued(doc) if u is not row]
    rows.insert(max(0, min(pos - 1, len(rows))), row)
    renumber(rows)


def blocked_by(u):
    return [n for n in u.get("blocked_by", []) if not issue_closed(n)]


def first_ready(doc):
    for u in queued(doc):
        if not blocked_by(u):
            return u
    return None


def line(u):
    return "\t".join([str(u["queue"]), str(u["issue"]), u["flow"], u["goal"],
                      ",".join("#%d" % n for n in u.get("blocked_by", [])) or "-"])


def parse_opts(args, names):
    opts, pos = {}, []
    it = iter(args)
    for a in it:
        if a.startswith("--"):
            if a[2:] not in names:
                raise Refused("unknown option %s" % a)
            try:
                opts[a[2:]] = next(it)
            except StopIteration:
                raise Refused("%s needs a value" % a)
        else:
            pos.append(a)
    return opts, pos


def to_int(s, what):
    try:
        return int(s.lstrip("#"))
    except ValueError:
        raise Refused("%s must be a number: %s" % (what, s))


def cmd_add(doc, args):
    o, p = parse_opts(args, ("flow", "goal", "model", "blocked-by", "project"))
    if len(p) != 1:
        raise Refused("usage: queue.sh add <bot> <issue> [--flow F] [--goal TEXT]")
    issue = to_int(p[0], "issue")
    for u in doc.get("units", []):
        if u["issue"] == issue or u["unit"] == "u%d" % issue:
            raise Refused("#%d is already in the ledger (%s)" % (issue, u["state"]))
    state, _, title = gh_issue(issue, "state", "title").partition("\t")
    if state.strip().upper() == "CLOSED":
        raise Refused("#%d is closed" % issue)
    flow = o.get("flow", "feature")
    row = {"unit": "u%d" % issue, "project": o.get("project", "default"), "issue": issue,
           "goal": o.get("goal") or title.strip() or "issue #%d" % issue, "depth": 1, "flow": flow,
           "model": o.get("model", "sonnet" if flow == "chore" else "opus"), "state": "queued", "queue": 0,
           "done_received": False, "worktree_deleted": False, "resets": []}
    if o.get("blocked-by"):
        row["blocked_by"] = [to_int(x, "blocked-by") for x in o["blocked-by"].split(",") if x]
        if any(n < 1 or n == issue for n in row["blocked_by"]):
            raise Refused("blocked-by must be other issue numbers")
    doc["units"] = doc.get("units", []) + [row]
    row["queue"] = len(queued(doc)) + 1
    renumber(queued(doc))
    return "added #%d at %d" % (issue, row["queue"]), True


def one_issue(args, verb):
    if len(args) != 1:
        raise Refused("usage: queue.sh %s <bot> <issue>" % verb)
    return to_int(args[0], "issue")


def cmd_push(doc, args):
    issue = one_issue(args, "push")
    reorder(doc, issue, 1)
    return "#%d is first" % issue, True


def cmd_move(doc, args):
    if len(args) != 2:
        raise Refused("usage: queue.sh move <bot> <issue> <pos>")
    issue, pos = to_int(args[0], "issue"), to_int(args[1], "pos")
    if pos < 1:
        raise Refused("pos starts at 1")
    reorder(doc, issue, pos)
    return "#%d is at %d" % (issue, find(doc, issue)["queue"]), True


def cmd_drop(doc, args):
    issue = one_issue(args, "drop")
    row = find(doc, issue)
    doc["units"] = [u for u in doc["units"] if u is not row]
    renumber(queued(doc))
    return "dropped #%d" % issue, True


def cmd_list(doc, args):
    return "\n".join(line(u) for u in queued(doc)), False


def cmd_next(doc, args):
    u = first_ready(doc)
    if not u:
        raise Refused("none")
    return line(u), False


GATE_USAGE = 'usage: queue.sh pop <bot> --gate PASS|FAIL "<reason>"'


class Usage(Refused):
    """A malformed call: exit 2, nothing changed."""


def gate_verdict(args):
    """The caller's capacity verdict (specs/2449-start-gate/contracts/queue_pop.md): `--gate PASS [note]`
    or `--gate FAIL <reason>`. Returns the refusal reason, or None for PASS. Missing or malformed
    is a usage error, so a caller that forgot the verdict never starts a unit (fail closed)."""
    if len(args) < 2 or args[0] != "--gate" or args[1] not in ("PASS", "FAIL"):
        raise Usage(GATE_USAGE)
    verdict, rest = args[1], args[2:]
    note = " ".join(rest).strip()  # an unquoted multi-word reason still reads as one reason
    if note.startswith("--"):
        raise Usage(GATE_USAGE)
    if verdict == "FAIL":
        if not note:
            raise Usage(GATE_USAGE)
        return note
    return None


def cmd_pop(doc, args):
    refusal = gate_verdict(args)
    running = sum(1 for u in doc.get("units", []) if u["state"] in LIVE)
    if running >= doc["cap"]:
        raise Refused("cap: %d running, cap %d" % (running, doc["cap"]))
    if refusal:
        raise Refused(refusal)
    u = first_ready(doc)
    if not u:
        raise Refused("none")
    out = line(u)
    u["state"] = "starting"
    u["queue"] = 0
    renumber(queued(doc))
    return out, True


BREACH = []  # set by resume-check when it refuses: the refusal is logged in the ledger, then exits 1


def cmd_resume_check(doc, args):
    """A resume (start_session of an existing unit) passes when the live rows other than the
    unit's own are below the cap. Reads the ledger only: no supervisor.sh, no gate() (#2727)."""
    if len(args) != 1:
        raise Usage("usage: queue.sh resume-check <bot> <unit>")
    running = sum(1 for u in doc.get("units", []) if u["state"] in LIVE and u["unit"] != args[0])
    if running < doc["cap"]:
        return "ok", False
    msg = "cap-breach: %d running, cap %d" % (running, doc["cap"])
    doc.setdefault("events", []).append({"at": now_utc(), "event": "failure", "unit": args[0], "cause": "cap-breach",
                                         "text": "%s (resume refused)" % msg})
    BREACH.append(msg)
    return "", True


CMDS = {"add": cmd_add, "push": cmd_push, "move": cmd_move, "drop": cmd_drop, "list": cmd_list,
        "next": cmd_next, "pop": cmd_pop, "resume-check": cmd_resume_check}


def main(argv):
    if len(argv) < 2 or argv[0] not in CMDS:
        print(__doc__.strip() + "\nusage: queue.sh add|push|move|drop|list|next|pop|resume-check <bot> ...", file=sys.stderr)
        return 2
    try:
        out = locked_update(ledger_path(argv[1]), lambda doc: CMDS[argv[0]](doc, argv[2:]))
        if BREACH:
            print("refused: %s" % BREACH[0], file=sys.stderr)
            return 1
        if out:
            print(out)
        return 0
    except Usage as e:
        print(e, file=sys.stderr)
        return 2
    except Refused as e:
        print("refused: %s" % e, file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
