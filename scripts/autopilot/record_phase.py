#!/usr/bin/env python3
"""Append a finished phase's rows to a run ledger, so no unit writes them by hand (#2724).

  record_phase.py <ledger>           checkpoint.sh: when the ledger's `phase` moved on since the last
                                     call, one `work` row in `phase_times` for the phase that finished,
                                     and the token rows of the worktree's sessions since the last ones
  record_phase.py <ledger> --close   handoff-check.sh --close: the run is over, so its open phase finished

The open phase and its start are kept in .autopilot/phase.json. Without that file (a fresh clone) the
phase started where the ledger's last work row ended, else when the branch was made. A wait with a row
of its own (kind ci, review, queue, blocked, owner) is taken off the work row's seconds. Calling it
again appends nothing. A ledger of another branch is another run's and is left alone.
"""
import datetime
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import schema  # noqa: E402

UTC = datetime.timezone.utc


def git(*args):
    return subprocess.run(["git", *args], capture_output=True, text=True).stdout.strip()


def when(iso):
    t = datetime.datetime.fromisoformat(iso.replace("Z", "+00:00"))
    return int((t if t.tzinfo else t.replace(tzinfo=UTC)).timestamp())


def iso(sec):
    return datetime.datetime.fromtimestamp(sec, UTC).strftime("%Y-%m-%dT%H:%M:%SZ")


def run_start(doc, branch, now):
    """When the branch was made, but not before the ledger's `started` day (a reused branch)."""
    made = git("reflog", "show", "--date=unix", "--format=%gd", branch).splitlines()
    first = int(made[-1].partition("@{")[2].rstrip("}")) if made else now
    return min(max(first, when(str(doc.get("started") or iso(now)))), now)


def waited(rows, start, end):
    """Seconds of [start, end] that rows of another kind than work cover."""
    total, at = 0, start
    for a, b in sorted((when(r["started_at"]), when(r["ended_at"])) for r in rows if r["kind"] != "work"):
        total += max(min(b, end) - max(a, at), 0)
        at = max(at, min(b, end))
    return total


def main(argv):
    ledger, close = argv[1], argv[2:] == ["--close"]
    doc = schema.parse(open(ledger).read())
    top, branch = git("rev-parse", "--show-toplevel"), git("branch", "--show-current")
    if doc.get("worktree_branch") != branch:
        return 0
    rel = os.path.relpath(os.path.realpath(ledger), os.path.realpath(top))
    state = os.path.join(top, ".autopilot", "phase.json")
    try:
        clock = json.load(open(state))
    except (OSError, ValueError):
        clock = {}
    if clock.get("ledger") != rel:
        clock = {}
    phase = "done" if close else str(doc["phase"])
    if clock.get("phase") == phase:
        return 0
    now = int(datetime.datetime.now(UTC).timestamp())
    rows = doc.get("phase_times") or []
    work = [r for r in rows if r["kind"] == "work"]
    if clock:
        old, start = clock["phase"], when(clock["started_at"])
    else:
        start = max(when(r["ended_at"]) for r in work) if work else run_start(doc, branch, now)
        # Closed with no clock: the flow's last phase, unless its row is there already.
        last = "close" if doc["flow"] == "feature" else doc["flow"]
        old = last if phase == "done" and not any(r["phase"] == last for r in work) else None
    finished = old not in (None, "done")
    if finished:
        row = {"phase": old, "kind": "work", "started_at": iso(start), "ended_at": iso(now),
               "wall_seconds": max(now - start - waited(rows, start, now), 0)}
        schema.list_add(ledger, "phase_times", [row])
        print("RECORDED %s wall_s=%d in %s: commit it if git tracks it" % (old, row["wall_seconds"], rel))
    # A close with no state directory makes none: the row just written is what stops a second one.
    if not close or os.path.isdir(os.path.dirname(state)):
        os.makedirs(os.path.dirname(state), exist_ok=True)
        with open(state + ".tmp", "w") as f:
            json.dump({"ledger": rel, "phase": phase, "started_at": iso(now if old else start)}, f)
        os.replace(state + ".tmp", state)
    if finished:
        r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "autopilot-tokens.py"), "--ledger", ledger, "--phase", old,
                            "--effort", str(doc.get("effort", "-")), "--worktree", top], capture_output=True, text=True)
        print("TOKENS %s" % (r.stdout.strip() if r.returncode == 0 else "none: " + (r.stderr.strip().splitlines() or ["failed"])[-1]))
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv))
    except (OSError, ValueError, KeyError, IndexError, schema.YamlError) as e:
        print("record_phase: %s: %r" % (" ".join(sys.argv[1:]), e))
        sys.exit(1)
