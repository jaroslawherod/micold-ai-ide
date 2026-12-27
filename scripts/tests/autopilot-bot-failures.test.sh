#!/usr/bin/env bash
# scripts/autopilot/bot-status.sh --failures (#2724): the bot ledger's events counted per cause and ISO
# week, by keyword where an event has no cause (golden file), and `cause` as bot-ledger.sh writes it.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
B="$ROOT/scripts/autopilot/bot-status.sh"
BL="$ROOT/scripts/autopilot/bot-ledger.sh"
S="$ROOT/scripts/autopilot/schema.sh"
FX="$ROOT/scripts/tests/fixtures/bot-failures"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail=0
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: want [$3] got [$2]"; fail=1; fi; }

ok "the fixture is a valid bot ledger" "$("$S" validate bot-ledger "$FX/bot.yml")" "valid bot-ledger"
"$B" --failures --ledger "$FX/bot.yml" --since 2026-12-14 >"$tmp/out.txt"
if diff -u "$FX/failures.golden.txt" "$tmp/out.txt"; then echo "ok   golden report"; else echo "FAIL golden report"; fail=1; fi
ok "without --since every event counts" "$("$B" --failures --ledger "$FX/bot.yml" | grep '^| cause\|^| oom')" "| cause | 2026-W50 | 2026-W51 | 2026-W52 | total |
| oom | 1 | 1 | 0 | 2 |"
ok "a bad --since is a usage error" "$("$B" --failures --ledger "$FX/bot.yml" --since nope >/dev/null 2>&1; echo $?)" "2"
printf 'bot: b\nprojects: [default]\ncap: 1\npriority: p\nlast_tick: "t"\nunits:\n  - {unit: u1, project: default, issue: 1, goal: g, depth: 1, flow: chore, model: sonnet, state: running, queue: 0, done_received: false, worktree_deleted: false, resets: []}\n' >"$tmp/bot.yml"
ok "a ledger with no events prints zeros" "$("$B" --failures --ledger "$tmp/bot.yml" | grep '^| oom')" "| oom | 0 |"

# writing a cause
"$BL" event "$tmp/bot.yml" failure u1 --cause bash-blocked --at 2026-12-16T10:00:00Z --text "shell in another worktree"
ok "event --cause is stored" "$("$S" json "$tmp/bot.yml" | jq -r '.events[0] | "\(.event) \(.cause)"')" "failure bash-blocked"
ok "an unknown cause is refused" "$("$BL" event "$tmp/bot.yml" failure u1 --cause bad-luck 2>&1 | grep -c 'refused: .*cause: expected one of parent-lost')" "1"
ok "the status names the cause" "$(sed 's/^last_tick: .*/last_tick: "2026-12-16T09:00:00Z"/' "$tmp/bot.yml" >"$tmp/b2.yml"; echo '{}' >"$tmp/live.json"; "$B" --ledger "$tmp/b2.yml" --live "$tmp/live.json" | grep '^- failure')" "- failure u1 [bash-blocked]: shell in another worktree"
"$B" --ledger "$tmp/b2.yml" --live "$tmp/live.json" --yaml >"$tmp/h.yml"
ok "the status document still validates" "$("$S" validate heartbeat "$tmp/h.yml")" "valid heartbeat"
# a resume refused at the cap is counted (queue.sh resume-check)
"$ROOT/scripts/autopilot/queue.sh" resume-check "$tmp/bot.yml" u2 >/dev/null 2>&1
ok "a refused resume is a cap breach" "$("$B" --failures --ledger "$tmp/bot.yml" | grep '^| cap-breach' | awk '{print $(NF-1)}')" "1"
ok "the coordinator skill writes causes" "$(grep -c -- '--cause' "$ROOT/.claude/skills/coordinator/SKILL.md" | sed 's/^[1-9].*/yes/')" "yes"
# wording an old event without a cause uses for a delete awaiting the owner
printf 'bot: b\nprojects: [default]\ncap: 1\npriority: p\nlast_tick: "t"\nunits: []\nevents:\n  - {at: "2026-12-16T10:00:00Z", event: left, unit: u1, text: delete_worktree requires confirmation}\n  - {at: "2026-12-16T11:00:00Z", event: left, unit: u2, text: delete confirmation pending}\n' >"$tmp/del.yml"
ok "a delete awaiting confirmation is counted" "$("$B" --failures --ledger "$tmp/del.yml" | grep '^| delete-unconfirmed' | awk '{print $(NF-1)}')" "2"

exit $fail
