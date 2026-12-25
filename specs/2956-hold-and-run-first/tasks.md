---
description: "Task list for #2956: put tasks on hold and run one task first"
---

# Tasks: Put tasks on hold and run one task first (#2956)

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/client-api.md](contracts/client-api.md), [contracts/agent-tools.md](contracts/agent-tools.md), [quickstart.md](quickstart.md)

**Scope**: plan M1 only: US1 to US4, US5 scenario 4 (FR-031) and scenario 5's "as today" part. With pods of their own, FR-004's second
sentence (host room free once the session stopped) and US2.14's come-back half are not met until M2. Giving a held worker's pod back
(FR-028 to FR-030, the rest of US5, SC-008) is open ([research R9](research.md)) and has no task here.

**Tests**: mandatory (Constitution I). Every test task comes before the code it covers and is seen red. Where a step has an end-to-end
test (`hold_and_first.rs`), it is written first in that step.

**Paths**: *core* = `crates/micold-core/src/coordination/`, *orch* = `crates/micold-orchestrator/src/coordination/`,
*client* = `apps/client/src/features/coordination/`.

## Phase 1: Setup

- [X] T001 Merge `origin/main` with PR #2961 (#2936) in it; compare every function, type and file that plan.md, data-model.md and the
      contracts name with `main`, and correct those documents and this file where they differ (plan.md *Risks*). Take the next free
      migration number (written `0035` below)

## Phase 2: Foundational (rules in the core, store)

- [X] T002 In core `board.rs`: copy the present `settle` into its test module as the oracle, then replace `Open.holds_slot` by
      `slot: Slot` (`Taken`, `Paused`, `OnHold`, `AfterHold { since }`; `holds_slot()` = `Taken`), add `Item.first: Option<FirstMark { order: u64 }>`
      and `Item.start: StartState` (`Ready`, `Failed`, `NoSpace { next_try }`); adapt every user of the old field (core `board/decision.rs`,
      `board/returns.rs`, `queue.rs`, `board/tests.rs`, `crates/micold-core/tests/capacity_look.rs`; orch `board_store.rs`, `queue_store.rs`,
      `queue.rs`); no behaviour changes, the existing tests stay green and `cargo check --workspace --all-targets` passes
- [X] T003 Failing tests in core `board/holds.rs` (new) for data-model *State of a hold*: every arrow; a hold clears `first` and
      `AfterHold` and changes neither `bounces`, `blocks`, `want.since`, position nor evidence; a hold of a held item and a resume of one that
      is not held change nothing; `RejectedToTodo` leaves `OnHold`; `OnHold` never ends by `DoneWithoutPr`; a resume of a `failed` or
      `stopped` unit sets it `running` and parked
- [X] T004 Failing tests in core `board/holds.rs` for data-model *`observe` and `absorb` for `OnHold`* (blocks and `want` stored, `bounces`
      not touched, no `BounceLimit` removed by green checks, no `void`, a user's `let_go` resets the count, `Advanced.blocked`, `no_checks`,
      `overdue`, `unapproved` leave out held items; time waiting for a slot after a resume does not count for the review reminder; a waiting
      item raises `bounces` only as it enters IMPLEMENT and a green run sets it to 0) and for `gate` (`OnHold`, `NoSlot`, a sent merge is read to its end), `wants_session`,
      `waiting_in_plan` (only items with a slot), `ready` and `WaitCause::OnHoldDependency`
- [X] T005 Implement the state of a hold in core `board.rs`, `board/decision.rs` and `board/returns.rs` (`World` gets holds, marks and
      rooms) until T003 and T004 are green; add `MoveCause::HeldAtStart`
- [X] T006 Failing generated-board tests in core `board/room.rs` (new) for data-model *Invariants* 1, 2, 3 (without keepers), 5, 6 (oracle), 7 and 8 (SC-006), over
      the boards of plan.md *Test strategy* (fast-path first tasks, pods without space for tasks with and without a mark, limits of 1, several first tasks, a full limit over all projects held by planned items, places all
      held by parked workers whose checks failed, a waiting coordinator, room held only from outside), with "another start is tried" after
      every `settle`
- [X] T007 Failing tests in core `board/room.rs` for data-model *Asks*, one per row of the table, the classes and order of FR-013, `Host`
      needs (`fresh` rooms only; `Host(Pods)` only while neither `quiet` nor `coordinator_waits`; `Unreachable` and not looked at wait; a
      BLOCKED `AfterHold` item makes no ask; one that waits only for its dependency becomes `Paused`). **Plan review round 3 F1**: a first
      task in TODO with an `Obstacle` or BLOCKED makes no ask and takes no place in the reckoning; the "takes none" half of invariant 9,
      with a generated board whose dependency is resumed and waits for the phase and `AllProjects` place the first task would take: the
      dependency gets it. With them `obstacle`: every row of the `StartRefusal` table of *Keeping room*, matched with no wildcard
- [X] T008 Implement `Pool`, `PoolRoom`, `HostNeed`, `Rooms`, `Kind`, `Ask`, `Obstacle`, `obstacle`, the variants
      `StartRefusal::OnHold` (`on_hold`) and `KeptForFirst { first }` (`kept_for_first`) and the new `settle` loop (first ask in order that fits and is
      not held up, then the exchange of #2814 FR-009) in core `board/room.rs` and `board.rs` until T006 and T007 are green
- [X] T009 Failing tests in core `board/room.rs` for data-model *Keeping room* (`keepers`, `waited_for` of research R4, invariant 4, the keeper half
      of invariant 3, the "keeps none" half of invariant 9, only the first task marked last keeps room from the
      other) and for *`first_room`* (takers, `short`, `outside`; **Plan review round 3 F2**: `Taker.frees` holds the index of a
      `Pods` room exactly for a taker whose `worker_pods` row is `starting`; all places for pods held by running workers and the chosen task
      lacking only a pod: no picks are enough; with one of them `starting`, picking it is enough)
- [X] T010 Implement `keepers`, `waited_for`, `Lacks` and `first_room` in core `board/room.rs`, and `start_check` with `on_hold` and
      `kept_for_first` in core `board.rs`, `queue.rs`, until T009 is green
- [X] T011 Failing tests: `tests/orchestrator/store_migrations.rs` (0035 on filled SQLite and PostgreSQL databases: rows of before read as never held,
      no mark; `on_node` = 1 where `running_since` is set) and `tests/orchestrator/board.rs` (each `Slot` decodes; `on_hold_at` with
      `resumed_at` or with `holds_slot = 1` is refused; mark, order, who and `orders` survive a restart)
- [X] T012 Add `crates/micold-orchestrator/migrations/{sqlite,postgres}/0035_hold_and_first.sql` (the columns of data-model *Tables*:
      `on_hold_at`, `on_hold_by`, `on_hold_for`, `resumed_at`, `hold_note`, `first_order`, `first_by`, `first_at` NULL;
      `orders` NOT NULL DEFAULT 0; `worker_pods.on_node` NOT NULL DEFAULT 0) and `place()` in orch `board_store.rs`, `queue_store.rs`

## Phase 3: US1, hold and resume (P1)

**Goal**: a held task's worker stops, its room is free, and a resume goes on in the same conversation.

**Independent test**: quickstart A, the hold and resume part of E1.

- [X] T013 [US1] Write `crates/micold-orchestrator/tests/hold_and_first.rs` (new target with its `[[test]]` entry in `Cargo.toml` as `autotests = false`, beside `bounce_limit.rs`, with
      `structured::fake_stream_cli` and a turn that starts a child process) with the hold and resume part of E1 of quickstart A (hold A, the count frees, its processes
      are gone, resume: same conversation), red; T025 adds the run-first part
- [X] T014 [US1] Failing tests in `tests/orchestrator/{board,ws_board_contract}.rs` for the orders `hold` and `resume`: one transaction
      with board edit, `settle`, coordinator events (`<event>:<task>:<orders>`, none for its own call) and audit (`task.hold`,
      `task.resume`); two orders on one item at once; holding a held task and resuming one that is not held change nothing and store no event;
      scenarios for `hold_task` and `resume_task`, their refusals and the marks `hold` and `waits_since` in
      `packages/protocol/tests/vectors/board-scenarios.json`, which the fake backend runs too
- [X] T015 [US1] Implement `hold` and `resume` in orch `holds.rs` (new), with `beside_store.rs`, `announce.rs`; `hold_task`, `resume_task` and the
      `TaskRow` fields `hold` and `waits_since` in core `platform/client_api/{messages,classify}.rs` (viewer refused), orch `platform/ws.rs`,
      `packages/protocol/src/generated` and, with the same rules, `packages/protocol/src/mock`
- [X] T016 [US1] Failing tests in `tests/orchestrator/board.rs` with played daemons for host room (research R5): `Rooms` from the registry,
      reservations, units with sessions and the `Book` (`placement::Room.places`), made in the capacity watch just before `board_tick`; the
      pool `Pods`, `coordinator_waits` and `quiet` computed from rows under the board lock; a return that was never on hold keeps its slot
      and `machine_wait` and asks for host room in the common order
- [X] T017 [US1] Implement orch `host_room.rs` (new) and its call in the capacity watch (`messages.rs`) until T016 is green
- [X] T018 [US1] Failing tests in `tests/orchestrator/board_sessions.rs` for research R6: a held item's session is stopped without waiting
      for the turn and parked first; `failed` or `stopped` units; a daemon that does not answer (`stopping`); a session that takes the last room
      between look and tick puts the resumed item back to `AfterHold`; a worker marked failed for
      its silence whose session still runs; `started_again` skips held and waiting items; after a resume exactly one session runs
- [X] T019 [US1] Implement the branch for held items in orch `board_sessions.rs` (and `due`, `bring_back` going back to `AfterHold` when
      there is no room) until T018 is green
- [X] T020 [US1] Failing tests for the guard: a walk over every variant of `RequestBody` that fails on one listed neither as guarded nor
      as harmless (contracts, *Changed answers*), `waits_for_room`, a store that cannot be read refuses; `merge_gate.rs`: approve, request
      changes and `retry_merge` refused `on_hold`, reject as today, nothing merges; a resumed task that waits in REVIEW/SHIP takes every
      decision, keeps an approval and merges once it has the slot (FR-035); scenarios for `on_hold` and `waits_for_room` in
      `board-scenarios.json`
- [X] T021 [US1] Implement `guard(session or unit)` in orch `holds.rs`, called from `crates/micold-orchestrator/src/platform/ws.rs`, the
      tools that act on a unit (`coordinator_calls.rs`, `worker_calls.rs`) and `merge_gate.rs`; the same refusals in `packages/protocol/src/mock`

## Phase 4: US3, what happens to a held task is not lost (P1)

**Goal**: facts of a held task are shown, nothing acts on them, and the worker gets them once at the resume.

**Independent test**: quickstart A, E2 and E5.

- [X] T022 [US3] Add E2 and E5 to `tests/hold_and_first.rs`, and the assertion of one `resumed` after E1's resume, red
- [X] T023 [US3] Failing tests in `tests/orchestrator/{board,messages,pr_monitors}.rs`: `board::tell` leaves held items out;
      `pr_watch::apply_read_since` stores no coordinator event for a pull request whose only open item is held but saves the monitor's row;
      `deliver_pointers` types nothing to a held worker; answers and messages are kept and read once, the sender told `on_hold` /
      `waits_for_room`; worker tools refused `on_hold`; `resumed` once per hold (`resumed:<task>:<held_at>`) with `cause`, `held`, `cut_off`
      and what has to be done; a new session when the conversation cannot be resumed (US1.8); a newer green run replaces a failure; an end without a resume (FR-010) is told as today
- [X] T024 [US3] Implement them in orch `board.rs`, `pr_watch.rs`, `messages.rs`, `worker_calls.rs`, `board_sessions.rs` (the `resumed`
      words; `brief_due` keeps the way of the brief, with a new session when the conversation cannot be resumed) and core `briefing.rs`,
      `crates/micold-core/prompts/worker.md`

## Phase 5: US2, run one task first (P1)

**Goal**: the user's picks are held, the chosen task is marked, keeps its room and starts before all others.

**Independent test**: quickstart A, E3 and E4.

- [X] T025 [US2] Add the run-first part of E1, E3 and E4 to `tests/hold_and_first.rs`, red
- [X] T026 [US2] Failing tests in `tests/orchestrator/{board,queue,ws_board_contract}.rs`: `run_task_first` is one transaction (FR-020; a
      crash injected in it), holds exactly the ids given with `on_hold_for`, passes over ended ones, refuses `held_dependency` and
      `invalid_argument` (the task itself, over 200 ids), resumes a held task, makes a first task the one marked last and clears a failed
      start; `clear_task_first`; the events `task_first` and `task_first_removed` to the coordinator (none for its own call); the audit
      entry of a hold names the task it was given for; the orders work while the coordinator is stopped (FR-026); `still_on_hold` once per coordinator when the first task ends or loses its mark; audit `task.first`,
      `task.first_removed`; scenarios in `board-scenarios.json` for `run_task_first`, `clear_task_first` and `get_first_room`, their refusals,
      the mark `first` with what it lacks and each cause, among them `all_pods_taken` (**Plan review round 3 F2**: the shape on the wire
      only; `board.rs` `no_worker_that_runs_makes_room_for_a_pod` proves that all places for pods held by running workers are freed by no
      taker, `board.test.tsx` that the dialog stays "not enough" with all ticked)
- [X] T027 [US2] Implement `run_first`, `clear_first`, `task_first`, `task_first_removed` and `still_on_hold` in orch `holds.rs`, `board.rs`; `run_task_first`, `clear_task_first`,
      `get_first_room` (read) and `TaskRow.first` in core `platform/client_api/{messages,classify}.rs`, orch `platform/ws.rs`,
      `packages/protocol/src/generated` and, with the same rules, `packages/protocol/src/mock`
- [X] T028 [US2] Failing tests in `tests/orchestrator/queue.rs` and core `queue.rs`: `first_start_pick` takes the first task in TODO with
      the highest order that `start_check` admits, with auto-start on or off, only while its coordinator runs, without
      `max_waiting_in_plan`; a failed start is told once and retried only after start or mark; a first task keeps its room until started;
      `create_worktree` and `start_capacity` of a coordinator refused `kept_for_first`, `start_task` likewise and counted as "no room" by
      auto-start; no message names kept room
- [X] T029 [US2] Implement `first_start_tick` before `auto_start_tick` in orch `coordinator_calls.rs`, the keepers asked at the claim
      (`queue.rs`, `placement.rs`, `places.rs`) and the event `auto_started` / `auto_start_failed` with `first: true`; rename `Candidate.held` to `passed_over` (research R8)
- [X] T030 [US2] Failing tests in `tests/orchestrator/worker_pods.rs` and core `worker_pod.rs` for research R10. **Plan review round 3
      F3**: `on_node` is set when the cluster gives the pod its node (`AwaitLink` with no `waiting`, or `Running`, as `placed()` of
      `worker_pods_store.rs` reads it), whether the daemon links or not; it is set back to 0 when the instance is seen waiting for room and
      when the start ends `Failure::NoRoom` (`AwaitLink` with no `waiting` is also the state before the scheduler looked): after
      `AwaitLink`, waiting for a node, no room and the row deleted, `quiet_until` stays set; the silence ends when a pod with `on_node` goes: its row is
      deleted, or it is removed for a further attempt, which starts at `on_node` = 0 (a node freed by a pod that never linked: image pull,
      not online in time, held while starting); a pod without a node ends nothing; a first task whose pod found no space keeps no room, is
      in no count, and is tried again first
- [X] T031 [US2] Implement `on_node` and the end of the silence in core `worker_pod.rs` and orch `worker_pods.rs`,
      `worker_pods_store.rs`
- [X] T032 [US2] [US5] Failing tests in `tests/orchestrator/worker_pods.rs`, then implement: a held worker's pod stays and keeps its place
      and the same conversation goes on after the resume; a hold while the pod starts ends the start as `cancel_task` does, item in TODO,
      on hold, `HeldAtStart`, also in the clone (FR-031); on a shared machine the item is held in its phase, `link_start` types no brief and
      sets `brief_due`; a unit closed on hold with unsaved work follows #2915 FR-019
- [X] T033 [US2] Failing tests in `tests/orchestrator/{queue,board}.rs` and `crates/micold-core/tests/role_prompt_contract.rs` (contracts/agent-tools.md:
      four tools, their refusals, `needs_choice`, other coordinators' tasks in `room` as counts, `hold: []`, a worker refused, `list_queue`
      fields, briefing lines), then implement core `platform/mcp/{tools,errors}.rs`, `coordinator_permissions.rs`, `briefing.rs`,
      `crates/micold-core/prompts/coordinator.md`, `crates/micold-daemon/src/platform/mcp/tools.rs`, orch `queue.rs`,
      `coordinator_calls.rs` and `.claude/skills/coordinator/SKILL.md`

## Phase 6: US4, on the web board (P1)

**Goal**: the board shows what is held and what runs first, and offers the actions in English and Polish.

**Independent test**: `coordinator-hold.spec.ts`.

- [X] T034 [US4] Run the `ui-design` skill on contracts/client-api.md *User interface*; add the rules it finds to that section; make the
      annotated screenshot of the four states in both themes before client code (no mockup covers the board)
- [X] T035 [US4] Failing test in `tests/orchestrator/ws_board_contract.rs`: the clients are woken when what a first task lacks changes; check
      that every new request, refusal, mark and cause has its scenario (T014, T020, T026) and add what is missing
- [X] T036 [US4] Wake the clients (`messages_changed`) from orch `platform/ws.rs` and `host_room.rs` when what a first task lacks changed
- [X] T037 [US4] Failing vitest tests, then implement: marks, texts, "{count} on hold", the holders of a first task's full kinds with those that need a person marked (FR-018), actions and `mayDecide` in
      `client/{BoardItem,BoardColumn,BoardPane}.tsx`, `board.ts`, `useItemText.ts`; keys `board.hold.*`, `board.first.*` in
      `apps/client/src/i18n/{en,pl}.json` with ICU plurals; `board.columnEmpty` only when the column has no item
- [X] T038 [US4] Failing vitest tests, then implement `client/RunFirstDialog.tsx` (new, on `AppDialog`, `Choice role="checkbox"`, live
      region, loading, error and empty states, "Run first" from the board in 3 steps (SC-004), the count of picks against `short` and `frees`, the picked-out dependency)
- [X] T039 [US4] `apps/client/e2e/coordinator-hold.spec.ts` on three engines: keyboard at phone width, two windows within 5 s, viewer,
      Polish, long and right-to-left languages, axe, screenshots in both themes

## Phase 7: Documentation and checks

- [X] T040 [P] `docs/user-guide/coordinators.md` (on hold, resume, run first, what a first task waits for, a held worker's question, a held
      worker's pod keeps its place until its unit is closed) and `docs/user-guide/agent-tools.md` (four tools, refusals, messages)
- [X] T041 Seeded faults of plan.md *Test strategy*, each seen red and then removed (among them: a first task with an obstacle takes a
      place; a taker whose worker has run is said to free a place for a pod; `on_node`
      stays 1 after its instance was seen waiting for room; the silence does not end with a pod that had a node and never linked),
      and `settle` under 50 ms for 200 unfinished items per queue and 5 coordinators (test in core `board/room/tests.rs`)
- [X] T042 Run quickstart A and B and the `ui-review` skill; fix what they find

## Dependencies and order

T001 first. Phase 2 before all stories. Then US1 (T013 to T021), US3 (needs US1), US2 (needs US1; T032's resume part needs T015 to T024),
US4 (needs the orders of US1 and US2, whose requests,
scenarios and fake-backend rules come with them in Phases 3 and 5; T034 can start after Phase 2), then Phase 7. Each step is green by itself. Within a phase the
files overlap, so tasks run in order; only T040 is parallel.

## Implementation Strategy

One pull request ([research R14](research.md)). A unit that nears its context limit hands over through the ledger between tasks.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Hold, resume and run first 🎯 MVP

- **Tasks**: T001–T042
- **Deliverable**: on the web board and through its coordinator, a user puts a task on hold, resumes it, and runs one task before all
  others while holding the tasks they pick.
- **Satisfies**: US1 to US4 (US2 scenario 14 only for a start), US5 scenario 4; FR-001 to FR-027 (FR-004 not for a worker's pod), FR-031 to FR-035; SC-001 to SC-007, SC-009, SC-010 (SC-006 without pods
  that come back)
- **Verify**: quickstart A (`hold_and_first.rs` E1 to E5, the orchestrator, core and client tests) and quickstart B
- **Depends on**: PR #2961 (#2936) merged to `main`; implementation does not start before that
- **Tier**: full
- **Acceptance, checked by every code review of this milestone** (plan review round 3, the last allowed, so no plan review has seen these
  fixes):
  1. A first task in TODO with an obstacle or BLOCKED makes no ask and takes no place in the reckoning; a generated board where its
     dependency waits for that place shows the dependency getting it (T007, T008; data-model *Asks*, invariant 9).
  2. `Taker.frees` holds a `Pods` room only for a taker whose worker is still starting, never for one whose worker has run; core test and
     the scenario `all_pods_taken` (T009, T010, T026, T038; data-model
     *`first_room`*, contracts/client-api.md `first_room`).
  3. `on_node` is set when the cluster gives the node, linked or not, is 0 again once the instance is seen waiting for room or the start ends
     for no room, and the silence ends also when such a pod is removed for a further attempt (T030, T031; data-model *`worker_pods`*, research R10).

M1 is far above the split size (15 tasks, 800 lines), and it is not split: the one order of admission (T006 to T010) serves hold,
resume and run first, and the user asked for few, large pull requests ([plan.md](plan.md) *Complexity Tracking*).

## Phase 8: TDD remediation

From [tdd/verification.md](tdd/verification.md) (FAIL): the feature is not done until these are cleared. Each new test is
seen red with the named mutant in place, then green without it.

- [X] T043 Finding 1: in `tests/orchestrator/board_sessions.rs`, a hold given again before `resumed` was told keeps
      `cut_off` (orch `holds.rs:196`); `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator board_sessions`
- [X] T044 Finding 2: in `tests/orchestrator/board_sessions.rs` (the units of `board.rs` cannot be parked), a resumed task with `machine_wait` asks for room again and is no
      holder of its machine (orch `host_room.rs:348`); `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator board`
- [X] T045 Finding 3: in `tests/orchestrator/board.rs`, the place of a held task's pod that is still starting is being given
      back, so a first task keeps room (orch `host_room.rs:320`); same command as T044
