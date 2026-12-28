# Implementation Plan: A dead worker frees its slot and can be restarted in one click

**Branch**: `task-8b961de9` | **Date**: 2026-12-28 | **Spec**: [spec.md](spec.md)

## Summary

The board gets a fourth way for an item to be without a slot, `Slot::Released`, and the time since when its worker is dead. The board step
releases the item after 15 minutes. When the look at the sessions finds the worker running again, the item becomes a resumed task that waits
for room, for which spec 2956 has every rule. Shared daemons get the mark *cannot be reached*. The card gets **Restart worker**, which
sends a request that exists. One migration, no new request, no new dependency.

## Technical Context

**Language/Version**: Rust (workspace toolchain), TypeScript with React Native Web

**Primary Dependencies**: those in place (sqlx, tokio, serde, schemars); none new

**Storage**: SQLite or PostgreSQL through `SqlQueueStore`; migration 0046 in both dialects ([data-model.md](data-model.md))

**Testing**: `cargo test` (core units and random runs, orchestrator integration), Jest, Playwright

**Target Platform**: orchestrator and daemons in Kubernetes pods; Chromium, Firefox and Safari

**Project Type**: Rust services with one web client

**Performance Goals**: release and unmark within one minute (FR-001, FR-009); the watch ticks every few seconds

**Constraints**: every change of a slot is in the board transaction, under its lock; no daemon is asked more often than today

**Scale/Scope**: about 12 source files, one migration, one card

## Constitution Check

| Principle | Result |
|---|---|
| I. Test-First | PASS. Each row of *Requirements* names its test layer; the test comes first. The real path (orchestrator, daemon) is `tests/orchestrator/dead_worker_e2e.rs`. |
| II. Multi-Session | PASS. The state is per item and unit, survives a restart, and changes under the board lock. |
| III. Worktrees | PASS. No worktree is made, moved or removed (FR-007). |
| IV. Kubernetes Runtime | PASS. State is in the database of the cluster; no other runtime or service. |
| V. Client and Rust core | PASS. The rules are in `micold-core`; `Slot` keeps the invalid mixes out; the client uses generated types. |
| VI. Linux, web reach | PASS. No browser-specific code; Playwright runs the action in the three engines. |
| VII. Documentation | PASS. `docs/user-guide/coordinators.md` and `agent-tools.md`, and the amended specs, are in the same PR. |
| VIII. Shared UI | PASS. `OverflowMenu`, `Mark`, `AppLoading`, `AppText`; no new component. |
| IX. Domain-named layout | PASS. New code goes into the modules of its domain; the only new source file is a test module. |

## Project Structure

```text
crates/micold-core/src/coordination/board.rs            Slot::Released, dead_since, blocks, absorb, needs_worker
crates/micold-core/src/coordination/board/room.rs       asks_of
crates/micold-core/src/coordination/board/decision.rs   gate
crates/micold-core/src/coordination/board/dead.rs       new: tests
crates/micold-core/src/coordination/board/returns.rs    World: deaths and returns
crates/micold-core/src/platform/client_api/messages.rs  TaskRow.slot_released
crates/micold-orchestrator/migrations/{sqlite,postgres}/0046_dead_since.sql   new
crates/micold-orchestrator/src/coordination/
  board_store.rs, queue_store.rs    columns, facts, freed slot, go_on_due
  board_sessions.rs                 who runs again, seen_down, the kept note
  messages.rs, service.rs           LostWatch::away, daemon_looks
  holds.rs                          resume
  board.rs                          Projects, still_blocked
  queue.rs                          list_queue, TaskRow
  board_sessions_store.rs           unpark_unit clears go_on_due; note_daemon_restarted
  unit_supervision.rs               observe: seen_down of a failed unit
crates/micold-orchestrator/src/fleet/directory.rs       watched_daemons: failed units too
crates/micold-orchestrator/src/fleet/link.rs            a daemon that restarted: seen_down of its failed units
apps/client/src/features/coordination/{BoardItem,BoardColumn}.tsx, board.ts, src/i18n/{en,pl}.json
docs/user-guide/{coordinators,agent-tools}.md, specs/2814-*/spec.md, specs/2956-*/spec.md
```

**Structure Decision**: the existing workspace; no new crate or module besides the test module.

## Order of work

1. **Core**: R1 to R4 as rules, with the random runs extended first. Everything after it depends on this.
2. **Store**: migration, `place`, `store_task`, facts, freed slots.
3. **Looks**: R4, R5, R8, then shared daemons (R6), then the resume (R7).
4. **API and tools**: `TaskRow`, `list_queue`, `item_unblocked`.
5. **Client**: header and mark, then **Restart worker**.
6. **Docs and earlier specs**.

It is one PR (issue #2904, D1).

## Requirements

| FR | Where | Tested in |
|---|---|---|
| 001, 002, 003, 008 | R2, R3; `absorb` | core unit; orchestrator on a set clock, with a restart |
| 004 | R1; `Occupancy`, `freed` in `change_beside` | core random runs; orchestrator messages |
| 005 | R1, R3; `asks_of`, `gate` | core unit |
| 006 | [contracts/board.md](contracts/board.md) | orchestrator `list_queue`; Jest |
| 007 | the release writes only `queue_tasks` | orchestrator: unit, pod row and session calls are unchanged |
| 009 | R4, R5 | end to end with a real daemon (`dead_worker_e2e.rs`); orchestrator: four causes by each way back (SC-002), with a failed worker live in the first summary after its daemon restarted; a worker that dies in the look after its return gets a new *dead since* |
| 010 | `tell_unblocked` | orchestrator messages |
| 011 | R1; `AfterHold` | core unit and random runs (SC-004) |
| 012 | R4, R8; `leave`, `bring_back` | orchestrator `board_sessions`; with a free slot no session is stopped |
| 013, 014, 015 | R9; contracts, *The card* | Jest; orchestrator (a failed restart changes nothing); Playwright |
| 016 | contracts, *The card* | the i18n parity test; Playwright by keyboard |
| 017 | docs and the amended specs | docs build in CI; review |
| 018 | R6 | core unit, with a parked worker of an item on hold; orchestrator `messages` with a kept daemon, an update, a parked worker, a restart |

The random runs of `World` get deaths, returns of workers and time. After each step they check: no phase over its limit but for the one return,
nothing taken back past the cap, no released item with a dead worker that gains a slot, and no item without a dead worker that loses one (SC-004, SC-005).
The look of the card and the header is checked by hand ([quickstart.md](quickstart.md) B) and by `ui-review`.

## Complexity Tracking

No violation.
