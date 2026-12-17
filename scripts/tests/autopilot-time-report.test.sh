#!/usr/bin/env bash
# scripts/autopilot/time-report.sh (#2558) over two YAML fixture ledgers (golden file), the done line,
# and the unit's elapsed time in bot-status.sh.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail=0
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: want [$3] got [$2]"; fail=1; fi; }
FX="$ROOT/scripts/tests/fixtures/time-report"
R="$ROOT/scripts/autopilot/time-report.sh"

"$R" "$FX" >"$tmp/out.md"
if diff -u "$FX/report.golden.md" "$tmp/out.md"; then echo "ok   golden report"; else echo "FAIL golden report"; fail=1; fi
ok "done line" "$("$R" --done-line "$FX/a.autopilot.yml")" "Wall: #101 flow=chore wall_s=3300 ci=1800 review=300 work=1200"
ok "the fixture ledger validates" "$("$ROOT/scripts/autopilot/schema.sh" validate ledger "$FX/a.autopilot.yml" 2>&1 | grep -c 'phase_times')" "0"

# bot-status: the elapsed time joins the activity cell, only when the unit has a start time
printf 'bot: bot-4\nprojects: [default]\ncap: 3\npriority: "none"\nlast_tick: "t"\nunits:\n  - {unit: u1, project: default, issue: 1, goal: g, depth: 1, flow: chore, model: sonnet, state: running, queue: 0, started_at: "2026-12-16T10:00:00Z", done_received: false, worktree_deleted: false, resets: []}\n  - {unit: u2, project: default, issue: 2, goal: g, depth: 1, flow: chore, model: sonnet, state: running, queue: 0, done_received: false, worktree_deleted: false, resets: []}\n' >"$tmp/bot.yml"
echo '{"time":"2026-12-16T11:05:00Z","gate":"PASS"}' >"$tmp/live.json"
out="$("$ROOT/scripts/autopilot/bot-status.sh" --ledger "$tmp/bot.yml" --live "$tmp/live.json")"
ok "elapsed in the row" "$(grep -c '| u1 | #1 | chore | sonnet | running | n/a (1h05m) |' <<<"$out")" "1"
ok "no start time, no elapsed" "$(grep -c '| u2 | #2 | chore | sonnet | running | n/a |' <<<"$out")" "1"
exit $fail
