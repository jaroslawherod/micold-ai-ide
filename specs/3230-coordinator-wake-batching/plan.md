# Implementation Plan: Wake a coordinator only when it can act, and group inbox events

**Branch**: `task-62c77695` | **Date**: 2026-12-30 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/3230-coordinator-wake-batching/spec.md`

## Summary

Each message for a coordinator gets a class: *now*, *grouped* (60 seconds) or *quiet* (30 minutes). A pure rule in `micold-core` says from the stored messages alone whether a line has to be typed. One function in the orchestrator types every line of a coordinator, right after a message was stored or from a loop of its own, and marks what the line told of. `read_inbox` marks what it returned, which ends the outstanding line. A `stuck` or `capacity_free` that is no longer true is withdrawn, and an offer that the coordinator saw and left is not sent again.

## Technical Context

**Language/Version**: Rust, the workspace's toolchain

**Primary Dependencies**: those of the workspace (`tokio`, `sqlx`, `serde_json`); none is added

**Storage**: the orchestrator's store, SQLite or PostgreSQL. Migration 0054: two columns on `message_state`, one table `capacity_offers`

**Testing**: `cargo test`: unit tests in `micold-core` and `micold-orchestrator`, store tests on both dialects, end to end with a real orchestrator and a real daemon over sockets

**Target Platform**: Linux, Kubernetes pods

**Project Type**: Rust workspace with a web client; only `micold-core`, `micold-orchestrator` and the docs change

**Performance Goals**: a *now* message is typed as fast as today. A due line is typed within 10 seconds

**Constraints**: one orchestrator process for each store, as `Outbox` and `Wakes` need today. A worker's inbox and the restart of a stuck worker do not change (FR-019)

**Scale/Scope**: tens of coordinators, thousands of stored messages for each. The look reads the messages of each live coordinator every 2 seconds, as today

No open question is left; the decisions are in [research.md](research.md).

## Constitution Check

*Checked before the research and again after the design.*

| Principle | Verdict |
|---|---|
| I. Test-First | PASS. Each rule is a pure function with tests before it; each milestone has an end-to-end test over real sockets. No cluster test: no fault here lies in Kubernetes |
| II. Multi-Session Support | PASS. All state is kept for each coordinator, in the store; each line is typed in a task of its own, so one coordinator's lines never wait for another's daemon (research R6) |
| III. Worktree Integration | PASS. No worktree or file operation is touched |
| IV. Kubernetes Runtime, User-Owned Data | PASS. State stays in the orchestrator's store; no new service, nothing leaves the cluster |
| V. TypeScript Client, Rust Core | PASS. Rust only; `CoordinatorEvent` makes an event without a class impossible to send. No client API type changes |
| VI. Linux Daemons, Web Client Reach | PASS. No client change, so nothing differs between browsers |
| VII. Documentation First-Class | PASS. The guide's table ships in the same change, and a test compares it with the code |
| VIII. Reusable UI Component Foundation | PASS. Not touched |
| IX. Standard, Domain-Named Layout | PASS. New code is in `coordination`; what runs over time is a pure rule in `micold-core`, state in and effects out |

## Design

`C` = `crates/micold-core/src/coordination`, `O` = `crates/micold-orchestrator/src/coordination`.

### 1. Classes (`C/wake.rs`, new) — FR-001, FR-002, FR-010

`WakeClass`, `CoordinatorEvent` and `class_of` as in research R1 and R2. The constants of the event types in `O` (for example `STARTED_EVENT` in `worker_pods.rs`) become values of the enum; the literals `stuck`, `context_full` and `escalated` and the types of `C/pr_monitor.rs` that go to a coordinator do too. In `O/messages.rs`, `store_event` and a split `store_event_for` take the enum for the coordinator and text for a worker's session. A type that goes to both, such as `ci_failed`, uses `as_str` for the worker.

### 2. The rule (`C/wake.rs`) — FR-003 to FR-009, FR-012

Pure functions over `&[(StoredMessage, MessageState)]` and `now`, by the *Derived* table of [data-model.md](data-model.md): `outstanding`, `first_line`, `can_be_repeated`. `inbox` in `C/message.rs` leaves out withdrawn messages. `needs_pointer` stays for workers.

### 3. Storing and typing (`O/messages.rs`, `O/messages_store.rs`, `O/coordinator_wakes.rs`) — FR-003, FR-006, FR-007, FR-011

- `pointers_of` returns a pointer for a coordinator when `first_line` says so, and marks nothing. `store_quiet` goes: `compacted` is *quiet* like the others. `tell_in` sets `pointer_pending` for a worker only.
- `deliver_or_skip` in `O/coordinator_calls.rs` hands a coordinator's pointer to `coordinator_wakes::type_line` (research R5): step back when a line is being typed for it, read the inbox, judge again, type with the current count, mark every message counted.
- `Outbox::park` keeps of a coordinator's pointer only that this coordinator was asked for (research R5), and `untyped` in `O/queue.rs` covers workers only. The parts of `Outbox` for coordinators (`holds_one_of`, the branch in `take_due`) go.

### 4. The loop and the look (`O/coordinator_wakes.rs`, spawned in `O/messages.rs#watch_worker_exits`) — FR-006, FR-009, FR-011

`watch`, a loop of its own (research R6): each second it types for the coordinators that were asked for, and every 2 seconds it looks at all. It starts each `type_line` as a task and does not wait for it. The look, for each live coordinator: withdraw what is out of date (5), then, while its session is up, type a first line, or else a repetition that is owed (research R7). Coordinators that were removed are not in the list of live ones and get nothing.

### 5. `stuck` (`O/unit_supervision.rs`, `C/unit_ladder.rs`) — FR-013, FR-014, FR-018, FR-019

A pure `silence_over` in `C/unit_ladder.rs`, `active_at` and `ended_at` in the supervisor's rows, the withdrawal in the look, and the check for the same silence before a `stuck` is told (research R8). `assess`, the ladder and `stuck_sent_at` stay.

### 6. `capacity_free` (`C/queue.rs`, `O/announce.rs`, `O/queue.rs`, `O/beside_store.rs`, `O/capacity_offers_store.rs` new) — FR-015 to FR-018

- `C/queue.rs`: pure functions for "startable now", "not startable for another reason than room" and "covered" (research R9). `look` gets the offers that count and room as yes, no or unknown, and returns, beside `told` and `forgotten`, what is withdrawn, what is spent, what is covered and what `held` becomes.
- `Beside` writes the offer's rows, withdrawals and deletions in the transaction it has.
- `emit_capacity_free` uses the same functions; `board_tick` withdraws where workers have no pods of their own (research R10).
- In both senders a withdrawn offer no longer counts as an unacknowledged one that holds back the next (research R9).
- The coordinator's `start_task` (`O/operations/start_task.rs`) deletes the coordinator's offers, whether it starts a task or is refused. Auto-start does not.

### 7. `read_inbox` (`O/operations/read_inbox.rs`) — FR-005, FR-008, FR-012, FR-018

As the [contract](contracts/inbox-wake.md) says. The marks are one new method of `MessageStore`, `mark(ids, patch)`, which `type_line` uses too, so that a line's or an answer's marks are all stored or none.

### 8. Guide and instructions — FR-020

The table and text in `docs/user-guide/agent-tools.md`; the sentence in the briefings of `C/briefing.rs` and in the description of `read_inbox` in `crates/micold-core/src/platform/mcp/tools.rs` (research R11).

## Test strategy

FR-021 asks for these. "core" = unit tests in `micold-core`; "orch" = unit and store tests in `micold-orchestrator`; "e2e" = `crates/micold-orchestrator/tests/orchestrator/coordinator_wake.rs` (new, a module of the `orchestrator` test binary), real orchestrator and daemon over sockets. There is no client or geometry test and no visual pass, as nothing in the client changes.

| Requirement | Layer |
|---|---|
| FR-001, FR-002 | core: each type of the spec's table with its class, both cases of the two types that depend on the body, an unknown type, a message from before the update |
| FR-003 | core; orch: a *now* event that is only parked is typed on the next tick of 1 second; e2e: a question and a `done` for an idle coordinator, at once |
| FR-004, FR-005, FR-010 | core: the second before and after each time; later events do not move it |
| FR-006, FR-007 | core: the rule; orch: `type_line` with a session that is away, refuses, or gets two callers at once; a daemon that does not answer delays no other coordinator's due line; e2e: ten grouped events, one line |
| FR-008, FR-012 | orch: `read_inbox` with every class, partial acknowledgement, a closed question whose line was typed |
| FR-009 | core: the set; orch: back, at rest, once for each message, a line typed just after the session is back |
| FR-011 | e2e: restart of the orchestrator and of the coordinator's session with a grouped and a quiet event waiting; orch: a stop between typing and marking repeats that line once, not more |
| FR-013, FR-014, FR-019 | core: `silence_over`; orch: the same silence after a new supervisor, a restart after two silences as today; today's tests of the ladder and of the worker's inbox stay unchanged |
| FR-015 to FR-017 | core: covered, spent, withdrawn, each row of the table in research R10; orch, for both senders: withdrawn and then room again gives a new offer, room that goes and comes, one more task, a start, a refused start, two offers whose union would cover; orch, with pods of their own: every task cancelled in the quiet time withdraws, an acknowledgement in the quiet time covers nothing, a hold and release in the quiet time gives a new offer after it; orch, without: a restart whose daemon links late withdraws nothing, and one whose daemon never links withdraws after 15 minutes |
| FR-018 | orch: not returned, not counted, acknowledged without effect, still in the history with its time |
| FR-020, SC-008 | core: the guide's table against `CoordinatorEvent::ALL`, both ways; the sentence in each briefing |
| FR-021 (a type without a class) | the build, by the `match` in `class`; core: `parse` and `as_str` agree over `ALL`; orch: no source file but `messages.rs` builds an event for a coordinator's inbox by hand |

Tests that expect a pointer from `store_event` for a type that is now *grouped* or *quiet* change with section 3; each change is listed in its task.

## Order of the work

1. Classes, columns and the rule (sections 1 and 2). No behaviour changes yet: `pointers_of` and `store_quiet` stay as they are.
2. Typing, look and `read_inbox` (3, 4, 7), with the guide and instructions (8). Stories 1, 2, 3 and 5.
3. `stuck` (5). Story 4, first half.
4. `capacity_free` (6). Story 4, second half.

Each step can be merged by itself.

## Project Structure

### Documentation (this feature)

```text
specs/3230-coordinator-wake-batching/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/inbox-wake.md
└── tasks.md             # by the tasks unit
```

### Source Code (repository root)

```text
crates/micold-core/src/coordination/
├── wake.rs                       # new: classes and the rule
├── message.rs                    # state fields, inbox without withdrawn, MessageStore::mark
├── queue.rs, unit_ladder.rs      # offers; end of a silence
├── pr_monitor.rs, briefing.rs    # typed events; the sentence
crates/micold-core/src/platform/mcp/tools.rs
crates/micold-orchestrator/
├── migrations/{sqlite,postgres}/0054_wake_classes.sql   # new
├── src/coordination/
│   ├── coordinator_wakes.rs      # type_line, watch, look, repetitions
│   ├── capacity_offers_store.rs  # new
│   ├── messages.rs, messages_store.rs, outbox.rs, coordinator_calls.rs
│   ├── queue.rs, announce.rs, beside_store.rs, unit_supervision.rs, worker_pods.rs
│   └── operations/{read_inbox,start_task}.rs
└── tests/orchestrator/coordinator_wake.rs               # new
docs/user-guide/agent-tools.md
```

**Structure Decision**: the existing crates and the `coordination` domain. Two new source files: the rule in `micold-core`, and the store of offers beside the other stores.

## Complexity Tracking

No violation to justify.
