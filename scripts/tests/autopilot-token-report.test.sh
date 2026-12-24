#!/usr/bin/env bash
# scripts/autopilot/token-report.sh over two fixture ledgers (golden file), a DONE-line run, and
# scripts/autopilot/autopilot-tokens.py --ledger: append-only rows, no double count, --done-line.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail=0
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: want [$3] got [$2]"; fail=1; fi; }
FX="$ROOT/scripts/tests/fixtures/token-report"
R="$ROOT/scripts/autopilot/token-report.sh"
T="$ROOT/scripts/autopilot/autopilot-tokens.py"

"$R" "$FX" >"$tmp/out.md"
if diff -u "$FX/report.golden.md" "$tmp/out.md"; then echo "ok   golden report"; else echo "FAIL golden report"; fail=1; fi

# A DONE line adds a run without a ledger; one for an issue that has a ledger is ignored.
printf 'Tokens: #103 flow=chore input=5 cache_read=50 cache_write=5 output=1 cost_eq=99\nTokens: #101 flow=chore input=9 cache_read=9 cache_write=9 output=9 cost_eq=9\n' >"$tmp/done.txt"
"$R" --done "$tmp/done.txt" "$FX" >"$tmp/out2.md"
ok "done line run" "$(grep -c '^| #103 | 5 | 50 | 5 | 1 | 99 |' "$tmp/out2.md")" "1"
ok "done line ignored for a ledger" "$(sed -n 's/^runs: \([0-9]*\).*/\1/p' "$tmp/out2.md")" "3"

# --ledger: one session, one subagent
s="$tmp/sess"; mkdir -p "$s/subagents"
msg() { printf '{"type":"assistant","timestamp":"%s","message":{"id":"%s","model":"claude-sonnet-4-6","usage":{"input_tokens":%s,"cache_read_input_tokens":%s,"cache_creation_input_tokens":%s,"output_tokens":%s},"content":[{"type":"tool_use","name":"Read","input":{}}]}}\n' "$@"; }
{ msg 2026-12-07T10:00:00Z m1 10 100 20 5; msg 2026-12-07T10:01:00Z m2 10 200 0 5; } >"$tmp/sess.jsonl"
msg 2026-12-07T10:00:10Z s1 4 40 8 2 >"$s/subagents/agent-abc123def.jsonl"
echo '{"description":"review","parentAgentId":"main"}' >"$s/subagents/agent-abc123def.meta.json"
# a YAML ledger (schemas/ledger.yml `tokens`): summed by the report and the DONE line, unit rows only
mkdir "$tmp/y"
cat >"$tmp/y/l.autopilot.yml" <<'Y'
flow: chore
issue: 9
started: 2026-12-09
tokens:
  - {phase: chore, kind: unit, unit: orchestrator, model_name: sonnet-4-6, effort_level: medium, executes: self, input: 10, cache_read: 100, cache_write: 5, output: 2, cost_eq: 50, wall_s: 1, tool_calls: 1, rebuilds: 0}
  - {phase: chore, kind: unit, unit: review, model_name: sonnet-4-6, effort_level: medium, executes: unit, input: 1, cache_read: 10, cache_write: 0, output: 1, cost_eq: 7, wall_s: 1, tool_calls: 1, rebuilds: 0}
  - {phase: chore, kind: total, unit: run, model_name: "-", effort_level: "-", executes: "-", input: 11, cache_read: 110, cache_write: 5, output: 3, cost_eq: 57, wall_s: 2, tool_calls: 2, rebuilds: 0}
Y
"$R" "$tmp/y" >"$tmp/y.md"
ok "yaml ledger summed" "$(grep '^| #9 | 11 | 110 | 5 | 3 | 57 |' "$tmp/y.md")" "| #9 | 11 | 110 | 5 | 3 | 57 | 0.87 |"
ok "yaml done-line" "$(python3 -I "$T" --done-line "$tmp/y/l.autopilot.yml")" "Tokens: #9 flow=chore input=11 cache_read=110 cache_write=5 output=3 cost_eq=57"

# --ledger on a YAML ledger appends `tokens` rows (unit rows, then total and model rows), layout kept
printf 'flow: chore\nissue: 9\nstarted: 2026-12-09\n# keep me\ntokens: []\nreviews:\n  - {review: A, round: 1, scope: C, head: h, verdict: OK}\nhandover: None.\n' >"$tmp/w.autopilot.yml"
python3 -I "$T" --ledger "$tmp/w.autopilot.yml" --phase chore "$tmp/sess.jsonl" >/dev/null
ok "yaml unit rows" "$(grep -c 'kind: unit' "$tmp/w.autopilot.yml")" "2"
ok "yaml done-line after append" "$(python3 -I "$T" --done-line "$tmp/w.autopilot.yml" | cut -d" " -f1-7)" "Tokens: #9 flow=chore input=24 cache_read=340 cache_write=28 output=12"
ok "yaml layout kept" "$(grep -c '^# keep me\|^handover: None.' "$tmp/w.autopilot.yml")" "2"
python3 -I "$T" --ledger "$tmp/w.autopilot.yml" --phase again "$tmp/sess.jsonl" >/dev/null
ok "yaml no double count" "$(grep -c 'kind: unit' "$tmp/w.autopilot.yml")" "2"
msg 2026-12-07T10:05:00Z m3 1 10 0 1 >>"$tmp/sess.jsonl"
python3 -I "$T" --ledger "$tmp/w.autopilot.yml" --phase handoff "$tmp/sess.jsonl" >/dev/null
ok "yaml delta row" "$(awk '/^  - / { on = ($0 ~ /phase: handoff/); u = 0; next } on && /^    kind: unit/ { u = 1 } u && /^    (input|cache_read|cache_write|output):/ { printf "%s ", $2 }' "$tmp/w.autopilot.yml" | tr -d '\n')" "1 10 0 1 "
exit $fail
