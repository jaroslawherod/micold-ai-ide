#!/usr/bin/env bash
# Drives scripts/ci/ci-peak-memory.sh (#2382 M5): the per-job peak memory that `ci complete` reports.
# The memory figures come from a stand-in meminfo file, so what is checked is the arithmetic and the
# annotation, not the runner.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/ci/ci-peak-memory.sh"
failures=0
pass() { printf 'ok    %s\n' "$1"; }
fail() { printf 'FAIL  %s\n' "$1"; [ $# -gt 1 ] && printf '      %s\n' "$2"; failures=$((failures + 1)); }

work="$(mktemp -d)"
trap 'kill "$(cat "$work/peak.pid" 2>/dev/null)" 2>/dev/null; rm -rf "$work"' EXIT
# alive <pid>: running, not a zombie (an orphan's reaper may be slow to collect it).
alive() { [ -n "$1" ] && [ -r "/proc/$1/stat" ] && [ "$(awk '{print $3}' "/proc/$1/stat")" != Z ]; }

meminfo() { # <total kB> <available kB>
  printf 'MemTotal:       %s kB\nMemFree:          1000 kB\nMemAvailable:   %s kB\n' "$1" "$2" >"$work/meminfo"
}
env_run() { CI_MEMINFO="$work/meminfo" CI_PEAK_FILE="$work/peak" GITHUB_STEP_SUMMARY="$work/summary" "$S" "$@"; }

# 16000 MiB total; 4000 MiB used, then 2000 MiB used: the peak is the larger sample.
meminfo 16384000 12288000
env_run sample
meminfo 16384000 14336000
env_run sample
out="$(env_run report 2>&1)"
if grep -qx '::notice title=peak memory::4000 MiB of 16000 MiB (25%)' <<<"$out"; then
  pass "report annotates the largest sample"
else
  fail "report annotates the largest sample" "$out"
fi
if grep -q 'Peak memory: 4000 MiB of 16000 MiB (25%)' "$work/summary" 2>/dev/null; then
  pass "report writes the job summary"
else
  fail "report writes the job summary" "$(cat "$work/summary" 2>/dev/null)"
fi

# report takes a last sample, so a short job that never sampled still has a figure.
rm -f "$work/peak"
meminfo 16384000 8192000
out="$(env_run report 2>&1)"
if grep -qx '::notice title=peak memory::8000 MiB of 16000 MiB (50%)' <<<"$out"; then
  pass "report samples once itself"
else
  fail "report samples once itself" "$out"
fi

# No meminfo and no samples: nothing to report, and the job is not failed for it.
rm -f "$work/peak" "$work/meminfo"
out="$(env_run report 2>&1)"; rc=$?
if [ "$rc" -eq 0 ] && ! grep -q '::notice' <<<"$out" && grep -q 'not recorded' <<<"$out"; then
  pass "no data: exit 0, no annotation"
else
  fail "no data: exit 0, no annotation" "rc=$rc $out"
fi

# start leaves a sampler running in the background; report stops it.
rm -f "$work/peak"
meminfo 16384000 12288000
CI_PEAK_INTERVAL=0.1 env_run start
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s "$work/peak" ] && break; sleep 0.2; done
pid="$(cat "$work/peak.pid" 2>/dev/null)"
if [ -s "$work/peak" ] && alive "$pid"; then
  pass "start runs a sampler in the background"
else
  fail "start runs a sampler in the background" "peak=$(cat "$work/peak" 2>/dev/null) pid=$pid"
fi
env_run report >/dev/null 2>&1
sleep 0.3
if [ -n "$pid" ] && ! alive "$pid"; then
  pass "report stops the sampler"
else
  fail "report stops the sampler" "pid $pid still alive"
fi

if env_run bogus >/dev/null 2>&1; then fail "an unknown command exits non-zero"; else pass "an unknown command exits non-zero"; fi

echo
if [ "$failures" -eq 0 ]; then echo "ci-peak-memory: all passed"; else echo "ci-peak-memory: $failures failed"; exit 1; fi
