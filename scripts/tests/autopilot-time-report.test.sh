#!/usr/bin/env bash
# scripts/autopilot/time-report.sh (#2558) over two YAML fixture ledgers (golden file), the done line,
# a ledger tree with a broken ledger, the rows checkpoint.sh and handoff-check.sh append on their own
# (record_phase.py, #2724), and the unit's elapsed time in bot-status.sh.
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

# A specs tree: <n>-<slug>/autopilot.yml and quick/*.autopilot.yml are read, a ledger that does not
# parse is skipped with a warning naming it (#2724).
TREE="$ROOT/scripts/tests/fixtures/ledger-tree"
"$R" "$TREE" >"$tmp/tree.md" 2>"$tmp/tree.err"; rc=$?
ok "a broken ledger does not fail the report" "$rc" "0"
ok "both ledger places are read" "$(sed -n 3p "$tmp/tree.md")" "runs: 2 | total: 0h30m00s"
ok "the skipped ledger is named" "$(grep -c "^warning: skipped $TREE/102-broken/autopilot.yml: " "$tmp/tree.err")" "1"
ok "one warning only" "$(grep -c '' "$tmp/tree.err")" "1"
mkdir "$tmp/odd"; printf 'issue: 1\nphase_times:\n  - {phase: a, kind: work}\n' >"$tmp/odd/autopilot.yml"
ok "a row without wall_seconds skips its ledger only" "$("$R" "$tmp/odd" "$TREE" 2>/dev/null | sed -n 3p)" "runs: 2 | total: 0h30m00s"
ok "the specs/2657 ledger parses" "$("$R" "$ROOT"/specs/2657-*/ 2>&1 | grep -c '^warning')" "0"

# checkpoint.sh appends one phase_times row and the token rows once the ledger's phase moved on, and
# handoff-check.sh --close closes a run whose ledger is not committed: no unit writes a row by hand.
S="$ROOT/scripts/autopilot"
# run_repo <flow> <phase>: a new repo $W on branch wt, its uncommitted ledger $L, its home $H and a transcript $T
run_repo() {
  local r; r="$(mktemp -d "$tmp/run.XXXX")"; W="$r/wt"; H="$r/home"; L=specs/quick/2026-12-27-9-x.autopilot.yml
  git init -q --bare -b main "$r/origin.git"; git clone -q "$r/origin.git" "$W" 2>/dev/null
  (cd "$W"; git config user.email t@example.com; git config user.name t; git config commit.gpgsign false
    git switch -q -c main 2>/dev/null; printf '/specs/quick/\n/.autopilot/\n' >.gitignore
    git add -A; git commit -qm seed; git push -q origin main 2>/dev/null; git switch -q -c wt)
  mkdir -p "$W/specs/quick"
  "$S/schema.sh" new ledger flow="$1" issue=9 worktree_branch=wt started="$(date -u +%F)" phase="$2" >"$W/$L"
  local p; p="$H/.claude/projects/$(cd "$W" && pwd -P | sed 's/[^A-Za-z0-9]/-/g')"; mkdir -p "$p"; T="$p/s1.jsonl"
}
turn() { printf '{"type":"assistant","timestamp":"2026-12-27T10:00:00Z","message":{"id":"%s","model":"claude-sonnet-4-6","usage":{"input_tokens":10,"cache_read_input_tokens":100,"cache_creation_input_tokens":20,"output_tokens":5},"content":[]}}\n' "$1" >>"$T"; }
cpt() { (cd "$W" && HOME="$H" "$S/checkpoint.sh" "none" "$L" 2>/dev/null); }
rows() { "$S/schema.sh" json "$W/$L" | jq -r "$1"; }
phases() { rows '[.phase_times[]? | "\(.phase):\(.kind)"] | join(" ")'; }
inputs() { rows '[.tokens[]? | select(.kind == "unit") | "\(.phase):\(.input)"] | join(" ")'; }
set_phase() { "$S/schema.sh" set "$W/$L" phase "$1"; }
# started <phase> <time>: move the open phase's start, as if the first checkpoint had been then
started() { printf '{"ledger": "%s", "phase": "%s", "started_at": "%s"}\n' "$L" "$1" "$2" >"$W/.autopilot/phase.json"; }

run_repo feature plan; turn m1
cpt >/dev/null; cpt >/dev/null
ok "an open phase gets no row" "$(phases)" ""
started plan 2026-12-27T00:00:00Z; set_phase tasks
ok "the checkpoint says what it recorded" "$(cpt | grep -c '^RECORDED plan ')" "1"
cpt >/dev/null
ok "a finished phase gets one row" "$(phases)" "plan:work"
ok "the row starts where the phase did" "$(rows '.phase_times[0].started_at')" "2026-12-27T00:00:00Z"
ok "its seconds are its span" "$(rows '.phase_times[0] | (.ended_at | fromdate) - (.started_at | fromdate) == .wall_seconds')" "true"
ok "the token rows are the phase's" "$(inputs)" "plan:10"
turn m2; set_phase done; cpt >/dev/null; cpt >/dev/null
ok "the close step records the last phase once" "$(phases)" "plan:work tasks:work"
ok "later token rows are the change only" "$(inputs)" "plan:10 tasks:10"
ok "the next phase starts where the last ended" "$(rows '.phase_times[1].started_at == .phase_times[0].ended_at')" "true"
ok "the ledger validates with the rows" "$("$S/schema.sh" validate ledger "$W/$L")" "valid ledger"
set_phase milestones; cpt >/dev/null; set_phase done; cpt >/dev/null
ok "a run that goes on after done records its new phase" "$(phases)" "plan:work tasks:work milestones:work"

# a fresh clone has no .autopilot/: the ledger alone says where the open phase started
run_repo feature tasks
printf 'phase_times:\n  - {phase: plan, kind: work, started_at: "2026-12-27T00:00:00Z", ended_at: "2026-12-27T00:10:00Z", wall_seconds: 600}\n' >>"$W/$L"
cpt >/dev/null; set_phase done; cpt >/dev/null
ok "without the clock file the phase starts at the last row's end" "$(rows '.phase_times[1] | "\(.phase) \(.started_at)"')" "tasks 2026-12-27T00:10:00Z"

# a wait that has its own row (a CI wait) is not counted twice
run_repo chore chore; cpt >/dev/null; started chore 2026-12-27T00:00:00Z
printf 'phase_times:\n  - {phase: pr, kind: ci, started_at: "2026-12-26T23:50:00Z", ended_at: "2026-12-27T00:10:00Z", wall_seconds: 1200}\n  - {phase: pr, kind: ci, started_at: "2026-12-27T00:05:00Z", ended_at: "2026-12-27T00:15:00Z", wall_seconds: 600}\n' >>"$W/$L"
set_phase done; cpt >/dev/null
ok "the wait's seconds are taken off the work row" "$(rows '.phase_times[2] | (.ended_at | fromdate) - (.started_at | fromdate) - .wall_seconds')" "900"

# a run that never ran a checkpoint is recorded by the handoff, after the merge
mkdir "$tmp/bin"; printf '#!/bin/sh\n[ "$1 $2" = "pr list" ] || echo MERGED\n' >"$tmp/bin/gh"; chmod +x "$tmp/bin/gh"
inrun() { (cd "$W" && PATH="$tmp/bin:$PATH" HOME="$H" "$@" 2>/dev/null); }
hand() { inrun "$S/handoff-check.sh" "$L" --close "$@"; }
run_repo chore chore; turn m1
ok "a handoff that is not done records nothing" "$(hand | head -1) $(phases)" "NOT DONE "
sed -i 's/^    state: running/    state: done/' "$W/$L"
# a status poll reads a finished run: it writes no row, so none ends when somebody looked
cp "$W/$L" "$tmp/chore.yml"; set_phase done; cp "$W/$L" "$tmp/before.yml"
ok "run-status reads the run as done" "$(inrun "$S/run-status.sh" --json . | jq -r .state)" "done"
ok "run-status leaves the ledger as it was" "$(cmp "$W/$L" "$tmp/before.yml" && echo same)" "same"
inrun "$S/verify-run.sh" . >/dev/null
ok "verify-run leaves the ledger as it was" "$(cmp "$W/$L" "$tmp/before.yml" && echo same)" "same"
ok "a handoff check without --close passes" "$(inrun "$S/handoff-check.sh" "$L" | head -1)" "OK"
ok "a handoff check without --close records nothing" "$(cmp "$W/$L" "$tmp/before.yml" && echo same)" "same"
cp "$tmp/chore.yml" "$W/$L"
out="$(hand)"
ok "the handoff passes" "$(head -1 <<<"$out")" "OK"
ok "the handoff records the run" "$(phases)" "chore:work"
ok "the handoff records the tokens" "$(inputs)" "chore:10"
ok "the handoff prints the lines of the done message" "$(sed 1d <<<"$out" | sed 's/ wall_s=.*//; s/ cache_read=.*//')" "Tokens: #9 flow=chore input=10
Wall: #9 flow=chore"
hand >/dev/null
ok "a second handoff adds nothing" "$(phases) $(inputs)" "chore:work chore:10"
# the done message carries both lines
printf 'msg: DONE\nunit: u9\nissue: 9\nresult: merged\nprs: []\ncriteria: met\nfollowups: []\ncleanup: none\n' >"$tmp/done.yml"
ok "a done message without the lines is refused" "$(hand --done "$tmp/done.yml" | grep -c '^- done message: no \(tokens\|wall\) line')" "2"
sed 1d <<<"$out" | sed 's/^Tokens: .*/tokens: "&"/; s/^Wall: .*/wall: "&"/' >>"$tmp/done.yml"
ok "a done message with both lines passes" "$(hand --done "$tmp/done.yml" | head -1)" "OK"
# a ledger that git tracks is not changed after its merge
run_repo feature done; sed -i 's/^    state: running/    state: done/' "$W/$L"
(cd "$W"; git add -f "$L"; git commit -qm l; git push -q origin HEAD:main 2>/dev/null)
ok "the handoff of a committed ledger passes" "$(hand | head -1)" "OK"
ok "a committed ledger stays clean at the handoff" "$(git -C "$W" status --porcelain)" ""

# no transcripts (a cloud thread): the wall row is still written, and the checkpoint says so
run_repo chore chore; cpt >/dev/null; set_phase done
ok "no transcripts: the tokens are named missing" "$(cpt | grep -c '^TOKENS none: ')" "1"
ok "no transcripts: the phase is still recorded" "$(phases)" "chore:work"
ok "no transcripts: the done line says unknown" "$(python3 -I "$S/autopilot-tokens.py" --done-line "$W/$L")" "Tokens: #9 flow=chore unknown"
# a ledger of another branch is another run's
run_repo chore chore; "$S/schema.sh" set "$W/$L" worktree_branch other; cpt >/dev/null; set_phase done; cpt >/dev/null
ok "a ledger of another branch gets no row" "$(phases)" ""

# bot-status: the elapsed time joins the activity cell, only when the unit has a start time
printf 'bot: bot-4\nprojects: [default]\ncap: 3\npriority: "none"\nlast_tick: "t"\nunits:\n  - {unit: u1, project: default, issue: 1, goal: g, depth: 1, flow: chore, model: sonnet, state: running, queue: 0, started_at: "2026-12-16T10:00:00Z", done_received: false, worktree_deleted: false, resets: []}\n  - {unit: u2, project: default, issue: 2, goal: g, depth: 1, flow: chore, model: sonnet, state: running, queue: 0, done_received: false, worktree_deleted: false, resets: []}\n' >"$tmp/bot.yml"
echo '{"time":"2026-12-16T11:05:00Z","gate":"PASS"}' >"$tmp/live.json"
out="$("$ROOT/scripts/autopilot/bot-status.sh" --ledger "$tmp/bot.yml" --live "$tmp/live.json")"
ok "elapsed in the row" "$(grep -c '| u1 | #1 | chore | sonnet | running | n/a (1h05m) |' <<<"$out")" "1"
ok "no start time, no elapsed" "$(grep -c '| u2 | #2 | chore | sonnet | running | n/a |' <<<"$out")" "1"
exit $fail
