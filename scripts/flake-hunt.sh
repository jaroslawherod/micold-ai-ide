#!/usr/bin/env bash
# Hunt a flaky test: loop one test under a stress profile and stop at the first failure (#2718).
#
#   scripts/flake-hunt.sh <crate> <test> --profile cpu|io|single|order [--iterations N]
#                         [--seed S] [--out DIR]
#
# Builds the crate's test binaries once (`cargo test -p <crate> --no-run`), finds the binaries that
# hold <test>, then runs only that test per iteration (default 500; 200 to verify a fix). The first
# failing iteration stops the loop: its whole output is saved to DIR/<crate>-<test>-<profile>-iter<k>.log
# (default DIR: flake-hunt-logs) and the profile, seed and iteration are printed.
#
# Profiles (the load runs for the whole loop; a profile whose load tool is missing exits 2 and
# never runs the test unloaded):
#   cpu     stress-ng --cpu 0 when installed, else one busy loop per core (needs nproc)
#   io      a write-and-fsync loop (dd conv=fsync) in a temp dir
#   single  taskset -c 0, --test-threads=1, TOKIO_WORKER_THREADS=1 (read by a multi_thread runtime
#           that does not set worker_threads; a test that sets them explicitly keeps its own)
#   order   a seed per iteration (S + k) exported as FLAKE_HUNT_SEED and passed to libtest as
#           --shuffle-seed (RUSTC_BOOTSTRAP=1 enables the unstable flags on stable). Only the named
#           test runs, so there is nothing to reorder: the seed matters to a test that reads
#           FLAKE_HUNT_SEED. An order dependence on other tests needs the module or binary run by hand.
#
# Exit: 0 every iteration passed, 1 an iteration failed, 2 usage error, missing tool or build failure.
#
# Env (for tests and CI): FLAKE_HUNT_TEST_BIN skips the build and names the test binary;
# FLAKE_HUNT_CARGO is the cargo command (default `scripts/build-lock.sh cargo`; CI sets `cargo`);
# FLAKE_HUNT_TASKSET, FLAKE_HUNT_STRESS_NG and FLAKE_HUNT_DD name the load tools.

set -uo pipefail

usage() {
  echo "usage: scripts/flake-hunt.sh <crate> <test> --profile cpu|io|single|order [--iterations N] [--seed S] [--out DIR]" >&2
  exit 2
}

crate="" test="" profile="" iterations=500 seed="" out="flake-hunt-logs"
pos=()
while [ $# -gt 0 ]; do
  case "$1" in
    --profile) [ $# -ge 2 ] || usage; profile="$2"; shift 2 ;;
    --iterations) [ $# -ge 2 ] || usage; iterations="$2"; shift 2 ;;
    --seed) [ $# -ge 2 ] || usage; seed="$2"; shift 2 ;;
    --out) [ $# -ge 2 ] || usage; out="$2"; shift 2 ;;
    -h | --help) usage ;;
    -*) echo "flake-hunt: unknown option $1" >&2; usage ;;
    *) pos+=("$1"); shift ;;
  esac
done
[ "${#pos[@]}" -eq 2 ] || usage
crate="${pos[0]}" test="${pos[1]}"
case "$profile" in cpu | io | single | order) ;; *) echo "flake-hunt: --profile must be cpu, io, single or order" >&2; usage ;; esac
case "$iterations" in '' | *[!0-9]* | 0) echo "flake-hunt: --iterations must be a positive integer" >&2; usage ;; esac
[ -n "$seed" ] || seed="$((RANDOM * 32768 + RANDOM))"
case "$seed" in *[!0-9]*) echo "flake-hunt: --seed must be a non-negative integer" >&2; usage ;; esac

# Load tools first: a missing one stops here, before any build.
taskset_bin="${FLAKE_HUNT_TASKSET:-taskset}"
stress_bin="${FLAKE_HUNT_STRESS_NG:-stress-ng}"
dd_bin="${FLAKE_HUNT_DD:-dd}"
need() { # need <tool> <what>
  command -v "$1" >/dev/null 2>&1 && return 0
  echo "flake-hunt: profile $profile needs $1 ($2), which is not installed; not running the test unloaded" >&2
  exit 2
}
case "$profile" in
  single) need "$taskset_bin" "pins the test to one core" ;;
  io) need "$dd_bin" "writes and fsyncs files as the load" ;;
  cpu) command -v "$stress_bin" >/dev/null 2>&1 || need nproc "one busy loop per core, as stress-ng is missing" ;;
esac

# Build once (only test-profile artifacts count: other binaries must never be run), then find the binaries that hold the test.
bins=()
if [ -n "${FLAKE_HUNT_TEST_BIN:-}" ]; then
  bins=("$FLAKE_HUNT_TEST_BIN")
else
  need jq "reads cargo's build output"
  read -r -a cargo_cmd <<<"${FLAKE_HUNT_CARGO:-scripts/build-lock.sh cargo}"
  build_log="$(mktemp)"
  if ! "${cargo_cmd[@]}" test -p "$crate" --no-run --message-format=json >"$build_log"; then
    echo "flake-hunt: building $crate failed" >&2
    rm -f "$build_log"
    exit 2
  fi
  while IFS= read -r b; do bins+=("$b"); done < <(jq -r 'select(.reason == "compiler-artifact" and .profile.test == true and .executable != null) | .executable' "$build_log" | sort -u)
  rm -f "$build_log"
fi
run_bins=() names=()
pat="(^|::)$(printf '%s' "$test" | sed 's/[][\.*^$+?(){}|/]/\\&/g'): test$"
for b in "${bins[@]}"; do
  found="$("$b" --list 2>/dev/null | grep -E "$pat" | sed 's/: test$//')" || true
  [ -n "$found" ] || continue
  run_bins+=("$b")
  while IFS= read -r n; do names+=("$n"); done <<<"$found"
done
if [ "${#run_bins[@]}" -eq 0 ]; then
  echo "flake-hunt: no test named $test in the test binaries of $crate" >&2
  exit 2
fi
filters=()
for n in "${names[@]}"; do filters+=("$n"); done

# The load, stopped on exit.
work="$(mktemp -d)"
load_pids=()
cleanup() {
  [ "${#load_pids[@]}" -gt 0 ] && kill "${load_pids[@]}" 2>/dev/null
  [ "${#load_pids[@]}" -gt 0 ] && wait "${load_pids[@]}" 2>/dev/null
  rm -rf "$work"
}
trap cleanup EXIT
case "$profile" in
  cpu)
    if command -v "$stress_bin" >/dev/null 2>&1; then
      "$stress_bin" --cpu 0 --timeout 0 >/dev/null 2>&1 &
      load_pids+=("$!")
    else
      for _ in $(seq "$(nproc)"); do
        (while :; do :; done) &
        load_pids+=("$!")
      done
    fi ;;
  io)
    (while :; do "$dd_bin" if=/dev/zero of="$work/io-load" bs=1M count=64 conv=fsync status=none; done) &
    load_pids+=("$!") ;;
esac

mkdir -p "$out"
log="$work/iteration.log"
echo "flake-hunt: $crate $test profile=$profile iterations=$iterations seed=$seed binaries=${#run_bins[@]}"
for ((k = 1; k <= iterations; k++)); do
  : >"$log"
  rc=0
  for b in "${run_bins[@]}"; do
    args=(--exact "${filters[@]}")
    env_pre=()
    cmd=("$b")
    case "$profile" in
      single)
        cmd=("$taskset_bin" -c 0 "$b")
        args+=(--test-threads=1)
        env_pre=(TOKIO_WORKER_THREADS=1) ;;
      order)
        env_pre=(RUSTC_BOOTSTRAP=1 "FLAKE_HUNT_SEED=$((seed + k))")
        args+=(-Zunstable-options --shuffle-seed "$((seed + k))") ;;
    esac
    env "${env_pre[@]}" "${cmd[@]}" "${args[@]}" >>"$log" 2>&1 || { rc=$?; break; }
  done
  if [ "$rc" -ne 0 ]; then
    saved="$out/$crate-${test//[^A-Za-z0-9_.-]/_}-$profile-iter$k.log"
    cp "$log" "$saved"
    echo "flake-hunt: FAILED profile=$profile seed=$seed iteration=$k of $iterations (exit $rc) log=$saved"
    exit 1
  fi
done
echo "flake-hunt: $iterations iterations passed profile=$profile seed=$seed"
