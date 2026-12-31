#!/usr/bin/env python3
"""Rows of the comparison between runs of the autopilot skill and tasks on the board (#3062 FR-024).

  compare-runs.py <input>...   print one Markdown table with a row for each run, in the order given

An input is a run ledger (`*.yml`: its `tokens` rows of kind unit, and the number of its `reviews` rows),
or a JSON file of one run: `run`, `flow`, `side` (`skill` or `board`), `source`, and one of
  figures, rounds   the four sums the runtime recorded (input, written, read, output) and the review
                    rounds of each step (a board task)
  tokens_line       the `Tokens:` line: of a run of the skill, or of a hand-off on the board
  rows, reviews     a ledger's `tokens` rows and the number of its review rows (null: not recorded)
  tasks             several of the above, each with its `run`: a feature is listed and added up
  not_run           why there is no number yet; the row says it

Both sides are counted alike. The weighted figure is that of autopilot-tokens.py, a cache write at 5
minutes, since neither side keeps the time of each write.
"""

import importlib.util
import json
import re
import sys
from pathlib import Path

_spec = importlib.util.spec_from_file_location("autopilot_tokens", Path(__file__).with_name("autopilot-tokens.py"))
tokens = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(tokens)

KINDS = ("input", "written", "read", "output")
HEADER = ("| Run | Flow | Side | Input | Cache write | Cache read | Output | Weighted | Review rounds |\n"
          "|---|---|---|---|---|---|---|---|---|")
BOARD_LINE = re.compile(r"Tokens: (at least )?input (\d+), cache write (\d+), cache read (\d+), output (\d+); "
                        r"review rounds: (\d+)")


class Unusable(Exception):
    """An input that gives no numbers."""


def from_rows(rows):
    units = [row for row in rows if row.get("kind", "unit") == "unit"]
    if not units:
        raise Unusable("it has no `tokens` row of a unit: it was never measured")
    names = {"input": "input", "written": "cache_write", "read": "cache_read", "output": "output"}
    return {kind: sum(int(row.get(names[kind]) or 0) for row in units) for kind in KINDS}


def numbers(run):
    """The four sums of one run or task, its review rounds (None: not recorded) and whether they are a lower bound."""
    if "figures" in run:
        rounds = run.get("rounds")
        return {kind: int(run["figures"][kind]) for kind in KINDS}, sum(rounds.values()) if rounds is not None else None, False
    if "rows" in run:
        return from_rows(run["rows"]), run.get("reviews"), False
    line = run.get("tokens_line", "")
    board, done = BOARD_LINE.match(line), tokens.DONE_RE.match(line)
    if board:
        return dict(zip(KINDS, map(int, board.groups()[1:5]))), int(board[6]), bool(board[1])
    if done:
        return ({"input": int(done[3]), "written": int(done[5]), "read": int(done[4]), "output": int(done[6])},
                run.get("reviews"), False)
    raise Unusable("it has no `figures`, `rows` or `Tokens:` line with numbers")


def row(name, flow, side, counted, rounds, at_least):
    weighted = round(tokens.cost_eq(counted["input"], counted["written"], 0, counted["read"], counted["output"]))
    least = "at least " if at_least else ""
    cells = [name, flow, side, *(f"{least}{counted[kind]}" for kind in KINDS), f"{least}{weighted}",
             "not recorded" if rounds is None else str(rounds)]
    return "| " + " | ".join(cells) + " |"


def rows_of(path):
    if path.suffix in (".yml", ".yaml"):
        ledger = tokens.read_ledger(path.read_text(encoding="utf-8"))
        rows = [{"kind": r["Kind"], "input": r["Input"], "cache_write": r["Cache write"], "cache_read": r["Cache read"],
                 "output": r["Output"]} for r in ledger["rows"]]
        return [row(ledger["issue"], ledger["flow"], "skill", from_rows(rows), len(ledger["reviews"]), False)]
    run = json.loads(path.read_text(encoding="utf-8"))
    name, flow, side = run["run"], run["flow"], run["side"]
    if "not_run" in run:
        return ["| " + " | ".join([name, flow, side, run["not_run"], "-", "-", "-", "-", "-"]) + " |"]
    if "tasks" not in run:
        return [row(name, flow, side, *numbers(run))]
    each = [(task["run"], *numbers(task)) for task in run["tasks"]]
    total = {kind: sum(counted[kind] for _, counted, _, _ in each) for kind in KINDS}
    rounds = [one for _, _, one, _ in each]
    return [row(f"{name}: {task}", flow, side, *rest) for task, *rest in each] + [
        row(name, flow, side, total, None if None in rounds else sum(rounds), any(one for *_, one in each))]


def main(argv):
    if not argv or argv[0] in ("-h", "--help"):
        print(__doc__.strip())
        return 0 if argv else 2
    lines = [HEADER]
    for name in argv:
        try:
            lines += rows_of(Path(name))
        except (OSError, ValueError, KeyError, Unusable) as error:
            print(f"compare-runs: {name}: {error!r}" if isinstance(error, KeyError) else f"compare-runs: {name}: {error}",
                  file=sys.stderr)
            return 1
    print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
