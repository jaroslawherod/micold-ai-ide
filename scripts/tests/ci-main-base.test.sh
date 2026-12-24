#!/usr/bin/env bash
# Drives scripts/ci/ci-main-base.sh (#2578) over a crafted runs list in a throwaway repository.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
BASE="$ROOT/scripts/ci/ci-main-base.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failures=0
cases=0
cd "$work" || exit 1
git init -q
git config user.email t@example.com
git config user.name t
git config commit.gpgsign false
for n in 1 2 3 4 5; do echo "$n" >f; git add f; git commit -qm "c$n"; done
c() { git rev-parse "HEAD~$((5 - $1))"; }   # c 1 is the oldest, c 5 the tip
git checkout -q -b side "$(c 2)"; echo s >g; git add g; git commit -qm side; side="$(git rev-parse HEAD)"; git checkout -q -

# run <id> <number> <sha> <conclusion|null>
run() { printf '{"id":%s,"run_number":%s,"head_sha":"%s","status":"%s","conclusion":%s}' "$1" "$2" "$3" "$([ "$4" = null ] && echo in_progress || echo completed)" "$([ "$4" = null ] && echo null || echo "\"$4\"")"; }
runs() { local IFS=,; printf '{"workflow_runs":[%s]}' "$*" >"$work/runs.json"; }
expect() { # <name> <expected> [sha]
  local got
  got="$(CI_MAIN_RUNS_FILE="$work/runs.json" SHA="${3:-$(c 5)}" RUN_ID=99 "$BASE" 2>/dev/null)"
  cases=$((cases + 1))
  if [ "$got" = "$2" ]; then printf 'ok   %s\n' "$1"; else failures=$((failures + 1)); printf 'FAIL %s: want %s got %s\n' "$1" "$2" "$got"; fi
}

runs "$(run 1 1 "$(c 1)" success)" "$(run 2 2 "$(c 3)" success)" "$(run 99 3 "$(c 5)" null)"
expect "the newest earlier run, skipped commits in the range" "$(c 3)"
runs "$(run 1 1 "$(c 1)" success)" "$(run 2 2 "$(c 3)" cancelled)" "$(run 99 3 "$(c 5)" null)"
expect "a cancelled run proved nothing" "$(c 1)"
runs "$(run 1 1 "$(c 2)" success)" "$(run 2 2 "$(c 4)" failure)" "$(run 99 3 "$(c 5)" null)"
expect "a failed run is still a run" "$(c 4)"
runs "$(run 1 1 "$(c 2)" success)" "$(run 2 2 "$(c 4)" null)"
expect "a run still in progress is no base (it could be cancelled)" "$(c 2)"
runs "$(run 1 1 "$(c 2)" success)" "$(run 2 2 "$side" success)"
expect "a commit that is not an ancestor is ignored" "$(c 2)"
runs "$(run 1 1 "$(c 5)" success)"
expect "this commit's own earlier run is no base" ""
runs "$(run 1 1 "$(c 5)" success)" "$(run 2 2 "$(printf '%040d' 7)" success)"
expect "a commit this clone does not have is ignored" ""
runs
expect "no runs: nothing (the plan is then full)" ""
printf 'not json' >"$work/runs.json"
expect "garbage: nothing" ""
out="$(CI_MAIN_RUNS_FILE="$work/none.json" SHA="$(c 5)" RUN_ID=99 "$BASE" 2>/dev/null)"
cases=$((cases + 1)); if [ -z "$out" ]; then echo "ok   unreadable file: nothing"; else failures=$((failures + 1)); echo "FAIL unreadable file"; fi

printf '%s case(s), %s failure(s)\n' "$cases" "$failures"
[ "$failures" -eq 0 ]
