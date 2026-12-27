#!/usr/bin/env python3
"""Wall time per phase and per kind from YAML ledgers (`phase_times`, schemas/ledger.yml).

  time_report.py [<ledger|dir>...]            report; default specs/
  time_report.py --done-line <ledger>         the `Wall:` line a unit's done message carries
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import schema  # noqa: E402


def load(paths):
    """(ledger, its phase_times rows) of each ledger that can be read."""
    for path, doc in schema.run_ledgers(paths):
        try:
            rows = [dict(phase=r["phase"], kind=r["kind"], wall=int(r["wall_seconds"]), queued=int(r.get("queued_seconds", 0)))
                    for r in doc.get("phase_times") or []]
        except (KeyError, TypeError, ValueError) as e:
            schema.warn_skipped(path, "bad phase_times row: %r" % e)
            continue
        yield doc, rows


def fmt(sec):
    return "%dh%02dm%02ds" % (sec // 3600, sec % 3600 // 60, sec % 60)


def table(title, head, rows):
    return ["## " + title, "", "| " + " | ".join(head) + " |", "|" + "---|" * len(head)] + \
           ["| " + " | ".join(str(c) for c in r) + " |" for r in rows] + [""]


def report(paths):
    phase, kind, flow, sink, ci = {}, {}, {}, {}, []
    runs = 0
    for doc, rows in load(paths):
        if not rows:
            continue
        runs += 1
        tag = "#%s" % doc.get("issue", "?")
        for r in rows:
            w = r["wall"]
            phase[r["phase"]] = phase.get(r["phase"], 0) + w
            kind[r["kind"]] = kind.get(r["kind"], 0) + w
            flow[doc.get("flow", "?")] = flow.get(doc.get("flow", "?"), 0) + w
            sink[(tag, r["phase"], r["kind"])] = sink.get((tag, r["phase"], r["kind"]), 0) + w
            if r["kind"] == "ci":
                ci.append((tag, w, r["queued"]))
    total = sum(kind.values())
    out = ["# Autopilot wall time", "", "runs: %d | total: %s" % (runs, fmt(total)), ""]
    by = lambda d: sorted(d.items(), key=lambda kv: (-kv[1], kv[0]))
    for title, d, name in (("By phase", phase, "phase"), ("By kind", kind, "kind"), ("By flow", flow, "flow")):
        out += table(title, [name, "wall", "share"], [(k, fmt(v), "%d%%" % round(100 * v / total)) for k, v in by(d)] if total else [])
    top = sorted(sink.items(), key=lambda kv: (-kv[1], kv[0]))[:3]
    out += table("Top 3 sinks", ["run", "phase", "kind", "wall"], [(t, ph, k, fmt(v)) for (t, ph, k), v in top])
    if phase:
        out.append("slowest phase: %s (%s)" % (by(phase)[0][0], fmt(by(phase)[0][1])))
    out.append("ci wait: %s over %d PRs, first check queued %s" % (
        fmt(sum(c[1] for c in ci)), len(ci), fmt(sum(c[2] for c in ci))))
    return "\n".join(out) + "\n"


def done_line(path):
    doc = schema.parse(open(path).read())
    kinds = {}
    for r in doc.get("phase_times") or []:
        kinds[r["kind"]] = kinds.get(r["kind"], 0) + int(r["wall_seconds"])
    return "Wall: #%s flow=%s wall_s=%d %s" % (doc.get("issue", "?"), doc.get("flow", "?"), sum(kinds.values()),
                                              " ".join("%s=%d" % kv for kv in sorted(kinds.items())))


def main(argv):
    if len(argv) == 3 and argv[1] == "--done-line":
        print(done_line(argv[2]))
        return 0
    if len(argv) > 1 and argv[1].startswith("-"):
        print(__doc__)
        return 2
    print(report(argv[1:] or ["specs"]), end="")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
