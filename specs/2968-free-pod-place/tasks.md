# Tasks: Free the pod place of a held or finished worker (#2968)

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/client-api.md](contracts/client-api.md), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). Every test task is written and seen to fail before the code tasks of its group. `[P]`: other files,
no open dependency. Paths without a prefix: `core/` = `crates/micold-core/`, `orch/` = `crates/micold-orchestrator/`,
`e2e/` = `orch/tests/orchestrator/worker_pods/`, `client/` = `apps/client/`.

Run one test with `scripts/dev/build-lock.sh cargo test -p <crate> <name>`.

## Phase 1: Setup

- [x] T001 [P] Extend the stand in `orch/tests/orchestrator/worker_pods.rs` so a test can set `maxInstances`, report `podLeft` for an instance (true while its fake pod terminates), move the clock past the 20 s read, 60 s retry, relink and 10 minute bounds, and count pods against the limit on every step (SC-003)

## Phase 2: Foundational (M1; blocks US1, US3, US2)

### Tests

- [x] T002 [P] Failing tests in `orch/tests/orchestrator/store_migrations.rs` and `worker_pod_store.rs`: the next free migration (`0042` or later) on both stores adds `pod` TEXT NOT NULL DEFAULT `present` (`present`, `suspending`, `away`, `resuming`), `away_since`, `active_at`, `wanted_since` BIGINT NULL, `by_hand` INTEGER NOT NULL DEFAULT 0, `received` TEXT NULL (JSON array of labels); existing rows read `present`; a `pod` write is compare-and-set on the old row
- [x] T003 [P] Failing unit tests for `core/src/coordination/worker_place.rs` (new, module only): the transitions table of data-model.md for `Kept` rows; no linked/unlinked rule runs while `pod != present`; an absent instance is still lost; `attempts` reset when due and on a user's start; `by_hand` and `wanted_since` cleared and kept as data-model.md says; `active_at` set on `present`; a resize is cleared when the row becomes due (plan *Design* 8)
- [x] T004 [P] Failing unit tests in `core/src/coordination/places.rs`: an `away` row is no claim; `Asks::Worker { first: false }` leaves every `wanted_since` place free, `{ first: true }` none; `Asks::ComeBack(unit)` leaves free only `by_hand` rows that wait longer (not an older row with `by_hand = 0`); a waiting coordinator goes first; pods never pass the limit
- [x] T005 [P] Failing tests in `orch/tests/listener_reconcile.rs` and `core/src/fleet/daemon_instance/reconcile.rs`: status `podLeft` is true with a terminating pod of a suspended worker (still counted), false once gone or ended; a `Suspended` worker with `podLeft: false` does not count against `maxInstances`; a scale from 0 at the limit is `Pending`/`TemplateFull`; coordinators and owners unchanged; absent `podLeft` is never counted free
- [x] T006 [P] Failing tests in `orch/tests/crd_provisioner.rs`: at each of the three give-ups (room bound, enrol bound, cancel) an enrolled, a revoked and an unreadable worker are suspended and a never enrolled one deleted; `core/src/fleet/provisioning/state.rs` test: `Failed -> Stopping` is legal

### Code

- [x] T007 Add the migration under `orch/migrations/{postgres,sqlite}/`, the `PodAt` enum and record fields in `core/src/coordination/worker_pod.rs`, and read/write with compare-and-set in `orch/src/coordination/worker_pods_store.rs`
- [x] T008 Write `core/src/coordination/worker_place.rs` (due for `Kept`, `suspending`, `away`, `resuming`, attempts, last order) with `Effect::GiveBack`/`BringBack`; `step` in `worker_pod.rs` hands a row with `pod != present` to it
- [x] T009 Places: one function in `core/src/coordination/places.rs` for what is held for waiting come-backs, `Asks::Worker { first }` and `Asks::ComeBack`; `PoolRoom.reserved` (the `by_hand` count, subtracted by every ask but a first task's) in `core/src/coordination/board/room.rs`; `pods_pool` in `orch/src/coordination/host_room.rs` leaves `away` rows out, also `Kept` ones
- [x] T010 [P] `podLeft` and the worker's `Suspended` rules in `core/src/fleet/daemon_instance/{reconcile,spec,crd}.rs`, `deploy/helm/micold/crds/daemoninstances.yaml` and `orch/src/fleet/listener/executor.rs` (observe it, count by role and pod)
- [x] T011 [P] The minter's `enrolled` (#3074) in `orch/src/fleet/provisioning/link_outcome.rs`; give-up suspends an enrolled worker in `orch/src/fleet/provisioning/crd.rs`; `Failed -> Stopping` in `state.rs`

## Phase 3: US1, a finished worker takes no place (P1, M1)

**Goal**: a done worker with unsaved work keeps its files and no place. **Independent test**: spec US1.

### Tests (`e2e/done.rs`, one place unless said)

- [x] T012 [US1] `kept_worker_gives_its_place_and_lists_its_work` (US1.1, SC-001: within 2 minutes with the daemon linked, 15 away; freed room ends the no-space silence and waiting tasks are told or started, and the "run first" picks count the place the same, FR-005; also restart of the orchestrator midway, and a terminating pod keeps the place)
- [x] T013 [US1] `clean_done_worker_is_removed_with_its_volume` (US1.2, also after its coordinator removed: SC-004)
- [x] T014 [US1] `unreadable_work_is_retried_then_put_away_as_unknown` (US1.3, FR-002, offline daemon too)
- [x] T015 [US1] `repository_added_later_is_not_unsaved_work` (US1.4, FR-003: also a project that left the registry, a received repository that is gone = unknown, and an unknowable session ended 10 minutes after the unit)
- [x] T016 [US1] `workers_kept_before_the_upgrade_give_their_pods_back` (US1.5, FR-006, R6: rows with `received` NULL get the project's repositories at boot)
- [x] T017 [P] [US1] Failing unit tests for `checking` in `core/src/coordination/worker_pod.rs`: `sessions == None` after `last_turn`; 60 s from `checked_at`; `received` only, empty or NULL list = unknown

### Code

- [x] T018 [US1] Driver: `orch/src/coordination/worker_place.rs` (new) observes the instance, asks `GiveBack` = `supervisor.stop` until `away` (then `away_since`, clear `room_backoff` when `on_node`) and `BringBack` = `supervisor.start`; wired in `orch/src/coordination/worker_pods.rs`; restart and orphan cases covered by the tests of T012
- [x] T019 [US1] `received` written when the clone step is `Listed` and filled for old rows at boot; `unsaved_work` asks `received` plus what the daemon holds (`orch/src/coordination/worker_pods.rs`, `orch/src/fleet/directory.rs`)
- [x] T020 [US1] `checking` changes (plan *Design* 5) in `core/src/coordination/worker_pod.rs` and the driver; a `Kept` row is due at once, read bounded to 20 s; freed room per FR-005

## Phase 4: US3, saving or discarding what a finished worker left (P2, M1)

**Goal**: **Start session** and **Discard** work without a pod. **Independent test**: spec US3.

### Tests (`e2e/done.rs`)

- [x] T021 [US3] `start_session_brings_the_pod_back_on_the_files` (US3.1, FR-008: after certificate expiry, same conversation, SC-002; also for a task that was on hold when it ended; `start_worker_session` refused for an open task on hold)
- [x] T022 [US3] `start_session_without_a_place_waits_for_room` (US3.2: row says it waits, no click needed, reserved against a later `create_worktree`, a first task still goes first, two users = one come-back)
- [x] T023 [US3] `saved_work_removes_pod_and_volume` (US3.3) and `a_unit_that_ends_without_a_pod_removes_a_clean_volume` (FR-011)
- [x] T024 [US3] `left_unsaved_is_put_away_again_after_ten_idle_minutes` (US3.4, FR-010: coordinator not told again)
- [x] T025 [US3] `discard_needs_no_pod` (US3.5: also while waiting for room; discard wins over a start; `delete_worktree` and coordinator removal take the loss from the row, with the confirmations and audit entries of #2915 FR-019/FR-020)
- [x] T026 [US3] `failed_come_back_keeps_the_files` (FR-009: three failed attempts, no room is none, orchestrator restart, lost volume = lost; a revoked daemon fails with that cause and Discard still works; a come-back uses the size in force, #2996)

### Code

- [x] T027 [US3] **Start session** of a finished worker sets `wanted_since`, `by_hand`, `attempts = 0` in `orch/src/coordination/worker_loss.rs`; the driver admits `Asks::ComeBack` under the board lock after first tasks, starts the session once linked (`start_worker_session` code) in `orch/src/coordination/worker_place.rs`
- [x] T028 [US3] Close, merge, discard, `delete_worktree` and coordinator removal without a pod (plan *Design* 6) in `orch/src/coordination/{worker_loss,worker_calls,worker_pods}.rs`

### Showing it (M1)

- [x] T029 [P] [US3] Failing client tests in `client/tests/features/coordination/workerPod.test.tsx`: the states of contracts/client-api.md (kept without pod, `WaitingForRoom`, `Starting`, cause, unsaved unknown, since and last active), `en` and `pl`, Discard first and Start session last, no text says it holds a place; geometry gates at 390 px, right to left, and the three browser engines
- [x] T030 [P] [US3] Failing tests in `orch/tests/orchestrator/coordinator_calls.rs`: `list_children` gives `pod: "kept files, no place"`, `unsaved`, `waits`/`cause`, names no pod or daemon; client API schema test for `WithoutPod`
- [x] T031 [US3] `WorkerPodView.without_pod` in `core/src/platform/client_api/messages.rs`, views in `orch/src/coordination/{worker_calls,host_room}.rs` and the agent tool text in `core/src/platform/mcp/tools.rs`; regenerate API types
- [x] T032 [US3] Mockup of the row states (wide and 390 px), then `client/src/features/coordination/{WorkerPod.tsx,worker.ts}` and i18n `en`/`pl` with the rule anchors of plan *Design* 9; `RelativeTime` muted tone in `client/src/ui/`; `kept`, `discardBody`, `removeBody` texts fixed
- [x] T033 [US3] Docs: `docs/user-guide/coordinators.md` (finished workers: what takes a place, Workers, Start session, Discard), `core/prompts/coordinator.md` (a worker without a pod is not lost), `docs/user-guide/daemon-templates.md` (apply the CRDs first)
- [x] T034 [US1] Kind test in `scripts/e2e/e2e-kind-workers.sh` with `maxInstances` 1: the pod goes, the claim stays, the freed place runs another worker, the come-back finds the file (FR-014)

## Phase 5: US2, a held or waiting worker takes no place (P1, M2)

**Goal**: held, paused and waiting workers give their pod back and return with slot and place together. **Independent test**: spec US2.

### Tests: core

- [x] T035 [P] [US2] Failing unit tests in `core/src/coordination/worker_place.rs`, one per line of the *State table* of data-model.md on the driver side: held due, parked due only while not wanted (readmitted and still parked is not given back), failed/stopped unit kept, unanswered question kept, `by_hand` 10 idle minutes, third failure clears the wish, no room keeps it
- [x] T036 [P] [US2] Failing unit tests in `core/src/coordination/board/{returns,holds,tests}.rs`, each with 0 and 1 free places, one per board line of the *State table*: `gone`, `Step::Pod` on failed checks, changes asked, conflict, paused and a holding slot; slot given up (not for a starting row or unknown need); `wanted_since` only when the place is all that lacks; `waits_for_room` shown; a hold's `gives_back` of a running worker's place; a `WorkerFailed` item with `attempts = 3` and no pod drops its slot and asks nothing; one older board return and one **Start session** with 1 free place: the first goes, not neither; failed checks with a Dependency block set (admitted: pod written `resuming`; none free: it waits); an item on hold with `attempts = 3` stays on hold and a second settle changes nothing

### Tests: end to end (`e2e/hold.rs`, `e2e/merged.rs`)

- [x] T037 [US2] `held_worker_gives_its_place_and_resumes_on_its_files` (#2956 US5.1, 5.2; own US2.1 past certificate expiry); rewrites `a_held_workers_pod_stays_and_the_same_session_goes_on_in_it` (`hold.rs`), which asserts the old behaviour (spec *What changes from earlier specifications*)
- [x] T038 [US2] `resume_without_a_place_waits_and_spends_no_attempt` (#2956 US5.3, 5.7: a waiting coordinator goes first)
- [x] T039 [US2] `hold_of_a_starting_worker_leaves_nothing` (#2956 US5.4 stays green; a starting worker with 0 free places keeps its slot)
- [x] T040 [US2] `closed_on_hold_keeps_and_reports_the_work` (#2956 US5.5, 5.6)
- [x] T041 [US2] `unreachable_held_worker_is_put_away_after_the_bound` (US2.2: unsaved unknown, unreachable mark cleared and told once)
- [x] T042 [US2] `paused_task_gives_its_place_and_returns_with_its_conversation` (US2.3)
- [x] T043 [US2] `waiting_for_checks_frees_the_place` and `failed_checks_bring_it_back_before_a_new_start` (US2.4, US2.5, FR-016); rewrites `a_merge_on_github_gives_the_pod_back_and_waiting_for_checks_does_not` (`done.rs`), which asserts that waiting for checks keeps the pod (spec *What changes from earlier specifications*)
- [x] T044 [US2] `green_checks_take_a_review_slot_without_a_pod` then `changes_or_conflict_bring_it_back` (US2.6)
- [x] T045 [US2] `unanswered_question_keeps_the_pod` (US2.7)
- [x] T046 [US2] `third_failed_come_back_holds_neither_slot_nor_place` (FR-009: BLOCKED, coordinator told once, **Start session** brings it back with three new attempts) and `start_session_on_a_paused_task_runs_then_goes_idle` (FR-010); the hand-started session is still live after several idle looks of the board
- [x] T047 [US2] `held_and_parked_workers_of_before_give_their_pods_back` (FR-006) and `two_orders_in_quick_succession_never_give_two_pods` (spec *Concurrency*: hold/resume, checks while suspending, orchestrator restart)

### Code

- [x] T048 [US2] Due rules for held and parked in `core/src/coordination/worker_place.rs`; facts `wants_session` and parked passed in by `orch/src/coordination/worker_place.rs`; `Change::PutAway` clears an unreachable mark and tells the coordinator once (contracts *Agent tools*)
- [x] T049 [US2] `Rooms.gone`, the need of a row without a pod and of a `Starting` row, `Step::Pod`, the slot given up, `gives_back` counting every holder, in `core/src/coordination/board/room.rs` and `orch/src/coordination/host_room.rs` (`pods_pool`: a held row not `away` is `leaving`)
- [x] T050 [US2] `admit` carries out `Step::Pod`, `wait_cause` answers `Machine`, `take_slots` drops the slot after a failed come-back, in `core/src/coordination/board.rs`
- [x] T051 [US2] The tick's pod writes (`resuming`, `wanted_since`) in its own transaction, rollback on a changed row, in `orch/src/coordination/board_store.rs`
- [x] T052 [US2] What the tick writes for held and parked workers (third failure: unit `Failed` and parked; `leave()` stops no session of a `by_hand = 1` row) in `orch/src/coordination/{board_sessions,holds,worker_place}.rs`
- [x] T053 [US2] **Start session** of a parked or BLOCKED worker (plan *Design* 3) in `orch/src/coordination/worker_loss.rs`
- [x] T054 [US2] Rows of held and parked workers: views in `orch/src/coordination/{worker_calls,host_room}.rs`, `client/src/features/coordination/WorkerPod.tsx` and i18n `en`/`pl` with a failing test first in `client/tests/features/coordination/workerPod.test.tsx` (row stays in the user's group, board shows waiting for room, paused and in-checks keep their text; the same from `list_children` and the board tools, test in `orch/tests/orchestrator/coordinator_calls.rs`)
- [x] T055 [US2] Docs: `docs/user-guide/coordinators.md` (held, paused, waiting workers) and `core/prompts/coordinator.md`

## Phase 6: Polish

- [x] T056 Run quickstart §B and fill its result into the M2 PR body (`specs/2968-free-pod-place/quickstart.md`). Done as a visual pass on the mock (Chromium, wide and 390 px, `en` and `pl`); by hand on a cluster: not done, none was at hand

## Dependencies and order

Phase 1 → 2 → 3 → 4 → 5 → 6. US3 needs US1's `away` state. US2 needs all of M1. Inside a phase tests come first. `[P]` tasks in one
group (T002 to T006, T010 with T011) can run in parallel; tasks that share `worker_pods.rs`, `worker_place.rs`, `room.rs` or
`e2e/done.rs` cannot. Merge `origin/main` before each milestone (#2996 shares the worker pod files).

## Implementation Strategy

MVP is M1: it ends the worst case (finished workers blocking the board) and leaves held and parked workers as today. M2 completes the
issue. Every acceptance scenario has an end-to-end test by name; SC-005 is the unchanged suites for orchestrators without pods.

**Size.** Both milestones are above the usual 15 tasks. M1 is not split: US1 without US3 would leave kept files with no way to save or
discard them, and the cluster and store groups alone show nothing (milestones rules 1 and 2). M2 is one story, and its acceptance
scenarios share `room.rs` and the tick. A unit that fills up hands over through the ledger.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Finished workers give their pod back and come back on their files 🎯 MVP

- **Tasks**: T001–T034
- **Deliverable**: with workers in pods, a done worker with unsaved work takes no place, and **Start session** or **Discard** works on its files.
- **Satisfies**: US1 and US3, all scenarios; FR-001 to FR-003, FR-005 to FR-015 as far as they concern finished workers
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator worker_pods::`, `cargo test -p micold-core coordination`; suite `workers` of `scripts/e2e/e2e-kind.sh`
- **Depends on**: —
- **Tier**: full

### M2 — Held, paused and waiting workers likewise

- **Tasks**: T035–T056
- **Deliverable**: a held, paused or in-checks worker takes no place and returns with slot and place together.
- **Satisfies**: US2 all scenarios and #2956 US5.1 to 5.7; FR-004, FR-007, FR-014, FR-016, and FR-005, 006, 008, 009, 010, 012, 013, 015 for held and parked workers
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator worker_pods::` and `cargo test -p micold-core board`
- **Depends on**: M1
- **Tier**: full
