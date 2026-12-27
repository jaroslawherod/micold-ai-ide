#!/usr/bin/env bash
# scripts/autopilot/bot-status.sh (#2484): six sections in a fixed order from a bot ledger and an
# injected live state (golden file), `none` for an empty section, and the YAML form validates.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
B="$ROOT/scripts/autopilot/bot-status.sh"
FX="$ROOT/scripts/tests/fixtures/bot-status"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail=0
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: want [$3] got [$2]"; fail=1; fi; }

"$B" --ledger "$FX/bot.yml" --live "$FX/live.json" >"$tmp/out.txt"
if diff -u "$FX/status.golden.txt" "$tmp/out.txt"; then echo "ok   golden status"; else echo "FAIL golden status"; fail=1; fi
ok "six sections in order" "$(grep '^## ' "$tmp/out.txt" | cut -d' ' -f2 | tr '\n' ' ')" "1. 2. 3. 4. 5. 6. "
ok "same input, same output" "$("$B" --ledger "$FX/bot.yml" --live "$FX/live.json" | cmp - "$tmp/out.txt" && echo same)" "same"

# an empty ledger: every section after the header says none
cat >"$tmp/empty.yml" <<'Y'
bot: bot-2
projects: [default]
cap: 3
priority: "none"
last_tick: "2026-12-14T10:00:00Z"
units: []
Y
echo '{"time":"2026-12-14T11:00:00Z","gate":"PASS"}' >"$tmp/live.json"
"$B" --ledger "$tmp/empty.yml" --live "$tmp/live.json" >"$tmp/e.txt"
ok "empty sections say none" "$(grep -c '^none$' "$tmp/e.txt")" "5"
ok "header falls back to n/a" "$(sed -n 2p "$tmp/e.txt")" "bot: bot-2 | time: 2026-12-14T11:00:00Z | cap: 3 | live: 0 | gate: PASS | memory: n/a GiB anon | uptime: n/a"

# a done unit whose worktree is not deleted is awaiting deletion even without a left_reason
printf 'bot: bot-3\nprojects: [default]\ncap: 3\npriority: "none"\nlast_tick: "t"\nunits:\n  - {unit: u1, project: default, issue: 1, goal: g, depth: 1, flow: chore, model: sonnet, state: done, queue: 0, done_received: true, worktree_deleted: false, resets: []}\n' >"$tmp/done.yml"
ok "cleanup lists a done unit" "$("$B" --ledger "$tmp/done.yml" --live "$tmp/live.json" | grep '^left:')" "left: u1 (awaiting-deletion)"

# the YAML form is a valid heartbeat document
"$B" --ledger "$FX/bot.yml" --live "$FX/live.json" --yaml >"$tmp/h.yml"
ok "heartbeat document validates" "$("$ROOT/scripts/autopilot/schema.sh" validate heartbeat "$tmp/h.yml")" "valid heartbeat"

# the queue names a gate failure as the block
echo '{"time":"t","gate":"FAIL","live":0}' >"$tmp/fail.json"
ok "queue blocked by a failed gate" "$("$B" --ledger "$FX/bot.yml" --live "$tmp/fail.json" | grep '^| 1 | u2490')" "| 1 | u2490 | #2490 | gate FAIL |"
ok "a bad ledger is refused" "$(printf 'bot: x\n' >"$tmp/bad.yml"; "$B" --ledger "$tmp/bad.yml" --live "$tmp/live.json" 2>&1 | head -1)" "invalid projects: missing"
# a ledger with owner (#2632) renders the same status block
sed 's/^cap: 2$/&\nowner: 6b0f2c9e-sess/' "$FX/bot.yml" >"$tmp/owner.yml"
ok "owner field validates in the fixture" "$("$ROOT/scripts/autopilot/schema.sh" validate bot-ledger "$tmp/owner.yml")" "valid bot-ledger"
ok "owner leaves the status unchanged" "$("$B" --ledger "$tmp/owner.yml" --live "$FX/live.json" | cmp - "$tmp/out.txt" && echo same)" "same"
# pending deletes (#2727): units whose delete_worktree awaits the owner's confirmation are one line, not one per unit
sed 's/left_reason: no-done/left_reason: delete-unconfirmed/' "$FX/bot.yml" >"$tmp/pend.yml"
"$B" --ledger "$tmp/pend.yml" --live "$FX/live.json" >"$tmp/pend.txt"
ok "validates with delete-unconfirmed" "$("$ROOT/scripts/autopilot/schema.sh" validate bot-ledger "$tmp/pend.yml")" "valid bot-ledger"
ok "one pending-deletes line" "$(grep -c '^pending deletes:' "$tmp/pend.txt")" "1"
ok "it names the unit" "$(grep '^pending deletes:' "$tmp/pend.txt")" "pending deletes: u2480"
ok "no second per-unit line for it" "$(grep -c 'u2480 (' "$tmp/pend.txt")" "0"
ok "no pending line without one" "$(grep -c '^pending deletes:' "$tmp/out.txt")" "0"

# coordinator SKILL.md: a delete awaiting confirmation is recorded once, never retried on the next tick
SK="$ROOT/.claude/skills/coordinator/SKILL.md"
ok "SKILL.md has no retry-on-next-tick rule for delete_worktree" "$(grep -ci 'retry on the next tick' "$SK")" "0"
ok "SKILL.md names delete-unconfirmed" "$(grep -c 'delete-unconfirmed' "$SK" | sed 's/^[1-9].*/yes/')" "yes"
exit $fail
