#!/usr/bin/env bash
# The peak memory of a CI job (#2382 M5, for #2383): the runner's used memory (MemTotal minus
# MemAvailable, so the page cache does not count), sampled while the job runs.
#
#   ci-peak-memory.sh start    start a sampler in the background and return
#   ci-peak-memory.sh sample   take one sample
#   ci-peak-memory.sh report   take a last sample, stop the sampler, and print the peak as a
#                              `::notice title=peak memory::` annotation and a job-summary line
#
# .github/actions/peak-memory runs `start` as its step and `report` as its post step, so a job needs
# one `uses:` line. `ci complete` reads the annotations back (scripts/ci/ci-run-report.sh). The VM's
# whole memory is measured, containers (kind, the sandbox runtime) included. Never fails the job.
#
# Env (all optional): CI_MEMINFO (/proc/meminfo), CI_PEAK_FILE ($RUNNER_TEMP/micold-peak-memory; the
# peak in kB, and `<file>.pid` for the sampler), CI_PEAK_INTERVAL (seconds, 2).
# Tested by scripts/tests/ci-peak-memory.test.sh.
set -uo pipefail

meminfo="${CI_MEMINFO:-/proc/meminfo}"
peak="${CI_PEAK_FILE:-${RUNNER_TEMP:-/tmp}/micold-peak-memory}"

# sample: keep "<used kB> <total kB>" of the largest sample so far in $peak.
sample() {
  local now
  now="$(awk '/^MemTotal:/ {t = $2} /^MemAvailable:/ {a = $2} END {if (t && a) print t - a, t}' "$meminfo" 2>/dev/null)"
  [ -n "$now" ] || return 0
  if [ ! -s "$peak" ] || [ "${now%% *}" -gt "$(cut -d' ' -f1 "$peak")" ]; then
    printf '%s\n' "$now" >"$peak.tmp" && mv "$peak.tmp" "$peak"
  fi
}

case "${1:-}" in
  sample) sample ;;
  start)
    interval="${CI_PEAK_INTERVAL:-2}"
    setsid nohup bash -c 'while :; do "$0" sample; sleep "$1"; done' "$0" "$interval" >/dev/null 2>&1 &
    echo "$!" >"$peak.pid" ;;
  report)
    sample
    [ -s "$peak.pid" ] && kill "$(cat "$peak.pid")" 2>/dev/null
    if [ ! -s "$peak" ]; then
      echo "peak memory: not recorded (no $meminfo)"
      exit 0
    fi
    read -r used total <"$peak"
    line="$((used / 1024)) MiB of $((total / 1024)) MiB ($((used * 100 / total))%)"
    echo "::notice title=peak memory::$line"
    [ -n "${GITHUB_STEP_SUMMARY:-}" ] && echo "Peak memory: $line" >>"$GITHUB_STEP_SUMMARY"
    exit 0 ;;
  *)
    echo "usage: ci-peak-memory.sh start|sample|report" >&2
    exit 2 ;;
esac
