---

description: "Task list for #2383 daemon survives memory pressure"
---

# Tasks: Daemon survives memory pressure from concurrent autopilot builds

**Input**: `/specs/2383-daemon-memory-pressure/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)

**Prerequisites**: plan.md, spec.md

**Tests**: MANDATORY (Constitution I). Every phase lists its failing tests first; write them, see them fail, then implement.

**Documentation**: user-facing stories (banner, OOM marker, waiting badge) carry a user-guide task in the same milestone (Constitution VII). Milestones that touch no path declared `micold-user-facing` in `.gitattributes` (M1, M2, M3, M6: shell, ops docs, daemon internals) use the `docs-not-needed` label.

**Platform**: Linux daemon, cgroup v2 first (v1 and `MemTotal` fallbacks); macOS for shell scripts only (Constitution VI).

**Build discipline**: 6 GiB host, one build at a time. Iterate with `mise run check` or one targeted test via `scripts/build-lock.sh cargo test -p <crate> <name>`; never `cargo test --workspace` outside `mise run gate`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: different files, no dependency on an incomplete task
- **[Story]**: US1 to US6 from spec.md

## Phase 1: Setup (shared infrastructure)

- [x] T001 Create the shared fixture table `crates/micold-core/tests/fixtures/memory-budget.json` from the rows of `specs/2383-daemon-memory-pressure/contracts/memory-budget.md` (limit, current, reclaimable, expected available, threshold, cap, jobs), read by both the shell and the Rust tests

## Phase 2: Foundational

- [x] T002 Create `scripts/lib/memory.sh` (new directory): a sourced library with `mem_limit_mib` (v2 `memory.max`, else v1 `memory.limit_in_bytes`, else `MemTotal`; `max` and values at or above 2^62 are unlimited; `hw.memsize` and used from `vm_stat` on macOS, verified by a stubbed `vm_stat`/`sysctl` case in T003), `mem_available_mib` (limit - `memory.current` + `inactive_file`), `mem_threshold_mib` (max(1536, 15% of limit)); every unreadable or non-numeric value returns non-zero naming the file (fail closed). Root overridable by `AUTOPILOT_SUP_CGROUP_DIR`. Per `contracts/memory-budget.md` and research D1

## Phase 3: User Story 1 - A unit does not start when memory is short (P1) 🎯 MVP

**Goal**: `supervisor.sh gate` refuses a start when cgroup available memory is under the threshold.
**Independent test**: `scripts/tests/supervisor.test.sh` with a fake cgroup directory.

### Tests (write first, must fail)

- [x] T003 [US1] Add gate cases to `scripts/tests/supervisor.test.sh` using a fake cgroup dir: v2 6 GiB with 5.5 GiB used and 0.2 GiB reclaimable gives `FAIL memory:` with limit, used, reclaimable, available, threshold in MiB and exit 1; 2 GiB used gives PASS; `max` and absent `memory.max` fall back to v1 then `MemTotal`; threshold 1536 on 6 GiB and about 4915 on 32 GiB; the exact boundary; malformed and empty `memory.max`, `memory.current`, `memory.stat` give `FAIL memory: unreadable` naming the file and never PASS; `--min-mem-mib` and `AUTOPILOT_SUP_MEM_MIB` still override (FR-001 to FR-005)
- [x] T004 [US1] Add a test in `scripts/tests/supervisor.test.sh` that iterates every row of `crates/micold-core/tests/fixtures/memory-budget.json` and asserts available and threshold match

### Implementation

- [x] T005 [US1] Make `gate` in `scripts/autopilot/supervisor.sh` (around the `--min-mem-mib` handling, line ~204 to 224) source `scripts/lib/memory.sh`, replace the fixed 4096 MiB host-wide default by the cgroup-aware threshold, and print the `FAIL memory:` line with the five numbers (FR-002, FR-003, FR-004)

## Phase 4: User Story 2 - The orchestrator caps units from the same numbers (P1)

**Goal**: `supervisor.sh cap` prints the unit cap; the orchestrator-bot skill uses it.
**Independent test**: `supervisor.sh cap` against fake limits.

### Tests (write first, must fail)

- [x] T006 [US2] Add `cap` cases to `scripts/tests/supervisor.test.sh`: 6 GiB gives 3, 2 GiB gives 1, reserve and per-unit overridden by option and by environment, every row of the fixture table (FR-006)

### Implementation

- [x] T007 [US2] Add the `cap` subcommand to `scripts/autopilot/supervisor.sh` printing `max(1, floor((limit - reserve) / per_unit))`, defaults reserve 1536 and per-unit 1536 MiB, options and `AUTOPILOT_SUP_*` environment overrides per `contracts/supervisor-cli.md`; extend the usage line at the top of the file
- [x] T008 [US2] Edit `.claude/skills/orchestrator-bot/SKILL.md` so the child cap comes from `scripts/autopilot/supervisor.sh cap` unless the user names a cap (replace the fixed "3")

**Checkpoint M1**: `scripts/tests/supervisor.test.sh` green; `supervisor.sh gate` and `cap` work on a fake cgroup dir.

## Phase 5: User Story 3 - A build is bounded and sized (P2)

**Goal**: `CARGO_BUILD_JOBS` derived from the memory budget; measured peaks and a sizing table documented.
**Independent test**: `scripts/tests/build-lock.test.sh` with a fake budget; read the docs table.

### Tests (write first, must fail)

- [x] T009 [US3] Add cases to `scripts/tests/build-lock.test.sh`: 6 GiB gives jobs 4, 64 GiB on 16 cores gives 16 (clamped to `nproc`), tiny limit gives 1, a preset `CARGO_BUILD_JOBS` is left alone, the per-job MiB figure comes from one named variable, every `jobs` row of the fixture table (FR-007)
- [x] T010 [P] [US3] Add a doc-check case under `scripts/tests/` asserting `docs/development/shared-build.md` has three measured peak-RSS rows (`mise run check`, `mise run test-core`, `mise run gate`, each with date, host, command), the linker and debuginfo decision with a number, and the sizing table (FR-008, SC-005)

### Implementation

- [x] T011 [US3] In `scripts/build-lock.sh` source `scripts/lib/memory.sh` and export `CARGO_BUILD_JOBS` = floor((limit - 1536) / 1024) clamped to [1, nproc] when unset; never override a set value (FR-007)
- [x] T012 [US3] Measure peak RSS with `/usr/bin/time -v` for `mise run check`, `mise run test-core` and `mise run gate` (one build at a time, not on this 6 GiB shared host while other units build; if it cannot run safely, record the blocker in the ledger and escalate) and the linker peak for the dev profile. Done on the 6 GiB host: `check` 1879 MiB and `test-core` 3317 MiB are measured; the `gate` peak is a lower bound of at least 5200 MiB (a sampler guard aborted it at 5.2 GiB to protect the daemon; user decision, see the ledger)
- [ ] T012a [US3] Follow-up, not blocking: measure the `mise run gate` peak on a host of 12 GiB or more and replace the lower bound in `docs/development/shared-build.md`
- [x] T013 [US3] Write the measurements, the lld/debuginfo decision (`.cargo/config.toml`, `Cargo.toml` change only if the numbers say so) and the sizing table of host memory against concurrent units in `docs/development/shared-build.md`
- [x] T014 [US3] Replace the 1536 MiB per-unit default in `scripts/autopilot/supervisor.sh` and the 1024 MiB per-job figure in `scripts/build-lock.sh` (and their tests and the `cap` and `jobs` columns of the fixture table) with the measured figures, if they differ; M3's `memory.rs` reads the same fixture, so it follows in T018
- [x] T015 [US3] Document, as host/ops config, `MemoryHigh` at about 85% of `MemoryMax`, `OOMScoreAdjust` (negative or zero for the daemon) and a build sub-cgroup, with copyable example unit text, in `docs/development/shared-build.md` (FR-009, US6 scenario 1)

**Checkpoint M2**: `scripts/tests/build-lock.test.sh` green, docs table present.

## Phase 6: User Story 5 daemon side - Memory sampling and health (P3)

**Goal**: sampler, log lines and a memory message served by the daemon.
**Independent test**: `mise run test-core`; `cargo test -p micold-daemon --test sampler`; `scripts/api-types.sh --check`.

### Tests (write first, must fail)

- [x] T016 [US5] Unit tests in `crates/micold-core/src/memory.rs` on a fake cgroup dir: `read` parses v2, v1, `MemTotal` fallback and fails closed naming the file; `deltas`; `threshold_mib`, `cap`, `jobs` against `crates/micold-core/tests/fixtures/memory-budget.json`; no cgroup gives an unavailable result (US5 scenario 4); the sampler interval is clamped to at most 30 s (SC-004)
- [x] T017 [US5] `crates/micold-daemon/tests/sampler.rs`: `oom_kill` rising by 1 logs one line `oom=<d> oom_kill=<d> max=<d>` (target `micold_daemon::memory`), all-zero deltas log none, no cgroup logs one "unavailable" line per process lifetime, a `ClientMsg::MemoryRequest` returns the snapshot, a changed sample is pushed as `DaemonMsg::Memory`

### Implementation

- [x] T018 [US5] Create `crates/micold-core/src/memory.rs` with `MemorySnapshot`, `MemoryEvents { oom, oom_kill, max, high }`, `MemoryError`, `read(root: &Path)`, `deltas`, `threshold_mib`, `cap`, `jobs`, and a `MemorySource` trait with a "none" implementation; field constraints from `data-model.md`: `percent_used` u8 0 to 100 rounded down, `available_mib` floored at 0, unavailable is `Option::None`, never zeros; register the module in `crates/micold-core/src/lib.rs`
- [x] T019 [US5] Add `DaemonMsg::Memory { snapshot: Option<MemorySnapshot> }` and `ClientMsg::MemoryRequest` in `crates/micold-core/src/protocol/messages.rs` (find placement with `grep -n "Status" messages.rs`), bump the protocol version per `protocol/version.rs` if the handshake rule requires it, and relay `memory` in the daemon status entry of `crates/micold-core/src/client_api/messages.rs` per `contracts/memory-wire.md`
- [x] T020 [US5] Create `crates/micold-daemon/src/memory.rs`: a tokio sampler task (default 15 s, clamped to at most 30 s, no state-lock I/O), delta log lines, the push on change, the answer to `MemoryRequest`, and persistence of the last `oom_kill` counter in `<data_dir>/memory-last.json` (write-rename); start it from `crates/micold-daemon/src/server.rs`
- [x] T021 [US5] Run `scripts/api-types.sh` to regenerate `packages/protocol/**` and commit the result; `scripts/api-types.sh --check` passes

**Checkpoint M3**: the three test commands above are green.

## Phase 7: User Story 5 client side - UI warning (P3)

**Goal**: the client shows a banner above 85% memory use.
**Independent test**: client Jest for the banner.

### Tests (write first, must fail)

- [x] T022 [US5] Jest tests in `apps/client/src/features/sidebar/` (next to the banner component): 86% shows the banner, exactly 85% and below shows none, `None` snapshot shows nothing and no error (FR-013, FR-014)

### Implementation

- [x] T023 [US5] `grep -n` the client for the shared notice/banner primitive (Constitution VIII); reuse it, or add it to the shared UI library if missing, never feature-local
- [x] T024 [US5] Add the memory banner under `apps/client/src/features/sidebar/` rendering from the generated `packages/protocol` type, plain React Native `View`/`Text` (no browser-specific code), shown when `percent_used > 85`
- [x] T025 [P] [US5] User-guide page for the memory warning banner in `docs/user-guide/` (new page or the daemon status page), plus `docs/daemon.md` mention of the memory sampler and message
- [x] T026 [US5] Visual check of the banner at 86% on a fake snapshot via the web client Playwright screenshots (`mise run client-e2e`), per quickstart M4; run it only after `scripts/autopilot/supervisor.sh gate` passes (deferred to CI or a later visual pass: no browser on the 6 GiB host, approved)

**Checkpoint M4**: banner Jest green, `scripts/check-user-guide-updated.sh` satisfied.

## Phase 8: User Story 4 - A daemon restart resumes the sessions that were running (P2)

**Goal**: restart resumes running sessions, bounded and throttled, and marks sessions lost to OOM.
**Independent test**: `cargo test -p micold-daemon --test auto_resume`.

### Tests (write first, must fail)

- [x] T027 [US4] First, list and re-baseline the tests that assert 010 FR-006b (plan table): `crates/micold-daemon/tests/connection/version_recovery.rs:128` and `crates/micold-daemon/tests/idle_stop.rs:329` run with `auto_resume_on_restart = false`, plus a twin asserting the new default
- [x] T028 [US4] Pure planner tests for `plan_resume` in `crates/micold-core/` (next to `session.rs`): order oldest-first by session id, `give_up` when `resume_attempts >= max` (exactly `max` launches, and an overridden max takes effect), user-stopped and no-`resume_handle` sessions excluded, after an `oom_kill` admit one at a time while `available >= threshold` and live units < `cap` and the rest `wait`, no `oom_kill` and no cgroup start all, counter reset rules of research D7
- [x] T029 [US4] `crates/micold-daemon/tests/auto_resume.rs`: start three sessions, restart the test daemon, assert all resumed with same id and worktree; a user-stopped session is not resumed; a planned (daemon-initiated) shutdown also resumes; a loop test SIGKILLs the daemon right after each launch and asserts it stops after 3 and the session is `Failed`; `oom_kill` above `memory-last.json` sets `lost_to_oom`, which survives a second restart and clears on normal end (the dismiss path is tested in T036); `WaitingForMemory` is queued and re-planned on a sampler tick; the attempt max override (for example 1) takes effect

### Implementation

- [x] T030 [US4] Add `was_running: bool`, `resume_attempts: u8`, `lost_to_oom: bool` to `StoredSession` in `crates/micold-core/src/store.rs`, all `#[serde(default)]` (default false, 0, false; schema version unchanged), persisted by the existing per-session path (`crates/micold-daemon/src/session_records.rs` record files, sessions file in local mode)
- [x] T031 [US4] Add the non-persisted lifecycle `WaitingForMemory` to `crates/micold-core/src/session.rs` (`InterruptedResumable -> WaitingForMemory -> Starting`; not `is_live`), and set `was_running` on process start, clear it on user stop and clean exit, keep it on kill and daemon-initiated shutdown; clear `lost_to_oom` when the session next ends normally
- [x] T032 [US4] Implement pure `plan_resume(sessions, snapshot, oom_lost, max_attempts) -> ResumePlan { start_now, wait, give_up }` per `data-model.md`
- [x] T033 [US4] Create `crates/micold-daemon/src/resume.rs`, the startup sweep of `contracts/resume.md`: set `lost_to_oom`, plan, increment `resume_attempts` synchronously and durably (write-rename plus fsync, outside the state lock, bypassing the async record writer) before `start_session_gated`, queue `wait` sessions and re-plan on every sampler tick; call it from `crates/micold-daemon/src/server.rs` after `present_interrupted_resumable_at_startup`; add the config switch `auto_resume_on_restart` (default on) and the attempt max (default 3, overridable)
- [ ] T034 [US4] In `crates/micold-daemon/src/supervision.rs` reset `resume_attempts` when a resumed session recovers (stable for `RESTART_STABLE_AFTER`), on clean exit or user action, never on daemon restart (research D7); rewrite the doc comment at `crates/micold-daemon/src/state.rs:8107`
- [ ] T034a [US4] Rewrite the restart paragraph of `docs/daemon.md` (supersedes 010 FR-006b, names the `auto_resume_on_restart` switch and the attempt max)
- [ ] T034b [US4] Run quickstart M5 (three sessions, `kill -9` the daemon, restart) and record the 60 s result (SC-003) in `docs/daemon.md` (deferred: not measured on the 6 GiB host, see drift-M5a.md)

**Checkpoint M5a**: `cargo test -p micold-daemon --test auto_resume` green; SC-003 result recorded in `docs/daemon.md`.

### Phase 8b: User Story 4 client side - marker and badge (P2)

**Goal**: the sidebar shows "lost to OOM" (with dismiss) and "waiting for memory".
**Independent test**: client Jest; daemon dismiss test in `auto_resume.rs`.

- [x] T035 [US4] Jest tests first in `apps/client/src/features/sidebar/`: the marker shows when `lost_to_oom` is set and disappears after dismiss, the badge shows for `WaitingForMemory`, neither when unset
- [x] T036 [US4] Daemon test in `crates/micold-daemon/tests/auto_resume.rs` first, then add a client-to-daemon dismiss message that clears `lost_to_oom`; relay `lost_to_oom` and `WaitingForMemory` in `crates/micold-core/src/client_api/messages.rs`; regenerate `packages/protocol/**` with `scripts/api-types.sh`
- [x] T036a [US4] Render the "lost to OOM" marker with a dismiss action and the "waiting for memory" badge on the session row in `apps/client/src/features/sidebar/` (reuse shared primitives)
- [x] T036b [P] [US4] User-guide text for the marker and badge in `docs/user-guide/`

**Checkpoint M5b**: client Jest green, `scripts/check-user-guide-updated.sh` satisfied.

## Phase 9: User Story 6 - The daemon outlives a build (P3)

**Goal**: build sub-cgroup (best effort) and positive `oom_score_adj` for child builds; the three-unit acceptance run.
**Independent test**: `scripts/tests/build-lock.test.sh` reads `/proc/self/oom_score_adj` of a child.

### Tests (write first, must fail)

- [x] T038 [US6] Add cases to `scripts/tests/build-lock.test.sh`: a child started by the wrapper has a positive `oom_score_adj`; `oom_score_adj` not writable skips silently; a fake writable cgroup dir gets a sub-cgroup with `memory.max`; no writable cgroup skips the sub-cgroup silently and the build proceeds (FR-015, US6 scenarios 2 and 4)
- [ ] T038a [US6] (moved to follow-up issue #2445) Find the e2e browser launcher (`grep -n` under `crates/micold-e2e/` and `e2e/`), then add a `scripts/tests/` case that its child has a positive `oom_score_adj` and that a non-writable value is skipped silently

### Implementation

- [x] T039 [US6] In `scripts/build-lock.sh` set a positive `oom_score_adj` on the build process and place it in a sub-cgroup with its own `memory.max` when writable, both fail-soft
- [ ] T040 [US6] (moved to follow-up issue #2445) In the launcher found by T038a, set a positive `oom_score_adj` on the processes it starts, silently skipping when not permitted
- [ ] T041 [US6] (moved to follow-up issue #2445) Three-unit acceptance run on the 6 GiB host, started only after `supervisor.sh gate` passes (SC-002): record `memory.events` before and after three `mise run gate` units one after another in `docs/development/shared-build.md`; record the sub-cgroup kill check (US6 scenario 3) and state that it and `MemoryHigh` are not covered in CI

**Checkpoint M6**: `scripts/tests/build-lock.test.sh` green; acceptance numbers moved to #2445.

## Dependencies & execution order

- T001, T002 precede everything in M1; M2's T011 reuses T002; M3's T016 reuses T001's fixture.
- M1 first and alone, then M2 (edits M1's per-unit default, T014), M3, then M4 and M5a/M5b (all need M3's type; M5a also needs M1's gate numbers via `micold-core` `cap`/`threshold_mib`), M6 last.
- Within a story: tests, then implementation; T019 precedes T020 and T021.
- Parallel (different files): T010 with T009; T025 with T024; T036b with T036a.

## Implementation strategy

- MVP: M1 (T001 to T008). It needs no daemon change and protects every later milestone's builds.
- Deliver one milestone per PR, `main` green after each; wire changes (M3, M5b) regenerate client types in the same PR.
- Resource rule for this feature's own work: one cargo build at a time on the 6 GiB host.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Memory gate and unit cap 🎯 MVP

- **Tasks**: T001–T008
- **Deliverable**: `supervisor.sh gate` refuses a start on cgroup available memory and `supervisor.sh cap` prints the unit cap the orchestrator-bot skill now uses
- **Satisfies**: US1 acceptance scenarios 1–5; US2 acceptance scenarios 1–4; FR-001 to FR-006
- **Verify**: `scripts/tests/supervisor.test.sh`; `AUTOPILOT_SUP_CGROUP_DIR=<fake> scripts/autopilot/supervisor.sh cap`
- **Depends on**: —
- **Tier**: full

### M2 — Build limits and sizing docs

- **Tasks**: T009–T015
- **Deliverable**: `scripts/build-lock.sh` exports a memory-derived `CARGO_BUILD_JOBS` and `docs/development/shared-build.md` holds measured peaks, the sizing table and example ops units
- **Satisfies**: US3 acceptance scenarios 1–5; US6 scenario 1; FR-007, FR-008, FR-009 (docs), SC-005
- **Verify**: `scripts/tests/build-lock.test.sh`; quickstart M2
- **Depends on**: M1
- **Tier**: full

### M3 — Memory sampling and health

- **Tasks**: T016–T021
- **Deliverable**: the daemon samples cgroup memory, logs `oom`, `oom_kill`, `max` deltas and serves a memory snapshot over its wire protocol
- **Satisfies**: US5 acceptance scenarios 1, 2, 4; FR-012, FR-014 (daemon side), SC-004
- **Verify**: `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon --test sampler`; `scripts/api-types.sh --check`
- **Depends on**: M1
- **Tier**: full

### M4 — UI memory warning

- **Tasks**: T022–T026
- **Deliverable**: the client shows a warning banner when daemon memory use exceeds 85%
- **Satisfies**: US5 acceptance scenario 3; FR-013, FR-014 (client side)
- **Verify**: client Jest for the banner; quickstart M4 visual pass
- **Depends on**: M3
- **Tier**: full

### M5a — Auto-resume after a daemon restart

- **Tasks**: T027–T034b
- **Deliverable**: after a daemon restart the sessions that were running resume on their own with the same id and worktree, bounded to 3 attempts and throttled by the memory gate after an OOM; sessions lost to OOM are flagged in the daemon
- **Satisfies**: US4 acceptance scenarios 1, 2, 4, 5 and the flag part of 3; FR-010, FR-011 (daemon side), SC-003
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test auto_resume`; quickstart M5
- **Depends on**: M1, M3
- **Tier**: full

### M5b — Sidebar marker and waiting badge

- **Tasks**: T035–T036b
- **Deliverable**: the sidebar shows a dismissable "lost to OOM" marker and a "waiting for memory" badge
- **Satisfies**: US4 acceptance scenario 3 (marker, dismiss) and scenario 4 (waiting shown); FR-011 (sidebar)
- **Verify**: client Jest for the marker and badge; `scripts/build-lock.sh cargo test -p micold-daemon --test auto_resume` (dismiss case)
- **Depends on**: M5a
- **Tier**: full

### M6 — Build sub-cgroup, per-child OOM score and acceptance run

- **Tasks**: T038, T038a, T039–T041
- **Deliverable**: build and e2e browser children get a positive `oom_score_adj` and builds run in a best-effort sub-cgroup; the three-unit run is recorded
- **Satisfies**: US6 acceptance scenarios 2–4; FR-015, SC-002
- **Verify**: `scripts/tests/build-lock.test.sh`; quickstart M6
- **Depends on**: M2, M5a
- **Tier**: full
