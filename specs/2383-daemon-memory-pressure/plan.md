# Implementation Plan: Daemon survives memory pressure from concurrent autopilot builds

**Branch**: `fix/2383_daemon-host-6-gib-cgroup-is-oom-killed-when` | **Date**: 2026-12-11 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/2383-daemon-memory-pressure/spec.md` (clarified, six milestones M1 to M6)

## Summary

Six parts, delivered as six milestones in dependency order. M1 and M2 are shell and docs only: a
cgroup-aware start gate and unit cap in `scripts/autopilot/supervisor.sh`, and a memory-derived
`CARGO_BUILD_JOBS` plus measured sizing in `scripts/build-lock.sh` and
`docs/development/shared-build.md`. M3 and M4 add a cgroup sampler in `micold-core`, served by the
daemon over its existing wire protocol and shown as a banner by the client. M5 makes a daemon restart
resume the sessions that were running, bounded by a persisted attempt counter and throttled by the
same memory budget the shell gate uses. M6 adds the optional build sub-cgroup and per-child
`oom_score_adj`, and the three-unit acceptance run.

One memory formula (limit, reclaimable, available, threshold, cap, jobs) is implemented twice, in
bash (M1, M2) and in Rust (M3, M5). A shared fixture table, read by both test suites, keeps the two
from drifting ([contracts/memory-budget.md](contracts/memory-budget.md)).

## Technical Context

**Language/Version**: Rust (workspace `rust-toolchain.toml`), bash (`scripts/`), TypeScript + React Native (`apps/client`)

**Primary Dependencies**: no new crates. `std::fs` reads cgroup files; `tokio` (already in `micold-daemon`) runs the sampler task; `serde`/`schemars` (already in `micold-core`) for the wire type

**Storage**: per-session run record fields added to the existing `StoredSession` (`crates/micold-core/src/store.rs`), persisted by the path every other per-session field uses (`projects.json` sessions file in local mode, `crates/micold-daemon/src/session_records.rs` record files otherwise); one small file `<data_dir>/memory-last.json` for the last seen `oom_kill` counter

**Testing**: `scripts/tests/*.test.sh` (shell, fake cgroup dir), `cargo test -p micold-core` (pure logic, fake cgroup dir), `crates/micold-daemon/tests/` (restart, resume, sampler), client Jest tests for the banner and the marker, `scripts/api-types.sh --check`

**Target Platform**: Linux daemon with cgroup v2 (v1 and `MemTotal` fallbacks), macOS for the shell scripts only

**Project Type**: Rust workspace (core, daemon, e2e) + React Native client + shell tooling

**Performance Goals**: sampler at most every 30 s (default 15 s), one `read` of three small files per sample; no allocation proportional to anything but those files

**Constraints**: gate fails closed; no cgroup means "unavailable", never an error to the user; no new listener or port; sampler never touches the state lock for I/O (Principle II)

**Scale/Scope**: one cgroup per daemon host, tens of sessions per daemon

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-checked after Phase 1 design: unchanged, see the table.*

| Principle | Status | How |
|---|---|---|
| I. Test-First | PASS | Every milestone's first task is the failing test (fake cgroup dir for shell and Rust, restart test for resume, Jest for the banner). M1 lands gate and tests together, tests first. [Test strategy](#test-strategy) |
| II. Multi-Session | PASS with a tracked deviation | "Daemons are stateless": the run record rides `StoredSession`, the existing per-session path (record files in stateless mode, #2309), so no new daemon-owned store; the deviation from the spec wording is in Complexity Tracking. The run record is per session (`StoredSession`); the sampler holds no session state; the resume sweep reads sessions under the lock and does its I/O outside it; sessions stay independently addressable. The resume sweep is the only cross-session code and it only orders starts |
| III. Worktree Integration | PASS | A resumed session keeps its worktree and id (US4 scenario 1); nothing here creates, switches or removes a worktree |
| IV. Local-First | PASS | cgroup files and one data-dir file; no network, no remote service. Without cgroup files everything reports "unavailable" |
| V. TypeScript + RN client, Rust core | PASS | Sampler, budget formula and resume planner are Rust in `micold-core`; the client only renders the generated wire type; "waiting" and "lost to OOM" are enum variants and bool fields, not strings. The bash gate is repo tooling, not product code |
| VI. Linux Daemons, Web Client Reach | PASS | Linux cgroup reads sit behind one `MemorySource` trait with a "none" implementation for macOS; the banner is plain DOM-free React Native `View`/`Text`, no browser-specific code |
| VII. Documentation | PASS | `docs/development/shared-build.md` (M2), `docs/daemon.md` (supersedes its restart paragraph, M5), user guide page for the banner and the marker (M4, M5), ops example units (M2) |
| VIII. Reusable UI Components | PASS | The banner reuses the shared notice/banner primitive; the grep for it is the first M4 task, and a missing primitive is added to the shared library, not built feature-local |

### Complexity Tracking

| Deviation | Why needed | Simpler alternative rejected because |
|---|---|---|
| Reverses feature 010 FR-006b ("never auto-relaunched after a restart") | Issue #2383 and spec FR-010 require it | Keeping 010 leaves every OOM restart a manual step. Recorded in research D4; 010 stays as history, `docs/daemon.md` is updated in M5, and a config switch `auto_resume_on_restart` (default on) keeps the old behaviour available |
| Daemon, not orchestrator, owns resume, run record and OOM flag (spec Part D said orchestrator; amended) | The daemon owns the processes and its cgroup; the hub cannot start a daemon's session. Precedent: `session_records.rs` (#2309) already persists per-session records on the daemon volume | A hub-driven resume needs a hub that is present at every daemon restart and cannot satisfy US4 scenario 1 for a standalone daemon. The record fields sit in `StoredSession`, the one per-session persistence path, so the orchestrator-owned store of stateless mode is unchanged |
| Same formula in bash and Rust | The gate runs before any daemon exists; the resume throttle runs inside the daemon | One implementation cannot serve both: the daemon cannot shell out to `supervisor.sh` (not shipped in the image), and the gate cannot link Rust. Shared fixture table instead of shared code |
| New non-persisted lifecycle `WaitingForMemory` | US4 scenario 4 needs "queued, marked waiting" visible to the client | A flag on `InterruptedResumable` would let two states mean one thing. A new variant makes the invalid combination unrepresentable (Principle V) |

### Existing tests and code that assert 010 FR-006b (M5 first task)

| Where | Treatment |
|---|---|
| `crates/micold-daemon/tests/connection/version_recovery.rs:128` ("service startup relaunches nothing") | keep, run with `auto_resume_on_restart = false`; add the new-rule twin |
| `crates/micold-daemon/tests/idle_stop.rs:329` | same: keep under the switch off, or rewrite if it asserts the default |
| `crates/micold-daemon/src/state.rs:8107` doc comment ("marked, never resumed") | rewrite to name the switch and the sweep |
| `docs/daemon.md` restart paragraph | rewrite (M5) |

## Project Structure

### Documentation (this feature)

```text
specs/2383-daemon-memory-pressure/
├── plan.md
├── research.md          # decisions, rejected alternatives, deferred item resolved (D1-D9)
├── data-model.md        # MemorySnapshot, RunRecord, lifecycle change
├── quickstart.md        # manual verification per milestone
├── contracts/
│   ├── memory-budget.md   # the one formula and its fixture table
│   ├── supervisor-cli.md  # gate and cap command lines and output
│   ├── memory-wire.md     # wire type, request, push, client mapping
│   └── resume.md          # startup resume sweep, counter, OOM flag
├── checklists/
└── tasks.md             # tasks unit, not this one
```

### Source code (repository root)

```text
scripts/autopilot/supervisor.sh              # M1: gate (cgroup-aware), cap
scripts/tests/supervisor.test.sh             # M1: fake cgroup cases; reads the fixture table
scripts/lib/memory.sh                        # M1 NEW: shared limit reader, sourced by supervisor.sh and build-lock.sh (dir is new)
scripts/build-lock.sh                        # M2: jobs; M6: sub-cgroup, oom_score_adj
scripts/tests/build-lock.test.sh             # M2, M6
.claude/skills/orchestrator-bot/SKILL.md     # M1: use `supervisor.sh cap`
.cargo/config.toml, Cargo.toml               # M2: only if measurement says change
docs/development/shared-build.md             # M2: measurements, sizing table, ops example units
docs/daemon.md, docs/user-guide/...          # M4, M5

crates/micold-core/src/memory.rs             # M3 NEW: cgroup reader, MemorySnapshot, budget math, deltas
crates/micold-core/tests/fixtures/memory-budget.json   # M1 NEW: shared fixture table
crates/micold-core/src/session.rs            # M5: WaitingForMemory, run record fields
crates/micold-core/src/store.rs              # M5: StoredSession fields
crates/micold-core/src/protocol/messages.rs  # M3: memory message
crates/micold-core/src/client_api/messages.rs        # M3/M4: memory in the client API
packages/protocol/...                        # M3/M4: regenerated by scripts/api-types.sh

crates/micold-daemon/src/memory.rs           # M3 NEW: sampler task, log lines, memory-last.json
crates/micold-daemon/src/resume.rs           # M5 NEW: startup resume sweep (plan then execute)
crates/micold-daemon/src/server.rs           # M3 start sampler; M5 call the sweep after present_interrupted_resumable
crates/micold-daemon/src/supervision.rs      # M5: recovered-after-resume clears the counter
crates/micold-daemon/tests/                  # M3 sampler.rs, M5 auto_resume.rs

apps/client/src/features/sidebar/            # M4 banner, M5 marker and waiting badge
crates/micold-e2e/ or e2e/ launcher          # M6: oom_score_adj (path found in M6's first task)
```

**Structure Decision**: pure logic in `micold-core` (testable without a daemon or a GUI), thin I/O
adapters in `micold-daemon`, rendering in the client. No new crate.

## Requirement map

| Requirement | Plan section | Milestone |
|---|---|---|
| FR-001 to FR-005 | supervisor-cli.md, memory-budget.md, research D1, D2 | M1 |
| FR-006 | supervisor-cli.md (`cap`), research D3 | M1 |
| FR-007, FR-008 | research D5, quickstart M2 | M2 |
| FR-009 | research D6 (docs, example units); M6 for the wrapper step | M2, M6 |
| FR-010 | resume.md, research D4, D7 (counter reset) | M5 |
| FR-011 | resume.md (OOM flag), data-model RunRecord | M5 |
| FR-012 | memory-wire.md, research D8 (endpoint choice) | M3 |
| FR-013, FR-014 | memory-wire.md (client mapping), data-model | M4 |
| FR-015 | research D9 | M6 |

## Test strategy

| Requirement | Layer | Test |
|---|---|---|
| FR-001 to FR-005 | shell | `scripts/tests/supervisor.test.sh` with `AUTOPILOT_SUP_CGROUP_DIR` fake dir: v2, v1, `MemTotal`, unlimited, boundary, malformed; plus every row of the fixture table |
| FR-006 | shell | `supervisor.sh cap` against the same fixture table, defaults and overrides |
| FR-007 | shell | `build-lock.test.sh` with a fake budget; set `CARGO_BUILD_JOBS` is left alone |
| FR-008 | doc check | a `scripts/tests/` case that the three measurement rows and the sizing table exist (SC-005) |
| FR-012 | core unit + daemon | `micold-core` `memory.rs` unit tests on fake dirs (parse, delta, no-cgroup); daemon `sampler.rs` for log lines and the pushed message |
| FR-010 | core unit + daemon | pure planner tests (order, cap, gate, counter, user-stopped); `auto_resume.rs` restart test: start three sessions, restart the test daemon, assert resumed with same id and worktree; loop test asserts stop after 3 |
| FR-011 | core unit + daemon | `oom_kill` above `memory-last.json` sets the flag; flag survives a second restart; cleared by dismiss or normal end |
| FR-013, FR-014 | client Jest + geometry gate | banner at 86% shown, at 85% not, no cgroup shows nothing; the quickstart visual pass covers the banner layout |
| FR-015 | shell | `build-lock.test.sh` reads `/proc/self/oom_score_adj` of a child; skip case when not writable |
| SC-002, SC-003 | manual, recorded in docs | quickstart M6 (three units one after another on a 6 GiB host) and M5 (60 s resume) |

Not covered in CI, stated in the docs: the sub-cgroup kill (US6 scenario 3) and `MemoryHigh`.

## Milestone order and gates

M1 first and alone: it needs no daemon change and protects every later milestone's builds (the
gate and `cap` protect this feature's own implementation). M2 follows (its measurements replace the
1.5 GiB per-unit default, so M2 edits M1's defaults in one place: `supervisor.sh`). M3 before M4 and
M5 (M4 renders M3's type; M5 reads M3's `oom_kill` detection). M6 last (acceptance run needs the
rest). Wire changes (M3, M4) regenerate the checked-in client types in the same PR.
