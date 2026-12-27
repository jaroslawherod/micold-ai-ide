#!/usr/bin/env bash
# Runs the shell suites the build plan lists (#2463), several at a time (#2845: one after the other
# they took 11 minutes, four of which were two suites).
#
#   ci-shell-suites.sh [<suite>...]     (default: scripts/ci/ci-plan-select.sh shell-suites, from $PLAN)
#
# Each suite's output is printed whole when it ends, under its `== <suite>` line, so the log reads as
# it did one after the other. Every suite runs even when one failed; the end lists the time of each
# and the failures. Exit 1 when a suite failed, left no result (it never ran, or was killed), or
# when there was nothing to run.
#
# CI_SHELL_JOBS: how many at a time (default: the number of CPUs).
# Tested by scripts/tests/ci-shell-suites.test.sh.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [ "$#" -gt 0 ]; then suites=("$@"); else
  list="$("$here/ci-plan-select.sh" shell-suites)" || { echo "ci-shell-suites: cannot list the suites" >&2; exit 1; }
  mapfile -t suites < <(sed '/^$/d' <<<"$list")
fi
[ "${#suites[@]}" -gt 0 ] || { echo "ci-shell-suites: no suite to run" >&2; exit 1; }

jobs="${CI_SHELL_JOBS:-$(nproc 2>/dev/null || echo 2)}"
case "$jobs" in '' | *[!0-9]* | 0) jobs=2 ;; esac
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# The longest suites start first, so that none of them is left running alone at the end.
ordered=()
for slow in retired-env-release local-stack-session-probe close-out autopilot tokens-ts-drift verdict-guard run-status; do
  for t in "${suites[@]}"; do [ "$(basename -- "$t")" = "$slow.test.sh" ] && ordered+=("$t"); done
done
for t in "${suites[@]}"; do case " ${ordered[*]:-} " in *" $t "*) ;; *) ordered+=("$t") ;; esac; done

# run_one <work dir> <index> <suite>: its output, then "<rc> <seconds>" in <index>.result.
run_one() {
  local work="$1" i="$2" t="$3" start rc
  start="$(date +%s)"
  "$t" >"$work/$i.log" 2>&1 </dev/null
  rc=$?
  echo "$rc $(($(date +%s) - start))" >"$work/$i.result"
  {
    flock 9
    echo "== $t"
    cat "$work/$i.log"
    [ "$rc" -eq 0 ] || echo "== FAILED ($rc): $t"
  } 9>"$work/lock"
}
export -f run_one

for i in "${!ordered[@]}"; do printf '%s\0%s\0%s\0' "$work" "$i" "${ordered[$i]}"; done \
  | xargs -0 -n 3 -P "$jobs" bash -c 'run_one "$@"' run_one

echo
echo "== seconds per suite ($jobs at a time)"
for i in "${!ordered[@]}"; do
  secs="?"
  [ ! -s "$work/$i.result" ] || read -r _ secs <"$work/$i.result"
  printf '%5s  %s\n' "$secs" "${ordered[$i]}"
done | sort -rn

status=0
failed=()
for i in "${!ordered[@]}"; do
  rc="no result"
  [ ! -s "$work/$i.result" ] || read -r rc _ <"$work/$i.result"
  [ "$rc" = 0 ] || { failed+=("${ordered[$i]} ($rc)"); status=1; }
done
if [ "$status" -ne 0 ]; then
  echo "ci-shell-suites: ${#failed[@]} of ${#ordered[@]} suite(s) failed:"
  printf '  %s\n' "${failed[@]}"
else
  echo "ci-shell-suites: all ${#ordered[@]} suites passed"
fi
exit "$status"
