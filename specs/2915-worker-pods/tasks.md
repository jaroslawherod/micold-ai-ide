# Tasks: Each worker runs in its own pod

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). A test task comes before the tasks it covers, and its tests are seen red first. A
kind row is seen red with the seeded fault that plan *Test strategy* names.

**Paths**: `core/` is `crates/micold-core/src/`, `daemon/` is `crates/micold-daemon/src/`, `orch/` is
`crates/micold-daemon/src/orchestrator/`. A new test file is wired into its crate's test `main.rs`.

**Order**: by task number, except where *Dependencies* says otherwise. Each task is at most a day and is one commit.

## Phase 1: Setup

- [X] T001 Migration `worker_pods` with the columns of [data-model.md](data-model.md) (`worker_pods`, `queue_tasks.last_start`,
  `start_cause`, `told_at`, table `room_backoff`), M2's included, under the next free number (0030 is PR #2880's), in
  `crates/micold-daemon/migrations/{postgres,sqlite}/`; extend `crates/micold-daemon/tests/orchestrator/store_migrations.rs`
  first
- [X] T002 The played listener: `PlayedListener` over `FakeInstances`, a real daemon with a fresh home per instance, which can
  refuse, hold back, kill and empty a home (research R14), in `crates/micold-daemon/tests/orchestrator/worker_pods.rs`

## Phase 2: Foundational (blocks every story)

- [X] T003 Failing tests for every transition of `step(record, seen, bounds)` of a start and a release (not unreachable or
  lost), attempts 0 to 3, one instance id stored before the instance is made, in `crates/micold-core/tests/worker_pod.rs` (new)
- [X] T004 `worker_pod.rs`: the pure state machine with the states of data-model *States* and the cause keys of
  [contracts/agent-tools.md](contracts/agent-tools.md), in `core/orchestrator/worker_pod.rs`
- [X] T005 Failing tests for `places` under generated sequences (never above the limit, coordinators first, the hold), then
  `places.rs` as data-model *Places* has it, in `core/orchestrator/places.rs` and `crates/micold-core/tests/places.rs` (new)
- [X] T006 Failing tests on status objects recorded from the kind stack's Kubernetes version, then the exact room reasons of
  research R4 (1 to 4) and `RoomPolicy` (`Bounded`, `Forever`, `WithinEnrol`; the enrol clock held while a room reason
  stands), in `core/daemon_instance/{reconcile.rs,spec.rs}`, `daemon/listener/executor.rs` and `orch/provisioning/mod.rs`
  (`crates/micold-daemon/tests/listener_reconcile.rs`, `crd_provisioner.rs`)
- [X] T007 Failing tests, then role `worker` runs: `settings_for(template, Role::Worker)`, finalizer, claim, secrets,
  Deployment, release; an old `Pending/Unsupported` worker is made like any other, in
  `core/daemon_instance/reconcile.rs` and `crates/micold-daemon/tests/listener_reconcile.rs`
- [X] T008 Default places 10 (local 4): `DEFAULT_MAX_INSTANCES`, `deploy/helm/micold/values.yaml`,
  `deploy/environments/local/micold.yaml`, the generated default in `deploy/helm/micold/crds/daemontemplates.yaml`,
  `deploy/helm/micold/README.md`; the tests that
  expect 4 change first (`crates/micold-core/tests/daemon_instance_crd.rs`, chart tests)
- [X] T009 A worker entry of `deploy/environments/e2e/listener.yaml` with values of its own, and A5 of `scripts/e2e/e2e-kind-listener.sh` rewritten: a
  worker instance gets exactly one pod with the worker entry's limits, and nothing is left after its deletion, which the
  step waits for; `scripts/ci/ci-kind-checks.txt` row A5
- [X] T010 Failing store tests on PostgreSQL and SQLite (insert at the limit from two tasks; `put_if`; insert refused for a
  project gone from the registry and for a coordinator `removing` or `removed`, read in the insert's transaction;
  `delete_project` `StillPlaced`), then the store `orch/db/worker_pods.rs` and `orch/db/projects.rs`
  (`crates/micold-daemon/tests/orchestrator/store_suite.rs`)
- [X] T011 Failing tests (a step that wrote commits although no item changed; a lost `put_if` rolls back row, unit, item,
  message and audit entry), then the step inside `SqlQueueStore::change` that forces the commit when it wrote, and the forms
  that take a transaction: message and audit inserts, unit insert with a chosen id, `link_unit`, `mark_removing`, in
  `orch/db/{board,messages,audit,units,queue,coordinator_runtime}.rs`
- [X] T012 Move what both drivers need (insert, start, remove, read a provisioned row, is its daemon linked) from
  `orch/coordinator_hooks.rs` into `orch/pod_ports.rs`; existing tests unchanged; `orch/provisioning/crd.rs` takes role and
  parent `coordinator-<coordinator id>` from the row (research R3), with a failing test in
  `crates/micold-daemon/tests/crd_provisioner.rs`
- [X] T013 Board: failing tests, then `MoveCause::NoRoom` and `StartCancelled` (no bounce), PLAN or IMPLEMENT back to TODO at
  the old position or to cancelled while the worker starts, a starting item holds its slot, in
  `core/orchestrator/board.rs` and `queue.rs`; then, failing test first, a started item with no unit whose coordinator is
  removed ends `Cancelled`, not `failed` (`Facts::no_unit`, set in `orch/db/board.rs` `facts_in`)

## Phase 3: User Story 1 - a worker gets a pod of its own (P1) MVP

**Goal**: a start is answered at once, and the worker runs in a new pod. **Independent Test**: quickstart W1.

- [X] T014 [US1] Kind script `scripts/e2e/e2e-kind-workers.sh` with row W1 (seeded fault: the worker on the coordinator's
  daemon), the `crates/micold-e2e/` support it needs, shard `workers` in `scripts/ci/ci-kube-shards.json`, rows in
  `scripts/ci/ci-kind-checks.txt` and `scripts/ci/ci-e2e-map.txt`; W1 samples that each worker pod holds one worker and no
  coordinator's pod holds one (SC-002), and replaces the kind assertion that a worker adds no pod
- [X] T015 [US1] Failing end-to-end tests in `crates/micold-daemon/tests/orchestrator/worker_pods.rs`: US1.1 to US1.3 (what the page shows
  is T042's) and US1.5 to US1.7, the call answered within 10 s while the pod is held back, `starting` for tools that need the session, the two
  refusals `no_repository_url` and a template that is missing, invalid, without a worker entry or with retention `keep`,
  two starts of one task, a worker of a coordinator that has no pod of its own, no access to the coordinator's state area
  (FR-005), and a coordinator removed between claim and insert (no row, item `cancelled` whether the removal ends before or
  after the undone claim; refused `removed` while it is `removing`, and also once it is `removed` for a call already past
  the role check)
- [X] T016 [US1] `worker_pods::enabled()` and `worker_calls::accept` for `start_task` and `create_worktree` (plan Design 1, 2:
  access check with 5 s for GitHub, template, claim, insert under the place lock, undo the claim and cancel the item of a
  removed coordinator, `told_at` and `last_start` cleared), with one branch each in `orch/coordinator_calls.rs` and
  `orch/queue.rs`, in `orch/worker_calls.rs`; `enabled()` is false under `MICOLD_E2E_SHARED_COORDINATORS` (plan Design 1,
  with a failing unit test), so the `tokens` release's suites stay; `starting` in the tool answers (contracts/agent-tools.md *Tools*); the descriptions agents read of `start_task` and
  `create_worktree`, in `crates/micold-core/src/mcp/tools.rs` (`crates/micold-core/tests/mcp_tools_catalog.rs` first)
- [X] T017 [US1] Additive clone failure `reason` (`refused`, `empty`, `broken_off`; missing means `broken_off`) in
  `core/protocol/messages.rs` and the daemon's clone code, with failing tests in `crates/micold-daemon/tests/clone_restart.rs`
  or beside the existing clone tests
- [X] T018 [US1] The driver for `pod` and `clone`: `WorkerPorts`, `tick`, `run`, in `orch/worker_pods.rs`, woken by `accept`
- [X] T019 [US1] The driver for `workspace` and `session`: `start_unit` with this daemon as the only candidate, adopting a
  listed session; one transaction for unit row, task link, `running` and `worker_started`; then the first prompt, sent at
  least once, and `briefed`, in `orch/worker_pods.rs`
- [X] T020 [US1] `boot`: failing restart tests (restarted at each start step and before the instance is made, also with the
  switch off: one row, one instance, item in its phase; a crash after claim and before the row: TODO, or cancelled when the
  coordinator is gone), then `queue::boot` leaving a task of a `starting` row alone, `worker_pods::boot` after it, and
  `untyped` taking coordinators of `worker_pods` rows too, in `orch/queue.rs` and `orch/worker_pods.rs`

## Phase 4: User Story 4 - a pod that does not come up (P2, needed with US1)

**Goal**: three failed attempts end a start; a start can be cancelled. **Independent Test**: US4 scenarios in process.

- [X] T021 [US4] Failing end-to-end tests: three pods made and released one after the other, then the start fails; refused and
  empty clone end it at once; listener not running counts nothing; cancel by `cancel_task`, the user, `close_unit`,
  `delete_worktree` and removal at each step leaves nothing; a project deletion at each step is refused `still_placed`; a crash before and after each of these transactions, in
  `crates/micold-daemon/tests/orchestrator/worker_pods.rs`
- [X] T022 [US4] Failed attempts and the end of a start without a worker (plan Design 3: item to TODO at its position,
  `last_start`, `start_cause`, `releasing`, `worker_start_failed`, one transaction), in `orch/worker_pods.rs` and
  `orch/db/worker_pods.rs`
- [X] T023 [US4] Cancel: `over` and `releasing` with `put_if`, item `cancelled`, the provisioner's cancel token, `cancel_task`
  for a starting task, in `orch/worker_calls.rs`; the driver ends a `starting` row whose coordinator is `removing` or
  `removed`, in `orch/worker_pods.rs`; the description of `cancel_task` in `crates/micold-core/src/mcp/tools.rs`
  (`crates/micold-core/tests/mcp_tools_catalog.rs` first)
- [X] T024 [US4] `releasing`: credentials revoked, instance deleted and looked at every 2 s until gone, registration revoked
  (`enroll_api::revoke_daemon`), its project placements dropped, row deleted, in `orch/worker_pods.rs`

## Phase 5: User Story 2 - a closed worker gives its pod back (P1)

**Goal**: released when everything is saved, else kept. **Independent Test**: quickstart W2 and W3.

- [X] T025 [US2] Kind rows W2 (seeded fault: claim kept) and W3 (no check before the release) in
  `scripts/e2e/e2e-kind-workers.sh` and `scripts/ci/ci-kind-checks.txt`; remove step C of `scripts/e2e/e2e-kind-units.sh`, its call in
  `scripts/e2e/e2e-kind-coordinator.sh` and its row
- [X] T026 [US2] Failing tests on real repositories: each kind of unsaved work, ignored files, a squash merge, a pruned branch,
  a detached HEAD, a second worktree, a broken repository, nothing changed in index or worktree, in
  `crates/micold-daemon/tests/unsaved_work.rs` (new)
- [X] T027 [US2] Failing tests in `crates/micold-core/tests/unsaved.rs` (new) for the bounds and in
  `crates/micold-core/tests/protocol_roundtrip.rs` for the request and version, then `UnsavedWork` with its bounds (50 files, 50 commits, 20 stashes, each with the full count; strings up to 200
  characters, control characters replaced; `is_empty` only for `read`) and `CheckUnsavedWork` with capability
  `unsaved-work/1`, `saved` up to 200 ids, protocol version up by one, in `core/orchestrator/unsaved.rs` and
  `core/protocol/messages.rs`
- [X] T028 [US2] The daemon's git reads and the keeper of `refs/micold/saved/*` (every 10 s in a turn, at its end and at each
  check), answered within 8 s or `unknown`, in `daemon/unsaved_work.rs`
- [X] T029 [US2] Failing end-to-end tests: US2.1 to US2.6 and US2.8 to US2.11, both checks of a kept pod, a worker instance without a row, a worker from before the upgrade (no row: close, delete, removal), in `crates/micold-daemon/tests/orchestrator/worker_pods.rs`
- [X] T030 [US2] Failing tests: a deletion that fails and is tried again, the orchestrator restarted in `checking`, `kept` and
  `releasing`, a crash around each transaction of the release, a unit closed while worker pods are switched off and released once they are on
  again, in `crates/micold-daemon/tests/orchestrator/worker_pods.rs`
- [X] T031 [US2] `checking` and `kept` (plan Design 5: end of turn or 10 minutes after `over_at`, `worker_kept` in the
  transaction, re-check every 30 s and at turn end, second check before release) in `orch/worker_pods.rs`;
  `board_sessions::stop_closed` skips units with a pod row, in `orch/board_sessions.rs`
- [X] T032 [US2] `delete_worktree` and `close_unit` on a worker in a pod (end at once, `released`, `kept` or `checking` within
  10 s; on a starting unit cancel), in `orch/worker_calls.rs` and `orch/coordinator_calls.rs`; the descriptions of
  `close_unit` and `delete_worktree` in `crates/micold-core/src/mcp/tools.rs` (`crates/micold-core/tests/mcp_tools_catalog.rs` first)
- [X] T033 [US2] The boot step for worker instances without a row (not taking work, checked, released or listed,
  removable there after the confirmation of its unsaved work, with a failing test), in `orch/worker_pods.rs` and `orch/ws.rs`
- [X] T034 [US2] Remove `check_cleanup` and `UnitSupervisor::cleanup`, keeping the `reset` part of the twin test, in
  `core/orchestrator/unit_ladder.rs` and `orch/unit_supervision.rs`
- [X] T035 [US2] Failing tests, then removal with workers (plan Design 6: unsaved read in parallel, 8 s each;
  `loss_confirmation` or `unsaved_work` for a client without `accept_loss`; asked again on a new worker; one transaction
  under the place lock; audit entry), in `orch/coordinator_runtime.rs` and `core/client_api/messages.rs`
- [X] T036 [US2] Failing tests, then `discard_worker_pod` (digest, `not_kept`, `forbidden`, audit) and
  `start_worker_session`, in `orch/worker_calls.rs`, `orch/ws.rs` and `core/client_api/{messages.rs,classify.rs}`

## Phase 6: User Story 3 - a task waits when there is no room (P1)

**Goal**: full is a normal state, told once. **Independent Test**: quickstart W1 (refusal) and W4.

- [X] T037 [US3] Kind row W4 (seeded fault: `Stuck` read as `Pending`): a size no node has, then a full quota, then an image
  that never enrols (3 instances, then the start fails, nothing left: SC-006), in
  `scripts/e2e/e2e-kind-workers.sh` and `scripts/ci/ci-kind-checks.txt`
- [X] T038 [US3] Failing tests, then coordinators take places and wait: `no_place` and room waits with no attempt spent, the
  enrol clock from placement, `remove_coordinator` in both waits (US3.5 to US3.7), in `core/orchestrator/coordinator_pod.rs`
  and `orch/{coordinator_pods.rs,coordinator_hooks.rs,coordinator_runtime.rs}`
- [X] T039 [US3] Failing tests, then a worker start without room: `no_capacity` with its three causes, `NoRoom` after the enrol
  bound with no failed attempt, a next attempt under a hold, the quiet time of 5, 10, 20, 40, 60 minutes in `room_backoff`,
  `places` in `start_capacity` and in its description (`crates/micold-core/src/mcp/tools.rs`, test first in
  `crates/micold-core/tests/mcp_tools_catalog.rs`), in `orch/worker_calls.rs`, `orch/worker_pods.rs` and `orch/db/worker_pods.rs`
- [X] T040 [US3] Failing announcement tests with a paused clock, each case of plan *Test strategy* (data-model invariants 4
  and 5), then the look of research R7 in `watch_worker_exits` (`orch/messages.rs`), `queue::emit_capacity_free` returning
  at once where worker pods are made, and the tellable rule in `core/orchestrator/queue.rs`; off the switch nothing changes

## Phase 7: User Story 6 - the user sees where a worker stands (P2)

**Goal**: states, kept pods and refusals on the page. **Independent Test**: US6 in the web client.

- [X] T041 [US6] Failing tests, one per request of [contracts/client-api.md](contracts/client-api.md) and the classifier over
  every request, then `changes_daemon` (a `match` without a wildcard) and `refuse_on_worker` (`worker_daemon`), in
  `core/client_api/classify.rs`, `orch/worker_calls.rs` and `orch/ws.rs`
- [X] T042 [US6] Failing tests in `crates/micold-daemon/tests/orchestrator/worker_pods.rs` (US1.3: the item shows its worker is
  starting; each state pushed within 5 s), then the `pod` view of `CoordinatorChild` and the board item, `start_cause` in TODO, `role` in
  `ProvisionedSummary`, pushed within 5 s, TypeScript types generated, in `core/client_api/messages.rs`, `orch/view.rs`
  and `orch/feed.rs`
- [X] T043 [US6] Written and seen failing before the next two tasks: Playwright `apps/client/e2e/coordinator-workers.spec.ts` on Chromium, Firefox and WebKit, phone width,
  keyboard only, axe, a viewer without *Discard*, a refused request on a worker's daemon
- [X] T044 [US6] Failing Vitest tests, then the states of a worker in
  `apps/client/src/features/coordinators/{BoardItem,ChildrenPane,CoordinatorPage}.tsx`, with text and icon and a live
  region, keys `coordinator.worker.*` in `en` and `pl` with plurals
- [X] T045 [US6] Failing Vitest tests, then the shared `apps/client/src/components/UnsavedWorkList.tsx`, *Discard* and
  *Start session* by role, the removal dialog that asks again, the daemons list
  (`apps/client/src/features/settings/ProvisionedDaemons.tsx`) naming the coordinator and confirming the removal of a
  worker daemon without a row; focus returned
- [X] T046 [US6] User guide and skill for M1: `docs/user-guide/{coordinators,provisioned-daemons,daemon-templates,kubernetes-install,agent-tools}.md`
  and `.claude/skills/coordinator/SKILL.md` (plan *Documentation*: a pod per worker, places and memory, the sign-in, kept
  pods, removal, a start answered at once)
- [ ] T047 [US6] Run quickstart A and W1 to W4, and the visual pass C on the local stack; CI's runs without the
  provisioner and with the backend `pod` pass unchanged (SC-009); fix what it finds

## Phase 8: User Story 5 - a worker survives a restart, and a loss is told (P2)

**Goal**: restarts keep work, losses are told once. **Independent Test**: quickstart W5 to W8.

- [X] T048 [US5] Kind rows W5 (seeded fault: claim deleted with the pod) and W6 (workload made again on an empty claim) in
  `scripts/e2e/e2e-kind-workers.sh` and `scripts/ci/ci-kind-checks.txt`
- [X] T049 [US5] Kind rows W7 (coordinator limits used) and W8 (`onUnlinked: replace` applied to workers), in the same files
- [X] T050 [US5] Failing tests for unreachable, back and lost, then those transitions of `step` with `Bounds.keep_unlinked`,
  in `core/orchestrator/worker_pod.rs` and `crates/micold-core/tests/worker_pod.rs`
- [X] T051 [US5] Failing tests, then the listener's rule for a worker's gone or deleting claim (`DeleteWorkload`, `Failed`
  `IdentityMissing`, "the volume is gone"), in `core/daemon_instance/reconcile.rs` and
  `crates/micold-daemon/tests/listener_reconcile.rs`
- [X] T052 [US5] Failing end-to-end tests: resume on the claim with the same conversation and no attempt spent
  (`LadderCause::Rollout`), pod held back 10 minutes, loss, a unit that is over, discard of an unreachable worker against
  its return, a crash around each transaction with exactly one message, in
  `crates/micold-daemon/tests/orchestrator/worker_pods.rs`
- [X] T053 [US5] Unreachable and back in the driver: `BlockCause::Unreachable`, `worker_unreachable` and `worker_back` in the
  row's transaction, resume, `board::tell_mark` silent for them, in `orch/worker_pods.rs`, `orch/board.rs` and
  `core/orchestrator/board.rs`
- [X] T054 [US5] Lost: unit `stopped`, `BlockCause::WorkspaceLost`, `worker_lost`, `releasing` without a check, the mark kept
  by `board_sessions`, discard of an unreachable worker, in `orch/worker_pods.rs`, `orch/worker_calls.rs` and
  `orch/board_sessions.rs`
- [X] T055 [US5] Failing test, then the briefing after a coordinator's loss lists workers in pods as running (US5.3), in
  `core/orchestrator/briefing.rs`
- [X] T056 [US5] Failing Vitest and Playwright tests first, then the `unreachable` state on the page (`en` and `pl`), in
  `apps/client/src/features/coordinators/`
- [X] T057 [US5] User guide for M2: what a restart keeps, what a loss loses, unreachable workers, in
  `docs/user-guide/{coordinators,provisioned-daemons}.md`
- [X] T059 [US2] Failing tests, then the unit of every item that is done is closed (FR-035, US2.12), in
  `crates/micold-orchestrator/src/coordination/merge_gate.rs`,
  `crates/micold-orchestrator/tests/orchestrator/{merge_gate,worker_pods/done}.rs`, the end of kind row W2 and
  `docs/user-guide/coordinators.md`
- [ ] T058 [US5] Run quickstart B whole (W1 to W8) and check each success criterion SC-001 to SC-009 against its test

## Dependencies

- Phase 2 blocks every story. Phase 3 needs it; Phase 4 needs Phase 3; T024 is needed by Phases 5 and 6.
- T025 and T037 may be written any time after T014. T034 needs T031.
- Phases 5, 6 and 7 need Phase 4. T036 needs T031. T042 needs T031 and T039.
- Phase 8 needs M1 on `main`.

Parallel, where one session has helpers: T005, T006 and T026 touch disjoint files.

## Implementation Strategy

Two pull requests (plan *Milestones*). Phases 1 to 7 are one, because a pod without a release, or a release without the
check, must not reach `main`. Phase 8 follows. A session that hands over does so at a task boundary.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — A pod per worker, from start to release 🎯 MVP

- **Tasks**: T001–T047
- **Deliverable**: a coordinator's worker runs in a pod of its own with the worker limits, waits when there is no room, and
  its pod is released when nothing in it is unsaved, else kept and shown on the page.
- **Satisfies**: US1 (scenario 4's test is M2), US2, US3, US4, US5.4, US6; FR-001–FR-021, FR-026 (starts, releases,
  running), FR-027 (without unreachable), FR-028–FR-030, FR-031 (without restart and loss), FR-032, FR-033; SC-001, SC-002,
  SC-004 (without loss), SC-005–SC-007, SC-009
- **Verify**: quickstart A, and `scripts/e2e/e2e-kind-workers.sh` rows W1 to W4
- **Depends on**: —
- **Tier**: full

### M2 — A worker survives a restart, and a loss is told

- **Tasks**: T048–T059
- **Deliverable**: a restarted worker pod goes on with its files and conversation; a worker that cannot be reached or is
  lost is marked and told once; the pod of a task that is done goes, whoever merged it.
- **Satisfies**: US5, US1 scenario 4, US2 scenario 12; FR-022–FR-025, FR-034, FR-035, the rest of FR-027, FR-030 and FR-031; SC-003, SC-008
- **Verify**: `scripts/e2e/e2e-kind-workers.sh` rows W2 and W5 to W8, and `worker_pods` tests
- **Depends on**: M1
- **Tier**: full

M1 is far above the split size of [plan.md](plan.md) *Complexity Tracking*, and it is not split: no half of it can reach
`main` without pods that are never released or work that is destroyed.
