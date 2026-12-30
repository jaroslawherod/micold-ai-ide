# Data model: 3247

## Storage

Migration `<next free>_task_settings.sql` in `crates/micold-orchestrator/migrations/{postgres,sqlite}/` (new, milestone 1). It creates the tables and adds `task_decisions.approval_source` (`TEXT`, null: decided before the upgrade or by the owner). It changes no value.

| Table | Columns | Meaning |
|---|---|---|
| `coordinator_settings` | `tenant_id`, `coordinator`, `setting`, `value TEXT NOT NULL`; key: the first three | one coordinator value; no row: none |
| `task_settings` | `tenant_id`, `task`, `setting`, `value TEXT NOT NULL`; key: the first three | one override; no row: none |
| `task_prs` | `tenant_id`, `task`, `pr`; key: all | a pull request (`PrFacts::key`) of a task, never deleted; with `Follow::reported` all of the task's pull requests (R4) |

Milestone 3 adds `worker_pods.model_source` and `effort_source` (`TEXT`, null: read from `model_of_project` and `effort_of_project` as before).

Rows are not deleted when a coordinator is removed or a task ends. A rejection to TODO keeps them.

| `setting` | Task | Coordinator | `value` |
|---|---|---|---|
| `approval` | yes, see below | `required`, `not_required` | |
| `max_ci_bounces` | yes | yes | whole number, 1 to 20 |
| `auto_start` | no | yes | `on`, `off` |
| `max_waiting_in_plan` | no | yes | whole number, 1 to 100 |
| `review_reminder_hours` | no | yes | whole number, 1 to 720 |
| `model`, `effort` | yes | columns `worker_model`, `worker_effort` | as those columns |
| `memory` | yes | no | bytes |
| `cpu` | yes | no | millicpus |
| `auto_fix` | column | column | as in #3072 |

The ranges are the constants of `kanban.rs`; memory and processor use `WorkerLimits`. A stored value that cannot be read counts as absent and is logged. For the approval it counts as `required`.

A task's approval has up to two rows: `approval_required` with the time it was set (Unix milliseconds) and `approval_waived` with JSON `{ prs, void_by? }`: the task's pull requests at that moment and, once it is void, the other task (R5).

## Core types (`crates/micold-core/src/coordination/settings.rs`, new)

- `Source`: `Task`, `LinkedTask { id, title }`, `Coordinator`, `Project { identity }`, `Installation`.
- `InForce<T>`: `value: T`, `source: Source`.
- `resolve(task: Option<T>, coordinator: Option<T>, project: Option<T>, default: T) -> InForce<T>`.
- `TaskSetting`, `CoordinatorSetting`: one variant per setting that has the level, with its typed value. A setting without a level has no variant there, so a request for it cannot be parsed (FR-001).
- `TaskSettings`, `CoordinatorSettings`: the values of one task or coordinator, each `Option`.
- `CoordinatorSettings::auto_fix`: `Some(false)` for off, `None` for on (FR-019).

## Approval (`crates/micold-core/src/coordination/settings/approval.rs`, new)

Input per task, ended ones too: id, title, project, coordinator, issue, pull requests, `required`, `waived` with its list and `void_by`; the coordinator values; the projects' values. Output: `InForce<Approval>` per task, and the waivers that became void with the other task of each.

1. **Groups**: tasks of one project with the same issue or a common pull request, joined transitively.
2. **Base**, first match:
   - `waived` is set and not void: not required, source this task;
   - a task of the group has `required`: required, source the earliest (then smallest id); it is `Task` when that is the task itself;
   - `waived` is void: required, source `void_by`;
   - `resolve(None, coordinator, project, required)`.
3. **Void waivers** (R5): repeat until nothing changes: a waiver of a task that has a pull request which is not in its list and which a task that is required has too becomes void, `void_by` that other task (the earliest created). The task is then as in case 2.

A load only computes step 3. `settle` stores what it found, in `change_beside` and in `projects_store.rs#update`, under the board's lock and before the change that the transaction makes (R5). So a waiver stays void when the other task no longer needs the approval.

**Changes** (owner only):

| Choice at task T | Effect |
|---|---|
| required | T gets `required` (kept if it has one), loses `waived` |
| not required | T gets a new `waived` with its pull requests of now, not void; `required` stays where it is |
| default, T has a waiver that is not void | T loses `waived` |
| default, T shows required for the group or by a void waiver (a lift) | all tasks of the group lose `required` and their void waivers; waivers that are not void stay |
| default otherwise | nothing |

The choice shown: `required` when the value comes from a task (a `required` of the group or a void waiver); `not_required` with a waiver that is not void; else `default`. A request for the choice that is shown changes nothing; so "required" at a task that shows it through a linked task does too.

**Preview** of a change: the values before and after are computed with the same function, after `settle`. `projects`: those the change reaches. `tasks`: open tasks in REVIEW/SHIP that become not required; for a lift, all open tasks that do, in any phase. `no_checks_green`: the projects reached that have it. `needs_confirm`: a task becomes not required; or the coordinator is `not_required` in a project where it was not; or a project is added to a `not_required` coordinator; or a lift.

## Changed types

- `Facts::approval_off` (core) is filled from the task's value in force; its readers stay.
- `Loaded` (`board_store.rs`): `settings` per coordinator and the approval of each task replace `auto_fix` and `approval_off`.
- `StoredTask`: `settings: TaskSettings`.
- `Limits` loses the four values of milestone 2, new `Pace` has them (R9). `Item`: `max_ci_bounces: u32`. `Candidate`: `auto_start: bool`, `max_waiting_in_plan: u32`. `ReviewClock::is_due` takes hours.
- `WorkerSession::of_project` becomes the `Source` of model and effort.
- `DaemonInstanceSpec`: `task_sizes: Option<TaskSizes { memory, cpu }>`, optional in the CRD, for a worker only. `DaemonInstanceStatus`: the same field, what the operator read.
- `InstanceApi::set_task_sizes(name, Option<TaskSizes>)`; `SettingsOfWorker` also gives the sizes for a new instance.

## Audit

| Action | Subject | Detail |
|---|---|---|
| `coordinator.setting_set` | coordinator id | `setting=max_ci_bounces before=none after=5` |
| `task.setting_set` | task id | the same; a lift adds `lifted=<task>,…` |
| `coordinator.auto_fix_set`, `task.auto_fix_set`, `coordinator.choices_set` | as today | as today |
| `item.merged` without an approval | task id | today's text, then `source=coordinator` (or `task`, `project:<identity>`, `installation`), as stored with the decision |

Written in the transaction of the change (`coordinator.choices_set` as today, after it); none for a refusal or an unchanged value (FR-009).
