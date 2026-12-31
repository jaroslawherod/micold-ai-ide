# Tasks: Coordinator-level settings with per-task overrides (3247)

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md).

**Tests**: mandatory and first (Constitution I). Write each test task's tests, see them fail, then implement. T1 to T6 below are the test groups of plan.md, *Test strategy*.

Paths: `core` = `crates/micold-core`, `orch` = `crates/micold-orchestrator`, `client` = `apps/client`. After any change of `core/src/platform/client_api/`, run `mise run api-types` and commit the result. New client strings go in `client/src/i18n/en.json` and `pl.json` under `coordinator.settings.*` and `task.settings.*`. Client work follows `docs/development/ui-design-rules.md` (plan.md, Design 6) and ends with `ui-review`. Each milestone's pull request updates the user guide and carries screenshots before and after.

"Milestone 1, 2, 3" (and "M1" to "M3") in spec.md, research.md, data-model.md, contracts/ and quickstart.md are the issue's: its 1 is M1 and M2 here, its 2 is M3, its 3 is M4 and M5.

A setting has no variant in the API and no control until its milestone.

## Phase 1: Foundational (M1)

- [X] T001 Write failing tests in `core/tests/coordination_settings.rs` (T1): `resolve` for every combination of present and absent levels of `approval` and auto-fix with value and source (SC-001); `CoordinatorSettings::auto_fix` is `Some(false)` for off and `None` for on; an unreadable stored approval counts as `required`, any other unreadable value as absent; a coordinator setting that has no such level cannot be parsed (FR-001); approval per task from coordinator and project (a registered project's `require_approval` is its value, "required" for an unregistered one, R12) and the preview for the changes `coordinator`, `projects`, `project` (`projects`, `tasks`, `no_checks_green`, `needs_confirm`; data-model.md, *Preview*)
- [X] T002 Implement `core/src/coordination/settings.rs` (data-model.md, *Core types*; research R1): `Source` (`Task`, `LinkedTask { id, title }`, `Coordinator`, `Project { identity }`, `Installation`), `InForce<T>`, `resolve`, `CoordinatorSetting`, `CoordinatorSettings`; replace `AutoFix::in_force` in `core/src/coordination/{board,coordinator,kanban}.rs` and its callers with `resolve`; T001's `resolve` and type tests go green here (the file compiles with its approval tests behind T007: write those in a `mod approval` added to the file in T007's first step)
- [X] T003 Write failing store tests in `orch/tests/orchestrator/settings.rs` (add `mod settings;` to `main.rs`), both dialects: a store from before the feature, with fixtures in `tests/fixtures/orchestrator`, gives the same values in force afterwards, source the project (SC-002, US4 1 to 3); values survive a restart; links (R4): a reported pull request survives a rejection and a second report
- [X] T004 Add the migration `<next free>_task_settings.sql` in `orch/migrations/{sqlite,postgres}/` as data-model.md, *Storage*: `coordinator_settings` (`tenant_id`, `coordinator`, `setting`, `value TEXT NOT NULL`; key the first three), `task_settings` (the same with `task`), `task_prs` (`tenant_id`, `task`, `pr`; key all), column `task_decisions.approval_source TEXT` (null); changes no value. Add `orch/src/coordination/settings_store.rs` for the rows, and fill `Loaded` in `orch/src/coordination/board_store.rs` with `settings` per coordinator in place of `auto_fix`; `fix_rule_of_task` and `fix_rule_of_unit` in `auto_fix.rs` use `resolve`; record links from now on, so none is lost before M2: `register` in `orch/src/coordination/pr_monitors_store.rs` adds to `task_prs` in its transaction and `starts_anew` copies `Follow::reported` there first (R4)

## Phase 2: User Story 1, approval per coordinator, with US3 1 to 5 and US4 (P1, M1)

**Goal**: an owner sets per coordinator whether its merges need approval, on the coordinator's settings view. **Test**: two coordinators in one project that requires approval; only the green pull request of the "not required" one merges.

- [X] T005 [US1] Write failing tests in `orch/tests/orchestrator/settings.rs` and `ws_viewer.rs` (T2, T3): two coordinators in one project at the merge gate; "required" set between claim and send, for a decision of the runtime (ended) and of the owner (goes out), and between send and record (the audit keeps the claimed source); roles, unchanged values add no audit entry, `owner_only`, `confirmation_outdated` for a missing or outdated `confirm`; an operator adding a project to a `not_required` coordinator is refused whole, also against a concurrent switch (US1 1 to 5, US3 2 to 5, FR-009, FR-011 to FR-015)
- [X] T006 [US3] Write a guard test (it enumerates the setting enums, so each later milestone's setting is covered by it; only the `list_queue` half fails first) in `orch/tests/orchestrator/settings.rs` (T4): no schema of a coordinator or worker tool names a setting, and every tool called with one leaves all values unchanged; `list_queue` gives each task and project board `settings: { <setting>: { in_force, source } }` (FR-007, FR-008, US3 1)
- [X] T007 [US1] Add `core/src/coordination/settings/approval.rs` until T001 passes: the value per task from coordinator and project (a registered project's `require_approval` is its value, "required" for an unregistered one, R12) and the preview for the changes `coordinator`, `projects`, `project` (`projects`, `tasks` in REVIEW/SHIP that become not required, `no_checks_green`, `needs_confirm`; data-model.md, *Preview*)
- [X] T008 [US1] Add the API in `core/src/platform/client_api/{messages,classify}.rs` (contracts/client-api.md): `set_coordinator_setting { coordinator, setting, value?, confirm? }`, `preview_approval { change }` (`coordinator`, `projects`, `project`), `set_coordinator_projects { confirm? }`, refusals `owner_only`, `confirmation_outdated`, `invalid_setting`, rows `CoordinatorRow.settings`, `TaskRow.settings.approval { in_force, source }` (not on an ended task), `ProjectBoard.overridden_by`, `Source` as `{ level, id?, name? }`; `ProjectBoard.require_approval` stays the project's
- [X] T009 [US1] Implement `orch/src/coordination/settings.rs`: `set_coordinator_setting` (compare, store, audit `coordinator.setting_set` with `before=… after=…` in one transaction with the board's step, then wake the feed; `set_coordinator_auto_fix` becomes a thin caller) and `preview_approval`; call them from `orch/src/platform/ws.rs` with `may_approve` for the approval; `set_coordinator_projects` in `coordinators.rs`/`coordinators_store.rs` reads the approval and writes the list in one transaction that locks the coordinator's row, as the approval setter does (R7)
- [X] T010 [US1] Make every reader use the task's value: `Facts::approval_off` filled from it, `merges_alone` and `end_auto`, `claim` (stores `approval_source`) and `send` (reads once more, ends an `Auto` claim) in `orch/src/coordination/{merge_gate,decisions_store,board}.rs`; `record` writes `source=coordinator|project:<identity>|installation` into `item.merged`; Approve, Withdraw and `merges_without_approval` follow it; rows and `list_queue` in `orch/src/coordination/{announce,queue}.rs` and the tools carry value and source (FR-003, FR-015, FR-016)
- [X] T011 [US1] Write the mockup of the settings view, the task dialog with its card button, and the confirmation (wide and 390 px, owner and operator) in the scratchpad and check it against the rules with `ui-design`; then write failing tests in `client/tests/features/coordination/settings.test.tsx` (T6): choice with "Default (…)" and source caption, operator sees the approval disabled with the reason, confirmation lists from the preview and `notice` on `confirmation_outdated`, failed save returns to the stored value, `SwitchOffDialog` shows the server's preview, and changing a coordinator's projects in `NewCoordinatorDialog.tsx` previews kind `projects`, shows `ApprovalConfirm` with the added projects, sends `confirm` and shows an operator the `owner_only` reason (FR-012, US3 3); also failing tests in `client/tests/features/coordination/{board,projectKanbanGroup}.test.tsx` and `desk/` for T013: Approve, Withdraw and the marks follow the task's value where it differs from the project's, `BoardPane` names the projects that merge without approval, the fallback note names the coordinators (US1 6, FR-016, FR-020)
- [X] T012 [US1] Build `client/src/features/coordination/settings/{SettingControl,ApprovalConfirm,CoordinatorSettings}.tsx` and the view `settings` in `desk/{Desk,DeskHeader}.tsx`, `desk/useDeskAddress.ts` (overflow menu in every layout, text button back); move the auto-fix switch and the worker's model and effort there from the details panel (`CoordinatorModels.tsx`); add the confirmation for added projects to `NewCoordinatorDialog.tsx`
- [X] T013 [US1] Read the task's row in `client/src/features/coordination/{BoardItem,BoardPane}.tsx` and `desk/NeedsYou.tsx`; `BoardPane` names the projects that merge without approval for this coordinator; `ProjectKanbanGroup.tsx` says its value is the fallback, names the coordinators with their own and uses the preview (US1 6, FR-020)
- [X] T014 [US1] Add `orch/tests/hold_and_first/settings_e2e.rs` (add `mod settings_e2e;` to `tests/hold_and_first.rs`; T5): two coordinators, one merges without approval and the other waits. Add `client/e2e/coordinator-settings.spec.ts` (keyboard, touch, operator, viewer, at most three presses, adding a project to a `not_required` coordinator) and the view in `client/e2e/visual/screens.ts`
- [X] T015 [US1] Add the section *Settings of a coordinator and of a task* to `docs/user-guide/coordinators.md` (coordinator level, order, sources, who, when it takes effect) and the `list_queue` settings to `docs/user-guide/agent-tools.md` (FR-037); in `docs/user-guide/projects.md` one sentence that the approval there is the fallback, with a link

## Phase 3: User Story 2, approval per task, with US3 6 to 10 (P1, M2)

**Goal**: an owner sets one task to required or not required from a button on its card; "required" holds for linked tasks. **Test**: in a coordinator that merges without approval, the task set to "required" waits and the next one merges.

- [X] T016 [US2] Write failing tests in `core/tests/coordination_settings.rs` (T1): groups by issue or common pull request, transitively; base value and source in data-model.md's order; void waivers to the fixed point; the table *Changes* including the lift; US3 6 to 10 and both edge cases of a stale waiver; property test: the result does not depend on task order, a lift leaves no "required" in the group, a coordinator's value changes no task of another (SC-008)
- [X] T017 [US2] Extend `core/src/coordination/settings/approval.rs` with groups (union-find), `required`, `waived { prs, void_by? }`, void waivers and the preview for the change `task`, with `tasks` for a lift (all open tasks that become not required, any phase); add `TaskSetting::Approval`, `TaskSettings`
- [X] T018 [US2] Write failing tests in `orch/tests/orchestrator/settings.rs` (T2, T3): a second report after the upgrade keeps the first link; a waiver that becomes void while no item moves stays void after the other task stops needing the approval (by a setter, by `UpdateProject`) and after a restart; links after a rejection, an ended task and a removed coordinator; setter roles, confirmation of a lift, audit `task.setting_set` with `lifted=<task>,…`; 10,000 tasks load within the board's budget; at the merge gate: a "not required" task merges under a project that requires approval and its audit says `source=task`, a waiting green one merges after the confirmation, "required" set between claim and send stops the merge (US2 1, 2, 4, 5)
- [X] T019 [US2] Read the links: `Loaded` reads `task_settings` (`approval_required` with its time in ms, `approval_waived` JSON) and `task_prs` (a task's pull requests are its rows there and `Follow::reported`), and `StoredTask.settings`
- [X] T020 [US2] Implement `settle` (stores void marks under the board's lock before the change, in `change_beside` and in `orch/src/workspaces/projects_store.rs#update` when it changes the approval, R5) and `set_task_setting` in `orch/src/coordination/settings.rs`, refusing an ended task as `set_task_auto_fix` does; `set_task_auto_fix` keeps its own column and shares only the open check (drift-M2.md); `merge_gate.rs` and `decisions_store.rs` store and record `source=task`
- [X] T021 [US2] Add to the API (`core/src/platform/client_api/{messages,classify}.rs`, `orch/src/platform/ws.rs`): `set_task_setting { task, setting, value?, confirm? }` (`approval`: owner), `preview_approval` kind `task`, `confirm.tasks`, `TaskRow.settings { choice, in_force, source }` and what `default` stands for
- [X] T022 [US2] Write failing tests in `client/tests/features/coordination/settings.test.tsx` (T6): the card's *Settings* button opens the dialog; choice shown for a linked "required" with the source task's name; lift confirmation says later linked tasks are no longer bound; a value that differs from the board's shows as `Mark`; "merged without approval" mark
- [X] T023 [US2] Build `client/src/features/coordination/settings/TaskSettings.tsx` (`AppDialog size="large"`, `AppDialogScroll`) with approval and auto-fix, opened by a *Settings* button on the card in `BoardItem.tsx` for every task not ended, also queued (deviation from `R-CARD-1`, plan.md Design 6; name it in the pull request); remove `TaskAutoFix.tsx`
- [X] T024 [US2] Extend `orch/tests/hold_and_first/settings_e2e.rs` ("required" on a task outlives its cancellation; a "not required" task merges in a project that requires approval) and `client/e2e/coordinator-settings.spec.ts` (task dialog: at most three presses wide, four on a phone; 390 px), add the dialog to `client/e2e/visual/screens.ts`
- [X] T025 [US2] Extend `docs/user-guide/coordinators.md`: the task level; in *Approval and merge* linked tasks, how an owner lifts "required", that a new task naming neither the issue nor a pull request is not caught and that "required" on the coordinator covers that case (FR-037, FR-038)

## Phase 4: User Story 5, pace per coordinator (P2, M3)

**Goal**: `max_ci_bounces`, `auto_start`, `max_waiting_in_plan`, `review_reminder_hours` per coordinator, the first also per task. **Test**: two coordinators in one project, auto-start on for one only.

- [ ] T026 [US5] Write failing tests in `core/tests/coordination_settings.rs` and `queue.rs` tests (T1): the four settings at every level with source and range (`max_ci_bounces` 1 to 20, `max_waiting_in_plan` 1 to 100, `review_reminder_hours` 1 to 720, `auto_start` `on`/`off`); `auto_start_target` per candidate; `waiting_in_plan` counts all coordinators; fast path not held; `ReviewClock::is_due` with the task's hours
- [ ] T027 [US5] Write failing tests in `orch/tests/orchestrator/settings.rs` (T2, T3, T4): two coordinators in one project for the bounce question, the reminder and automatic starts (US5 1 to 6); a task limit above the project's with all failures in the question; a lower limit asks at the next failure; a change wakes the board at once (SC-006); older rows of the project unchanged; `list_queue` settings; no tool sets them; rows: `CoordinatorRow.settings`, `TaskRow.settings.max_ci_bounces` and `ProjectBoard.overridden_by` carry the four values with source
- [ ] T028 [US5] Core: move the four values out of `Limits` into `Pace` (`core/src/coordination/{kanban,board,queue}.rs`, `board/decision.rs`), `Item.max_ci_bounces`, `Candidate.auto_start` and `.max_waiting_in_plan`, `ReviewClock::is_due` takes hours; add the variants to `CoordinatorSetting` and `TaskSetting` (`max_ci_bounces` only) (R9)
- [ ] T029 [US5] Orchestrator: fill them per task in `board_store.rs` (`Loaded::moved` cuts `failure_log` to the task's limit), `board.rs` (message to a returned worker), `queue_store.rs`, `operations/auto_start.rs`, `announce.rs`; `capacity_changed` on a change; `list_queue` `rules` and `ProjectBoard.rules` keep the project's own `Pace`; fill `CoordinatorRow.settings`, `TaskRow.settings.max_ci_bounces` and `ProjectBoard.overridden_by` with the four values and their source (`core/src/platform/client_api/messages.rs`, `orch/src/coordination/queue.rs`)
- [ ] T030 [US5] Client, test first in `client/tests/features/coordination/settings.test.tsx`: Pace section in `CoordinatorSettings.tsx` (numbers as `AppTextField` with range helper, Enter or button, "Default"; per project where they differ), `max_ci_bounces` in `TaskSettings.tsx`, fallback notes in `ProjectKanbanGroup.tsx`, `BoardItem.tsx` showing "n of limit" from the task's `max_ci_bounces.in_force` instead of the board's `rules` (failing test for a task whose limit differs); extend `client/e2e/coordinator-settings.spec.ts`
- [ ] T031 [US5] Add auto-start for one of two coordinators to `orch/tests/hold_and_first/settings_e2e.rs`; describe the four settings in `docs/user-guide/coordinators.md`; say in `docs/user-guide/projects.md`, *The limits of a project's board*, which values are now the fallback, with a link

## Phase 5: User Story 6, model and effort (P2, M4)

**Goal**: task, then coordinator, then project's confirmed value, then default of Settings. **Test**: three different models at the three levels, two workers.

- [ ] T032 [US6] Write failing tests for `choice` in the test module of `core/src/fleet/daemon_instance/worker_settings.rs` (T1): four levels, model and effort each on its own, refusal of another named value only when task or project has one, named value holds when only the coordinator has one, `effort_not_applied` (US6 1 to 7, FR-027, FR-028)
- [ ] T033 [US6] Write failing tests in `orch/tests/orchestrator/settings.rs` (T2 to T4): `create_worktree`, `create_session`, `start_task` (hand, coordinator, automatic, first) start on the value in force; refusal text of contracts/agents-and-cluster.md, with the proposal hint only when the project is the source; resume keeps `WorkerRecord.picks`; proposal and `list_worker_settings` name the coordinators with their own value (FR-030); `list_queue` gives `model` and `effort` with value and source (FR-008)
- [ ] T034 [US6] Implement in `core/src/fleet/daemon_instance/worker_settings.rs` (`choice` with levels apart, R10), `core/src/coordination/settings.rs` (task `model`, `effort`), `core/src/platform/client_api/{messages,worker_tuning}.rs` (notes `holds_for_next_worker`, `effort_not_applied`, `CoordinatorRow.settings` for `model` and `effort` with per-project value and source)
- [ ] T035 [US6] Add migration `<next free>_model_source.sql` (`worker_pods.model_source`, `effort_source` `TEXT`, null: read from `model_of_project`/`effort_of_project`) in both dialects; wire `orch/src/coordination/operations/{start_task,create_worktree,create_session}.rs`, `worker_pods_store.rs`, `worker_settings.rs`, `worker_proposals.rs`, `queue.rs` (`list_queue`); `WorkerSession::of_project` becomes the `Source`
- [ ] T036 [US6] Client, test first: model and effort in `TaskSettings.tsx` with source and notes, and in `CoordinatorSettings.tsx` with the per-project fallback and its source (FR-017, FR-019), coordinators named in `client/src/features/workspaces/WorkerSettingsGroup.tsx` and in the open proposal; extend `client/e2e/coordinator-settings.spec.ts`
- [ ] T037 [US6] Add a worker starting on its task's model to `orch/tests/hold_and_first/settings_e2e.rs`; in `docs/user-guide/coordinators.md` and `agent-tools.md` state the reversed order, what it changes for a setup with both, and the refusals; the pull request says the same (FR-037)

## Phase 6: User Story 7, memory and processor per task (P2, M5)

**Goal**: a task's memory and processor limit, applied when its worker's pod is created. **Test**: the task's pod has its limit, the next task's pod the project's.

- [ ] T038 [US7] Write failing tests (T1) in `core/src/fleet/daemon_instance/worker_settings.rs`: `with_task_sizes` over the project's values and the cut to the template's limits, request cut with it; `core/tests/daemon_instance_crd.rs`: optional `taskSizes` in spec and status, workers only, immutability rule names it; `core/src/fleet/daemon_instance/reconcile.rs`: waiting and placed worker with changed sizes
- [ ] T039 [US7] Write failing tests in `orch/tests/orchestrator/settings.rs`, `tests/kube_adapters.rs`, `tests/listener_reconcile.rs` (T2, T5): range refused also where the project's confirmed value is above it, `not_settable` without an own pod; CRD that drops the field and operator that does not repeat it give `not_applied` without repeated patches; `cut`, `WaitingForRoom` with the size, new pod after out of memory, proposal counts leave these workers out, only users may set, `list_queue` gives `memory` and `cpu` with value and source (FR-008, FR-031 to FR-036, FR-039)
- [ ] T040 [US7] Core: `task_sizes: Option<TaskSizes { memory, cpu }>` in `core/src/fleet/daemon_instance/{spec,crd,reconcile,worker_settings}.rs` (R11), task settings `memory` (bytes) and `cpu` (millicpus) checked against `WorkerLimits`, API values and notes `holds_for_next_pod`, `cut { to }`, `not_applied`, `no_own_pod`; generate `deploy/helm/micold/crds/daemoninstances.yaml` again
- [ ] T041 [US7] Operator: `InstanceApi::set_task_sizes` and sizes for a new instance in `orch/src/fleet/provisioning/{crd,fake_instances,worker_settings}.rs`; lay them over the project's values in `orch/src/fleet/listener/executor.rs#project_values` before `plan`
- [ ] T042 [US7] Orchestrator: patch from the driver in `orch/src/coordination/worker_pods.rs` when the stored value differs from the last taken; the `Cluster` of one worker carries the sizes (`worker_resize.rs`, `worker_diagnostics.rs`, `worker_evidence.rs`), `Cluster::read` stays the project's; `affected` in `worker_proposals.rs` leaves such workers out; `list_queue` in `queue.rs` carries both values
- [ ] T043 [US7] Client, test first: memory and processor in `TaskSettings.tsx` with range helper and `AppPill` warning for cut or not applied; extend `client/e2e/coordinator-settings.spec.ts`
- [ ] T044 [US7] Add the task's memory reaching the `DaemonInstance` and the pod's limits, also for a waiting pod, to `orch/tests/hold_and_first/settings_e2e.rs`; describe both values in `docs/user-guide/coordinators.md`

## Dependencies

M1 → M2, then M3, M4 and M5, each on M2 (its task dialog); they are delivered in that order. Inside a milestone, tests come first, then core, then orchestrator, then client.

No parallel tasks: everything touches shared files or depends on the step before; one heavy build at a time.

## Implementation Strategy

MVP is M1: the mechanism and the approval per coordinator, usable and safe by itself (no task override exists yet, so nothing needs linking). Each further milestone adds one level or group of settings and leaves the later ones as today.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). The issue names three; M1 and M3 of the issue exceed the feature cap of about 15 tasks or 800 changed lines and are cut in two along stories. M1 and M5 are still at or above that size and stay whole: no further cut along acceptance scenarios leaves a safe, usable state on `main`, and a cut by layer is not allowed.

### M1 — Approval per coordinator 🎯 MVP

- **Tasks**: T001–T015
- **Deliverable**: an owner sets on a coordinator's settings view whether its merges need approval, and the merge, the board and the agents follow it.
- **Satisfies**: US1 1–6; US3 1–5; US4 1–3; FR-001 to FR-012, FR-014 to FR-017, FR-019 to FR-021, FR-037
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator settings`; `--test hold_and_first settings_e2e`; `client/e2e/coordinator-settings.spec.ts`; quickstart B1, B3
- **Depends on**: —
- **Tier**: full

### M2 — Approval per task

- **Tasks**: T016–T025
- **Deliverable**: an owner sets one task's approval from a button on its card, and "required" holds for linked tasks.
- **Satisfies**: US2 1–5; US3 6–10; FR-013, FR-018, FR-037, FR-038
- **Verify**: the same test targets; quickstart B2
- **Depends on**: M1
- **Tier**: full

### M3 — Pace per coordinator

- **Tasks**: T026–T031
- **Deliverable**: two coordinators in one project differ in automatic starts, waiting tasks, reminders and failed attempts.
- **Satisfies**: US5 1–6; FR-008, FR-022 to FR-026, FR-037
- **Verify**: the same test targets; quickstart B4
- **Depends on**: M2
- **Tier**: full

### M4 — Model and effort per task, coordinator first

- **Tasks**: T032–T037
- **Deliverable**: a worker starts on its task's model and effort, else the coordinator's, else the project's.
- **Satisfies**: US4 4–5; US6 1–7; FR-008, FR-027 to FR-030, FR-037
- **Verify**: the same test targets; quickstart B5
- **Depends on**: M2
- **Tier**: full

### M5 — Memory and processor per task

- **Tasks**: T038–T044
- **Deliverable**: a task's memory and processor limit reach its worker's pod.
- **Satisfies**: US7 1–6; FR-008, FR-031 to FR-037, FR-039
- **Verify**: the same test targets, `kube_adapters`, `listener_reconcile`; quickstart B6
- **Depends on**: M2
- **Tier**: full
