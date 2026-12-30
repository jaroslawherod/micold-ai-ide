# Implementation Plan: Coordinator-level settings with per-task overrides

**Branch**: `task-4388f0b7` | **Date**: 2026-12-30 | **Spec**: [spec.md](spec.md)

## Summary

One pure function in `micold-core` resolves every setting: task, coordinator, project, installation default, with the source. #3072's setters, controls and audit become the general ones; its columns stay. New values are rows of two tables. The approval has one more rule, also pure: "required" belongs to all linked tasks. Every reader (merge gate, board, reminders, automatic starts, worker starts, pods, agents, client) gets the resolved value and no longer the project's.

Decisions: [research.md](research.md). State and rules: [data-model.md](data-model.md). Interfaces: [client-api](contracts/client-api.md), [agents and cluster](contracts/agents-and-cluster.md).

## Technical Context

**Language/Version**: Rust (workspace toolchain), TypeScript with React Native Web
**Primary Dependencies**: existing only (sqlx, serde, schemars, kube, react-native-paper)
**Storage**: PostgreSQL or SQLite, one migration in milestone 1 and one in milestone 3, both dialects
**Testing**: `cargo test`, client unit tests, Playwright (`apps/client/e2e`)
**Target Platform**: Linux daemons and orchestrator as pods; Chromium, Firefox, Safari
**Project Type**: Cargo workspace and web client
**Performance Goals**: a changed value acts on waiting tasks within one minute (SC-006): the board runs right after the change
**Constraints**: no new GitHub request; no data migration of values; older clients, daemons and operators keep working
**Scale/Scope**: the issue's three milestones, cut into five pull requests (tasks.md)

## Constitution Check

| Principle | Status | How |
|---|---|---|
| I. Test-First | PASS | each part starts with its failing test; one end-to-end test over real sockets per milestone (*Test strategy*) |
| II. Multi-Session | PASS | values belong to a task or coordinator, never to the process; a running session is not touched |
| III. Worktrees | PASS | no worktree operation changes |
| IV. Kubernetes, user-owned data | PASS | state in the existing database and the existing `DaemonInstance` resource; no new runtime or outside service |
| V. TypeScript client, Rust core | PASS | rules in core, API types generated, a level that a setting lacks cannot be expressed |
| VI. Linux, web reach | PASS | kit controls only, existing browser matrix |
| VII. Documentation | PASS | user guide in each milestone's pull request |
| VIII. Reusable UI | PASS | `ChoiceGroup`, `AppTextField`, `ConfirmDialog`, `AppDialog`, `SettingsCard` reused; one feature component for both levels |
| IX. Standard layout | PASS | domain `coordination`; the rules in core, entry points only translate |

Checked again after the design: no change, no violation.

## Project Structure

```text
specs/3247-coordinator-task-settings/   plan.md research.md data-model.md quickstart.md contracts/

crates/micold-core/src/
  coordination/settings.rs, settings/approval.rs          # NEW: resolve, types, linked tasks, preview
  coordination/{board,queue,coordinator,kanban}.rs        # AutoFix::in_force removed; per-task pace
  coordination/board/decision.rs                          # ReviewClock::is_due takes hours
  platform/client_api/{messages,classify,worker_tuning}.rs
  fleet/daemon_instance/{worker_settings,spec,reconcile,crd}.rs   # M3: choice, task sizes
crates/micold-orchestrator/
  migrations/{postgres,sqlite}/*_task_settings.sql, *_model_source.sql   # NEW (M1, M3)
  src/coordination/auto_fix.rs                            # keeps the go-ahead and the fix rule
  src/coordination/settings.rs, settings_store.rs         # NEW: setters, preview, rows
  src/coordination/{board,board_store,decisions_store,merge_gate,queue,queue_store,announce,coordinators,coordinators_store,pr_monitors_store}.rs
  src/coordination/operations/{auto_start,start_task,create_worktree,create_session}.rs
  src/coordination/{worker_pods,worker_pods_store,worker_resize,worker_diagnostics,worker_evidence,worker_proposals,worker_settings}.rs   # M3
  src/fleet/provisioning/{crd,fake_instances,worker_settings}.rs, src/fleet/listener/executor.rs   # M3: taskSizes
  src/platform/ws.rs, src/workspaces/projects_store.rs
  tests/orchestrator/settings.rs, tests/hold_and_first/settings_e2e.rs    # NEW
apps/client/src/features/coordination/
  settings/{SettingControl,ApprovalConfirm,CoordinatorSettings,TaskSettings}.tsx   # NEW
  NewCoordinatorDialog.tsx                              # confirmation of added projects
  TaskAutoFix.tsx (removed), CoordinatorModels.tsx, BoardItem.tsx, BoardPane.tsx, ProjectKanbanGroup.tsx
  desk/{Desk,DeskHeader,NeedsYou}.tsx, desk/useDeskAddress.ts
apps/client/src/features/workspaces/WorkerSettingsGroup.tsx
apps/client/e2e/coordinator-settings.spec.ts, e2e/visual/screens.ts
docs/user-guide/{coordinators,agent-tools}.md
deploy/helm/micold/crds/daemoninstances.yaml            # M3, generated
```

## Design

### 1. Resolver and store (M1)

`resolve` and the types: data-model.md. `Loaded` reads the two tables, `task_prs`, the coordinators' columns and the projects' values in the board's transaction, and offers one method per setting that returns `InForce`. The three old carriers go: `Loaded.auto_fix`, `Loaded.approval_off` and the four pace values in `Board.limits`. `fix_rule_of_task` and `fix_rule_of_unit` use the same resolver.

The setters in `settings.rs` follow `set_task_auto_fix` and `set_coordinator_auto_fix`: compare, store and audit in one transaction with the board's step, then wake the feed. Those two become thin callers of the general one. Only `ws.rs` calls them.

`register` in `pr_monitors_store.rs` adds to `task_prs` in its transaction (R4).

### 2. Approval (M1)

- `approvals(..)` computes all tasks of the store at once: groups by union-find, then base and stale waivers. Waivers that became void are stored before anything else changes (`settle`, R5): in `change_beside`, and in `projects_store.rs#update`, which takes the board's lock for a change of the approval. Its result fills `Facts::approval_off`, so the core's gate, `merged_without_approval` and the decisions need no other change.
- `merges_alone` reads the task's value. `end_auto` thereby ends the runtime's own decisions of tasks that need the approval now.
- `claim` decides in the board transaction, `send` reads the value once more for a decision of the runtime (R8). `claim` stores the source with the decision, `record` writes that one into `item.merged`.
- Approve, Withdraw and the refusal `merges_without_approval` use the task's value.
- Roles: `classify.rs` lets operators send the new requests; `ws.rs` refuses the approval with `may_approve`, as for `UpdateProject`. `set_coordinator_projects` refuses in the transaction (R7).
- Preview and confirmation: R6, data-model.md *Preview*.

FR-013 follows from the storage: creating a coordinator takes no approval; removing it deletes no row; no operation but the setters writes the tables; a queued task joins its group when it is read.

### 3. Pace (M2)

- `Limits` loses the four values to `Pace` (R9).
- `max_ci_bounces`: `Item.max_ci_bounces` is filled at load. `apply_to`, the message to a returned worker (`board.rs`) and the cut of `failure_log` (`Loaded::moved`) read it. The counter is untouched.
- `auto_start`, `max_waiting_in_plan`: on the `Candidate`, for its coordinator in its project. `auto_start_target`, and with it `room_to_start` and `announce`, reads them there, so a coordinator whose tasks do not start by themselves is told about free room.
- `review_reminder_hours`: passed to `ReviewClock::is_due` per task.
- A change of one of them wakes the same pass as a changed project value (`capacity_changed`).

### 4. Model and effort (M3)

`choice` gets the levels apart (R10). `start_task` passes the task's values, `create_worktree` none, `create_session` those of the unit's task if it has one. `WorkerRecord` keeps the source of what a worker runs on. Resume keeps `WorkerRecord.picks` (FR-029). When the model does not take the effort, `effort::availability` gives the note `effort_not_applied`.

A proposal, its confirmation and the project's worker settings name the coordinators with a value of their own (contracts).

### 5. Memory and processor (M3)

- The setter checks `WorkerLimits` of the template, also when the project's confirmed value is above them (FR-031), and refuses without worker pods.
- `with_task_sizes(settings, sizes)` in `worker_settings.rs` lays the task's values over the project's. The operator uses it in `executor.rs#project_values`, before `plan`. In the orchestrator the `Cluster` of one worker has it: `size_up` (`in_force`, `confirmed`), `worker_diagnostics.rs` and `worker_evidence.rs`, which compare the hash that the daemon reports. `Cluster::read` itself stays the project's, also for `settings_seen`. So FR-032, FR-033, FR-034 and FR-039 run on #2996's rules (R11): cut to the limits, a new pod after the turn, the waiting pod asked for again, `WaitingForRoom` with the size.
- `spec_of` in `provisioning/crd.rs` writes `taskSizes` with the instance; the driver in `worker_pods.rs` patches it with `set_task_sizes` when the stored value differs from the one last taken (R11).
- CRD: the field in spec and status, a rule that keeps it to workers, the message of the immutability rule; `deploy/helm/micold/crds/daemoninstances.yaml` is generated again. No change of a role.
- `affected` in `worker_proposals.rs` leaves out workers whose task has its own value for that setting (FR-035).
- The first pod without room gives the task back as today (`untold`); the next start reads the value anew.
- Note `cut` comes from the comparison that `worker_diagnostics.rs` makes today, `not_applied` from the resource (agents-and-cluster).

### 6. Client

Rules of `docs/development/ui-design-rules.md`, from the `ui-design` skill:

| Element | Built from | Rules |
|---|---|---|
| Coordinator settings: view `settings` from the overflow menu in every layout, named in the address, text button back | `DeskView`, `SettingsCard level="section"` for Approval, Pace, Workers; one column | `R-PRIN-2` (#principles), `R-TOOL-1`, #coordinator-desk, `R-CARD-1` (#cards), `R-SPACE-1..3` (#spacing-scale) |
| One setting, both levels: `SettingControl` | `ChoiceGroup` with "Default (…)" first; numbers `AppTextField` with range as helper, saved with Enter or its button, and "Default" | `R-INPUT-1` (#inputs), `R-TYPE-1`, `R-TYPE-2`, `R-TYPE-4` (#type-scale-and-roles), `R-DENS-1` (#density) |
| Source, reason, "holds for the next worker" | wrapped `caption`, never cut (SC-005) | `R-TYPE-4`, `R-COLOR-2` (#colour-roles) |
| Task settings | `AppDialog size="large"` with `AppDialogScroll`; opened by a *Settings* button on the card; a value that differs from the board's shows on the card as `Mark` with its source | `R-DIALOG-1` (#dialogs), `R-PRIN-1`, `R-CARD-1` (deviation: the button, see below) |
| Confirmation | `ConfirmDialog`, Cancel then the confirm button; lists from the preview; `notice` when what it reaches changed | `R-DIALOG-1`, `R-BTN-1`, `R-BTN-2` (#buttons) |
| Cut or not applied | `AppPill` warning, icon and words | `R-COLOR-2`, `R-COLOR-4` |
| Saving, failing, loading | `useSavedValue`, `AppBanner` above the setting, `AppLoading` | `R-STATE-2`, `R-STATE-3`, `R-BANNER-1` |
| Not allowed | control disabled with a visible reason, not hidden | FR-006, FR-011 |

- The auto-fix switch and the worker's model and effort move from the details panel to the view; the coordinator's own model stays there. The coordinator's auto-fix stays a switch, since its "on" is the default.
- `BoardItem.tsx`, `BoardPane.tsx` and `NeedsYou.tsx` read the task's row instead of the board's. `BoardPane` says which projects merge without approval for this coordinator.
- `ProjectKanbanGroup.tsx` and `WorkerSettingsGroup.tsx` say that their value is the fallback and name the coordinators. `SwitchOffDialog` shows the server's preview.
- A mockup of the view, the dialog and the confirmation (wide, 390 px, owner, operator) comes before their code; it is the first client task of milestone 1.
- New strings go in every locale file under `coordinator.settings.*` and `task.settings.*`.

**How the task's settings are opened** (answer of the user, 2026-12-30): a *Settings* button on the task card, which opens the dialog. Three presses from the coordinator's page on a wide screen, four on a phone. This is a recorded deviation from `R-CARD-1` (a card's actions go into one menu), with its reason: from the menu a change takes four presses wide and five on a phone. SC-004 is relaxed to four presses on a phone. The pull request of milestone 1 names the deviation.

## Requirements to design

| Requirement | Where | Tested by |
|---|---|---|
| FR-001, FR-002 | R1, data-model *Core types* | T1 |
| FR-003 | Design 1 to 5 | T1, T2 |
| FR-004 | R2, R12 | T2 |
| FR-005, FR-006 | client-api *Requests* | T3, T6 |
| FR-007 | agents-and-cluster *Tools* | T4 |
| FR-008 | agents-and-cluster *Tools* | T4 |
| FR-009 | data-model *Audit* | T3 |
| FR-010 | Design 1 | T2, T5 |
| FR-011, FR-012, FR-013 | Design 2, R7 | T3 |
| FR-014 | R6, data-model *Preview* | T1, T3, T6 |
| FR-015, FR-016 | Design 2, R8 | T2, T6 |
| FR-017 to FR-021 | client-api *Rows*, Design 6 | T3, T6 |
| FR-022 to FR-026 | Design 3, R9 | T1, T2 |
| FR-027, FR-028, FR-029 | Design 4, R10 | T1, T2 |
| FR-030 | agents-and-cluster, client-api *Rows* | T3, T4 |
| FR-031 to FR-036, FR-039 | Design 5, R11 | T1, T2, T5 |
| FR-037 | *Documentation* | review |
| FR-038 | R3, R4, R5, data-model *Approval* | T1, T2, T3 |

## Test strategy

- **T1, core unit** (`settings.rs`, `settings/approval.rs`, `queue.rs`, `worker_settings.rs`): every combination of present and absent levels per setting (SC-001); linked tasks as a table of the spec's scenarios (US3 6 to 10, both edge cases of a stale waiver, and a void waiver that stays void after the other task is waived, its coordinator or project changes) and a property test over random tasks: the result does not depend on their order, a lift leaves no "required" in the group, a value of one coordinator changes no task of another (SC-008); preview against before and after; `choice` for the four levels; sizes over the project's values; the CRD's rules and the status field (`tests/daemon_instance_crd.rs`), a waiting and a placed worker with changed task sizes (`reconcile.rs`).
- **T2, orchestrator with a store** (`tests/orchestrator/settings.rs`, both dialects): a store from before the feature gives the values of before (SC-002), from the fixtures in `tests/fixtures/orchestrator`; two coordinators in one project for the merge gate, the bounce question, the reminder and automatic starts; a change to "required" between claim and send, for a decision of the runtime and for one of the owner, and between send and record; a task limit of failed attempts above the project's, with all failures in the question; a store from before the feature and then a second report; a waiver that becomes void while no item moves, then the other task stops needing the approval (by a setter, by `UpdateProject`), then a restart: it is still void; links after a rejection, an ended task and a removed coordinator; a restart; `taskSizes` in `tests/kube_adapters.rs` and `tests/listener_reconcile.rs`, with a CRD that drops the field and an operator that does not repeat it.
- **T3, client API** (same file, `ws_viewer.rs`): roles, ranges, unchanged values, audit, outdated and missing confirmations, adding a project against a concurrent switch, older requests without `confirm`.
- **T4, tools**: no schema of a coordinator or worker tool names a setting of the table, except the session's own `model` and `effort` and the proposal of project values, and each tool called with one leaves all values as they were (SC-003); `list_queue`; the refusals of FR-028.
- **T5, end to end** (`tests/hold_and_first/settings_e2e.rs`: real orchestrator and linked daemon over sockets, `fake_github`):
  - M1: two coordinators, one merges without approval and the other waits; "required" on a task outlives its cancellation.
  - M2: auto-start for one of two coordinators in one project.
  - M3: a worker starts on its task's model; the task's memory reaches the `DaemonInstance` and the pod's limits, also for a waiting pod.
- **T6, client**: unit tests of the controls and dialogs; `coordinator-settings.spec.ts` with keyboard, touch, operator and viewer; the geometry gate at 390 px; screenshots before and after for each pull request.
- By hand: [quickstart.md](quickstart.md) B.

## Documentation

`docs/user-guide/coordinators.md` gets a section *Settings of a coordinator and of a task* (levels, order, who, when it takes effect), extended in each milestone; *Approval and merge* gets linked tasks, how to lift, and the case that is not caught (FR-037). Milestone 3 says there and in its pull request that the coordinator's worker model and effort now go before the project's. `docs/user-guide/agent-tools.md`: `list_queue`, `list_worker_settings`, refusals. No new page.

## Milestones

One pull request each, with its end-to-end test and its part of the user guide.

1. **M1**: resolver, tables, setters, `task_prs`; approval with linked tasks, preview, confirmation; auto-fix on the resolver; settings view, task dialog, fallback notes (US1, US2, US3, US4).
2. **M2**: the four pace values (US5).
3. **M3**: model and effort in the new order; memory and processor per task (US6, US7).

Until its milestone a setting has no variant in the API and no control.

These are the issue's milestones. tasks.md cuts 1 into M1 (coordinator level) and M2 (task level and linked tasks), 2 is M3, and 3 into M4 (model, effort) and M5 (memory, processor), by the size cap.

## Risks

| Risk | Answer |
|---|---|
| A reader still uses the project's value | the old carriers are removed, so it does not compile |
| Computing links for all tasks at each load | one pass over rows that `Loaded` reads already, plus `task_prs`; measured with 10,000 tasks in T2 |
| The CRD or the operator is older than the orchestrator | the field is missing in the answer or in the status; `not_applied` at the task, and no patch is repeated until the value changes or the orchestrator restarts |
| A confirmation is often outdated on a busy board | it is compared by projects, and by tasks only for a lift, not by the tasks in REVIEW/SHIP |

## Complexity Tracking

None.
