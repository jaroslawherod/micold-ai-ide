# The shared target directory and build lock

`mise run` tasks go through `scripts/dev/build-lock.sh`, which exports `CARGO_TARGET_DIR` to
`target-shared/` beside the main checkout, so every worktree's `mise run` build compiles into that
one directory. `scripts/dev/build-lock.sh --print-target-dir` resolves the path.

## A bare `cargo` does not share it

`.cargo/config.toml` sets `target-dir = "target-shared"`, a path relative to the config file's own
directory. That file is checked in, so every worktree has its own copy, and cargo's
closest-config-wins resolution picks it. Without the export above, `cargo build` in a worktree
compiles into a `target-shared/` beside the **worktree**. Confirm which one applies with
`cargo metadata --format-version 1 --no-deps | jq -r .target_directory`. The sharing is a property
of the `mise run` wrapper, not of the config, which is why `mise run sweep` sweeps each worktree's
directory too. In an agent session, `scripts/bare-cargo-hook.sh` (a PreToolUse hook in
`.claude/settings.json`) refuses a bare `cargo build|test|check|clippy|run|bench` and points at
`mise run`; `scripts/dev/build-lock.sh cargo ...` is the ad hoc form.

## Why one directory

Cargo takes an exclusive lock on the target directory, so a second build prints `Blocking waiting
for file lock on build directory` and waits instead of running alongside the first. `jobs = 4` caps
a single cargo process but does not compose across worktrees: four agents building at once meant
sixteen jobs, which oversubscribed RAM, spilled to a swap file on the same NVMe as the target dirs,
and left the machine stalled on I/O rather than short of CPU. Pointing `CARGO_TARGET_DIR` somewhere
private to skip the wait restores that pile-up.

## The build lock

`scripts/dev/build-lock.sh` also takes a lock in the shared git dir and names the holder while you
wait. `MICOLD_NO_BUILD_LOCK=1` skips it for a one-off run; cargo's own lock still applies. The
interactive tasks (such as `daemon`) skip it by design, since they stay in the foreground for as
long as the process is open.

`scripts/dev/build-lock.sh` also raises its own `oom_score_adj` to 500 (never lowers a higher value), so the OOM killer
picks a build or test child before the daemon and the sessions; it is inherited by cargo and its children.
It needs no privilege and is skipped silently when `/proc/self/oom_score_adj` is not writable.

Target dirs grow without bound; `mise run sweep` reclaims them. Run it on a schedule with a size
bound, e.g. `SWEEP_ARGS='--maxsize 60GB' mise run sweep` from cron or a systemd timer.

## Linking is the expensive part, not compiling

Before the consolidation below, the workspace had 591 top-level `tests/*.rs` files (client 262, core 229, daemon 99, material 1; the client and material crates were removed in #1959),
each its own executable: `cargo test --workspace` (or any `-p <crate>` run without a narrower
filter) links every one of them, even when only one test changed. Measured 2026-11-01: a single
`cargo test -p micold-client` (since removed) wrote ~39 GB in 14 minutes and pushed `/proc/pressure/io`'s `full`
average to 50%. `cargo check --workspace` does not link at all, and `cargo test -p <crate>
<test_name>` builds only the one binary whose tests match. Use `cargo check` (`mise run check`, or
`scripts/dev/build-lock.sh cargo check --workspace` ad hoc) while iterating, and narrow a test run to
the crate and test name you are working on (e.g. `mise run test-core`, or
`scripts/dev/build-lock.sh cargo test -p <crate> <test_name>`); reserve `cargo test --workspace` (`mise
run gate`, or `mise run test`) for before a push.

`cargo nextest` was evaluated for `mise run test` (issue #1635): it ran `micold-core`'s 4656 tests
in parallel in 40.6s with no failures. `mise run test` and `mise run gate` now run the workspace
suite with it (issue #1649; `mise.toml`'s `github:nextest-rs/nextest` tool comment and
`scripts/dev/gate.sh` explain the pin and why doctests still run separately under plain `cargo test
--doc`, which nextest does not run at all). The consolidation below (issue #1631) landed
independently and first, so nextest already runs over the consolidated ~150 executables below, not
the original 591 — adopting nextest is no longer gated on it. nextest's one-process-per-test
isolation is still a safer runner for any further consolidation.

## Few test executables

Every top-level `crates/*/tests/*.rs` used to be its own test target, linked as its own executable:
591 of them, 54 GB of test binaries for one `cargo test --workspace`. `micold-core` and `micold-daemon` (and, before #1959 removed it, `micold-client`) set `autotests = false`; each has a `tests/main.rs` that declares the ordinary
test files as modules. (#1631 left 201 test executables, 14.7 GiB; #1650 moved 39 more files that touch no
process-global state into those `main` executables.)

Measured with `cargo nextest list --workspace` on 2026-11-03 (debug profile):

| | Executables | Tests | Test binaries |
|---|---|---|---|
| 2026-11-01 baseline (591 `tests/*.rs`) | 591 | n/a | 54 GB |
| After #1631 | 201 | 12486 | 14.7 GiB |
| After #1650 | 162 | 12468 | 10.8 GiB |

The 18 tests fewer are copies of `inventory::tests` that three client files each compiled into their own
binary; the module now runs once (every other test name is unchanged). A full `mise run gate` after #1650 took 513 s and wrote about 18 GB (whole-device counter, incremental build with a warm cache and other worktrees building; no matching pre-change gate run was taken, so there is no before figure for bytes written or peak target-dir size; the test-binary sizes above are the like-for-like measure).
The remaining separate targets (core 31, client 56 minus those moved, daemon 99) set env vars, spawn
processes, time budgets, or need a runtime; merging them is only safe under nextest, but CI also runs the
plain test runner, which shares one process per binary.

A test file stays its own target, listed as a `[[test]]` in the crate's `Cargo.toml`, when it
changes process-global state (`std::env::set_var`, the working directory, a re-executed test
binary), times a budget, needs a container runtime or sshd, or is run by name from CI. A new file
under `tests/` must be a `mod` of `tests/main.rs` or a `[[test]]`; `every_test_file_is_wired`
fails otherwise. CI's all-platform architecture-gate step runs the merged ones by module filter
(`--test main -- <file>::`), since a merged file is no longer a target of its own. Run one test of the merged set with
`cargo test -p <crate> --test main <file>::<test> -- --exact`.

## Build memory: jobs, measured peaks and sizing

`scripts/dev/build-lock.sh` exports `CARGO_BUILD_JOBS` when it is unset (a value you set is never
changed): `jobs = clamp(floor((limit - 1536) / 1024), 1, nproc)`, where `limit` is the cgroup (or host)
memory in MiB read by `scripts/lib/memory.sh`, 1536 MiB is the daemon's reserve
(`MICOLD_BUILD_RESERVE_MIB`) and 1024 MiB is the per-job figure (`MICOLD_BUILD_PER_JOB_MIB`). A 6 GiB
limit gives 4 jobs, 64 GiB on 16 cores gives 16, a limit under the reserve gives 1. If the limit
cannot be read the wrapper exports nothing and `jobs = 4` in `.cargo/config.toml` applies. In a nested cgroup the nearest `memory.max` on `/proc/self/cgroup`'s path is used; the derived value replaces `jobs = 4`, so on a large host builds use up to `nproc` jobs. The same
fixture table as the supervisor's memory gate (`crates/micold-core/tests/fixtures/memory-budget.json`,
`jobs` column) pins the formula, and `scripts/tests/build-lock.test.sh` checks every row.

### Measured peak RSS

Peak is the sum of resident set sizes of the command's whole process tree, sampled every 0.3 s from
`/proc` (`/usr/bin/time -v` is not installed on the host and reports only the largest single
process). Host: 12th Gen Intel i7-12800H, 20 threads, 6 GiB cgroup (`memory.max` 6442450944) on a
31 GiB machine, warm `target-shared/`, `jobs = 4`, no other build running. One command at a time.

| Command | Peak tree RSS | Date | Host | Measured with |
|---|---|---|---|---|
| `mise run check` | 1879 MiB | 2026-12-11 | 6 GiB cgroup, 20 threads | `python3 peak.py mise run check` (sampler, 24 s, exit 0; the sampler walks `/proc` from the command's pid every 0.3 s, sums `VmRSS` over its descendants and keeps the maximum; it is a scratch script, not kept in the repo) |
| `mise run test-core` | 3317 MiB | 2026-12-11 | 6 GiB cgroup, 20 threads | `python3 peak.py mise run test-core` (sampler, 45 s; exit 101, see below) |
| `mise run gate` | 5200 MiB (lower bound) | 2026-12-11 | 6 GiB cgroup, 20 threads | `python3 peak.py mise run gate` (sampler, aborted at 154 s, see below) |

- `test-core` finished compiling, linking and running 2595 tests (peak reached while compiling
  `micold-core`: one `rustc` at 3219 MiB). Two `process::tests` that kill a process tree failed
  because the sampler launches the command in its own session; the peak does not depend on them.
- `gate` is a **lower bound**. The sampler aborts the run when anonymous plus kernel memory of the
  cgroup passes 5.2 GiB, so a measurement cannot take the daemon down with it. It stopped in the
  workspace clippy step with a `rustc` at 2642 MiB and a `clippy-driver` at 2259 MiB running
  together. A second attempt with `CARGO_BUILD_JOBS=3` stopped at 5098 MiB after 40 s, with one
  `rustc` at 2995 MiB: fewer jobs did not lower the peak, because the big crates (`micold-core`,
  `micold-daemon`) dominate it. The real gate peak needs a host with more memory and is still to be
  measured (tracked in the ledger of #2383); do not treat 5200 MiB as a ceiling.
- Peak cgroup `memory.current` reached the 6144 MiB limit in every run: the rest is page cache, which
  the kernel reclaims, so use anonymous memory and the RSS sum, not `memory.current`, to size a host.

### Linker and debuginfo decision

Decision: `rust-lld` stays the linker (already the default on `x86_64-unknown-linux-gnu`, with `--threads=4`), and `debug = "line-tables-only"` stays for `profile.dev` and `profile.test`. Linker peak: a `rust-lld` at 522 MiB RSS in the gate run (485 MiB in `test-core`).

That is far below the 2.3 to 3.2 GiB of the largest `rustc` and `clippy-driver` processes, so switching to `mold` cannot move the peak; `.cargo/config.toml` keeps the #1632 notes (stripping debuginfo cut a test binary from 7.2 MB to 1.1 MB but lost panic line numbers). Full debuginfo would raise both memory and binary size, so it stays off.

### Per-job and per-unit figures

The 1024 MiB per-job and 1536 MiB per-unit figures are unchanged. The measured peaks are set by a few
large compiler processes, not by the job count (3 jobs and 4 jobs both reached about 5.1 to 5.2 GiB), so a per-job
figure only approximates them. The 1536 MiB per-unit figure is an estimate that no run here measured. Revisit when the gate is measured on a larger host.

### Sizing table

This table is an estimate until the gate is measured. It assumes one gate peaks at about 5.5 GiB (extrapolated from the lower bound), the daemon reserve is 1.5 GiB and
each other unit idles at about 1.5 GiB. The build lock lets one build run at a time, so the units
that fit beside one running gate are `1 + floor((host - 7 GiB) / 1.5 GiB)`. `jobs` and `cap` are the
formulas above (`micold_core::platform::memory::cap`, the figure `start_capacity` reports), with 20 cores.

| Host memory | `CARGO_BUILD_JOBS` | `start_capacity` `cap` | Concurrent units beside one gate |
|---|---|---|---|
| 6 GiB | 4 | 3 | 0 (a gate alone needs about 7 GiB with the daemon) |
| 8 GiB | 6 | 4 | 1 |
| 12 GiB | 10 | 7 | 4 |
| 16 GiB | 14 | 9 | 7 |
| 32 GiB | 20 | 20 | 17 |

On a 6 GiB host run `mise run check` and a targeted test while iterating and leave the full gate to
CI, or run units one at a time. The supervisor's memory gate keeps further units from starting while
available memory is below its threshold.

## Host and ops configuration for the daemon

None of this is applied by the repository; an operator sets it on the host. It keeps the daemon alive
when a build runs out of memory (spec 2383, FR-009). Example unit for a 6 GiB daemon host:

```ini
# /etc/systemd/system/micold-daemon.service.d/memory.conf
[Service]
MemoryMax=6G
# About 85% of MemoryMax: the kernel throttles and reclaims before it has to kill anything.
MemoryHigh=5200M
# Negative or zero. A unit value applies to every child too, so it cannot rank children against the
# daemon; the build gets its own limit through the sub-cgroup below.
OOMScoreAdjust=-200
# Lets the daemon (and the wrapper) manage cgroups below the unit's own.
Delegate=yes
```

A build sub-cgroup bounds the build on its own, so the kernel kills the build and not the daemon.
With cgroup v2 a cgroup that holds processes cannot hand `memory` to children (no internal
processes), so the daemon runs in a leaf and the build gets a sibling, both under the unit's cgroup
(systemd places a system service at `/sys/fs/cgroup/system.slice/<unit>`). The build limit is the
unit's limit minus the 1536 MiB reserve (4608 MiB on 6 GiB):

```sh
unit=/sys/fs/cgroup/system.slice/micold-daemon.service
mkdir "$unit/daemon" && echo "$DAEMON_PID" > "$unit/daemon/cgroup.procs"   # move the daemon (and its other processes) to a leaf
echo +memory > "$unit/cgroup.subtree_control"
mkdir "$unit/build"
echo 4608M > "$unit/build/memory.max"
echo 4000M > "$unit/build/memory.high"
echo "$$" > "$unit/build/cgroup.procs"   # this shell, then run the build from it
echo 500 > /proc/self/oom_score_adj     # optional: a positive score ranks the build above the daemon
```

This needs root or a delegated unit. A `systemd-run --user --scope` does not do the same job: it
lands under `user.slice`, outside the daemon's `MemoryMax`, and needs a user manager the service
account usually lacks.

With no writable cgroup (CI, macOS, a rootless host) skip this; the memory gate and
`CARGO_BUILD_JOBS` still apply. Verify by hand: run a build that exceeds the sub-cgroup `memory.max`
and confirm only the build is killed (the sub-cgroup's `memory.events.local` counts `oom_kill`; the
parent's `memory.events` also counts descendants, so compare the daemon's pid and
`systemctl show -p NRestarts` instead). Not covered in CI.
