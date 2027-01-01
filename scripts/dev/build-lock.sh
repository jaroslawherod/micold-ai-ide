#!/usr/bin/env bash
#
# Run a cargo command against this repository's *shared* target directory and,
# unless --no-lock is given, hold a repo-wide lock so that only one build runs
# at a time across every worktree.
#
# `jobs = 4` in .cargo/config.toml caps one cargo process (the wrapper replaces it with a
# memory-derived value below). It does not compose:
# four agent worktrees building at once means sixteen jobs, which oversubscribes
# RAM, spills to the swap file on the same NVMe as the target dirs, and stalls
# the whole machine on I/O. This wrapper makes the cap compose.
#
# The shared target dir replaces one ~30 GB target/ per worktree with a single
# one, so dependencies are compiled once rather than once per branch.
#
# Usage:
#   scripts/dev/build-lock.sh cargo test --workspace         # shared target + lock
#   scripts/dev/build-lock.sh --no-lock cargo run -p foo     # shared target only
#   scripts/dev/build-lock.sh --print-target-dir             # resolve the path only
#
# Opt out of the lock:          MICOLD_NO_BUILD_LOCK=1
# Opt out of the shared target: set CARGO_TARGET_DIR yourself
# Build under a small limit:    MICOLD_BUILD_ANY_MEMORY=1

set -euo pipefail

want_lock=1
print_target_dir=0
case "${1:-}" in
--no-lock)
	want_lock=0
	shift
	;;
--print-target-dir)
	print_target_dir=1
	shift
	;;
esac
if [ -n "${MICOLD_NO_BUILD_LOCK:-}" ]; then
	want_lock=0
fi
# A nested call (the gate's script tests run site/capture/demo-project.sh, which builds through
# this wrapper) runs under the lock its own ancestor holds; taking it again would wait forever.
if [ -n "${MICOLD_BUILD_LOCK_HELD:-}" ]; then
	want_lock=0
fi

if [ "$#" -eq 0 ] && [ "$print_target_dir" -eq 0 ]; then
	echo "usage: ${0##*/} [--no-lock | --print-target-dir] <command> [args...]" >&2
	exit 2
fi

# The common git dir is shared by the main checkout and every linked worktree,
# so paths derived from it are visible to all of them. It also sits outside the
# working tree, so the lock never shows up in `git status`.
if ! common_dir=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null); then
	if [ "$print_target_dir" -eq 1 ]; then
		echo "${CARGO_TARGET_DIR:-target}"
		exit 0
	fi
	echo "${0##*/}: not a git repository, running unmodified" >&2
	exec "$@"
fi

# This export is what actually makes the target directory shared. `target-dir`
# in .cargo/config.toml does not: it is relative to its own config file, that
# file is checked in, and cargo's closest config wins -- so a bare cargo in a
# worktree resolves it to a target-shared/ beside the *worktree*, not this one.
# Deriving the path from the common git dir instead points every worktree at
# the main checkout's directory. Keep the directory name in sync with
# .cargo/config.toml. An explicit CARGO_TARGET_DIR still wins.
repo_root=$(dirname "$common_dir")
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$repo_root/target-shared}"

if [ "$print_target_dir" -eq 1 ]; then
	echo "$CARGO_TARGET_DIR"
	exit 0
fi

# A process in a nested cgroup (a systemd service) has no memory.max at the root: read the
# nearest limit on its own path instead of falling back to the host's MemTotal.
use_own_cgroup() {
	local cg
	[ -z "${AUTOPILOT_SUP_CGROUP_DIR:-}" ] && [ -r /proc/self/cgroup ] || return 0
	cg=$(sed -n 's/^0:://p' /proc/self/cgroup 2>/dev/null)
	while [ -n "$cg" ] && [ "$cg" != / ]; do
		if [ -r "/sys/fs/cgroup$cg/memory.max" ] && [ "$(cat "/sys/fs/cgroup$cg/memory.max")" != max ]; then
			export AUTOPILOT_SUP_CGROUP_DIR="/sys/fs/cgroup$cg"
			break
		fi
		cg="${cg%/*}"
	done
}

# Refuse a build that cannot fit (#3361): micold-core is one crate, and compiling it for a test
# peaks at about 4.1 GiB (one rustc; 3 jobs at this floor), so under a smaller cgroup limit the OOM killer ends the
# build and can take the session's turn with it. Only a cgroup limit counts: a host without one has swap.
MICOLD_BUILD_FLOOR_MIB=5120
cargo_builds='(^|[[:space:]/;])cargo([[:space:]]+[-+][^[:space:]]*)*[[:space:]]+(build|test|nextest|run|bench)($|[[:space:]])'
if [ -z "${MICOLD_BUILD_ANY_MEMORY:-}" ] && [[ "$*" =~ $cargo_builds ]]; then
	if limit=$(
		# shellcheck source=../lib/memory.sh
		. "$(dirname "$0")/../lib/memory.sh" 2>/dev/null || exit 1
		use_own_cgroup
		# No meminfo: without a cgroup limit this fails instead of reporting the host's memory.
		AUTOPILOT_SUP_MEMINFO=/dev/null mem_limit_mib 2>/dev/null
	) && [ "$limit" -lt "$MICOLD_BUILD_FLOOR_MIB" ]; then
		printf '%s\n' \
			"${0##*/}: not building: the memory limit is ${limit} MiB, and compiling micold-core for a test" \
			"needs about ${MICOLD_BUILD_FLOOR_MIB} MiB; it would be killed for want of memory (#3361)." \
			"Instead: push and let CI run the tests. From 3072 MiB on, 'mise run check' fits for compile errors." \
			"Run it anyway with MICOLD_BUILD_ANY_MEMORY=1. See docs/development/shared-build.md." >&2
		exit 3
	fi
fi

# Bound the build's memory (feature 2383, FR-007): jobs = clamp(floor((limit - reserve) / per_job),
# 1, cores), where limit is the cgroup or host memory in MiB (scripts/lib/memory.sh). A preset
# CARGO_BUILD_JOBS wins. Anything unreadable leaves cargo to `jobs` in .cargo/config.toml.
# Measured figures and the sizing table: docs/development/shared-build.md.
MICOLD_BUILD_RESERVE_MIB="${MICOLD_BUILD_RESERVE_MIB:-1536}" # the daemon's share of the limit
MICOLD_BUILD_PER_JOB_MIB="${MICOLD_BUILD_PER_JOB_MIB:-1024}" # one cargo job's peak
if [ -z "${CARGO_BUILD_JOBS:-}" ]; then
	if jobs=$(
		# shellcheck source=../lib/memory.sh
		. "$(dirname "$0")/../lib/memory.sh" 2>/dev/null || exit 1
		use_own_cgroup
		limit=$(mem_limit_mib 2>/dev/null) || exit 1
		cores="${AUTOPILOT_SUP_CORES:-$(nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo 1)}"
		case "$cores$MICOLD_BUILD_RESERVE_MIB$MICOLD_BUILD_PER_JOB_MIB" in '' | *[!0-9]*) exit 1 ;; esac
		[ "${#MICOLD_BUILD_RESERVE_MIB}" -le 18 ] && [ "${#MICOLD_BUILD_PER_JOB_MIB}" -le 18 ] && [ "${#cores}" -le 18 ] || exit 1
		[ "$MICOLD_BUILD_PER_JOB_MIB" -gt 0 ] || exit 1
		n=$(((limit - MICOLD_BUILD_RESERVE_MIB) / MICOLD_BUILD_PER_JOB_MIB))
		[ "$limit" -gt "$MICOLD_BUILD_RESERVE_MIB" ] || n=1
		[ "$n" -le "$cores" ] || n="$cores"
		[ "$n" -ge 1 ] || n=1
		echo "$n"
	) 2>/dev/null && [ -n "$jobs" ]; then
		export CARGO_BUILD_JOBS="$jobs"
	fi
fi

# Rank the build below the daemon for the OOM killer (feature 2383, FR-015): a positive
# oom_score_adj is inherited by cargo and every child, and raising one's own score needs no
# privilege. Fail soft: never lower a higher value, skip silently when the file is not writable.
oom_file="${MICOLD_OOM_SCORE_ADJ_FILE:-/proc/self/oom_score_adj}"
oom_want="${MICOLD_BUILD_OOM_SCORE_ADJ:-500}"
oom_cur=$(cat "$oom_file" 2>/dev/null || true)
case "$oom_cur$oom_want" in '' | *[!0-9-]*) oom_cur="" ;; esac
if [ -n "$oom_cur" ] && [ "$oom_cur" -lt "$oom_want" ] 2>/dev/null; then
	{ printf '%s\n' "$oom_want" >"$oom_file"; } 2>/dev/null || true
fi

# A host may have no flock. The lock only protects many worktrees on one machine, and
# cargo's own target-directory lock still applies without it.
if [ "$want_lock" -eq 1 ] && ! command -v flock >/dev/null 2>&1; then
	echo "${0##*/}: no flock on this host, running without the repo-wide lock" >&2
	want_lock=0
fi

if [ "$want_lock" -eq 0 ]; then
	exec "$@"
fi

lock_file="$common_dir/micold-build.lock"
owner_file="$common_dir/micold-build.owner"

exec 9>"$lock_file"

# Take the lock without blocking first, so the "waiting" note is only printed
# when there is something to wait for.
if ! flock --nonblock 9; then
	holder=$(cat "$owner_file" 2>/dev/null || true)
	echo "${0##*/}: another build holds the lock${holder:+ ($holder)}; waiting..." >&2
	flock 9
fi

printf '%s, pid %s\n' "$PWD" "$$" >"$owner_file"
trap 'rm -f "$owner_file"' EXIT

# Close fd 9 for the command: the flock lives on the open file description, so any child that
# outlives this script (a stray `sleep`, a daemon) would otherwise keep the lock held forever.
export MICOLD_BUILD_LOCK_HELD=1
status=0
"$@" 9>&- || status=$?
exit "$status"
