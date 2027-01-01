#!/usr/bin/env bash
# Drives `scripts/dev/build-lock.sh` on a PATH without `flock` (feature 030, FR-016).
#
# A host without `flock` still builds through this wrapper. The repo-wide lock is a concession to many worktrees on one Linux machine; cargo's own
# target-directory lock still applies without it. Runs in a throwaway git repository, so the real
# lock file is never touched.

set -uo pipefail

ROOT="$(git rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/dev/build-lock.sh"

failures=0
cases=0

pass() { printf 'ok    %s\n' "$1"; }
fail() {
  printf 'FAIL  %s\n      %s\n' "$1" "$2"
  failures=$((failures + 1))
}

# new_path_without_flock: a temp dir whose bin/ links every tool the wrapper needs except `flock`.
# Echoes the dir, which also holds an initialised git repository in repo/.
new_path_without_flock() {
  local dir tool
  dir="$(mktemp -d)"
  mkdir -p "$dir/bin" "$dir/repo"
  for tool in bash git dirname cat rm; do
    ln -s "$(command -v "$tool")" "$dir/bin/$tool"
  done
  git -C "$dir/repo" init --quiet
  echo "$dir"
}

# --- no flock ----------------------------------------------------------------------------------

d="$(new_path_without_flock)"
cases=$((cases + 1))
output="$(cd "$d/repo" && env PATH="$d/bin" "$SCRIPT" bash -c 'echo built; exit 3' 2>&1)"
status=$?
if [ "$status" -ne 3 ]; then
  fail "runs the command unlocked when flock is missing" "want exit 3 (the command's), got $status; output: $output"
elif ! grep -qx 'built' <<<"$output"; then
  fail "runs the command unlocked when flock is missing" "want the command's output \`built\`, got: $output"
else
  pass "runs the command unlocked when flock is missing"
fi
rm -rf "$d"

# --- orphaned children do not keep the lock -----------------------------------------------------

d="$(mktemp -d)"
git -C "$d" init --quiet
cases=$((cases + 1))
(cd "$d" && "$SCRIPT" bash -c 'sleep 5 </dev/null >/dev/null 2>&1 & exit 0')
if flock --nonblock "$d/.git/micold-build.lock" true; then
  pass "releases the lock when the command exits, even with a child still running"
else
  fail "releases the lock when the command exits, even with a child still running" "lock still held by an orphaned child"
fi
rm -rf "$d"

# --- nested calls ---------------------------------------------------------------------------------

d="$(mktemp -d)"
git -C "$d" init --quiet
cases=$((cases + 1))
if (cd "$d" && env -u MICOLD_BUILD_LOCK_HELD -u MICOLD_NO_BUILD_LOCK timeout 20 \
  "$SCRIPT" "$SCRIPT" bash -c 'echo nested' >/dev/null 2>&1); then
  pass "a build-lock.sh call nested under the lock runs without waiting on it"
else
  fail "a build-lock.sh call nested under the lock runs without waiting on it" "nested call blocked or failed"
fi
rm -rf "$d"

# --- memory-derived CARGO_BUILD_JOBS (feature 2383, FR-007) ---------------------------------------

FIX="$ROOT/crates/micold-core/tests/fixtures/memory-budget.json"

# jobs_for <cgroup dir> <cores> [extra env...]: what a build under the wrapper sees; `unset` when none.
jobs_for() {
  local cg="$1" cores="$2"
  shift 2
  (cd "$ROOT" && env -u CARGO_BUILD_JOBS AUTOPILOT_SUP_CGROUP_DIR="$cg" AUTOPILOT_SUP_CORES="$cores" "$@" \
    "$SCRIPT" --no-lock bash -c 'echo "${CARGO_BUILD_JOBS-unset}"' 2>/dev/null)
}
# fake_cgroup <dir> <limit bytes>: a cgroup that holds `limit` and uses 1 GiB.
fake_cgroup() {
  mkdir -p "$1"
  printf '%s\n' "$2" >"$1/memory.max"
  printf '1073741824\n' >"$1/memory.current"
  printf 'anon 1000\nfile 0\nactive_file 0\ninactive_file 0\n' >"$1/memory.stat"
}
want_jobs() { # <name> <want> <got>
  cases=$((cases + 1))
  if [ "$3" = "$2" ]; then pass "$1"; else fail "$1" "want CARGO_BUILD_JOBS=$2, got $3"; fi
}

tmp="$(mktemp -d)"
fake_cgroup "$tmp/6g" 6442450944
want_jobs "6 GiB on 8 cores exports jobs 4" 4 "$(jobs_for "$tmp/6g" 8)"
fake_cgroup "$tmp/64g" 68719476736
want_jobs "64 GiB on 16 cores is clamped to nproc (16)" 16 "$(jobs_for "$tmp/64g" 16)"
want_jobs "64 GiB on 4 cores is clamped to nproc (4)" 4 "$(jobs_for "$tmp/64g" 4)"
fake_cgroup "$tmp/tiny" 1073741824
want_jobs "a limit under the reserve gives jobs 1" 1 "$(jobs_for "$tmp/tiny" 8)"
want_jobs "a preset CARGO_BUILD_JOBS is left alone" 7 \
  "$(cd "$ROOT" && AUTOPILOT_SUP_CGROUP_DIR="$tmp/6g" CARGO_BUILD_JOBS=7 "$SCRIPT" --no-lock bash -c 'echo "${CARGO_BUILD_JOBS-unset}"' 2>/dev/null)"
want_jobs "the per-job figure comes from MICOLD_BUILD_PER_JOB_MIB" 2 "$(jobs_for "$tmp/6g" 8 MICOLD_BUILD_PER_JOB_MIB=2048)"
want_jobs "the reserve comes from MICOLD_BUILD_RESERVE_MIB" 5 "$(jobs_for "$tmp/6g" 8 MICOLD_BUILD_RESERVE_MIB=1024)"
mkdir -p "$tmp/bad"
printf 'lots\n' >"$tmp/bad/memory.max"
want_jobs "an unreadable limit leaves jobs to cargo's config" unset "$(jobs_for "$tmp/bad" 8)"

# Every row of the shared fixture table: `jobs` for the readable rows, none for the malformed ones.
nrows="$(jq '.rows | length' "$FIX")"
for i in $(seq 0 $((nrows - 1))); do
  name="$(jq -r ".rows[$i].name" "$FIX")"
  fc="$tmp/fx.$i"
  mkdir -p "$fc"
  jq -r ".rows[$i].files | to_entries[] | select(.value != null) | .key" "$FIX" | while IFS= read -r k; do
    jq -j ".rows[$i].files[\"$k\"]" "$FIX" >"$fc/$k"
  done
  extra=()
  if [ -f "$fc/meminfo" ]; then extra=(AUTOPILOT_SUP_MEMINFO="$fc/meminfo"); fi
  want="$(jq -r ".rows[$i].expect.jobs // \"unset\"" "$FIX")"
  want_jobs "fixture $name: jobs $want" "$want" "$(jobs_for "$fc" "$(jq -r ".rows[$i].nproc" "$FIX")" ${extra[@]+"${extra[@]}"})"
done
rm -rf "$tmp"

# --- oom_score_adj (feature 2383, T038) -----------------------------------------------------------

d="$(mktemp -d)"
git -C "$d" init --quiet
cases=$((cases + 1))
got="$(cd "$d" && "$SCRIPT" --no-lock bash -c 'cat /proc/self/oom_score_adj' 2>&1)"
if [ "${got:-0}" -gt 0 ] 2>/dev/null; then
  pass "a child started by the wrapper has a positive oom_score_adj ($got)"
else
  fail "a child started by the wrapper has a positive oom_score_adj" "got: $got"
fi

cases=$((cases + 1))
printf '0\n' >"$d/adj"
(cd "$d" && MICOLD_OOM_SCORE_ADJ_FILE="$d/adj" "$SCRIPT" --no-lock true)
if [ "$(cat "$d/adj")" = 500 ]; then
  pass "raises a lower oom_score_adj to 500"
else
  fail "raises a lower oom_score_adj to 500" "got: $(cat "$d/adj")"
fi

cases=$((cases + 1))
printf '900\n' >"$d/adj"
(cd "$d" && MICOLD_OOM_SCORE_ADJ_FILE="$d/adj" "$SCRIPT" --no-lock true)
if [ "$(cat "$d/adj")" = 900 ]; then
  pass "never lowers an already higher oom_score_adj"
else
  fail "never lowers an already higher oom_score_adj" "got: $(cat "$d/adj")"
fi

# --- a build that cannot fit is refused (#3361) ----------------------------------------------------

tmp="$(mktemp -d)"
git -C "$tmp" init --quiet
mkdir "$tmp/bin"
printf '#!/bin/sh\necho built\n' >"$tmp/bin/cargo"
chmod +x "$tmp/bin/cargo"
printf 'MemTotal: 2097152 kB\n' >"$tmp/meminfo"
fake_cgroup "$tmp/2560m" 2684354560
fake_cgroup "$tmp/6g" 6442450944
fake_cgroup "$tmp/nolimit" max
fake_cgroup "$tmp/5g" 5368709120
fake_cgroup "$tmp/under5g" 5367660544 # 5119 MiB

# build_under <cgroup dir> <command...>: the wrapper's status and output, with a fake cargo.
build_under() {
  local cg="$1"
  shift
  (cd "$tmp" && env -u MICOLD_BUILD_ANY_MEMORY PATH="$tmp/bin:$PATH" AUTOPILOT_SUP_CGROUP_DIR="$cg" \
    AUTOPILOT_SUP_MEMINFO="$tmp/meminfo" "$SCRIPT" --no-lock "$@" 2>&1)
}
want_refused() { # <name> <command...>
  local name="$1" out status
  shift
  cases=$((cases + 1))
  out="$(build_under "$tmp/2560m" "$@")"
  status=$?
  if [ "$status" -eq 3 ] && [[ $out == *"2560 MiB"*"mise run check"* && $out != *built* ]]; then
    pass "$name"
  else
    fail "$name" "status $status, output: $out"
  fi
}
want_built() { # <name> <cgroup dir> <command...>
  local name="$1" out
  shift
  cases=$((cases + 1))
  out="$(build_under "$@")"
  if [ "$out" = built ]; then pass "$name"; else fail "$name" "output: $out"; fi
}

want_refused "a targeted test is refused under 2560 MiB" cargo test -p micold-core some_test
want_refused "so is a test inside a bash -c script" bash -c 'x=0; cargo nextest run --workspace'
want_refused "so is a build with a flag before the subcommand" cargo --locked build
want_built "cargo check runs under 2560 MiB" "$tmp/2560m" cargo check --workspace
want_built "a test runs at the chart's 6 GiB default" "$tmp/6g" cargo test
want_built "a test runs at the floor, 5120 MiB (#3402)" "$tmp/5g" cargo test
cases=$((cases + 1))
out="$(build_under "$tmp/under5g" cargo test)"
status=$?
if [ "$status" -eq 3 ] && [[ $out == *"5119 MiB"*"about 5120 MiB"* ]]; then
  pass "and is refused one MiB under it"
else
  fail "and is refused one MiB under it" "status $status, output: $out"
fi
want_built "a host without a cgroup limit is not refused" "$tmp/nolimit" cargo test
cases=$((cases + 1))
out="$(cd "$tmp" && PATH="$tmp/bin:$PATH" AUTOPILOT_SUP_CGROUP_DIR="$tmp/2560m" MICOLD_BUILD_ANY_MEMORY=1 \
  "$SCRIPT" --no-lock cargo test 2>&1)"
if [ "$out" = built ]; then pass "MICOLD_BUILD_ANY_MEMORY builds anyway"; else fail "MICOLD_BUILD_ANY_MEMORY builds anyway" "output: $out"; fi
rm -rf "${tmp:?}"

cases=$((cases + 1))
mkdir "$d/readonly-adj" # a directory: reading and writing it fails, even for root
out="$(cd "$d" && MICOLD_OOM_SCORE_ADJ_FILE="$d/readonly-adj" "$SCRIPT" --no-lock bash -c 'exit 4' 2>&1)"
status=$?
if [ "$status" -eq 4 ] && [ -z "$out" ]; then
  pass "an unwritable oom_score_adj is skipped silently and the command still runs"
else
  fail "an unwritable oom_score_adj is skipped silently and the command still runs" "status $status, output: $out"
fi
rm -rf "$d"

# -----------------------------------------------------------------------------------------------

printf '\n%d case(s), %d failure(s)\n' "$cases" "$failures"
[ "$failures" -eq 0 ]
