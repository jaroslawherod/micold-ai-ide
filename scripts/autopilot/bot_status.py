#!/usr/bin/env python3
"""The coordinator's one status form (#2484): six fixed sections from the bot ledger and live state.

  bot_status.py --ledger <.orchestrator/bot.yml> [--live <live.json>] [--now <time>] [--yaml]
  bot_status.py --failures --ledger <.orchestrator/bot.yml> [--since <YYYY-MM-DD>]

The live state is injectable: a JSON file with the optional keys time, gate, memory_gib, uptime,
live (a count), units ({unit: {activity, checks}}) and blocked ({unit: reason}). Without it the
script reads what the host gives (time, the cgroup's anonymous memory, /proc/uptime) and writes
`n/a` for the rest. `--yaml` prints the `heartbeat` document instead of the text. `--failures` prints the ledger's failure events per cause and week instead.
"""
import datetime
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import schema  # noqa: E402

PENDING = "delete-unconfirmed"  # delete_worktree awaits the owner (#2727)
LIVE_STATES = ("starting", "running", "asking")


def host_live():
    live = {}
    live["time"] = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    try:
        for ln in open("/sys/fs/cgroup/memory.stat"):
            if ln.startswith("anon "):
                live["memory_gib"] = "%.1f" % (int(ln.split()[1]) / 2**30)
    except OSError:
        pass
    try:
        sec = int(float(open("/proc/uptime").read().split()[0]))
        live["uptime"] = "%dd %dh" % (sec // 86400, sec % 86400 // 3600)
    except OSError:
        pass
    return live


def elapsed(start, now):
    """`12m` or `1h05m` between two ISO times, or None when either is missing or unreadable."""
    try:
        fmt = "%Y-%m-%dT%H:%M:%SZ"
        sec = int((datetime.datetime.strptime(now, fmt) - datetime.datetime.strptime(start, fmt)).total_seconds())
    except (TypeError, ValueError):
        return None
    return "%dh%02dm" % (sec // 3600, sec % 3600 // 60) if sec >= 3600 else "%dm" % (max(sec, 0) // 60)


def build(ledger, live):
    units = ledger.get("units", [])
    lu = live.get("units", {})
    n_live = live.get("live", sum(1 for u in units if u["state"] in LIVE_STATES))
    cap = ledger["cap"]
    gate = live.get("gate", "n/a")
    rep = {"header": {"bot": ledger["bot"], "time": live.get("time", "n/a"), "cap": cap, "live": n_live,
                      "gate": gate, "memory_gib": str(live.get("memory_gib", "n/a")),
                      "uptime": live.get("uptime", "n/a")}}
    rep["units"] = []
    for u in units:
        if u["state"] == "queued" or u.get("worktree_deleted"):
            continue
        row = {"unit": u["unit"], "issue": u["issue"], "flow": u["flow"], "model": u["model"], "state": u["state"],
               "activity": lu.get(u["unit"], {}).get("activity", "n/a"),
               "checks": lu.get(u["unit"], {}).get("checks", "n/a"), "news": u.get("news", "none")}
        el = elapsed(u.get("started_at"), live.get("time"))
        if el:
            row["activity"] += " (%s)" % el
        if u.get("pr"):
            row["pr"] = u["pr"]
        rep["units"].append(row)
    queued = sorted((u for u in units if u["state"] == "queued"), key=lambda u: u.get("queue", 0))
    rep["queue"] = []
    for i, u in enumerate(queued[:3], 1):
        why = live.get("blocked", {}).get(u["unit"])
        if not why:
            why = "gate FAIL" if gate == "FAIL" else "cap reached (%d of %d live)" % (n_live, cap) if n_live >= cap else "none"
        rep["queue"].append({"order": u.get("queue") or i, "unit": u["unit"], "issue": u["issue"], "blocked_by": why})
    since = ledger.get("last_tick", "")
    rep["events"] = [{k: v for k, v in e.items() if k not in ("at", "tokens", "wall")} for e in ledger.get("events", []) if e["at"] > since]
    rep["cleanup"] = {"deleted": [e["unit"] for e in rep["events"] if e["event"] == "deleted"],
                      "left": [{"unit": u["unit"], "reason": u.get("left_reason", "awaiting-deletion")} for u in units
                               if u["state"] == "done" and not u.get("worktree_deleted")
                               and u.get("left_reason") != PENDING]}
    rep["cleanup"]["pending"] = [u["unit"] for u in units if u.get("left_reason") == PENDING and not u.get("worktree_deleted")]
    rep["needs_user"] = [{"unit": u["unit"], "question": u["question"], "recommended": u.get("recommended", "none")}
                         for u in units if u["state"] in ("asking", "blocked", "escalated") and u.get("question")]
    return rep


def table(head, rows):
    return (["| " + " | ".join(head) + " |", "|" + "---|" * len(head)]
            + ["| " + " | ".join(str(c) for c in r) + " |" for r in rows])


def section(n, title, lines):
    return ["## %d. %s" % (n, title)] + (lines or ["none"]) + [""]


def text(rep):
    h = rep["header"]
    out = section(1, "Header", ["bot: %s | time: %s | cap: %s | live: %s | gate: %s | memory: %s GiB anon | uptime: %s" % (
        h["bot"], h["time"], h["cap"], h["live"], h["gate"], h["memory_gib"], h["uptime"])])
    out += section(2, "Units", table(["unit", "issue", "flow", "model", "state", "activity", "pr", "checks", "news"],
                   [[u["unit"], "#%s" % u["issue"], u["flow"], u["model"], u["state"], u["activity"],
                     "#%s" % u["pr"] if u.get("pr") else "none", u["checks"], u["news"]] for u in rep["units"]]) if rep["units"] else [])
    out += section(3, "Queue (next 3)", table(["order", "unit", "issue", "blocked by"],
                   [[q["order"], q["unit"], "#%s" % q["issue"], q["blocked_by"]] for q in rep["queue"]]) if rep["queue"] else [])
    ev = []
    for e in rep["events"]:
        ev.append("- %s %s%s%s%s%s" % (e["event"], e["unit"], " [%s]" % e["cause"] if e.get("cause") else "", " PR #%s" % e["pr"] if e.get("pr") else "",
                                     " %s" % e["sha"] if e.get("sha") else "", ": %s" % e["text"] if e.get("text") else ""))
    out += section(4, "Events this tick", ev)
    c = rep["cleanup"]
    cl = (["deleted: " + ", ".join(c["deleted"])] if c["deleted"] else []) + \
         ["left: %s (%s)" % (x["unit"], x["reason"]) for x in c["left"]] + \
         (["pending deletes: " + ", ".join(c["pending"])] if c["pending"] else [])
    out += section(5, "Cleanup", cl)
    out += section(6, "Needs the user", ["- %s: %s (recommended: %s)" % (x["unit"], x["question"], x["recommended"])
                                        for x in rep["needs_user"]])
    return "\n".join(out).rstrip("\n") + "\n"


# What went right: the text of these events may name a failure that is over, so only a cause counts.
SUCCESS = ("started", "merged", "done", "answered", "deleted")

# Keywords for an event written without a cause, the most telling first: one event counts once.
KEYWORDS = [(cause, re.compile(rx, re.I)) for cause, rx in (
    ("parent-lost", r"parent\b.{0,30}\b(lost|missing|gone|none|removed)|\b(no|lost|missing|without a?) ?parent\b|ownership check"),
    ("delete-unconfirmed", r"delet\w*.{0,40}(unconfirmed|\b(not|never|needs?|await\w*|wait\w*|pending|requir\w*)\b.{0,20}confirm)|confirmation.{0,10}\b(required|pending)\b|needs.confirmation|unanswered delete"),
    ("oom", r"\boom\b|out of memory"),
    ("cap-breach", r"cap.breach|^(?!.*context).*\b(over|above|past|exceed\w*) (the |its )?cap\b"),
    ("verdict-refused", r"verdict.{0,20}(refused|stale|missing)|(stale|missing|no) (review )?verdict"),
    ("ci-infra", r"docker ?hub|\b429\b|\binfra\b|red main|main (is|was) red"),
    ("bash-blocked", r"(bash|shell).{0,40}(blocked|stuck|denied)|worktree guard"),
    ("invalid-message", r"invalid (message|done|msg)|(message|done).{0,30}(not validated|unvalidated|unexpanded)|wrong unit id"),
    ("gh-auth", r"\bgh\b.{0,30}(auth|credential|logged)"),
    ("orphan", r"\borphan"),
    ("watcher-dead", r"(watcher|wait-merge\S*).{0,30}(dead|died|lost|killed|gone|stale)"),
    ("stalled", r"\bstall|\bidle\b|\bnudg"),
    ("restart", r"\brestart"))]


def cause_of(e):
    """(cause, how): its own cause, else (not for a success) the first keyword match, else `restart` for a restart event."""
    if e.get("cause"):
        return e["cause"], "cause"
    if e["event"] in SUCCESS:
        return None, "none"
    for cause, rx in KEYWORDS:
        if rx.search(e.get("text", "")):
            return cause, "keyword"
    return ("restart", "keyword") if e["event"] == "restart" else (None, "failure" if e["event"] == "failure" else "none")


def failures(ledger, since):
    """Failure events per cause and ISO week (#2724), every cause listed so two reports compare."""
    counts, how, weeks, n = {}, {}, set(), 0
    for e in ledger.get("events", []):
        if e["at"][:10] < since:
            continue
        n += 1
        cause, h = cause_of(e)
        how[h] = how.get(h, 0) + 1
        if cause:
            try:
                week = datetime.date.fromisoformat(e["at"][:10]).strftime("%G-W%V")
            except ValueError:
                week = "no date"
            weeks.add(week)
            counts[cause, week] = counts.get((cause, week), 0) + 1
    ws = sorted(weeks)
    rows = [[c] + [counts.get((c, w), 0) for w in ws] for c in schema.enums()["cause"]]
    return "\n".join(["# Failures of %s%s" % (ledger["bot"], " since " + since if since else ""), ""]
                     + table(["cause"] + ws + ["total"], [r + [sum(r[1:])] for r in rows])
                     + ["", "events: %d, with a cause: %d, by keyword: %d, not a failure: %d, failure without a known cause: %d" % (
                         n, how.get("cause", 0), how.get("keyword", 0), how.get("none", 0), how.get("failure", 0))]) + "\n"


def main(argv):
    opts, i = {}, 1
    while i < len(argv):
        if argv[i] in ("--yaml", "--failures"):
            opts[argv[i][2:]] = True
            i += 1
        elif argv[i] in ("--ledger", "--live", "--now", "--since") and i + 1 < len(argv):
            opts[argv[i][2:]] = argv[i + 1]
            i += 2
        else:
            print(__doc__)
            return 2
    if "ledger" not in opts:
        print(__doc__)
        return 2
    try:
        doc = schema.parse(open(opts["ledger"]).read())
    except (OSError, schema.YamlError) as e:
        print("bot-status.sh: %s" % e, file=sys.stderr)
        return 2
    errs = schema.validate("bot-ledger", doc)
    if errs:
        print("\n".join(errs), file=sys.stderr)
        return 1
    if "failures" in opts:
        since = opts.get("since", "")
        if since and not re.fullmatch(r"\d{4}-\d{2}-\d{2}", since):
            print("bot-status.sh: --since needs a date like 2026-12-14", file=sys.stderr)
            return 2
        print(failures(doc, since), end="")
        return 0
    live = json.load(open(opts["live"])) if "live" in opts else host_live()
    if "now" in opts:
        live["time"] = opts["now"]
    rep = build(doc, live)
    if opts.get("yaml"):
        print("\n".join(schema.dump(rep)))
    else:
        print(text(rep), end="")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
