#!/usr/bin/env bash
# #2720: the unit's durable state record, beat and watcher file under .autopilot/. Shell only; `gh` is
# the fixture stub. Covers the record's content and schema (US1.1), the beat and its no-record rule
# (US1.2), the watcher file and log place (US1.3) and survival of a killed writer and a deleted
# $TMPDIR.
set -uo pipefail
# shellcheck source=lib/autopilot-fixtures.sh
. "$(dirname "$0")/lib/autopilot-fixtures.sh"
unset AUTOPILOT_SUPERVISED AUTOPILOT_LOG_DIR
U="$S/unit-state.sh"
LEDGER=specs/quick/2026-12-19-42-y.autopilot.yml

# A repo on branch wt with a ledger naming it; GH_FIXTURES set.
unit() { d="$(new_repo)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"; yaml_ledger "$LEDGER" wt chore None.; }
field() { jq -r ".$1 | tostring" .autopilot/unit-state.json; }
hook() { echo "{\"cwd\":\"$1\"}" | python3 "$S/context-hook.py"; }

unit
check "write: no record before the first write" 0 '^RECORD none$' "$U" show
check "write: succeeds" 0 '' "$U" write
check "write: the record is valid against schema unit-state" 0 '^valid unit-state$' "$S/schema.sh" validate unit-state .autopilot/unit-state.json
check "write: branch" 0 '^wt$' field branch
check "write: head is the commit" 0 "^$(git rev-parse HEAD)\$" field head
check "write: task is the ledger phase when it has no task row" 0 '^chore$' field task
check "write: pr is null when no PR is open" 0 '^null$' field pr
check "write: ledger path is relative to the worktree" 0 "^$LEDGER\$" field ledger
check "write: gh_auth ok" 0 '^ok$' field gh_auth
check "write: written is a UTC time" 0 '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:]{8}Z$' field written

yaml_ledger "$LEDGER" wt chore None. 7; sed -i 's/state: merged/state: open/' "$LEDGER"
"$U" write
check "write: pr is the open PR" 0 '^7$' field pr
check "write: a PR record is still valid" 0 '^valid unit-state$' "$S/schema.sh" validate unit-state .autopilot/unit-state.json
touch "$d/fx/auth.fail"; "$U" write
check "write: failing gh auth is recorded" 0 '^failed$' field gh_auth
check "write: a failing gh auth still validates" 0 '^valid unit-state$' "$S/schema.sh" validate unit-state .autopilot/unit-state.json
check "write: a missing ledger fails and keeps the record" 2 'no ledger' "$U" write nowhere.yml
check "write: the record survived the failed write" 0 '^valid unit-state$' "$S/schema.sh" validate unit-state .autopilot/unit-state.json

# checkpoint.sh writes the record
unit; rm -rf .autopilot
check "checkpoint: runs (context unknown: exit 2)" 2 'BRANCH' env HOME="$d/home" "$S/checkpoint.sh" "Chore 42" "$LEDGER"
check "checkpoint: writes the record" 0 '^valid unit-state$' "$S/schema.sh" validate unit-state .autopilot/unit-state.json

# beat: the shell command and the hook
unit
check "beat: no record, no file (command)" 0 '^none$' bash -c "$U beat; [ -e .autopilot/beat ] && echo yes || echo none"
check "beat: no record, no file (hook)" 0 '^none$' bash -c "$(declare -f hook); S=$S; hook '$PWD'; [ -e .autopilot/beat ] && echo yes || echo none"
check "beat: no .autopilot directory made without a record" 0 '^none$' bash -c '[ -e .autopilot ] && echo yes || echo none'
"$U" write
mkdir -p sub; echo 100 > .autopilot/beat
hook "$PWD/sub"
check "beat: the hook moves the beat forward from a subdirectory" 0 '^yes$' bash -c '[ "$(cat .autopilot/beat)" -gt 100 ] && echo yes'
echo 100 > .autopilot/beat; "$U" beat
check "beat: the command moves the beat forward" 0 '^yes$' bash -c '[ "$(cat .autopilot/beat)" -gt 100 ] && echo yes'
check "show: prints record, beat and no watcher" 0 '^BEAT [0-9]+ \([0-9]+s ago\)$' "$U" show

# the watcher file and the log place of wait-merge.sh
unit; "$U" write
export AUTOPILOT_POLL=0 AUTOPILOT_CHECKLESS_AFTER=0
pr_json "$d/fx" 5 MERGED > "$d/fx/pr-5.json"
check "watcher: a terminal line" 0 '^MERGED 5 abc123' "$S/wait-merge.sh" 5
check "watcher: removed on the terminal line" 0 '^none$' bash -c '[ -e .autopilot/watcher-5.json ] && echo yes || echo none'

unit; "$U" write
pr_json "$d/fx" 5 OPEN COMPLETED FAILURE > "$d/fx/pr-5.json"
check "watcher: red" 1 '^RED 5 77 ' "$S/wait-merge.sh" 5
check "watcher: the log is under .autopilot/logs" 0 'E0308' cat .autopilot/logs/pr-5-failed.log

# a killed watcher and a deleted $TMPDIR leave the record, beat and watcher file readable
unit; "$U" write; "$U" beat
pr_json "$d/fx" 5 OPEN > "$d/fx/pr-5.json"
mkdir -p "$d/tmpdir"
TMPDIR="$d/tmpdir" AUTOPILOT_POLL=1 AUTOPILOT_CHECKLESS_AFTER=999 "$S/wait-merge.sh" 5 >/dev/null 2>&1 &
wpid=$!
for _ in $(seq 1 50); do [ -s .autopilot/watcher-5.json ] && break; sleep 0.1; done
check "watcher: holds its pid" 0 "^$wpid\$" jq -r .pid .autopilot/watcher-5.json
check "watcher: holds the pr" 0 '^5$' jq -r .pr .autopilot/watcher-5.json
b1="$(jq -r .beat .autopilot/watcher-5.json)"; sleep 2.2; b2="$(jq -r .beat .autopilot/watcher-5.json)"
check "watcher: the beat moves on each poll" 0 '^yes$' bash -c "[ $b2 -gt $b1 ] && echo yes"
kill -9 "$wpid"; wait "$wpid" 2>/dev/null; rm -rf "$d/tmpdir"
check "killed: the record is readable" 0 '^valid unit-state$' "$S/schema.sh" validate unit-state .autopilot/unit-state.json
check "killed: the beat is readable" 0 '^[0-9]+$' cat .autopilot/beat
check "killed: the watcher file is readable and stale" 0 "\"pid\": $wpid" cat .autopilot/watcher-5.json
check "killed: show prints all three" 0 'WATCHER watcher-5.json' "$U" show

cd "$ROOT"
echo "unit-state: $cases case(s), $failures failure(s)"
[ "$failures" -eq 0 ]
