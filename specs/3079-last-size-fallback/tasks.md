---
description: "Tasks for 3079: a worker waiting for room can go on at its last size"
---

# Tasks: A worker waiting for room can go on at its last size

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/interfaces.md](contracts/interfaces.md), [quickstart.md](quickstart.md).

**Tests**: mandatory (Constitution I). Each test task is written first and seen to fail.

**Format**: `[ID] [P?] [Story] Description`. `[P]`: touches no file of another open task of the same phase.

Paths: `core/` = `crates/micold-core/src/`, `orch/` = `crates/micold-orchestrator/src/`,
`client/` = `apps/client/src/features/coordination/`, `orch-tests/` =
`crates/micold-orchestrator/tests/orchestrator/worker_pods/`.

## Phase 1: Setup

No task: no new crate, package or tool.

## Phase 2: Foundational (the pod of the last size)

**Purpose**: an instance can say that its next pod takes the last size, and the listener makes that pod.

- [X] T001 Write failing unit tests in `core/fleet/daemon_instance/reconcile.rs` and `spec.rs` for `keepLastSize` (plan design 1): the four sizes are those of `status.applied` and all else of the values in force; a limit is cut to the larger of the `workerLimits` maximum and the limit in force after `effective()`, then each request to its limit; a template size or a confirmed value above the limits is not cut; a limit lowered since holds; `settings_hash` and `PodValues.source_hash` differ with the flag; without `applied` the flag does nothing; a placed pod is not touched; `refusal()` refuses it for a coordinator
- [X] T002 [P] Write failing tests in `crates/micold-core/tests/daemon_instance_crd.rs` and `crates/micold-orchestrator/tests/listener_reconcile.rs`: the CRD has `spec.keepLastSize` (boolean, default false, refused for a coordinator, left out when false) and the listener makes the pod of the last size, and the pod of the values in force once the flag is dropped
- [X] T003 Implement `keepLastSize` in `core/fleet/daemon_instance/spec.rs`, `reconcile.rs` (`Made::of`, both hashes) and `worker_settings.rs`; `source_hash()` and `WorkerFile.settings_source` stay as they are; regenerate `deploy/helm/micold/crds/daemoninstances.yaml`
- [X] T004 Write failing tests in `crates/micold-orchestrator/tests/kube_adapters.rs` for `set_keep_last_size`: a merge patch; an answer without the field is a definite refusal; 4xx other than 408 and 429 is definite; time-out, broken connection, 408, 429 and 5xx are unclear
- [X] T005 Implement `set_keep_last_size` in `orch/fleet/provisioning/crd.rs` and in `orch/fleet/provisioning/fake_instances.rs` (with injectable refusal, dropped field, and time-out with the patch done or not done)

**Checkpoint**: a `DaemonInstance` with the flag gets a pod of its last size.

## Phase 3: User Story 1 - Let a waiting worker go on at its last size (Priority: P1) 🎯 MVP

**Goal**: a user's choice brings a waiting worker back in a pod of its last size.

**Independent Test**: over sockets with fake instances, bring a worker into the wait, send `continue_at_last_size`,
see it back with the last size and the project's value unchanged; on kind, `t10`.

- [X] T006 [US1] Write failing tests for the choice in `core/coordination/last_size.rs` (new, add `pub mod` in `core/coordination/mod.rs`) and, for the step, `crates/micold-core/tests/worker_resize.rs`: the stages of data-model.md (`Asked` to `Back`, `HadRoom`, `Over`, `NotStored`; at most one `Asked`; `flag_may_be_set`); `waiting`/`no_room_for` write the last size from `sizes.applied`, `None` when not readable; no choice and any clock goes on waiting (FR-003); with a choice asked never `WaitingForRoom`, unreachable after the relink bound, back once the session is up; the bound pod judged before the link (*had room*); linked without a resumed session stays asked; over when the value in force no longer asks for more (by what the refusing quota counted), and on give-back, discard, unit over; a failed or evicted pod does not end it; `Effect::KeepLastSize` while asked and the flag is not seen, `Effect::DropLastSize` after the end until seen gone, also for a kept worker; a second waiting worker is unchanged
- [X] T007 [US1] Implement `LastSize`, `Choice`, `Stage` in `core/coordination/last_size.rs`, the step changes in `core/coordination/worker_resize.rs` and `worker_pod.rs` (`WorkerRecord.last_size`, the two effects) to pass T006
- [X] T008 [US1] Write failing store tests in `orch-tests/last_size.rs` (new, `mod last_size;` in `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs`), on SQLite and PostgreSQL: the `last_size` JSON column round-trips and survives a reopen; absent is `None`
- [X] T009 [US1] Add `crates/micold-orchestrator/migrations/{sqlite,postgres}/0055_last_size.sql` (next free number) with nullable text `worker_pods.last_size` and read and write it in `orch/coordination/worker_pods_store.rs`
- [X] T010 [US1] Write failing tests for the client API in `core/platform/client_api/messages.rs` and `classify.rs`: `continue_at_last_size {unit}` is a write of owner and operator, refused to a viewer; no agent tool names it; refusals `not_waiting_for_room`, `has_room`, `last_size_unknown`, `cluster_unavailable`, `not_stored`; `WorkerPodView.last_size` (`stage`, `size`, `waits_for`, `not_stored`, `out_of_memory`, `can_choose`) per contracts/interfaces.md, unit tested for each stage; in `packages/protocol/tests/real/coordinators.test.ts` and `packages/protocol/tests/mock.test.ts`: the frame sent, `ok` and each refusal
- [X] T011 [US1] Implement the request, refusals and view in `core/platform/client_api/{messages,classify}.rs`, run `mise run api-types`, and add the call to `packages/protocol/src/api.ts`, `mock/` and `real/`
- [X] T012 [US1] Write case `t10` in `crates/micold-e2e/tests/workers/tuning.rs` per quickstart.md A steps 1-3: still waiting without a choice (the relink bound, 900 s there, is left to the step tests); after it, back within 240 s with the requests and limits of the pod before, the same claim and uncommitted file, the project's value unchanged, one `worker_back`, `keepLastSize` gone; kind runs in CI only, and its red is shown by the two faults of T017
- [X] T013 [US1] Write failing socket tests in `orch-tests/last_size.rs` for the use case: choice; chosen twice and by two users is one choice; viewer; a value in force that no longer asks for more is refused `not_waiting_for_room`; each refusal changes nothing; a discard at the same moment counts; a held worker and one brought back (#2968) get no choice; refused patch and dropped field take the row back and are told `not_stored`; an unclear answer is `ok` and ends with one worker back at its last size, with the patch done and not done; audit `worker.last_size_chosen` and `worker.last_size_not_stored`; project values and changes unchanged; no failed attempt counted; the orchestrator restarted after each step
- [X] T014 [US1] Implement the use case in `orch/coordination/last_size.rs` (new, in `mod.rs`; plan design 3: check row, read instance, one compare-and-set transaction with the audit entry, patch and check) and the translation in `orch/platform/ws.rs`
- [X] T015 [US1] Write failing tests in `orch-tests/last_size.rs` for the driver and who is told: the flag is set until seen and dropped until seen gone; a definite refusal seen by the driver gives `not_stored`; a refused drop for a kept worker is retried; one `worker_back` after *back* with the size, the user's choice and the waiting larger value; today's message after *had room*; `list_queue` and `get_worker_diagnostics` say `starting` with `last_size: true` and afterwards the size it runs with and the larger value that waits; the task's phase is back; a choice with no room for the last size is reported unreachable after the relink bound and still comes back
- [X] T016 [US1] Implement in `orch/coordination/worker_pods.rs` (effects, `look()` not resting while `flag_may_be_set`, `size_up` reads), `worker_resize.rs`, `worker_diagnostics.rs`, `worker_calls.rs`, `worker_state.rs` and `web.rs`
- [X] T017 [US1] Add the `full|workers|tuning::t10_…` row to `scripts/ci/ci-kind-checks.txt` with the tests of `orch-tests/last_size.rs` (T013, T015) and of `listener_reconcile.rs` (T002) as twins; seed both faults (the listener ignores `keepLastSize`; the orchestrator never sets the flag), see each twin fail on its own and record the first failure in the row; run `scripts/tests/e2e-inventory.test.sh`

**Checkpoint**: the choice works through the client API.

## Phase 4: User Story 2 - The larger size comes back into use (Priority: P1)

**Goal**: each later pod asks for the value in force, and the old kill does not restart the worker.

**Independent Test**: after the choice nothing restarts the worker; its next pod has the value in force, or waits again.

- [X] T018 [US2] Extend `t10` in `crates/micold-e2e/tests/workers/tuning.rs` with quickstart.md A step 4: make room, delete the pod, the next one has the value in force
- [X] T019 [US2] Write failing tests in `core/coordination/last_size.rs` and `crates/micold-core/tests/worker_resize.rs` for `spares` (FR-013): a kill at or before the choice's time with a limit at most the limit at the choice is spared, also after the value was lowered; a limit above it or a later kill counts; a `NotStored` choice spares nothing; over a restart after the worker is back; the next pod with room has the value in force, without room waits again and offers a new choice
- [X] T020 [US2] Implement `spares` in `core/coordination/last_size.rs` and use it in `wants_restart` in `core/coordination/worker_resize.rs`
- [X] T021 [US2] Write failing tests in `orch-tests/last_size.rs`: the count of workers that a proposal starts again, at and above the limit of the choice; after *back* the flag is gone and a new pod has the value in force; the orchestrator restarted after the worker is back
- [X] T022 [US2] Use `spares` in `affected` in `orch/coordination/worker_proposals.rs` with the proposed limit
- [X] T023 [P] [US2] Describe what a coordinator is told in `docs/user-guide/agent-tools.md` and `crates/micold-core/prompts/coordinator.md` (`worker_back`, the diagnostics)
- [X] T024 [P] [US2] Add the line at FR-030 of `specs/2996-coordinator-worker-tuning/spec.md` naming specs/3079-last-size-fallback/spec.md, *What changes from earlier specs*

**Checkpoint**: the behaviour of US1 and US2 is complete in the orchestrator.

## Phase 5: User Story 1 in the app

**Goal**: the user sees the wait with both sizes and chooses in the app.

**Independent Test**: Playwright on the mock: a waiting worker shows both sizes; the button moves it to *starting*.

- [X] T025 [US1] Make the mockup of the waiting worker, wide and narrow, with the `ui-design` skill's rules (plan design 6), outside the repository; cite it in the pull request
- [X] T026 [US1] Write failing jest tests in `apps/client/tests/features/coordination/workerPod.test.tsx`: both sizes; the out-of-memory line; button "Go on with <size>" with an accessibility label that starts with it and names the project; viewer sees no button; no button without a known last size, with one muted line why; sending is loading and disabled; refused, failed and `not_stored` show the error banner and keep the button; "Starts with its last size"; *had room* announced politely
- [X] T027 [US1] Write failing cases in `apps/client/e2e/coordinator-workers.spec.ts`: the choice by keyboard and at phone width, in at most two actions from the list of workers (SC-001), and a second window that shows it without a reload, on three engines
- [X] T028 [US1] Implement in `client/WorkerPod.tsx` and `client/worker.ts`, with every text in `apps/client/src/i18n/en.json` and `pl.json` (dotted keys), and the mock states in `packages/protocol/src/mock/`
- [X] T029 [US1] Write a failing test in `orch-tests/last_size.rs`: the `next` text of `worker_waiting_for_room` says that a user can choose in the app
- [X] T030 [US1] Say it in `orch/coordination/worker_calls.rs`, and that only a user chooses, in the app, in `docs/user-guide/agent-tools.md` and `crates/micold-core/prompts/coordinator.md`
- [X] T031 [US1] Describe the wait, the choice, when the larger size applies again and that nothing falls back by itself in `docs/user-guide/coordinators.md`

**Checkpoint**: US1 and US2 are usable in the app.

## Phase 6: User Story 3 - See at the confirmation whether there is room (Priority: P2)

**Goal**: an open proposal for a larger size says "no room" or "not known" (and "room" once a source exists).

**Independent Test**: with fake instances, a proposal with an unschedulable pod that proves it says *no room*, else *not known*.

- [X] T032 [US3] Write failing table tests in `core/fleet/daemon_instance/room.rs` (existing) and `core/coordination/cluster_room.rs` (new) per research.md R5: `Lack` from `status.reason` and `status.message` (only the text before `preemption:`; one node, closed nodes, two resources, mixed, words not understood); `asked >= r + b` with `b` the largest request given back; a worker with no known old size, a quota's refusal and no waiting pod are *not known*; *room* is never returned; not larger in any of the four sizes is `not_a_larger_size`
- [X] T033 [US3] Implement the reading in `core/fleet/daemon_instance/room.rs` and `core/coordination/cluster_room.rs` (add `pub mod cluster_room` in `core/coordination/mod.rs`) to pass T032
- [X] T034 [US3] Write failing tests in `core/platform/client_api/classify.rs` and `orch-tests/last_size.rs` for `get_proposal_room {proposal}`: viewers too; `not_open`, `not_a_larger_size`; a list that fails or takes over 5 s is `unknown`; answered and confirmable while it is late; `at` is set; nothing stored; in `packages/protocol/tests/real/coordinators.test.ts` and `packages/protocol/tests/mock.test.ts`: the frame sent, each answer and refusal
- [X] T035 [US3] Implement the request in `core/platform/client_api/{messages,classify}.rs`, `orch/coordination/proposal_room.rs` (new; `affected` in `worker_proposals.rs` also returns the units; one `instances.list()`), `orch/platform/ws.rs`; run `mise run api-types`; add the call to `packages/protocol/src/api.ts`, `mock/`, `real/`
- [X] T036 [US3] Write failing jest tests in `apps/client/tests/features/coordination/proposalBody.test.tsx`: *room* and *not known* a muted mark; *no room* a warning banner that says it can still be confirmed, a worker would wait and can go on at its last size, and that it holds for now; loading; failed with retry; Confirm and Decline never disabled; asked on open and every 60 s; no line for a smaller size or another proposal
- [X] T037 [US3] Write failing cases for the *no room* and *not known* proposals in `apps/client/e2e/coordinator-workers.spec.ts`
- [X] T038 [US3] Implement `client/ProposalRoom.tsx` (new) and place it in `client/ProposalBody.tsx` by the "affects" line, with texts in `apps/client/src/i18n/en.json` and `pl.json`, after a wide and narrow mockup
- [X] T039 [US3] Describe the three answers in `docs/user-guide/coordinators.md`, and that with today's rights "there is room" does not appear

**Checkpoint**: all stories work.

## Phase 7: Polish

No code task. The quickstart's visual pass (B) is done by the `ui-review` of M2 and M3; the close unit records
quickstart results.

## Dependencies & Execution Order

- Phase 2 first. US1 (core, orchestrator) needs it. US2 needs US1. Phase 5 needs Phases 3 and 4. US3 needs `affected` as
  left by T022 and names the choice in its banner, so it follows Phase 5.
- Within a phase, the test task comes before the task it covers.
- Parallel: T001 and T002; T023 and T024. Builds and tests run one at a time.

## Implementation Strategy

MVP is M1 then M2: the way out of the wait. M3 adds the warning before it.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Go on at the last size, in the orchestrator 🎯 MVP

- **Tasks**: T001–T024
- **Deliverable**: a waiting worker sent `continue_at_last_size` through the client API comes back in a pod of its last size, the project's value unchanged, and its coordinator is told.
- **Satisfies**: US1 acceptance scenarios 2–7; US2 acceptance scenarios 1–4; FR-001 (API), FR-003–FR-015, FR-017, FR-024 (what the coordinator is told), FR-025
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator last_size`; quickstart A (`t10`) in CI
- **Depends on**: —
- **Tier**: full

### M2 — The choice in the app

- **Tasks**: T025–T031
- **Deliverable**: the app shows a waiting worker with both sizes and lets an owner or operator go on at the last one.
- **Satisfies**: US1 acceptance scenarios 1, 2, 7; FR-002, FR-004, FR-016, FR-023, FR-024 (wait and choice)
- **Verify**: jest `workerPod.test.tsx`; Playwright `coordinator-workers.spec.ts`; `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator last_size`; quickstart B
- **Depends on**: M1
- **Tier**: full

### M3 — Room at the confirmation

- **Tasks**: T032–T039
- **Deliverable**: an open proposal for a larger size says that there is no room for it now, or that this is not known.
- **Satisfies**: US3 acceptance scenarios 1–5 (1 in the client on the mock only, FR-021); FR-018–FR-022, FR-023, FR-024
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-core cluster_room`; jest `proposalBody.test.tsx`; `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator last_size`; Playwright `coordinator-workers.spec.ts`
- **Depends on**: M2
- **Tier**: full
