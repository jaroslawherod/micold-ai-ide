#!/usr/bin/env bash
# Drives scripts/release-e2e-gate.sh (#2475) against a stand-in `gh` serving canned jobs.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
SCRIPT="$PWD/scripts/release-e2e-gate.sh"
failures=0
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"
cat >"$work/bin/gh" <<'STANDIN'
#!/usr/bin/env bash
echo "gh $*" >>"$GH_LOG"
case "$*" in
  *"/runs?head_sha="*) cat "$GH_RUNS" ;;
  *"/jobs?"*) cat "$GH_JOBS" ;;
  "workflow run"*) : ;;
esac
STANDIN
chmod +x "$work/bin/gh"

jobs_file() { # <conclusion of the first job> [conclusion of the rest]
  local first="$1" rest="${2:-success}"
  printf 'orchestrator end to end on kind (linux, base)\t%s\n' "$first"
  for n in 'orchestrator end to end on kind (linux, auth)' 'orchestrator end to end on kind (linux, tokens)' \
    'local stack on kind (linux)' 'web client e2e on the real stack' 'unrelated job'; do
    printf '%s\t%s\n' "$n" "$rest"
  done
}
run() { # <name> <want exit> <want dispatch yes|no> ; jobs on stdin via $work/jobs
  local name="$1" want="$2" dispatch="$3" got=0
  : >"$work/log"
  echo 7 >"$work/runs"
  REPO=o/r SHA=abc REF=v1 E2E_WAIT_MINUTES=0 E2E_POLL_SECONDS=0 PATH="$work/bin:$PATH" \
    GH_LOG="$work/log" GH_RUNS="$work/runs" GH_JOBS="$work/jobs" "$SCRIPT" >"$work/out" 2>&1 || got=$?
  local did=no
  grep -q '^gh workflow run ci.yml' "$work/log" && did=yes
  if [ "$got" = "$want" ] && [ "$did" = "$dispatch" ]; then printf 'ok    %s\n' "$name"
  else printf 'FAIL  %s: exit %s (want %s), dispatched %s (want %s)\n' "$name" "$got" "$want" "$did" "$dispatch"; cat "$work/out"; failures=$((failures + 1)); fi
}

jobs_file success >"$work/jobs"; run "all green" 0 no
jobs_file failure >"$work/jobs"; run "a red shard blocks, no dispatch" 1 no
jobs_file skipped >"$work/jobs"; run "a skipped shard dispatches, then times out" 1 yes
jobs_file pending >"$work/jobs"; run "pending waits and times out" 1 no
: >"$work/jobs"; run "no e2e jobs dispatches" 1 yes
[ "$failures" -eq 0 ] && echo "release-e2e-gate: all cases passed" || { echo "release-e2e-gate: $failures failed"; exit 1; }
