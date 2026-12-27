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

# --ledger leaves a trailing newline, so a later append does not join the last line (#2724)
"$ROOT/scripts/autopilot/schema.sh" new ledger issue=9 >"$tmp/v.autopilot.yml"
python3 -I "$T" --ledger "$tmp/v.autopilot.yml" --phase chore "$tmp/sess.jsonl" >/dev/null
ok "the ledger ends in a newline" "$(tail -c1 "$tmp/v.autopilot.yml" | od -An -tx1 | tr -d ' ')" "0a"
cat >>"$tmp/v.autopilot.yml" <<'Y'
phase_times:
  - {phase: chore, kind: work, started_at: "2026-12-16T10:00:00Z", ended_at: "2026-12-16T10:20:00Z", wall_seconds: 1200}
Y
ok "phase_times appended after --ledger still validates" "$("$ROOT/scripts/autopilot/schema.sh" validate ledger "$tmp/v.autopilot.yml")" "valid ledger"
ok "both row kinds are in it" "$("$ROOT/scripts/autopilot/schema.sh" json "$tmp/v.autopilot.yml" | jq -r '"\(.tokens | length > 0) \(.phase_times | length)"')" "true 1"
cp "$tmp/v.autopilot.yml" "$tmp/same.yml"
python3 -I "$T" --ledger "$tmp/v.autopilot.yml" --phase chore "$tmp/sess.jsonl" >/dev/null
ok "no new usage appends no row" "$(cmp "$tmp/v.autopilot.yml" "$tmp/same.yml" && echo same)" "same"

# the ledger tree of the time report: both places are read, the broken ledger is skipped and named
TREE="$ROOT/scripts/tests/fixtures/ledger-tree"
"$R" "$TREE" >"$tmp/tree.md" 2>"$tmp/tree.err"; rc=$?
ok "a broken ledger does not fail the report" "$rc" "0"
ok "both ledger places are read" "$(sed -n 's/^runs: \([0-9]*\).*/\1/p' "$tmp/tree.md")" "2"
ok "the skipped ledger is named" "$(grep -c "^warning: skipped $TREE/102-broken/autopilot.yml: " "$tmp/tree.err")" "1"

# --done reads the bot ledger: the Tokens line of a done event, in the event's week
B="$ROOT/scripts/autopilot/bot-ledger.sh"
printf 'bot: b\nprojects: [default]\ncap: 3\npriority: p\nlast_tick: "t"\nunits:\n  - {unit: u2484, project: default, issue: 2484, goal: g, depth: 1, flow: chore, model: sonnet, state: done, queue: 0, done_received: true, worktree_deleted: false, resets: []}\n' >"$tmp/bot.yml"
"$B" event "$tmp/bot.yml" done u2484 --at 2026-12-16T10:00:00Z --done "$ROOT/scripts/tests/fixtures/schema/done-valid.yml"
ok "the bot records both lines" "$("$ROOT/scripts/autopilot/schema.sh" json "$tmp/bot.yml" | jq -r '.events[0] | "\(.tokens)|\(.wall)"')" "Tokens: #2484 flow=chore input=1 cache_read=2 cache_write=3 output=4 cost_eq=5|Wall: #2484 flow=chore wall_s=60 work=60"
"$R" --done "$tmp/bot.yml" "$TREE" >"$tmp/bot.md" 2>/dev/null
ok "token-report --done reads the bot ledger" "$(grep -c '^| #2484 | 1 | 2 | 3 | 4 | 5 |' "$tmp/bot.md")" "1"
ok "its week is the event's" "$(grep -c '^| 2026-W51 | 12 | 122 | 11 | 10 | 62 |' "$tmp/bot.md")" "1"
# a plan unit's message is a plan-done: it is validated as one, and its lines are kept too
PD="$ROOT/scripts/autopilot/schema.sh"
{ "$PD" new plan-done; printf 'tokens: "Tokens: #2286 flow=plan input=1"\nwall: "Wall: #2286 flow=plan wall_s=60"\n'; } >"$tmp/pd.yml"
"$B" event "$tmp/bot.yml" done u2484 --done "$tmp/pd.yml"
ok "a plan-done message is recorded with both lines" "$("$PD" json "$tmp/bot.yml" | jq -r '.events[1] | "\(.tokens)|\(.wall)"')" "Tokens: #2286 flow=plan input=1|Wall: #2286 flow=plan wall_s=60"
sed -i '/^mode:/d' "$tmp/pd.yml"
ok "an invalid plan-done message is refused" "$("$B" event "$tmp/bot.yml" done u2484 --done "$tmp/pd.yml" 2>&1)" "refused: --done: invalid mode: missing"
echo "msg: DONE" >"$tmp/bad.yml"
ok "an invalid done message is refused" "$("$B" event "$tmp/bot.yml" done u2484 --done "$tmp/bad.yml" 2>&1 | cut -d: -f1-2)" "refused: --done"
exit $fail
