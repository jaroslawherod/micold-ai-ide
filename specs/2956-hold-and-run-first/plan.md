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
board, the coordinator with four new tools. Where workers have pods of their own, M2 gives a held worker's pod back and keeps its files.

## Technical Context

**Language/Version**: Rust (stable, the workspace's toolchain); TypeScript with React Native Web for the client

**Primary Dependencies**: what the crates use today (tokio, sqlx, serde, schemars; react-native-paper); no new one

**Storage**: the orchestrator's database, SQLite or PostgreSQL: columns on `queue_tasks` (0034) and `worker_pods` (0035)

**Testing**: `cargo test` (core, orchestrator with real daemons), vitest, Playwright on three engines, one kind check

**Target Platform**: orchestrator and daemons in Kubernetes pods; web client in current Chromium, Firefox and Safari

**Project Type**: Rust workspace `crates/` with the client in `apps/client` and generated types in `packages/protocol`

**Performance Goals**: a held session stopped in 30 s, an urgent worker running in 60 s (SC-004), every window in 5 s (SC-007). The watch ticks
every 2 s. `settle` stays under 50 ms for 200 unfinished items per queue and 5 coordinators

**Constraints**: a board without holds and marks behaves as before (SC-010); no daemon is asked inside a board transaction; no daemon and no pod
is named to an agent

**Scale/Scope**: at most 200 unfinished tasks per coordinator (`MAX_UNFINISHED_TASKS`); 35 requirements, two milestones

## Constitution Check

| Principle | Before research | After design |
|---|---|---|
| I. Test-First | PASS: every rule is a pure function with a failing test first; each milestone has an end-to-end test | PASS: *Test strategy*; M1 `hold_and_first.rs`, M2 `worker_pods.rs`, each with a seeded fault seen red |
| II. Multi-Session | PASS: a hold touches one task's session; state is stored per task | PASS: holds and marks survive restarts (E3); two coordinators in E4 |
| III. Worktrees | PASS: no worktree is made, moved or deleted by a hold | PASS |
| IV. Kubernetes, user-owned data | PASS: pods only; state in the database and on the worker's volume | PASS: a pod is given back by the existing `DaemonInstance.spec.suspended`; nothing leaves the cluster |
| V. TypeScript client, Rust core | PASS: rules in `micold-core`; generated types | PASS: `Slot` makes "on hold with a slot" unrepresentable; texts go through i18n |
| VI. Browsers | PASS: no browser-specific code | PASS: Playwright on three engines, phone width, keyboard, RTL |
| VII. Documentation | PASS: guide in the same pull request | PASS: *Documentation*, per milestone |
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
├── src/coordination/{worker_pod,places}.rs   # M2: suspending, suspended, resuming; no claim while suspended
├── src/fleet/daemon_instance/{spec,reconcile}.rs   # M2: a suspended worker instance fills no place
├── src/fleet/provisioning/state.rs           # M2: Failed may be stopped
├── src/access/enroll.rs                      # M2: an expired certificate of a daemon that is waited for
├── src/platform/client_api/{messages,classify}.rs, src/platform/mcp/{tools,errors}.rs
└── prompts/{coordinator,worker}.md
crates/micold-daemon/src/platform/mcp/tools.rs   # the four tool names
crates/micold-orchestrator/
├── migrations/{sqlite,postgres}/0034_hold_and_first.sql, 0035_held_worker_pods.sql (M2)
├── src/coordination/holds.rs                 # new: hold, resume, run_first, clear_first, the session guard
├── src/coordination/host_room.rs             # new: makes Rooms from the daemons, the places and the sessions
├── src/coordination/{board,board_store,queue_store,queue,board_sessions,merge_gate,messages,pr_watch}.rs
├── src/coordination/{coordinator_calls,worker_calls,announce,beside_store}.rs
├── src/coordination/{worker_pods,worker_pods_store,worker_loss,pod_ports}.rs, src/fleet/listener/executor.rs   # M2
├── src/fleet/provisioning/{mod,crd,supervisor,link_outcome}.rs   # M2: GiveUp, bring_back, suspend, awaits
├── src/fleet/{link,link_listener}.rs         # M2: the link of R15
├── src/platform/ws.rs
└── tests/hold_and_first.rs (new target), tests/orchestrator/{board,queue,board_sessions,merge_gate,worker_pods,ws_board_contract}.rs,
    tests/{crd_provisioner,listener_reconcile,link_renew,link_cert}.rs (M2)
crates/micold-e2e/tests/workers/rows.rs       # M2: one row
packages/protocol/{src/generated,src/mock,tests}
apps/client/src/features/coordination/{BoardItem,BoardColumn,BoardPane}.tsx, board.ts, useItemText.ts, RunFirstDialog.tsx (new)
apps/client/src/i18n/{en,pl}.json, apps/client/e2e/coordinator-hold.spec.ts (new)
docs/user-guide/{coordinators,agent-tools}.md, docs/user-guide/{remote-daemons,provisioned-daemons}.md (M2), .claude/skills/coordinator/SKILL.md
```

**Structure Decision**: everything belongs to the existing domain `coordination`. Two new modules on each side, because `board.rs` has 1650 lines
and `queue.rs` 1550: what is about holds and about room is read alone.

## Design

### 1. The board's rules (core)

`Slot`, `Rooms`, asks, keeping and their invariants are in [data-model.md](data-model.md); reasons in [research.md](research.md) R1 to R5.

- `settle(board, now)` in a loop: pause for dependencies (`take_slots`), give up the slot of an `away` item without a place (M2), then the first
  ask in order that fits and is not held up, then the exchange. An ask that others carry out (the start of a first task, the session of an
  item that has its slot) takes its places in the reckoning only. It ends: an admitted or reckoned item is no ask any more, and an item
  gives its slot up only while no place is free, which nothing in the loop changes back.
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
  session is stopped, nothing is parked, and `due` counts it only while its session was last seen live or its machine did not answer. `started_again` skips held and waiting items; `is_lost` goes on for them, but not for a pod
  that was given back.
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
anything but room counts as failed, so that a task that cannot start keeps nothing. The cap `max_waiting_in_plan` is not asked. With pods the place is taken by `accept`, as for every start.

### 6. Facts and messages during a hold

`board::tell` leaves held items out, and `pr_watch::apply_read_since` stores no coordinator event for a pull request whose only open item is on
hold; the monitor's row is saved, so the board shows the checks (FR-008). `deliver_pointers` types nothing to a held worker, parked or not.
At the resume the marks that still stand are told once, and the worker gets `resumed` when it is needed. Details: contracts/agent-tools.md.

### 7. Pods of held workers (M2; orch `worker_pods.rs`, core `worker_pod.rs`)

The states are in data-model.md. The driver of the row does the rest as for the present states: every effect is asked for again until it is
seen.

- `suspending`: `check_unsaved_work` (20 s at most, else unknown), then `Supervisor::suspend`; `suspended` when the instance's status says so, which
  the listener sets when the pod is gone.
- A held row that is seen in `running` with its session ended goes on to `suspending`; so a hold of before M2, or one whose machine was away, is
  handled the same way.
- `resuming` was written with the slot, and the place counted in the same transaction. `Supervisor::bring_back` starts the instance and, whatever
  ends that start, suspends and never deletes it (R9). A daemon that links with a valid certificate, renewed first when it expired
  during the hold (R15), gives `running`, and `board_sessions::bring_back` resumes the session. No space
  within the bound of #2915: back through `suspending`, the silence begins, the item goes to `AfterHold` in the phase it reached; no attempt and no
  second bounce is counted, as the evidence of the return is stored. The next try waits for the end of the silence, first mark or not.
- The listener stops counting a suspended worker instance against `maxInstances`, else the freed place could not be used, and compares with
  the limit before it scales one up again (R9).
- `Book.hold()` (a coordinator waits) stops `resuming` as it stops a start; the tick sees it in `Rooms.coordinator_waits`.
- An item that is `away` and in a phase where its worker is not needed goes on without a pod. When it needs it: slot and place together, and
  without a place its slot is given up (FR-029).
- The end of a unit while `suspended`: `ended()` reads the stored check. `worker_loss.rs` lists a `suspended` row whose unit is over
  with what was stored, without asking a daemon; `discard` releases it, and `start_session` sets `wanted_since`.
- `worker_loss` and, when #2915 M2 is there, its rules for an unreachable or lost worker skip `suspending`, `suspended` and `resuming`;
  the bound of FR-034 begins at the link after `resuming`. Whichever of the two is merged second adds the test (spec, *Dependencies*).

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
| FR-028, 029, 030 | Design 7; R9 to R11 | core `worker_pod.rs`; `worker_pods.rs`; kind row |
| FR-031 | Design 2 | `worker_pods.rs` |
| FR-032, 033, 034 | *Test strategy*, *Documentation* | themselves |

## Test strategy

| Layer | What |
|---|---|
| Core units | each row of the tables in data-model.md; the walk of every edge case of the spec, *Rules of the board*, as a named test |
| Generated boards | the invariants of data-model.md, over limits of 1, fast-path first tasks, several first tasks, a full limit over all projects held by planned items, places all held by parked workers whose checks failed, pods without space for tasks with and without a first mark, a waiting coordinator, a first task that returns to a full machine while a resumed one and a start
wait for it, and room held only from outside (SC-006). A step "another start is tried" follows every `settle` (invariant 7). Seeds as `returns.rs` has them |
| Store | a `create_worktree` and a coordinator's pod that take the last place between the look and the tick's transaction: the resume stays `AfterHold` with no slot (M2); the migration on filled databases of both kinds; the decode of each `Slot`; two orders on one item at once |
| Listener (M2) | `listener_reconcile.rs`: with one place, suspending a worker lets the next one start; the suspended one, started again, then waits with `TemplateFull` at 0 replicas and starts when the place frees; `Suspended` is not reported while the pod is there; a coordinator's instance as before |
| Provisioner (M2) | `crd_provisioner.rs`: for each way out of a come-back (no room, not linked within the bound, cancelled by a hold, listener down) the instance is there and suspended; for each of a start it is deleted as today |
| Certificate (M2) | `link_renew.rs`, `link_cert`, with a moved clock, over TLS and over the socket: expired and awaited links and is renewed; expired and not awaited, awaited and revoked, awaited with another key are refused; no renewal in 60 s closes the link; a link lost before the renewal leaves the row in `resuming` |
| Orchestrator | the services with played daemons: a worker marked failed for its silence whose session still runs is held: stopped, and no daemon is asked after that; a first task that returns to a full machine gets its place before a resumed one; messages stored or not, keys, audit, the guard over every request variant |
| End to end without a cluster | M1 `tests/hold_and_first.rs` E1 to E5 ([quickstart.md](quickstart.md)); M2 in `worker_pods.rs`: hold with a file, a commit and a stash and resume with one place; a come-back after the certificate expired; no space at a start and at a come-back, tried again when a pod leaves its node and at the end of the silence with a paused clock; hold while starting; a unit closed on hold, saved, and discarded; a coordinator before a resumed task; a restart in each new state |
| Contract | `board-scenarios.json` against the fake backend and the orchestrator: every new request, refusal, mark and cause |
| Client | vitest for texts, marks and the count of picks; Playwright `coordinator-hold.spec.ts` on three engines: keyboard at phone width, two windows, viewer, Polish, long and right-to-left languages, axe, screenshots in both themes |
| Kind | one check, `full` with twins in `worker_pods.rs` and `listener_reconcile.rs` as the other rows of its suite (FR-032); what only the cluster shows is the new pod on the old claim |
| Visual pass | quickstart C |

Seeded faults, each seen red: E1 the hold waits for the end of the turn; E1 the freed slot is given in queue order; E2 the failure during the
hold counts as a bounce; E3 the hold is kept in memory; E4 `claim` does not ask the keepers; E5 the guard is missing; a first task in
TODO keeps room only while it lacks some; M2 the come-back gives up with `GiveUp::Delete`; the place is judged by the look alone; the silence ends with a pod that had no node; the kind check with a listener that deletes the claim.

## Documentation

M1: `docs/user-guide/coordinators.md` (*Board*: on hold, resume, run first, what a first task waits for; *Needs you*: a held worker's question),
`agent-tools.md` (four tools, new refusals and messages), prompts and the coordinator skill. A sentence that a held worker's pod stays until it
is given back by the user's close; M2 replaces it by what happens to the pod and the files, and extends *A pod for each worker*, and corrects *remote-daemons.md* on expired certificates (R15).

## Milestones

| Milestone | Contents | Requirements | End-to-end proof |
|---|---|---|---|
| **M1 Hold, resume and run first** | migration 0034; `Slot`, asks, keeping, `Rooms` for machines and for places of pods; orders, guard, sessions, first start with the tries after no space, messages, tools, prompts, briefing; client in English and Polish; guide | FR-001 to FR-027, FR-031 to FR-034; US1 to US4, US5.4; SC-001 to SC-007, 009, 010 | `hold_and_first.rs` E1 to E5 |
| **M2 A held worker gives its pod back** | migration 0035; new states of the row, come-back, no space at a come-back, files of a closed unit and their rescue, rows in the client for both; guide | FR-028 to FR-030, the rest of FR-016 to FR-018 for pods that come back, FR-032 to FR-034; US5; SC-006 (pods), SC-008 | `worker_pods.rs`; the kind check |

After M1 alone, a held worker in a pod of its own is stopped and its pod keeps its place, as a parked worker's does today: FR-004's host room
is given only on shared machines, the row goes on showing the pod (`TaskRow.pod`), and `first_room` counts the pod of a held worker as a kept
pod and a taker with a pod as one that frees no place for a pod. No first task keeps room for such a place, so the board goes on. M2 changes
this. `main` can be released after either.

M1 is built in this order, each step green by itself: rules in the core; store and orders; sessions and messages; room, keeping at the claim
and the first start; tools, prompts and briefing; protocol, fake backend and client; end-to-end tests are written with the step whose
behaviour they show first, red before it.

## Risks

- **#2961 changes after this plan.** The first task of M1 compares the functions named here with `main` and corrects the plan.
- **The common order changes boards without holds.** Invariant 6 compares with the present `settle` on generated boards.
- **R15 loosens a security check.** It is one argument of one function with tests for each refusal that stays, and the diff review of M2 looks
  at it first.
- **`TaskRow` and the prompts are changed by others at the same time.** All new fields are optional and at the end of their struct.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Task-size gate: M1 is more than one day for one person | jaro wants few, large pull requests; the parts are useless alone (R14) | Four milestones: four review, CI and merge rounds for one feature. The gate's purpose is met by tasks of `tasks.md` that each fit a day and by handing over through the ledger between units |
| `Rooms`, a second model of host room beside `placement` and `places` | FR-013 and FR-017 need slot and host room judged together, in one pure function that generated boards can test | Judging host room after the slot: the resumed item blocks the pods' holders (D12) |
| `GiveUp`, a second meaning of giving up a start (M2) | FR-028, FR-029: a come-back must never delete the files | Not suspending at all: the hold frees no pod, against D8. A new instance on a kept claim: a new identity, against FR-028 (R9) |
