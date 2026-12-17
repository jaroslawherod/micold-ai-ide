#!/usr/bin/env bash
# `supervisor.sh recover` (specs/1814-supervisor-watch-recovery, contracts/recover-cli.md): limits,
# the classifier's decision order and its input handling, from fixtures. No gh, no MCP.
set -uo pipefail
# shellcheck source=lib/autopilot-fixtures.sh
. "$(dirname "$0")/lib/autopilot-fixtures.sh"
SUP="$S/supervisor.sh"
cd "$tmp" || exit 1
unset AUTOPILOT_SUP_DWELL AUTOPILOT_SUP_RESTART_CAP AUTOPILOT_SUP_CONTEXT_CAP

L="$tmp/supervisor.md"
"$SUP" ledger init --ledger "$L" --owner s-0 --cap 2 --grace 600 --source issues 12 >/dev/null
NOW=100000

# rs <file> <state> [since]: a run-status JSON in the shape of `run-status.sh --json`.
rs() { jq -nc --arg s "$2" --argjson t "${3:-$((NOW - 100))}" '{state: $s, since: $t, ledger: "specs/x/autopilot.yml"}' > "$1"; }
# sess <ref> [lifecycle activity parent last_activity context_tokens]: one `list_sessions` row;
# an empty argument leaves the field out.
sess() {
  jq -nc --arg r "$1" --arg l "${2-running}" --arg a "${3-working}" --arg p "${4:-}" \
    --arg la "${5:-}" --arg ct "${6:-}" \
    '{ref: $r, label: "x", ai_cli: "claude", worktree: "wt", is_caller: false}
     + (if $l != "" then {lifecycle: $l} else {} end) + (if $a != "" then {activity: $a} else {} end)
     + (if $p != "" then {parent: $p} else {} end)
     + (if $la != "" then {last_activity: ($la | tonumber)} else {} end)
     + (if $ct != "" then {context_tokens: ($ct | tonumber)} else {} end)'
}
# list <file> <row-json>...: a session list as a JSON array; wrap <file> turns it into {sessions}.
list() { local f="$1"; shift; printf '%s\n' "$@" | jq -s . > "$f"; }
wrap() { jq '{sessions: .}' "$1" > "$2"; }
# iv <branch> <epoch> <kind>: an *Interventions* row in the supervisor ledger.
iv() {
  grep -q '^## Interventions$' "$L" || printf '\n## Interventions\n\n| Run | When | What |\n|---|---|---|\n' >> "$L"
  echo "| $1 | $2 | $3 |" >> "$L"
}
# cls <run.json> <sessions.json> [more args]: classify session s-1 of branch wt as sup-a's child.
cls() { local r="$1" s="$2"; shift 2; "$SUP" recover classify --ledger "$L" --run "$r" --sessions "$s" --session s-1 --branch wt --now "$NOW" --me sup-a "$@"; }
# withenv <VAR=value> <cmd...>: runs a command or a function with one variable set (check runs it
# in a subshell, so nothing leaks).
withenv() { export "$1"; shift; "$@"; }

# --- T001: the family exists ------------------------------------------------------------------
check "recover without a subcommand exits 2" 2 'usage.*recover' "$SUP" recover
check "recover with an unknown subcommand exits 2" 2 'usage.*recover' "$SUP" recover frobnicate

# --- T003: limits (FR-015) --------------------------------------------------------------------
check "limits: three default lines" 0 '^dwell 1800 default restart-cap 2 default context-cap 150000 default$' \
  bash -c '"$0" recover limits | tr "\n" " " | sed "s/ $//"' "$SUP"
check "limits: dwell from the environment" 0 '^dwell 60 env$' bash -c 'AUTOPILOT_SUP_DWELL=60 "$0" recover limits | head -1' "$SUP"
check "limits: restart cap from the environment" 0 '^restart-cap 5 env$' bash -c 'AUTOPILOT_SUP_RESTART_CAP=5 "$0" recover limits | sed -n 2p' "$SUP"
check "limits: context cap from the environment" 0 '^context-cap 9000 env$' bash -c 'AUTOPILOT_SUP_CONTEXT_CAP=9000 "$0" recover limits | sed -n 3p' "$SUP"
check "limits: a non-numeric dwell exits 2 naming it" 2 'AUTOPILOT_SUP_DWELL' env AUTOPILOT_SUP_DWELL=30m "$SUP" recover limits
check "limits: a zero restart cap exits 2 naming it" 2 'AUTOPILOT_SUP_RESTART_CAP' env AUTOPILOT_SUP_RESTART_CAP=0 "$SUP" recover limits
check "limits: a negative context cap exits 2 naming it" 2 'AUTOPILOT_SUP_CONTEXT_CAP' env AUTOPILOT_SUP_CONTEXT_CAP=-1 "$SUP" recover limits
check "classify: an invalid limit exits 2 too" 2 'AUTOPILOT_SUP_DWELL' env AUTOPILOT_SUP_DWELL=x "$SUP" recover classify --run - --branch wt --now 1

# --- T004: arguments and input (FR-014, Edge Cases) -------------------------------------------
rs run.json running
list live.json "$(sess s-1 running working sup-a)"
check "classify: missing --run exits 2" 2 '\-\-run' "$SUP" recover classify --ledger "$L" --sessions live.json --session s-1 --branch wt --now "$NOW"
check "classify: missing --branch exits 2" 2 '\-\-branch' "$SUP" recover classify --ledger "$L" --run run.json --sessions live.json --session s-1 --now "$NOW"
check "classify: missing --now exits 2" 2 '\-\-now' "$SUP" recover classify --ledger "$L" --run run.json --sessions live.json --session s-1 --branch wt
check "classify: a non-numeric --now exits 2" 2 '\-\-now' cls run.json live.json --now soon
echo '{"ledger": "x"}' > nostate.json
check "classify: run-status without .state exits 2" 2 'state' cls nostate.json live.json
check "classify: a missing run-status file exits 2" 2 'run-status' cls /nonexistent live.json
check "classify: run-status from stdin" 0 '^none healthy$' bash -c '"$0" "$@" < run.json' \
  "$SUP" recover classify --ledger "$L" --run - --sessions live.json --session s-1 --branch wt --now "$NOW" --me sup-a
check "classify: sessions as an array" 0 '^none healthy$' cls run.json live.json
wrap live.json wrapped.json
check "classify: sessions as {sessions}" 0 '^none healthy$' cls run.json wrapped.json
check "classify: sessions from stdin" 0 '^none healthy$' bash -c '"$0" "$@" < live.json' \
  "$SUP" recover classify --ledger "$L" --run run.json --sessions - --session s-1 --branch wt --now "$NOW" --me sup-a
check "classify: a missing session list is unreadable, not dead" 0 '^none sessions-unreadable$' cls run.json /nonexistent
echo 'not json' > bad.json
check "classify: invalid session JSON is unreadable" 0 '^none sessions-unreadable$' cls run.json bad.json
echo '[]' > empty.json
check "classify: an empty session list is unreadable" 0 '^none sessions-unreadable$' cls run.json empty.json
echo '{"sessions": []}' > emptyw.json
check "classify: an empty {sessions} is unreadable" 0 '^none sessions-unreadable$' cls run.json emptyw.json
echo '{"other": 1}' > noarr.json
check "classify: an object without sessions is unreadable" 0 '^none sessions-unreadable$' cls run.json noarr.json
check "classify: no --sessions at all is unreadable" 0 '^none sessions-unreadable$' \
  "$SUP" recover classify --ledger "$L" --run run.json --session s-1 --branch wt --now "$NOW"
list future.json "$(sess s-1 running working sup-a $((NOW + 5000)))"
check "classify: activity in the future is age 0, not idle" 0 '^none healthy$' withenv AUTOPILOT_SUP_DWELL=1 cls run.json future.json
rs dnl.json dead-no-ledger
check "classify: a start in the future is age 0, within Grace" 0 '^none grace$' cls dnl.json live.json --started $((NOW + 9999))

# --- T005: early rules (FR-001a, FR-008, FR-013) ----------------------------------------------
rs done.json done
list other.json "$(sess s-9 running working sup-a)"
check "done: none done" 0 '^none done$' cls done.json live.json
check "done: none done even when the session is absent" 0 '^none done$' cls done.json other.json
check "done: none done even with an unreadable list" 0 '^none done$' cls done.json bad.json
list foreign.json "$(sess s-1 running working sup-b)"
rs stuck.json stuck
check "foreign parent: none foreign" 0 '^none foreign$' cls stuck.json foreign.json
list foreigndead.json "$(sess s-1 failed ended sup-b)"
check "foreign parent: never restarted" 0 '^none foreign$' cls run.json foreigndead.json
check "foreign parent without --me is not checked" 0 '^none healthy$' \
  "$SUP" recover classify --ledger "$L" --run run.json --sessions foreign.json --session s-1 --branch wt --now "$NOW"
list noparent.json "$(sess s-1 running working '')"
check "no parent field: not foreign" 0 '^none healthy$' cls run.json noparent.json
check "dead-no-ledger within Grace: none grace" 0 '^none grace$' cls dnl.json live.json --started $((NOW - 100))
check "dead-no-ledger at exactly Grace: none grace" 0 '^none grace$' cls dnl.json live.json --started $((NOW - 600))
check "dead-no-ledger at Grace + 1: report lost-grace" 0 '^report lost-grace$' cls dnl.json live.json --started $((NOW - 601))
check "dead-no-ledger past Grace: report lost-grace" 0 '^report lost-grace$' cls dnl.json live.json --started $((NOW - 700))
check "dead-no-ledger: --grace overrides the ledger's" 0 '^report lost-grace$' cls dnl.json live.json --started $((NOW - 100)) --grace 50
check "dead-no-ledger: before an unreadable list" 0 '^report lost-grace$' cls dnl.json bad.json --started $((NOW - 700))
rs blocked.json blocked
list dead.json "$(sess s-1 failed ended sup-a)"
check "blocked: report blocked" 0 '^report blocked$' cls blocked.json live.json
check "blocked: report blocked before dead" 0 '^report blocked$' cls blocked.json dead.json
rs asking.json asking
check "asking: route asking" 0 '^route asking$' cls asking.json live.json
check "asking but dead: restart first" 0 '^restart dead$' cls asking.json dead.json

# --- T006: the dead rule (FR-002, FR-003) -----------------------------------------------------
check "dead: session absent from the list" 0 '^restart dead$' cls run.json other.json
for lc in idle failed interrupted_resumable stopped; do
  list "lc-$lc.json" "$(sess s-1 "$lc" working sup-a)"
  check "dead: lifecycle $lc" 0 '^restart dead$' cls run.json "lc-$lc.json"
done
for ac in ended stopped; do
  list "ac-$ac.json" "$(sess s-1 running "$ac" sup-a)"
  check "dead: activity $ac" 0 '^restart dead$' cls run.json "ac-$ac.json"
done
for lc in starting restarting; do
  list "lc-$lc.json" "$(sess s-1 "$lc" working sup-a)"
  check "live: lifecycle $lc is never acted on" 0 '^none healthy$' cls run.json "lc-$lc.json"
done
check "dead: an empty --session" 0 '^restart dead$' \
  "$SUP" recover classify --ledger "$L" --run run.json --sessions live.json --session "" --branch wt --now "$NOW" --me sup-a
check "dead: no --session" 0 '^restart dead$' \
  "$SUP" recover classify --ledger "$L" --run run.json --sessions live.json --branch wt --now "$NOW" --me sup-a
check "dead: a stuck run with a dead session restarts" 0 '^restart dead$' cls stuck.json dead.json
check "dead: never restart on an unreadable list" 0 '^none sessions-unreadable$' cls run.json bad.json
check "dead: never restart on an empty list" 0 '^none sessions-unreadable$' cls run.json empty.json

# --- T007: live rules with no rows (FR-004, FR-007, FR-009) -----------------------------------
check "stuck: nudge stalled-first" 0 '^nudge stalled-first$' cls stuck.json live.json
list idle.json "$(sess s-1 running waiting sup-a $((NOW - 1801)))"
check "running idle past the dwell limit: nudge stalled-first" 0 '^nudge stalled-first$' cls run.json idle.json
list fresh.json "$(sess s-1 running waiting sup-a $((NOW - 1800)))"
check "running idle exactly the dwell limit: not yet" 0 '^none healthy$' cls run.json fresh.json
check "idle limit follows AUTOPILOT_SUP_DWELL" 0 '^nudge stalled-first$' withenv AUTOPILOT_SUP_DWELL=60 cls run.json fresh.json
list nolast.json "$(sess s-1 running waiting sup-a)"
check "running without last_activity: none healthy" 0 '^none healthy$' cls run.json nolast.json
rs ci.json waiting-ci
check "waiting-ci idle is not stalled" 0 '^none healthy$' cls ci.json idle.json
check "asking idle is routed, not nudged" 0 '^route asking$' cls asking.json idle.json
list over.json "$(sess s-1 running working sup-a '' 150001)"
check "over the context cap: clear-resume over-cap" 0 '^clear-resume over-cap$' cls run.json over.json
check "over the cap and stuck: clear-resume first" 0 '^clear-resume over-cap$' cls stuck.json over.json
list atcap.json "$(sess s-1 running working sup-a '' 150000)"
check "at the context cap: not over" 0 '^none healthy$' cls run.json atcap.json
check "context cap follows AUTOPILOT_SUP_CONTEXT_CAP" 0 '^clear-resume over-cap$' withenv AUTOPILOT_SUP_CONTEXT_CAP=1000 cls run.json atcap.json
check "no context_tokens: never over the cap" 0 '^none healthy$' withenv AUTOPILOT_SUP_CONTEXT_CAP=1 cls run.json live.json
check "over the cap but dead: restart, never clear-resume" 0 '^restart dead$' cls run.json \
  "$(list overdead.json "$(sess s-1 failed ended sup-a '' 999999)"; echo overdead.json)"
check "healthy running: none healthy" 0 '^none healthy$' cls run.json live.json
check "healthy waiting-ci: none healthy" 0 '^none healthy$' cls ci.json live.json
check "unknown run-status state exits 2" 2 'state' cls "$(rs odd.json sideways; echo odd.json)" live.json

# --- M2: Interventions rows, ladder, deaths, escalation (#1814) --------------------------------
# cb <branch> <run.json> <sessions.json> [more args]: classify session s-1 of <branch>.
cb() { local b="$1"; shift; cls "$@" --branch "$b"; }
rss() { jq -nc --arg s "$2" --argjson t "$3" '{state: $s, since: $t, ledger: "specs/x/autopilot.yml"}' > "$1"; }

# T009: record (FR-010)
L2="$tmp/sup2.md"
"$SUP" ledger init --ledger "$L2" --owner s-0 --cap 2 --grace 600 --source issues 12 >/dev/null
check "record: prints the row" 0 '^\| wt \| 1000 \| nudge \|$' "$SUP" recover record --ledger "$L2" wt 1000 nudge
check "record: the section and header were created" 0 'Interventions' grep -n '^## Interventions$' "$L2"
check "record: header row" 0 'Run \| When \| What' grep -n '| Run | When | What |' "$L2"
"$SUP" recover record --ledger "$L2" wt 1100 restart >/dev/null
check "record: one row per call, appended" 0 '^2$' bash -c 'grep -cE "^\| wt \| [0-9]+ \| (nudge|restart) \|$" "$0"' "$L2"
check "record: one section only" 0 '^1$' bash -c 'grep -c "^## Interventions$" "$0"' "$L2"
sum="$(cksum < "$L2")"
check "record: a | in the branch exits 2" 2 'branch' "$SUP" recover record --ledger "$L2" 'a|b' 1 nudge
check "record: a non-numeric epoch exits 2" 2 'epoch' "$SUP" recover record --ledger "$L2" wt soon nudge
check "record: an unknown kind exits 2" 2 'kind' "$SUP" recover record --ledger "$L2" wt 1 frob
check "record: missing arguments exit 2" 2 'usage' "$SUP" recover record --ledger "$L2" wt 1
check "record: a rejected call writes nothing" 0 "^$sum\$" bash -c 'cksum < "$0"' "$L2"
for k in restart nudge interrupt-resume clear-resume escalate; do
  check "record: kind $k accepted" 0 "\\| $k \\|\$" "$SUP" recover record --ledger "$L2" wt 5 "$k"
done
check "record: run-row parsing ignores the section" 0 '^ok$' bash -c '"$0" ledger table --ledger "$1" | { grep -c nudge || true; } | grep -qx 0 && echo ok' "$SUP" "$L2"

# T010: the stall ladder (FR-005..007, FR-011)
S=$((NOW - 10000))
rss st.json stuck "$S"
check "ladder: no rows nudge" 0 '^nudge stalled-first$' cb l1 st.json live.json
iv l2 $((NOW - 100)) nudge
check "ladder: young nudge waits" 0 '^none stalled-wait$' cb l2 st.json live.json
iv l3 $((NOW - 1800)) nudge
check "ladder: old nudge interrupts" 0 '^interrupt-resume stalled-nudged$' cb l3 st.json live.json
iv l4 $((NOW - 3000)) nudge; iv l4 $((NOW - 100)) interrupt-resume
check "ladder: young interrupt waits" 0 '^none stalled-wait$' cb l4 st.json live.json
iv l5 $((NOW - 3600)) nudge; iv l5 $((NOW - 1800)) interrupt-resume
check "ladder: old interrupt escalates" 0 '^escalate stalled-spent$' cb l5 st.json live.json
iv l5 $((NOW - 1700)) escalate
check "ladder: escalated once, then none" 0 '^none escalated$' cb l5 st.json live.json
rss st2.json stuck $((NOW - 50))
check "ladder: a newer since restarts at nudge" 0 '^nudge stalled-first$' cb l5 st2.json live.json
iv l6 $((NOW - 50000)) nudge; iv l6 $((NOW - 49000)) interrupt-resume; iv l6 $((NOW - 40000)) escalate
check "ladder: rows before the episode do not count" 0 '^nudge stalled-first$' cb l6 st.json live.json
iv l6 $((NOW - 9000)) nudge; iv l6 $((NOW - 7000)) interrupt-resume
check "ladder: a second episode escalates again" 0 '^escalate stalled-spent$' cb l6 st.json live.json
iv l7 $((NOW - 3000)) nudge
list idle3.json "$(sess s-1 running waiting sup-a $((NOW - 2970)))"
check "ladder: idle answer within 60 s of our row stays in the episode" 0 '^interrupt-resume stalled-nudged$' cb l7 run.json idle3.json
list idle3b.json "$(sess s-1 running waiting sup-a $((NOW - 2940)))"
check "ladder: idle answer exactly 60 s after our row stays" 0 '^interrupt-resume stalled-nudged$' cb l7 run.json idle3b.json
list idle3c.json "$(sess s-1 running waiting sup-a $((NOW - 2939)))"
check "ladder: idle answer 61 s after our row resets" 0 '^nudge stalled-first$' cb l7 run.json idle3c.json
list idle4.json "$(sess s-1 running waiting sup-a $((NOW - 1900)))"
check "ladder: later activity resets the episode" 0 '^nudge stalled-first$' cb l7 run.json idle4.json
check "ladder: over the cap while stalled takes clear-resume at once" 0 '^clear-resume over-cap$' cb l8 st.json over.json
rss ov.json running $((NOW - 100))
iv l9 $((NOW - 50)) clear-resume
check "over-cap-done: a row at or after since" 0 '^none over-cap-done$' cb l9 ov.json over.json
iv l10 $((NOW - 500)) clear-resume
check "over-cap: a row before since does not count" 0 '^clear-resume over-cap$' cb l10 ov.json over.json

# T011: deaths (FR-006, FR-011)
check "death: no restarts yet restarts" 0 '^restart dead$' cb d1 run.json dead.json
iv d2 $((NOW - 9000)) restart
check "death: below the cap restarts" 0 '^restart dead$' cb d2 run.json dead.json
iv d3 $((NOW - 9000)) restart; iv d3 $((NOW - 5000)) restart
check "death: at the cap escalates dead-cap" 0 '^escalate dead-cap$' cb d3 run.json dead.json
iv d3 $((NOW - 100)) escalate
check "death: escalate row after the newest restart is none escalated" 0 '^none escalated$' cb d3 run.json dead.json
iv d3 $((NOW - 50)) restart
check "death: a hand restart after the cap escalates again" 0 '^escalate dead-cap$' cb d3 run.json dead.json
iv d4 $((NOW - 30000)) restart; iv d4 $((NOW - 20000)) nudge; iv d4 $((NOW - 10000)) restart
check "death: restarts span the whole life" 0 '^escalate dead-cap$' cb d4 run.json dead.json

# T012: recovered marker, record then classify, escalation text (FR-006, FR-010, FR-015)
check "escalated yes on a healthy run: recovered" 0 '^none recovered$' cb h1 run.json live.json --escalated yes
check "escalated no on a healthy run: healthy" 0 '^none healthy$' cb h1 run.json live.json --escalated no
check "escalated absent on a healthy run: healthy" 0 '^none healthy$' cb h1 run.json live.json
check "marker never suppresses a stall escalation" 0 '^escalate stalled-spent$' cb l11 st.json live.json --escalated yes \
  --now "$NOW" --ledger "$(iv l11 $((NOW - 3600)) nudge; iv l11 $((NOW - 1800)) interrupt-resume; echo "$L")"
check "marker never suppresses a death escalation" 0 '^escalate dead-cap$' cb d3b run.json dead.json --escalated yes \
  --ledger "$(iv d3b 1 restart; iv d3b 2 restart; echo "$L")"
"$SUP" recover record --ledger "$L" r1 $((NOW - 1800)) nudge >/dev/null
check "record then classify gives the next rung" 0 '^interrupt-resume stalled-nudged$' cb r1 st.json live.json
iv e1 $((NOW - 7000)) nudge; iv e1 5 restart; iv e2 1 nudge
check "escalation: first line" 0 '^#12 e1: no convergence \(dead-cap\)$' bash -c '"$0" recover escalation --ledger "$1" 12 e1 dead-cap | head -1' "$SUP" "$L"
check "escalation: limits line" 0 '^limits: dwell 1800s, restart cap 2, context cap 150000$' bash -c '"$0" recover escalation --ledger "$1" 12 e1 dead-cap | sed -n 2p' "$SUP" "$L"
check "escalation: rows oldest first, only that branch" 0 '^5 restart\|'"$((NOW - 7000))"' nudge$' \
  bash -c '"$0" recover escalation --ledger "$1" 12 e1 dead-cap | tail -n +3 | paste -sd"|" -' "$SUP" "$L"
check "escalation: missing arguments exit 2" 2 'usage' "$SUP" recover escalation --ledger "$L" 12 e1

# --- M3 T017: skill text (FR-001a, FR-003, FR-012, FR-013, FR-016, Edge Cases) -----------------
K="$ROOT/.claude/skills/orchestrator-bot/supervisor.md"
# sec <from> <to>: the skill's text from heading `## <from>` up to heading `## <to>`.
sec() { awk -v a="## $1" -v b="## $2" '$0 == a {on = 1} on && $0 == b && $0 != a {exit} on' "$K"; }
# in_order <from> <to> <token>...: each token's first occurrence in the section lies after the
# previous one's; prints ok.
in_order() {
  local text last=-1 pos t; text="$(sec "$1" "$2")"; shift 2
  for t in "$@"; do
    pos="$(printf '%s' "$text" | grep -boF -- "$t" | head -1 | cut -d: -f1)"
    [ -n "$pos" ] && [ "$pos" -gt "$last" ] || { echo "out of order or missing: $t"; return 1; }
    last="$pos"
  done
  echo ok
}
# has <from> <to> <regex>: the section has a line matching <regex>.
has() { sec "$1" "$2" | grep -nE -- "$3"; }
check "skill: a Recover section between Restart and Report" 0 '^ok$' \
  bash -c 'r=$(grep -n "^## Restart$" "$0" | cut -d: -f1); v=$(grep -n "^## Recover$" "$0" | cut -d: -f1); p=$(grep -n "^## Report$" "$0" | cut -d: -f1); [ -n "$v" ] && [ "$r" -lt "$v" ] && [ "$v" -lt "$p" ] && echo ok' "$K"
check "recover: the order per run" 0 '^ok$' in_order Recover Report \
  'runs-of-parent.sh <your ref> --check' 'run-status JSON' 'supervisor.sh recover classify' \
  'classify again' 'supervisor.sh recover record' '**Effect.**' 'Note "<error>"'
check "recover: runs in ascending issue order" 0 'ascending issue order' has Recover Report 'ascending issue order'
check "recover: orphans are reported, never acted on" 0 'orphans' has Recover Report -- '--orphans.*removed.*never'
check "recover: an unreadable list takes no action" 0 'sessions-unreadable' has Recover Report 'sessions-unreadable.*no action'
check "recover: classify passes the owner, the Note marker and the Started cell" 0 '^ok$' \
  bash -c 'for w in "--me <your ref>" "--escalated yes" "--started <Started>" "--session <Session>"; do grep -qF -- "$w" <<<"$0" || exit 1; done; echo ok' "$(sec Recover Report)"
check "recover: re-read then skip when the action changed" 0 'skip' has Recover Report 'classify again.*skip'
check "recover: restart creates a session with the resume prompt and sets Session" 0 'create_session' \
  has Recover Report '`restart`.*create_session.*/speckit-autopilot resume.*Session <id>.*Note "".*route drop'
check "recover: the fixed nudge text" 0 'Status check' has Recover Report \
  'Status check from the supervisor: continue, or write what blocks you into your ledger\.'
check "recover: interrupt-resume interrupts, then resumes" 0 'interrupt_session' has Recover Report '`interrupt-resume`.*interrupt_session.*/speckit-autopilot resume'
check "recover: clear-resume sends /clear, then the resume prompt after the send returns" 0 'clear' \
  has Recover Report '`clear-resume`.*`/clear`.*after.*returns.*/speckit-autopilot resume'
check "recover: escalate records, marks the Note and reports the escalation text" 0 'escalation' \
  has Recover Report '`escalate`.*Note "escalated: <reason>".*recover escalation'
check "recover: recovered after dead-cap records a restart row" 0 'recovered' has Recover Report '`recovered`.*dead-cap.*restart'
check "recover: not_found blanks the Session cell" 0 'not_found' has Recover Report 'not_found.*Session ""'
check "recover: a failed effect leaves the row and a Note, never retried" 0 'Failure' has Recover Report 'leaves the row.*never retr'
check "recover: blocked is never restarted" 0 'blocked' has Recover Report '`blocked`.*never restart'
check "restart: step 4 runs Recover, never turns a dead row into lost" 0 '^ok$' \
  bash -c 'l=$(grep -E "^4\. " <<<"$0"); grep -qF "*Recover*" <<<"$l" && ! grep -q "State lost" <<<"$l" && echo ok' "$(sec Restart Recover)"
check "report: the old never-restart sentence is gone" 1 '^$' grep -n 'Never unblock or restart' "$K"
check "report: still never unblocks, restarts only through Recover" 0 'Never unblock' has Report 'Route questions' 'Never unblock.*\*Recover\*'
check "watcher: recovery runs after any exit, CEILING included" 0 'CEILING' has Watcher '~' 'any exit.*`CEILING` included.*\*Recover\*'
check "watcher: no watcher when no run is starting or running" 0 'start no watcher' has Watcher '~' 'No row is `starting` or `running`: start no watcher'
check "skill: never reads session output" 1 '^$' grep -n 'read_session_output' "$K"

# --- M3 T019: scripted multi-wake fixture, SC-001..SC-006 (quickstart B) ------------------------
# The skill's per-run order with fakes for the MCP effects: classify, re-read and classify again
# (equal or skip), record, effect. Every effect appends `<branch> <action>` to $ACTS; a fake
# create_session hands out s-<n>. The *Interventions* rows must equal the actions (SC-004).
L3="$tmp/sup3.md"; ACTS="$tmp/acts"; : > "$ACTS"
"$SUP" ledger init --ledger "$L3" --owner s-0 --cap 3 --grace 600 --source issues 21 22 23 >/dev/null
# wake <issue> <branch> <run.json> <sessions.json> <now>: one wake of one run, as SKILL *Recover*.
wake() {
  local n="$1" b="$2" r="$3" s="$4" now="$5" sid note esc=no out again id
  sid="$("$SUP" ledger get --ledger "$L3" "$n" Session)"
  note="$("$SUP" ledger get --ledger "$L3" "$n" Note)"
  case "$note" in escalated*) esc=yes ;; esac
  out="$("$SUP" recover classify --ledger "$L3" --run "$r" --sessions "$s" --session "$sid" --branch "$b" --now "$now" --me sup-a --escalated "$esc")"
  case "${out%% *}" in
    none)
      [ "$out" = "none recovered" ] || return 0
      "$SUP" ledger set --ledger "$L3" "$n" Note ""
      [ "$note" = "escalated: dead-cap" ] && "$SUP" recover record --ledger "$L3" "$b" "$now" restart >/dev/null && echo "$b restart" >> "$ACTS"
      return 0 ;;
    route|report) return 0 ;;
  esac
  again="$("$SUP" recover classify --ledger "$L3" --run "$r" --sessions "$s" --session "$sid" --branch "$b" --now "$now" --me sup-a --escalated "$esc")"
  [ "$again" = "$out" ] || return 0
  "$SUP" recover record --ledger "$L3" "$b" "$now" "${out%% *}" >/dev/null
  echo "$b ${out%% *}" >> "$ACTS"
  case "${out%% *}" in
    restart) id="s-$(wc -l < "$ACTS" | tr -d ' ')"; "$SUP" ledger set --ledger "$L3" "$n" Session "$id"
             "$SUP" ledger set --ledger "$L3" "$n" Note "" ;;
    escalate) "$SUP" ledger set --ledger "$L3" "$n" Note "escalated: ${out#* }" ;;
  esac
}
# rows <branch> <kind>: that branch's rows of that kind.
rows() { grep -cE "^\| $1 \| [0-9]+ \| $2 \|$" "$L3"; }
T0=200000
# SC-001: a killed session is running again in a new session within one wake.
"$SUP" ledger set --ledger "$L3" 21 Session s-old
rss sc1.json running $((T0 - 100))
list sc1-dead.json "$(sess s-9 running working sup-a)"
wake 21 sc1 sc1.json sc1-dead.json "$T0"
check "SC-001: one restart row" 0 '^1$' rows sc1 restart
check "SC-001: the Session cell holds the new session" 0 '^s-1$' "$SUP" ledger get --ledger "$L3" 21 Session
list sc1-live.json "$(sess s-1 running working sup-a)"
wake 21 sc1 sc1.json sc1-live.json $((T0 + 600))
check "SC-001: the new session is healthy, no second restart" 0 '^1$' rows sc1 restart
# SC-002: a stuck run, wakes one dwell limit apart: nudge, interrupt-resume, escalate, then none.
"$SUP" ledger set --ledger "$L3" 22 Session s-1
rss sc2.json stuck $((T0 - 100))
for k in 0 1 2 3 4; do wake 22 sc2 sc2.json sc1-live.json $((T0 + k * 1800)); done
check "SC-002: one nudge, one interrupt-resume, one escalate" 0 '^1 1 1$' \
  echo "$(rows sc2 nudge) $(rows sc2 interrupt-resume) $(rows sc2 escalate)"
check "SC-002: the Note marks the run escalated" 0 '^escalated: stalled-spent$' "$SUP" ledger get --ledger "$L3" 22 Note
rss sc2b.json running $((T0 + 9000))
wake 22 sc2 sc2b.json sc1-live.json $((T0 + 9100))
check "SC-002: a run that progressed is recovered and its Note cleared" 0 '^$' "$SUP" ledger get --ledger "$L3" 22 Note
# SC-003: healthy runs, 50 wakes: no record, no send.
"$SUP" ledger set --ledger "$L3" 23 Session s-1
before="$(wc -l < "$ACTS")"
for k in $(seq 1 50); do
  for b in h1 h2 h3; do wake 23 "$b" sc1.json sc1-live.json $((T0 + k * 600)); done
done
check "SC-003: 50 wakes of 3 healthy runs act 0 times" 0 "^$before\$" bash -c 'wc -l < "$0" | tr -d " "' "$ACTS"
check "SC-003: and write no row" 0 '^0$' bash -c 'grep -cE "^\| h[123] \|" "$0"; true' "$L3"
# SC-005: a run of another parent is never acted on.
list sc5.json "$(sess s-1 failed ended sup-b)"
wake 23 sc5 sc1.json sc5.json "$T0"
check "SC-005: a foreign dead run gets no row" 0 '^0$' bash -c 'grep -cE "^\| sc5 \|" "$0"; true' "$L3"
# SC-006: over the context cap: one clear-resume, never a restart; the next wake does nothing.
list sc6.json "$(sess s-1 running working sup-a '' 200000)"
wake 23 sc6 sc1.json sc6.json "$T0"
wake 23 sc6 sc1.json sc6.json $((T0 + 600))
check "SC-006: one clear-resume, 0 restarts" 0 '^1 0$' echo "$(rows sc6 clear-resume) $(rows sc6 restart)"
# SC-004: every row is an action and every action a row, against literal expected rows.
check "SC-004: Interventions rows equal the expected actions" 0 '^ok$' \
  bash -c 'diff <(sed -nE "s/^\| ([^ |]+) \| [0-9]+ \| ([a-z-]+) \|$/\1 \2/p" "$0" | sort) <(printf "%s\n" "sc1 restart" "sc2 nudge" "sc2 interrupt-resume" "sc2 escalate" "sc6 clear-resume" | sort) && echo ok' "$L3"

echo "supervisor-recover: $cases case(s), $failures failure(s)"
[ "$failures" -eq 0 ]
