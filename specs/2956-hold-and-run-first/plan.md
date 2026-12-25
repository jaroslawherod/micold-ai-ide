# Implementation Plan: Put tasks on hold and run one task first

**Branch**: `claude/project-thread-an7a1x` | **Date**: 2026-12-24 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2956-hold-and-run-first/spec.md`

**Starts after PR #2961 (#2936) is merged.** The plan is written against its code; it changes the same functions of `board.rs`, `queue.rs`,
`messages.rs`, the prompts and `TaskRow`'s client. The first step of M1 merges `origin/main` and checks the names used here.

## Summary

A held item stays in its phase but gives up its slot; its worker's session is stopped at once and its conversation kept. The board goes
on reading what happens to it and does nothing about it. A resume lets it ask for room again, and what it needs follows from the facts of
that moment. A first mark puts an item before all others in one common order of admission, and keeps room for it from every item that it
does not itself wait for. Holding the picked items and marking the first one is one transaction. The user does all of it on the web
board, the coordinator with four new tools.

This plan covers **M1** in full. **M2** (US5: a held worker with a pod of its own gives the pod back) has no design that meets the spec without relaxing a
security check; the problem and the options are under [M2: open](#m2-open). M1 does not depend on the answer.

## Technical Context

**Language/Version**: Rust (stable, the workspace's toolchain); TypeScript with React Native Web for the client

**Primary Dependencies**: what the crates use today (tokio, sqlx, serde, schemars; react-native-paper); no new one

**Storage**: the orchestrator's database, SQLite or PostgreSQL: columns on `queue_tasks` and `worker_pods` (0035)

**Testing**: `cargo test` (core, orchestrator with real daemons), vitest, Playwright on three engines

**Target Platform**: orchestrator and daemons in Kubernetes pods; web client in current Chromium, Firefox and Safari

**Project Type**: Rust workspace `crates/` with the client in `apps/client` and generated types in `packages/protocol`

**Performance Goals**: a held session stopped in 30 s, an urgent worker running in 60 s (SC-004), every window in 5 s (SC-007). The watch ticks
every 2 s. `settle` stays under 50 ms for 200 unfinished items per queue and 5 coordinators

**Constraints**: a board without holds and marks behaves as before (SC-010); no daemon is asked inside a board transaction; no daemon and no pod
is named to an agent

**Scale/Scope**: at most 200 unfinished tasks per coordinator (`MAX_UNFINISHED_TASKS`); 35 requirements, of which FR-028 to FR-030 are open

## Constitution Check

| Principle | Before research | After design |
|---|---|---|
| I. Test-First | PASS: every rule is a pure function with a failing test first; each milestone has an end-to-end test | PASS: *Test strategy*; `hold_and_first.rs`, with seeded faults seen red |
| II. Multi-Session | PASS: a hold touches one task's session; state is stored per task | PASS: holds and marks survive restarts (E3); two coordinators in E4 |
| III. Worktrees | PASS: no worktree is made, moved or deleted by a hold | PASS |
| IV. Kubernetes, user-owned data | PASS: pods only; state in the database and on the worker's volume | PASS: no pod is made or ended in a new way; nothing leaves the cluster |
| V. TypeScript client, Rust core | PASS: rules in `micold-core`; generated types | PASS: `Slot` makes "on hold with a slot" unrepresentable; texts go through i18n |
| VI. Browsers | PASS: no browser-specific code | PASS: Playwright on three engines, phone width, keyboard, RTL |
| VII. Documentation | PASS: guide in the same pull request | PASS: *Documentation* |
| VIII. Reusable components | PASS: built from `AppDialog`, `Choice`, `Mark`, `RelativeTime` | PASS: no new primitive; `RunFirstDialog` is a feature view with typed props |
| IX. Domain layout | PASS: all under `coordination` | PASS: no new top-level or layer folder |

The task-size gate names milestones: see *Complexity Tracking*.

## Project Structure

### Documentation (this feature)

```text
specs/2956-hold-and-run-first/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md
├── contracts/client-api.md      # requests, rows, dialog, interface rules
├── contracts/agent-tools.md     # tools, messages, prompts
└── tasks.md                     # tasks unit
```

### Source code

```text
crates/micold-core/
├── src/coordination/board.rs                 # Slot, FirstMark, asks, settle
├── src/coordination/board/room.rs            # new: Rooms, Kind, keepers, waited_for, first_room
├── src/coordination/board/holds.rs           # new: tests of holds, order and keeping (as returns.rs)
├── src/coordination/board/{decision,returns}.rs  # Gate::OnHold, NoSlot; World with holds, marks and rooms
├── src/coordination/{queue,placement,places,briefing,coordinator_permissions}.rs
├── src/coordination/worker_pod.rs            # on_node; a start that a hold ends
├── src/platform/client_api/{messages,classify}.rs, src/platform/mcp/{tools,errors}.rs
└── prompts/{coordinator,worker}.md
crates/micold-daemon/src/platform/mcp/tools.rs   # the four tool names
crates/micold-orchestrator/
├── migrations/{sqlite,postgres}/0035_hold_and_first.sql
├── src/coordination/holds.rs                 # new: hold, resume, run_first, clear_first, the session guard
├── src/coordination/host_room.rs             # new: makes Rooms from the daemons, the places and the sessions
├── src/coordination/{board,board_store,queue_store,queue,board_sessions,merge_gate,messages,pr_watch}.rs
├── src/coordination/{coordinator_calls,worker_calls,announce,beside_store}.rs
├── src/coordination/{worker_pods,worker_pods_store}.rs   # a hold while the pod starts; on_node ends the silence
├── src/platform/ws.rs
└── tests/hold_and_first.rs (new target), tests/orchestrator/{board,queue,board_sessions,merge_gate,worker_pods,ws_board_contract}.rs
packages/protocol/{src/generated,src/mock,tests}
apps/client/src/features/coordination/{BoardItem,BoardColumn,BoardPane}.tsx, board.ts, useItemText.ts, RunFirstDialog.tsx (new)
apps/client/src/i18n/{en,pl}.json, apps/client/e2e/coordinator-hold.spec.ts (new)
docs/user-guide/{coordinators,agent-tools}.md, .claude/skills/coordinator/SKILL.md
```

**Structure Decision**: everything belongs to the existing domain `coordination`. Two new modules on each side, because `board.rs` has 1650 lines
and `queue.rs` 1550: what is about holds and about room is read alone.

## Design

### 1. The board's rules (core)

`Slot`, `Rooms`, asks, keeping and their invariants are in [data-model.md](data-model.md); reasons in [research.md](research.md) R1 to R5.

- `settle(board, now)` in a loop: pause for dependencies (`take_slots`), then the first
  ask in order that fits and is not held up, then the exchange. An ask that others carry out (the start of a first task, the session of an
  item that has its slot) takes its places in the reckoning only. It ends: an admitted or reckoned item is no ask any more, and nothing
  in the loop gives a place back that an ask took.
- `start_check` gets two more refusals, `OnHold` and `KeptForFirst`. `capacity_free_for`, `look`, `auto_start_target` and `start_task` all ask it, so
  no message names a held task or kept room, and auto-start passes over it (FR-006, FR-016, FR-017). A first task is left out of the
  announcements: the runtime starts it.
- `wants_session` is false without `Slot::Taken`, so a held or waiting item has no worker.
- `gate` answers `OnHold` or `NoSlot` before it asks for a decision; a merge that was sent (`merging`) is read to its end (edge case).
- `waiting_in_plan` counts only items with a slot (FR-004). `ready` needs `Taken`, so a dependent of a held item waits; its `WaitCause` says that
  the item is on hold.
- `first_room(board, rooms, task)` gives the full kinds, the takers and how many places are short, for the dialog, the tools and `lacks`.

### 2. Orders of a person (orch `holds.rs`)

Each of the four is one `change_beside` transaction: the board's edit, `settle`, the events for coordinators and the audit entry.

- `hold`: `Slot::OnHold`, `first` cleared, `hold_note` set. If the item was first, `still_on_hold` for the tasks held for it.
- `hold` while the worker starts: with a pod of its own, the row ends as `cancel_task` ends it (#2915 FR-011) and the item goes to TODO with
  the cause `MoveCause::HeldAtStart`, on hold (FR-031). On a shared machine the start takes seconds: the item is held in its
  phase; `link_start` still links the unit, the brief is not typed and `brief_due` is set, and the look stops the session.
- `resume`: `Slot::AfterHold`, or `Taken` in TODO; a failed or stopped unit is parked and running again (FR-014); then `settle` in the same
  transaction admits it at once when it needs no host room, else the next tick does.
- `run_first(task, hold)`: the holds with `on_hold_for`, the resume when it was held, and the mark. The rooms freed by the holds are kept from this
  transaction on, as the keeping is derived and not stored (FR-020). A pick that ended is passed over.
- `clear_first`: the mark goes, `still_on_hold` is told.
- The end of a first task tells `still_on_hold` in the transaction that ends it (`change` looks for `on_hold_for`).
- `guard(session or unit)`: the refusals `on_hold` and `waits_for_room`, called for client requests in `ws.rs` and for the tools that act on a
  unit. It fails closed: a store that cannot be read refuses.

### 3. Sessions (orch `board_sessions.rs`)

- A held item with a running unit: any live or starting session is parked and stopped without waiting for the turn (R6). `due` counts it until
  its unit is parked, so the first look after the hold acts. One whose unit is `failed` or `stopped` has a branch of its own: a live or starting
  session is stopped, nothing is parked, and `due` counts it only while its session was last seen live or its machine did not answer. `started_again` skips held and waiting items; `is_lost` goes on for them.
- `bring_back` for an item that was just admitted finds no room: the item goes back to `AfterHold` (R5). A return that was never on hold keeps
  its slot with today's `machine_wait` (SC-010) and asks for host room as a return or a first task; `bring_back` goes through the items in the
  order of the asks and passes over one that a first task holds up (FR-013, FR-017).
- The first words after a hold are those of `resumed`; `brief_due` keeps its way of the brief, the plan and the pull requests, and gets the
  sentence about the hold (FR-012).

### 4. Host room (orch `host_room.rs`)

- Made in the capacity watch before `board_tick`, from the registry and the facts of the daemons, the reservations, the units with their
  sessions, and with worker pods the `Book`. `placement::Room` gets `places: u32`; `headroom` is `places > 0`.
- It is kept on `TokenService`, and every board transaction and view reads the last one, less the places of items that got a slot since and are
  not in it; the places for pods it counts itself, from the rows under its lock (R5). Only the transaction of the tick, which made it just before, gives host room (`fresh`, R5).
- `needs` of a task in TODO: the machines `choose_daemon` would accept for its project, or `Pods`. Of a started one: its machine, or `Has`.
- It also says which coordinators run, whether one waits for a pod, and which machines do not answer. A failed start, the silence, blocks and
  dependencies come from the database in the same transaction.
- When what a first task lacks changed, the clients are woken (`messages_changed`).

### 5. Starting a first task (orch `coordinator_calls.rs`)

`first_start_tick` before `auto_start_tick`, with the same loop body (R8). `first_start_pick` takes the first task in TODO with the highest order
that `start_check` admits. Until it has started, the task keeps its room, also when all of it is free. A start that is refused for
anything but room counts as failed, and one that `start_check` does not admit for another cause has an obstacle (data-model, *Keeping room*), so that
a task that cannot start keeps nothing. The cap `max_waiting_in_plan` is not asked. With pods the place is taken by `accept`, as for every start.

### 6. Facts and messages during a hold

`board::tell` leaves held items out, and `pr_watch::apply_read_since` stores no coordinator event for a pull request whose only open item is on
hold; the monitor's row is saved, so the board shows the checks (FR-008). `deliver_pointers` types nothing to a held worker, parked or not.
At the resume the marks that still stand are told once, and the worker gets `resumed` when it is needed. Details: contracts/agent-tools.md.

### 7. Workers with pods of their own (orch `worker_pods.rs`)

A hold stops the session; the pod runs on and keeps its place, as a parked worker's does. So its link stays open, its certificate is renewed and a
resume needs no host room. `first_room` counts such a pod as kept and never names
it as freed by a hold (`Taker.frees` has a `Pods` room only for a worker that is still starting), and no first task keeps room for its place (`Outside::KeptPods`). The user frees
the place by closing the unit, under the rules of #2915 FR-019. A hold while the pod starts: Design 2. Tries after a cluster without space:
[research.md](research.md) R10.

### 8. Client

`contracts/client-api.md`, *User interface*. `board.ts` counts held items from the rows and orders nothing anew. The actions are shown to who may
change things for every unfinished item, also of another coordinator (FR-026); the other actions keep their `own` rule. `mayDecide` leaves only
the rejection on a held item. It follows [ui-design-rules.md](../../docs/development/ui-design-rules.md): R-SPACE-2, R-SPACE-3
([spacing](../../docs/development/ui-design-rules.md#spacing-scale)), R-TYPE-1, R-COLOR-4
([colour](../../docs/development/ui-design-rules.md#colour-roles)), R-ICON-1, R-ICON-2, R-DENS-1, R-STATE-1 to R-STATE-3, R-BTN-1, R-BTN-2,
R-DIALOG-1 ([dialogs](../../docs/development/ui-design-rules.md#dialogs)), R-LIST-1, R-BANNER-1, R-THEME-1. No deviation. The fake backend gets the same rules for the scenarios it runs: hold frees a slot, a first task starts first.

## Requirements to design

| Requirements | Where | Tested in |
|---|---|---|
| FR-001, 003, 004, 005 | Design 1, 2; data-model *State of a hold* | core `holds.rs`; `orchestrator/board.rs`; E1 |
| FR-002 | Design 3; R6 | `board_sessions.rs`; E1 |
| FR-006, 035 (by hand) | Design 1 (`start_check`), 2 (`guard`) | core; `ws_board_contract.rs`; E5 |
| FR-007 | data-model *Tables* | `store_migrations.rs`, `board.rs` on both databases; E3 |
| FR-008, 009 | Design 6; R2 | `board.rs`, `messages.rs`, `pr_monitors.rs`; E2, E5 |
| FR-010 | data-model; contracts, *Changed answers* | core; `merge_gate.rs` |
| FR-011, 012, 013, 014, 035 | Design 1, 2, 3; R3, R7 | core `holds.rs` and generated boards; `board.rs`; E1, E2 |
| FR-015, 016 | Design 2, 5; R8, R10 | core `queue.rs`; `orchestrator/queue.rs`; E1, E4 |
| FR-017, 018 | data-model *Keeping room*; R4 | core `room.rs`, generated boards; E4 |
| FR-019, 020 | `first_room`; Design 2 | core `room.rs`; `ws_board_contract.rs`; Playwright; a crash injected at the transaction |
| FR-021, 022, 023, 024 | contracts/agent-tools.md; data-model *Events and audit* | `coordinator_calls.rs`, `role_prompt_contract.rs`, `briefing.rs`, `board.rs` |
| FR-025, 026, 027 | Design 8 | vitest, Playwright, i18n lint, `classify.rs` |
| FR-028, 029, 030 | open: *M2: open*, R9. In M1 the pod stays, so files, identity and access do too, and #2915 FR-019 holds for unsaved work | `worker_pods.rs`: held, the pod and its place stay; resumed, the same conversation goes on |
| FR-031 | Design 2 | `worker_pods.rs` |
| FR-032, 033, 034 | *Test strategy*, *Documentation* | themselves |

## Test strategy

| Layer | What |
|---|---|
| Core units | each row of the tables in data-model.md; the walk of every edge case of the spec, *Rules of the board*, as a named test |
| Generated boards | the invariants of data-model.md, over limits of 1, fast-path first tasks, several first tasks, a full limit over all projects held by planned items, places all held by parked workers whose checks failed, a first task with an obstacle whose dependency waits for the place it would take, pods without space for tasks with and without a first mark, a waiting coordinator, a first task whose project is taken from its coordinator, a first task that returns to a full machine while a resumed one and a start
wait for it, and room held only from outside (SC-006). A step "another start is tried" follows every `settle` (invariant 7). Seeds as `returns.rs` has them |
| Store | a session that takes the last room of a machine between the look and the tick's transaction: the resumed item goes back to `AfterHold` with no slot; a `create_worktree` and a coordinator's pod that take the last place for a pod in between: the first task is not started and counts no failed start; the migration on filled databases of both kinds; the decode of each `Slot`; two orders on one item at once |
| Orchestrator | the services with played daemons: a worker marked failed for its silence whose session still runs is held: stopped, and no daemon is asked after that; a first task that returns to a full machine gets its place before a resumed one; messages stored or not, keys, audit, the guard over every request variant |
| End to end without a cluster | `tests/hold_and_first.rs` E1 to E5 ([quickstart.md](quickstart.md)); in `worker_pods.rs`: a held worker keeps its pod and its place and goes on after the resume; hold while starting, also in the clone, which ends the silence; no space at a start, tried again when a pod leaves its node (also one that never linked, released or removed for a further attempt) and at the end of the silence with a paused clock; a unit closed on hold with unsaved work |
| Contract | `board-scenarios.json` against the fake backend and the orchestrator: every new request, refusal, mark and cause |
| Client | vitest for texts, marks and the count of picks; Playwright `coordinator-hold.spec.ts` on three engines: keyboard at phone width, two windows, viewer, Polish, long and right-to-left languages, axe, screenshots in both themes |
| Kind | none: M1 has nothing that only a cluster shows (FR-032) |
| Visual pass | quickstart B |

Seeded faults, each seen red: E1 the hold waits for the end of the turn; E1 the freed slot is given in queue order; E2 the failure during the
hold counts as a bounce; E3 the hold is kept in memory; E4 `claim` does not ask the keepers; E5 the guard is missing; a first task in
TODO keeps room only while it lacks some; a first task that is BLOCKED `project_unselected` goes on keeping room; the place is judged by the look alone;
the silence ends with a pod that had no node, or not with one that had a node and never linked; a first task with an obstacle
takes a place in the reckoning; a taker whose worker has run is said to free a place for a pod; `on_node` stays set after the instance was seen waiting for room.

## Documentation

`docs/user-guide/coordinators.md` (*Board*: on hold, resume, run first, what a first task waits for; *Needs you*: a held worker's question; *A pod for each
worker*: a held worker's pod keeps its place until its unit is closed), `agent-tools.md` (four tools, new refusals and messages), prompts and the
coordinator skill.

## Milestones

| Milestone | Contents | Requirements | End-to-end proof |
|---|---|---|---|
| **M1 Hold, resume and run first** | migration 0035; `Slot`, asks, keeping, `Rooms` for machines and for places of pods; orders, guard, sessions, first start with the tries after no space, messages, tools, prompts, briefing; client in English and Polish; guide | FR-001 to FR-027, FR-031 to FR-035; US1 to US4, US5.4; SC-001 to SC-007, 009, 010 (SC-006 without pods that come back) | `hold_and_first.rs` E1 to E5 |

Where workers have pods of their own, M1 frees the slot but not the pod: FR-004's host room is given only on shared machines, the row goes on showing the
pod (`TaskRow.pod`), and the board goes on because no first task keeps room for such a place (Design 7). `main` can be released after M1.

M1 is built in this order, each step green by itself: rules in the core; store and orders; sessions and messages; room, keeping at the claim
and the first start; tools, prompts and briefing; protocol, fake backend and client; end-to-end tests are written with the step whose
behaviour they show first, red before it.

### M2: open

Giving the pod back and bringing it back on the same volume can be built on what exists ([m2-draft.md](m2-draft.md)), but the daemon's certificate lives 24 hours by default (7 days at
most) and is renewed only over an open link. After a longer hold the link is refused, and an enrolled daemon gets no second certificate: its files are kept
and out of reach, against FR-028 and FR-029. The options, with evidence and cost in [research.md](research.md) R9:

- **A**: a new one-time token for the same daemon id on the same volume. It meets the spec, but three refusals of today's enrolment need an exception,
  which is a security design of its own.
- **B**: a new daemon id on the old volume. No check changes; FR-028 has to give up "its identity".
- **C**: the pod comes back now and then to renew. No check changes; without a place or a node in time the files are lost to the user.
- **D** (recommended for now): M2 leaves this feature. A hold frees slots and shared machines, not pods; FR-028 to FR-030, US5 but its scenario 4,
  and SC-008 wait for option A as an issue of its own.
  FR-004's second sentence ("Its host room MUST be free as soon as its session has stopped") stays unmet for workers with pods.

The user decides. Until then the tasks unit plans M1 only.

## Risks

- **#2961 changes after this plan.** The first task of M1 compares the functions named here with `main` and corrects the plan.
- **The common order changes boards without holds.** Invariant 6 compares with the present `settle` on generated boards.
- **A held worker's pod blocks others where pods are scarce.** Known and shown: the board and the dialog say that a pod is kept (M2: open).
- **`TaskRow` and the prompts are changed by others at the same time.** All new fields are optional and at the end of their struct.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Task-size gate: M1 is more than one day for one person | jaro wants few, large pull requests; the parts are useless alone (R14) | Four milestones: four review, CI and merge rounds for one feature. The gate's purpose is met by tasks of `tasks.md` that each fit a day and by handing over through the ledger between units |
| `Rooms`, a second model of host room beside `placement` and `places` | FR-013 and FR-017 need slot and host room judged together, in one pure function that generated boards can test | Judging host room after the slot: the resumed item blocks the pods' holders (D12) |
