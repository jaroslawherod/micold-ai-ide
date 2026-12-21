# Feature Specification: Daemon survives memory pressure from concurrent autopilot builds

**Feature Branch**: `fix/2383_daemon-host-6-gib-cgroup-is-oom-killed-when`

**Created**: 2026-12-11

**Status**: Draft

**Input**: Issue #2383 "Daemon host (6 GiB cgroup) is OOM-killed when several autopilot units build at once: add a memory gate and limit concurrent builds"

## Where each part lives

| Part | Where | Kind |
|---|---|---|
| A. Memory-aware start gate and unit cap | `scripts/autopilot/supervisor.sh`, `scripts/tests/supervisor.test.sh`, `.claude/skills/orchestrator-bot/SKILL.md` | repo code and docs |
| B. Build limits, measured peak RSS, sizing docs | `.cargo/config.toml`, `Cargo.toml`, `scripts/build-lock.sh`, `docs/development/shared-build.md` | repo code and docs |
| C. Daemon protection (`MemoryHigh`, `OOMScoreAdjust`, build sub-cgroup) | deployment unit files and host/container config | **host/ops config, outside the repo**. The repo ships only a documented, copyable example and, for the build sub-cgroup, an optional best-effort wrapper step in `scripts/build-lock.sh` |
| D. Automatic session resume and "lost to OOM" marker | the daemon owns the run record fields (on `StoredSession`), the OOM flag and the resume (plan D4: only the daemon controls its session processes and sees its cgroup); it also reports `memory.events` and `memory.current`; client sidebar | repo code |
| E. `memory.events` deltas, health endpoint, UI warning above 85% | daemon sampler and log; memory state on the orchestrator ops listener (`/healthz` lives there) or a daemon endpoint, chosen in the plan with a stated reason; client | repo code |

Already in the repo (do not redo): `[build] jobs = 4`, `debug = "line-tables-only"`, capped lld threads in `.cargo/config.toml` and `Cargo.toml`; a `gate` that checks `MemAvailable` against a fixed 4096 MiB (host-wide, not the cgroup).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A unit does not start when memory is short (Priority: P1)

The operator runs several autopilot units on a host whose daemon lives in a 6 GiB cgroup. Before a unit starts, `supervisor.sh gate` compares the available memory of the effective limit with a threshold and refuses when it is short.

**Why this priority**: it is the only part that stops new load from being added; it needs no daemon change and protects every later milestone's own builds.

**Independent Test**: point the gate at a fake cgroup directory and run it; no real cgroup is needed.

**Acceptance Scenarios**:

1. **Given** a cgroup v2 `memory.max` of 6 GiB and `memory.current` of 5.5 GiB with 0.2 GiB of reclaimable file cache, **When** the gate runs, **Then** it prints `FAIL memory:` with limit, used, reclaimable, available and threshold in MiB, and exits 1.
2. **Given** the same limit and 2 GiB in use, **When** the gate runs, **Then** it prints `PASS`.
3. **Given** `memory.max` is `max` (unlimited) or the file is absent, **When** the gate runs, **Then** it falls back to cgroup v1 `memory.limit_in_bytes` (treating a value at or above 2^62 as unlimited), then to `MemTotal`.
4. **Given** a 6 GiB limit, **When** the threshold is computed, **Then** it is the larger of 1536 MiB and 15% of the limit (921 MiB), so 1536 MiB; **Given** a 32 GiB limit, **Then** it is about 4915 MiB.
5. **Given** an unreadable or malformed cgroup value, **When** the gate runs, **Then** it fails closed with a `FAIL memory: unreadable` line naming the file, never PASS.

---

### User Story 2 - The orchestrator caps concurrent units from the same numbers (Priority: P1)

The orchestrator-bot skill takes its unit cap from one function in `supervisor.sh`, not from a fixed "3".

**Why this priority**: the gate refuses one start; the cap prevents queueing more units than the budget can hold.

**Independent Test**: run `supervisor.sh cap` with fake limit values and compare the output with the formula.

**Acceptance Scenarios**:

1. **Given** a 6 GiB limit, daemon reserve 1.5 GiB and per-unit budget 1.5 GiB, **When** `cap` runs, **Then** it prints 3 (floor(4.5 / 1.5)).
2. **Given** a 2 GiB limit, **When** `cap` runs, **Then** it prints 1 (never below 1).
3. **Given** the per-unit budget or reserve overridden by option or environment, **When** `cap` runs, **Then** the formula uses them.
4. **Given** the orchestrator-bot skill, **When** it starts children, **Then** it uses `supervisor.sh cap` unless the user names a cap.

---

### User Story 3 - A build is bounded and sized (Priority: P2)

Build memory is bounded by `CARGO_BUILD_JOBS` derived from the memory budget, and the repo documents measured peak memory and recommended host size and concurrency.

**Why this priority**: cuts the peak that makes the gate necessary; the numbers feed the gate's default per-unit budget.

**Independent Test**: run the build wrapper with a fake memory budget and read the exported jobs value; read the measurements table in the docs.

**Acceptance Scenarios**:

1. **Given** a 6 GiB limit (budget 4608 MiB), **When** `scripts/build-lock.sh` starts a build with no `CARGO_BUILD_JOBS` set, **Then** it exports a jobs value from a documented formula (4 on 6 GiB, never above `nproc`, at least 1).
2. **Given** a 64 GiB limit on a 16-core host, **When** the wrapper runs, **Then** jobs is 16 (clamped to `nproc`).
3. **Given** `CARGO_BUILD_JOBS` already set, **When** the wrapper runs, **Then** it leaves the value alone.
4. **Given** `docs/development/shared-build.md`, **When** read, **Then** it holds peak RSS for `mise run check`, `mise run test-core` and `mise run gate` (each measured, with date, host and command) and a table of recommended host size and concurrent units per memory size.
5. **Given** the dev profile, **When** evaluated, **Then** the `mold` or lld choice and debuginfo setting are recorded with a measured linker peak, or recorded as already in place (lld with capped threads, `line-tables-only`) with the number.

---

### User Story 4 - A daemon restart resumes the sessions that were running (Priority: P2)

After the daemon restarts, every session that was running is restarted with `resume`, and one lost to an OOM kill is marked in the sidebar.

**Why this priority**: removes the manual orchestrator step and makes loss visible; it needs daemon and client changes, so it follows the gate.

**Independent Test**: start a session in a test daemon, kill the daemon, restart it, and check the session runs again with resume.

**Acceptance Scenarios**:

1. **Given** three sessions running when the daemon is killed, **When** it restarts, **Then** each is restarted with `resume` without a user action and keeps its worktree and id.
2. **Given** a session the user stopped before the restart, **When** the daemon restarts, **Then** it is not restarted.
3. **Given** the previous daemon run ended with `oom_kill` increased in `memory.events`, **When** the sessions are restarted, **Then** the sidebar shows a "lost to OOM" marker on them, cleared when the user dismisses it or the session next ends normally.
4. **Given** the restart followed an `oom_kill` and available memory is under the gate threshold, **When** the daemon resumes sessions, **Then** it starts them through the gate and cap of US1 and US2 (one at a time when over the cap), queues the rest and marks them as waiting, not all at once.
5. **Given** a restart loop (the session dies again at once), **When** the daemon restarts it, **Then** it stops after 3 attempts (default) and shows the session as failed, not looping.

---

### User Story 5 - Memory pressure is visible (Priority: P3)

The daemon logs `memory.events` deltas, exposes memory state on a health endpoint, and the UI warns above 85% use.

**Why this priority**: it explains incidents and warns before the kill; nothing else depends on it.

**Independent Test**: feed fake `memory.events` and `memory.current` files to the sampler and read the log lines, the endpoint body and the UI state.

**Acceptance Scenarios**:

1. **Given** `memory.events` where `oom_kill` rose by 1 between samples, **When** the sampler runs, **Then** the daemon log holds one line with the deltas of `oom`, `oom_kill` and `max`, and none when all deltas are 0.
2. **Given** the daemon's memory message (plan D8), **When** requested, **Then** its body holds `limit`, `current`, `available`, percent used and the cumulative event counters.
3. **Given** `memory.current` above 85% of the limit, **When** the client receives the memory state, **Then** it shows a warning banner; at or below 85% it shows none.
4. **Given** no cgroup (macOS, or a host without cgroup files), **When** the sampler runs, **Then** it reports memory as unavailable, logs once, and neither the log nor the UI shows an error.

---

### User Story 6 - The daemon outlives a build (Priority: P3, host/ops config)

On the host the daemon unit sets `MemoryHigh` below `MemoryMax` and a lower `OOMScoreAdjust` than build children, and builds run in a sub-cgroup with its own `memory.max`.

**Why this priority**: the strongest protection, but outside the repo and not testable in CI; the repo supplies documented values and an example.

**Independent Test**: on a host, run a build that exceeds the sub-cgroup limit and confirm the build is killed and the daemon is not (a manual verification step recorded in the docs).

**Acceptance Scenarios**:

1. **Given** the shipped example unit, **When** an operator applies it, **Then** `MemoryHigh` is about 85% of `MemoryMax` and the daemon's `OOMScoreAdjust` is negative or zero (a unit value applies to every child, so it cannot rank children).
2. **Given** `scripts/build-lock.sh` or the e2e browser launcher starts a child, **When** it runs, **Then** the child's `/proc/self/oom_score_adj` is positive (fail-soft where not writable), covered by a `scripts/tests/` case.
3. **Given** a build exceeding its sub-cgroup `memory.max`, **When** the kernel reaches it, **Then** only the build is OOM-killed.
4. **Given** no writable cgroup (CI, macOS, a rootless host), **When** `scripts/build-lock.sh` runs, **Then** it skips the sub-cgroup step silently and the build proceeds.

### Edge Cases

- Several gate calls at the same instant (concurrency, Principle II): each reads current memory, so two units may both pass; the cap (US2) bounds that, and the docs say the gate is a point-in-time check.
- `memory.current` includes page cache: only reclaimable file cache (`inactive_file`, see research D1 and `contracts/memory-budget.md`) is subtracted, never swap.
- Swap in use does not raise available memory; the gate reads cgroup memory only.
- cgroup v1 hosts, hybrid hosts, containers where `/sys/fs/cgroup` is the container's own cgroup, and macOS (no cgroup, `MemTotal` replaced by `hw.memsize`).
- Empty or zero-length `memory.max`, `memory.events` or `memory.stat`: the gate fails closed, the sampler reports unavailable.
- Daemon restart while a session was mid-write, with no resumable id: the session is shown as lost, not restarted.
- The client runs in several browsers (Principle VI): the warning banner is plain DOM, no browser-specific behaviour.

## Clarifications

### Session 2026-12-11

- Q: What sampling interval for `memory.events`? → A: at most 30 seconds, the bound SC-004 sets; the plan picks the exact value. _(agent-resolved: specs/2383-daemon-memory-pressure/spec.md#Success Criteria)_
- Q: Is the milestone split final? → A: yes, M1 to M6 as proposed; the tasks unit fixes the task ids. _(agent-resolved: specs/2383-daemon-memory-pressure/spec.md#Milestones)_
- Q: When does the resume attempt counter reset? → A: deferred to the plan (FR-010 fixes only the bound of 3). _(agent-resolved: specs/2383-daemon-memory-pressure/spec.md#Functional Requirements)_

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `supervisor.sh gate` MUST read the effective memory limit from cgroup v2 `memory.max`, else v1 `memory.limit_in_bytes`, else `MemTotal`, treating `max` and values at or above 2^62 as unlimited.
- **FR-002**: The gate MUST compute available memory as limit minus `memory.current` plus reclaimable file cache from `memory.stat`, and MUST fail when available is below the threshold, the larger of 1536 MiB and 15% of the limit.
- **FR-003**: The `FAIL memory:` line MUST name limit, used, reclaimable, available and threshold in MiB.
- **FR-004**: The gate MUST fail closed on an unreadable or non-numeric cgroup value, and the existing `--min-mem-mib` option MUST keep working as an explicit threshold override. `AUTOPILOT_SUP_MEM_MIB` keeps overriding the computed available MiB (a test hook); on macOS the limit is `hw.memsize` and used comes from `vm_stat`.
- **FR-005**: Tests MUST cover the gate with a fake cgroup directory (path overridable by environment): v2, v1, `MemTotal` fallback, unlimited, threshold boundary, malformed input.
- **FR-006**: `supervisor.sh cap` MUST print `max(1, floor((limit - reserve) / per_unit))`, defaults reserve 1536 MiB and per-unit 1536 MiB, both overridable; the orchestrator-bot skill MUST use it.
- **FR-007**: `scripts/build-lock.sh` MUST export `CARGO_BUILD_JOBS` = floor(budget MiB / 1024) clamped to [1, nproc], where budget = memory limit minus the 1536 MiB daemon reserve (4608 MiB on 6 GiB gives 4; the per-job 1024 MiB figure is replaced by M2's measurement) when unset, and MUST NOT override a set value.
- **FR-008**: `docs/development/shared-build.md` MUST record measured peak RSS of `mise run check`, `mise run test-core` and `mise run gate`, the linker and debuginfo decision with its number, and a table of recommended host memory and concurrent units.
- **FR-009**: The repo MUST document, as host/ops config, `MemoryHigh`, `OOMScoreAdjust` and a build sub-cgroup with example unit text, and `scripts/build-lock.sh` MAY place the build in a sub-cgroup when it can, skipping silently otherwise.
- **FR-010**: After a daemon restart the daemon MUST resume every session recorded as running at the previous shutdown, except sessions the user stopped; attempts MUST be bounded (default 3 per session, overridable, asserted by a test), and after an `oom_kill` the resumes MUST pass the gate and cap of FR-002/FR-006 so they do not restart the overload. Resume runs whether or not cgroup files exist.
- **FR-011**: The daemon MUST record whether the previous run ended with a cgroup `oom_kill` increase and expose a "lost to OOM" flag per affected session; the sidebar MUST show it.
- **FR-012**: The daemon MUST sample cgroup `memory.events` and `memory.current`, log non-zero deltas of `oom`, `oom_kill`, `max`, and serve limit, current, available and counters to clients (plan D8: a message on the daemon wire protocol, not the ops listener).
- **FR-013**: The client MUST show a warning when `memory.current` exceeds 85% of the limit.
- **FR-014**: Without cgroup files, FR-011 to FR-013 MUST degrade to "unavailable" with no error shown.
- **FR-015**: `scripts/build-lock.sh` and the e2e browser launcher MUST set a positive `oom_score_adj` on the processes they start, silently skipping when not permitted.

### Key Entities

- **Memory snapshot**: limit, current, reclaimable, available, event counters, taken at a time.
- **Session run record**: whether a session was running at shutdown, restart attempts, lost-to-OOM flag.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With available memory under the threshold the gate exits 1 with the numbers in its output in 100% of fake-cgroup test cases.
- **SC-002**: Three units running `mise run gate` one after another on a 6 GiB host produce zero `oom_kill` increase; the run is documented with `memory.events` before and after.
- **SC-003**: After a daemon restart, 100% of sessions running before it are running again, or queued and marked waiting when memory is short, within 60 seconds without a manual step.
- **SC-004**: An OOM kill is visible in the daemon log within one sampling interval (at most 30 seconds).
- **SC-005**: `shared-build.md` holds three peak-RSS numbers and a sizing table. `mise run check` and `mise run test-core` are measured; the `mise run gate` number is a lower bound (at least 5200 MiB on the 6 GiB host, where a guard stops the run to protect the daemon) until it is measured on a host of 12 GiB or more.

## Milestones (proposed split)

1. **M1 Gate and cap** (US1, US2): `supervisor.sh` memory gate, `cap`, tests, orchestrator-bot skill edit.
2. **M2 Build limits and sizing docs** (US3): jobs from budget, measurements, sizing table, ops example units for US6 (docs only).
3. **M3 Memory sampling and health** (US5 daemon side): sampler, log, health endpoint.
4. **M4 UI warning** (US5 client side).
5. **M5 Auto-resume and OOM marker** (US4), using M3's OOM detection; resume goes through the M1 gate and cap (depends on M1 and M3).
6. **M6 Build sub-cgroup, per-child `oom_score_adj` (FR-015, wrapper and e2e launcher, with its `scripts/tests/` case) and the three-unit acceptance run** (US6 code part, SC-002).

## Assumptions

- The deployment unit files are not in this repository; an operator applies Part C. The spec delivers values and an example, and verifies them manually.
- The existing `jobs = 4`, line-tables-only debuginfo and lld thread cap stay unless measurement shows a better setting.
- The fixed 4096 MiB host-wide default of `--min-mem-mib` is replaced by the cgroup-aware threshold; an explicit option still wins.
- The existing orchestrator ops listener (`/healthz`, `/readyz`) is the default home of the memory endpoint unless the plan finds a better fit.
- Per-unit budget 1.5 GiB is the issue's default, to be replaced by M2's measurement.

## Out of scope

- Changing Kubernetes or container manifests of other deployments.
- Killing or throttling other worktrees' running builds.
- Swap policy on the host.
- Remote-daemon (Zig cross build) memory.
