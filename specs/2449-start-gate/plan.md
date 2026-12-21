# Implementation Plan: Start gate and cap (M4 of #2286)

**Branch**: `feat/2449_m4-start-gate-and-cap-in-the-runtime-2286` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Epic plan**: `specs/2286-coordinator/plan.md` (M4) · **Builds on**: 2383 (memory), 2416, 2448

## Summary

Port `supervisor.sh cap` and `gate` into one pure core function, `start_gate::decide`, called by the daemon before `create_session` and `create_worktree` (with a session) create anything. A second view of the same function, `start_gate::capacity`, backs a read-only tool `start_capacity`, so the coordinator skill and `queue.sh pop --gate` get the verdict from the runtime and the shell cap and gate are deleted. Default mode is `warn` until M5 of #2286 switches it to `block` (owner decision D7).

## Technical Context

**Language/Version**: Rust (workspace edition), bash and Python 3 for `scripts/autopilot`.
**Primary Dependencies**: none new; reuses `micold_core::memory::{cap, threshold_mib}`.
**Storage**: N/A. Settings come from the daemon config file (`[session.start_gate]`), read per request; nothing persisted.
**Testing**: `cargo test -p micold-core start_gate`, daemon tool-server tests in `crates/micold-daemon/tests/mcp/`, shell suites in `scripts/tests/`.
**Target Platform**: Linux daemon pods (cgroup v2 files, `/proc/loadavg`); a host without them skips the check.
**Project Type**: Rust workspace (core library plus daemon), no UI change.
**Constraints**: the decision is pure (no I/O); the tool is read-only and never creates anything.
**Scale/Scope**: one decision per session start; a handful of live sessions.

## Constitution Check

| Principle | Result |
|---|---|
| I. Test-First | PASS. Each task lists its tests first (core table, daemon tool-server test, shell suites); T005 and T007 say "tests then code". |
| II. Multi-Session | PASS. Only tool-created starts are gated; a person starting a session in the app is never refused. Live sessions of other projects count because they share the cgroup. Nothing is stored per session. |
| III. Worktree Integration | PASS. `create_worktree` with a session is gated before the worktree exists, so a refusal leaves no worktree behind. No new file or VCS operation. |
| IV. Kubernetes Runtime | PASS. The gate reads the pod's own cgroup and load, so a pod of its own gets its own answer. No new service, file or runtime; the shell cap it replaces ran on the host side. |
| V. TypeScript client, Rust core | PASS. Decision and settings types live in `micold-core` (a mode enum, a `Role` argument, a typed `Refusal`); no client change. |
| VI. Linux Daemons, Web Client Reach | PASS. Daemon-only; Linux cgroup and `/proc` sources, other hosts skip the unreadable check. No client or browser code. |
| VII. Documentation | PASS. T004 and T008 update `docs/user-guide/daemon-configuration.md` and `agent-tools.md` in the same change. |
| VIII. Reusable UI | N/A. No UI. |

Complexity Tracking: no violation to justify.

## Design

- **Core `start_gate.rs`** (exists, M1). `StartGate` settings, `Readings`, `decide`; reuses `memory::cap` and `memory::threshold_mib`, so the script's formula stays one formula (FR-001 to FR-003).
- **Core `daemon_config/mod.rs`**: `Session.start_gate`. **Core `mcp/errors.rs`**: `OpError::no_capacity` (FR-004); the `no_capacity` row loses "reserved".
- **Daemon** `memory.rs` `MemoryHub::snapshot` (the sampler's last figures), `state.rs` `live_session_counts`, `mcp/tools.rs` `check_start_gate` after the policy check in `create_session` and in `create_worktree` with a session, before anything exists (FR-004, FR-005). All in M1.
- **Core `start_gate::capacity`** (FR-007, new): returns `Capacity { cap, live_workers, live_coordinators, free_workers, verdict }`; `capacity(readings, gate, role)` takes the role and `decide(..)` becomes `capacity(..).verdict`, so the refusal and the view cannot differ. Default mode stays `warn` in `StartGate::default` (`start_gate.rs`; D7 reverted the M1 flip to `block`, and M5 of #2286 flips it again), the existing `daemon_config/tests.rs` test `session_start_gate_defaults_to_warn_and_takes_its_limits` is renamed and updated, and the docs change with it.
- **Tool `start_capacity`** (FR-008, new): core `mcp/tools.rs` adds `Operation::StartCapacity` beside `ListWorktrees`, its schema (no arguments) and name; `mcp/policy.rs` lists it with the read-only operations (any role). Daemon `mcp/tools.rs` builds the `Readings` once in a helper shared with `check_start_gate`, calls `capacity` and returns the JSON of `contracts/start_capacity.md`.
- **Scripts (FR-009)**. Delete `cap_cmd`, `gate_cmd` and their helpers from `scripts/autopilot/supervisor.sh` (first check `scripts/lib/memory.sh` users: it stays if another script sources it); `queue.py` `gate()` reads the verdict from `queue.sh pop --gate PASS|FAIL <reason>` instead of running `supervisor.sh gate`, and takes over the `running < cap` check from the deleted script (contract: [contracts/queue_pop.md](contracts/queue_pop.md)); `bot-live.sh` drops the `supervisor.sh gate` probe (gate is `n/a` without `--gate`); `.claude/skills/coordinator/SKILL.md` and `supervisor.md`, `schemas/queue.yml`, `preflight.sh`, `image-binaries.list` and `docs/development/shared-build.md` (it cites `supervisor.sh cap` twice; it cites `micold_core::memory::cap` and `start_capacity` instead) are reworded; the cap and gate cases leave `supervisor.test.sh`, and `autopilot-queue.test.sh` and `autopilot-bot-live.test.sh` are adapted.
- **Not touched.** The wire protocol, `start_session` of an existing session, the web client.

## Requirement map

| Requirement | Where |
|---|---|
| FR-001, FR-002, FR-003 | `start_gate.rs` (`worker_cap`, `decide`, `StartGate`), `daemon_config` parse |
| FR-004 | `mcp/errors.rs` `no_capacity`, `check_start_gate` |
| FR-005 | daemon `memory.rs` snapshot, `/proc/loadavg` read in the daemon `mcp/tools.rs` readings builder, `state.rs` `live_session_counts` |
| FR-006 | `docs/user-guide/daemon-configuration.md`, `agent-tools.md` |
| FR-007 | `start_gate::capacity` ([data-model.md](data-model.md)) |
| FR-008 | `Operation::StartCapacity`, `policy.rs`, daemon tool ([contracts/start_capacity.md](contracts/start_capacity.md)) |
| FR-009 | scripts and skill files above |

## Tests

| Requirement | Layer |
|---|---|
| FR-001 to FR-003 | core unit: `start_gate` table tests (6 GiB, 1536 reserve and per-unit gives 3 workers plus the coordinator; limit under reserve gives cap 1; unreadable figures skipped); `daemon_config/tests.rs` parse and default |
| FR-004, FR-005 | daemon tool-server test `tests/mcp/mcp_start_gate.rs` (refusal, nothing created; warn and room pass) |
| FR-007 | core unit `capacity` table (worker and coordinator roles): free slots and verdict equal `decide` for the same readings |
| FR-008 | daemon test `tests/mcp/mcp_start_capacity.rs` (view agrees with a refusal, creates nothing); core `mcp/policy.rs` and `mcp/tools.rs` tests that the tool is listed and open to any role |
| FR-009 | shell suites `supervisor.test.sh` (it also runs the SC-002 search as a case: no `supervisor.sh cap` or `gate` call in `scripts`, `.claude`, `docs` outside `docs/design`), `autopilot-queue.test.sh` (cases of `contracts/queue_pop.md`), `autopilot-bot-live.test.sh`, `preflight.test.sh` and `session-tool-list.test.sh` (the reworded `uptime` row and hint) |
| FR-006 | docs checked in CI (Principle VII) |

The live-count refusal has a core table test only; a daemon test would need live child processes. No client, geometry or quickstart visual layer applies (no UI).

## Project Structure

```text
specs/2449-start-gate/
├── spec.md  plan.md  research.md  data-model.md  tasks.md
└── contracts/{start_capacity.md, queue_pop.md}
crates/micold-core/src/{start_gate.rs, daemon_config/, mcp/{errors,tools,policy}.rs}
crates/micold-daemon/src/{memory.rs, state.rs, mcp/tools.rs}
crates/micold-daemon/tests/mcp/{mcp_start_gate.rs, mcp_start_capacity.rs}
scripts/autopilot/{supervisor.sh, queue.py, queue.sh, bot-live.sh, preflight.sh}
docs/development/shared-build.md
```
