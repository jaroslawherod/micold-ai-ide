#!/usr/bin/env bash
# scripts/autopilot/compare-runs.py (#3062 FR-024): a row for a run of the skill and for a task on the
# board, in the same units, from stored input; and the baseline's rows come out again from the input
# under scripts/tests/fixtures/compare-runs/.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
C="$ROOT/scripts/autopilot/compare-runs.py"; FIX="$ROOT/scripts/tests/fixtures/compare-runs"
export PYTHONDONTWRITEBYTECODE=1
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
failures=0

# row <name> <exact line of the table> <input>...
row() {
  local name="$1" want="$2" out; shift 2
  out="$("$C" "$@" 2>&1)"
  if grep -qxF -- "$want" <<<"$out"; then echo "ok   $name"
  else failures=$((failures + 1)); echo "FAIL $name: no line '$want' in:"; sed 's/^/    /' <<<"$out"; fi
}
refused() { # <name> <regex> <input>
  local out code=0
  out="$("$C" "$3" 2>&1)" || code=$?
  if [ "$code" -ne 0 ] && grep -qE -- "$2" <<<"$out" && ! grep -q Traceback <<<"$out"; then echo "ok   $1"
  else failures=$((failures + 1)); echo "FAIL $1 (exit $code): $out"; fi
}
input() { cat >"$tmp/$1"; }

# 1000 + 1.25 * 2000 + 0.1 * 30000 + 5 * 400 = 8500: the formula of autopilot-tokens.py, a cache write at
# 5 minutes where its time is not known.
input board.json <<'J'
{"run": "7", "flow": "bug", "side": "board", "source": "the card",
 "figures": {"input": 1000, "written": 2000, "read": 30000, "output": 400, "weighted": 1},
 "rounds": {"review-plan": 1, "review-patch": 2}}
J
row "a board row from the recorded figures and rounds" '| 7 | bug | board | 1000 | 2000 | 30000 | 400 | 8500 | 3 |' "$tmp/board.json"
input line.json <<'J'
{"run": "7", "flow": "bug", "side": "board", "source": "the comment on the issue",
 "tokens_line": "Tokens: input 1000, cache write 2000, cache read 30000, output 400; review rounds: 3 (review-patch 2, review-plan 1). Before this hand-off."}
J
row "a board row from the line on the issue" '| 7 | bug | board | 1000 | 2000 | 30000 | 400 | 8500 | 3 |' "$tmp/line.json"
input atleast.json <<'J'
{"run": "8", "flow": "bug", "side": "board", "source": "s",
 "tokens_line": "Tokens: at least input 1000, cache write 2000, cache read 30000, output 400; review rounds: 0. Before this hand-off."}
J
row "a lower bound says so" '| 8 | bug | board | at least 1000 | at least 2000 | at least 30000 | at least 400 | at least 8500 | 0 |' "$tmp/atleast.json"

input done.json <<'J'
{"run": "#9", "flow": "feature", "side": "skill", "source": "a comment", "reviews": null,
 "tokens_line": "Tokens: #9 flow=feature input=1000 cache_read=30000 cache_write=2000 output=400 cost_eq=9999"}
J
row "a skill row from a Tokens: line, rounds not recorded" '| #9 | feature | skill | 1000 | 2000 | 30000 | 400 | 8500 | not recorded |' "$tmp/done.json"

cat >"$tmp/run.autopilot.yml" <<'Y'
flow: feature
issue: 10
tokens:
  - phase: spec
    kind: unit
    input: 400
    cache_read: 10000
    cache_write: 1000
    output: 100
  - phase: spec
    kind: total
    input: 400
    cache_read: 10000
    cache_write: 1000
    output: 100
  - phase: plan
    kind: unit
    input: 600
    cache_read: 20000
    cache_write: 1000
    output: 300
reviews:
  - review: Spec review
    round: 1
  - review: Spec review
    round: 2
Y
row "a skill row from a ledger: its unit rows and its review rows" \
  '| #10 | feature | skill | 1000 | 2000 | 30000 | 400 | 8500 | 2 |' "$tmp/run.autopilot.yml"

input tasks.json <<'J'
{"run": "11", "flow": "feature", "side": "board", "source": "the cards", "tasks": [
  {"run": "design", "figures": {"input": 600, "written": 1000, "read": 10000, "output": 100}, "rounds": {"review-spec": 2}},
  {"run": "M1", "figures": {"input": 400, "written": 1000, "read": 20000, "output": 300}, "rounds": {}}]}
J
row "a feature lists each task" '| 11: design | feature | board | 600 | 1000 | 10000 | 100 | 3350 | 2 |' "$tmp/tasks.json"
row "a feature adds up its tasks" '| 11 | feature | board | 1000 | 2000 | 30000 | 400 | 8500 | 2 |' "$tmp/tasks.json"

input notrun.json <<'J'
{"run": "the owner's bug", "flow": "bug", "side": "board", "source": "quickstart.md C", "not_run": "has not happened"}
J
row "a run that has not happened says so and gives no number" \
  "| the owner's bug | bug | board | has not happened | - | - | - | - | - |" "$tmp/notrun.json"

input unknown.json <<'J'
{"run": "#12", "flow": "bug", "side": "skill", "source": "a comment", "tokens_line": "Tokens: #12 flow=bug unknown"}
J
refused "a line with no numbers is named, not counted as none" 'unknown\.json' "$tmp/unknown.json"
input empty.json <<'J'
{"run": "13", "flow": "bug", "side": "skill", "source": "s"}
J
refused "an input with no numbers is named" 'empty\.json' "$tmp/empty.json"

# The baseline: every stored input gives its row of the table that comparison.md holds.
out="$("$C" "$FIX"/*.json 2>&1)"
if [ "$out" = "$(cat "$FIX/table.md" 2>/dev/null)" ]; then echo "ok   the baseline comes out of its stored input again"
else failures=$((failures + 1)); echo "FAIL the baseline does not come out of its stored input:"; diff <(printf '%s\n' "$out") "$FIX/table.md" | sed -n 1,20p; fi

[ "$failures" -eq 0 ] || exit 1
