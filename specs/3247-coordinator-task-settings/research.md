# Research: 3247

Each entry: decision, why, what was rejected.

## R1 One resolver for all settings

**Decision**: a pure function in `micold-core`, `resolve(task, coordinator, project, default) -> InForce { value, source }`, used for every setting of the table, `auto_fix` included. `AutoFix::in_force` (#3072) goes away.
**Why**: FR-002 asks for one rule. Today the rule is spread: `AutoFix::in_force`, `KanbanOverride::resolve`, `approval_off`, `daemon_instance::worker_settings::choice`.
**Rejected**: a rule per setting (a second mechanism); a generic registry with dynamic values (loses the types of ranges and choices).

## R2 Storage: two tables of rows, existing columns stay

**Decision**: `coordinator_settings` and `task_settings`, one row per value (data-model.md). An absent row is "no value". `coordinators.auto_fix`, `queue_tasks.auto_fix`, `coordinators.worker_model` and `worker_effort` keep their columns and are read into the same types.
**Why**: no data migration (FR-004); milestones 2 and 3 add a setting without another migration of the values.
**Rejected**: a column per setting and level (nine more columns, three migrations); JSON in one column (two writers of different settings overwrite each other); moving the columns of #3072 into the tables (a data migration).

## R3 Approval of linked tasks

**Decision**: two facts per task instead of one three-way value. `required`: when the owner set it here. `waived`: "not required" for this task, stored with the pull requests that the task had at that moment. "Required" of a group is computed: any linked task, ended or not, has `required`. A lift deletes `required` of all linked tasks in one transaction. Groups are computed at each load from the issue and from `task_prs`.
**Why**: FR-038 lets the task where "required" was set be waived without lifting it for the others; one value cannot hold both. The stored list of pull requests answers "reported after the owner set it" without comparing clocks. A computed group cannot be stale when a task joins or two groups meet.
**Rejected**: a stored group id (has to be merged when a report joins two groups); copying "required" to each new task (a later lift misses copies, and D8 says it is a property of all together); comparing `reported_at` with the time of the waiver (equal timestamps, and `reported_at` is the time of the last report only).

## R4 The links outlive a rejection

**Decision**: a new table `task_prs`, only ever added to, written in the transaction of `PrMonitorStore::register` that links a pull request to a unit of a task. The pull requests of a task are always the union of its rows there and of `Follow::reported`; `starts_anew`, the only place that resets `Follow`, first copies `Follow::reported` into `task_prs` in the same transaction.
**Why**: `Follow` is reset when a task goes back to TODO (`board_store.rs`), and `pr_monitor_units` loses rows when a coordinator is removed; "a link never ends". Written with `register`, there is no moment in which the board can merge a pull request whose link is not known yet.
**Effect**: a pull request that the runtime found for a worker that did not report it links too. That is the strict side.
**Rejected**: `Follow::reported` only until the task has a row (a second report after the upgrade would end the links of the first, so a worker could loosen the approval).
**Limit**: a report from before the upgrade by a task that was rejected before the upgrade is not known. No task had an override of the approval then.

## R5 A stale "not required"

**Decision**: a waiver becomes void when the task has a pull request that is not in the waiver's list and that a task which needs the approval has too. "Needs" is the least fixed point: start with the tasks that need it without this rule, among them those whose waiver is void already, add waived tasks that meet the condition, repeat until nothing is added. Void is stored on the waiver with the other task, and stays until the owner chooses anew: "not required" stores a new waiver, "required" and "default" remove it, and a lift at a linked task removes it too.
**When it is stored**: `settle` finds the waivers that are void now and are not marked. A load only computes the marks: `load` also runs read-only and without the lock. They are stored in two places, both under the board's lock and before the change itself: in `change_beside`, which every change of the board and each setter goes through, and in `projects_store.rs#update` when it changes the approval, which takes `lock_board_in` first for that. A mark that is not stored yet counts as a change, so neither the early return of `change_beside` nor the `still` check of `advance` drops it. Nothing else can make a task stop needing the approval (FR-013), so no void waiver is missed, whichever transaction made it void.
**Why**: FR-038: the task needs the approval "until the owner sets "not required" again", also when the other task no longer needs it. Two waived tasks that share a late pull request must not make each other need the approval, but a chain that starts at a task that needs it must reach both.
**Rejected**: one pass (the result would depend on the order of the tasks); computing it at each load without a mark (the waiver would count again when the owner waives the other task or its coordinator's value changes).

## R6 Confirmation

**Decision**: a read `preview_approval` for four kinds of change (task, coordinator, projects of a coordinator, project) returns what the change reaches. The setter carries it back as `confirm`. Inside its transaction the setter computes the preview again and refuses with `confirmation_outdated` when a change that needs a confirmation has none or names other projects (for a lift: other tasks).
**Why**: FR-014 and FR-012; the list depends on links and other coordinators, which the client cannot compute.
**Rejected**: the client's own list, as `ProjectKanbanGroup.tsx` does today (it lists all tasks in REVIEW/SHIP of the project, also those with a value of their own); a token of a stored preview (state to expire).
**Exception**: `UpdateProject` with `require_approval` has no `confirm`, so older clients work as before. It reaches exactly the project it names.

## R7 Adding a project

**Decision**: the approval of the coordinator is read and the project list written in one transaction, which locks the coordinator's row first; the setter of the approval locks the same row. In PostgreSQL with `SELECT … FOR UPDATE`; SQLite has one writer.
**Why**: the edge case "an operator adds a project while the owner switches".

## R8 When a merge counts as sent

**Decision**: the claim in `merge_gate.rs#claim` reads the value in force inside the board transaction. `send` reads it once more directly before the request, beside its check of the claim's age, and ends the claim when the approval is required now and the decision is the runtime's own (`DecisionKind::Auto`); a merge that the owner approved goes out. `claim` stores the source of the value with the decision (`task_decisions.approval_source`), and `record` writes that one into the audit, whatever the value is by then.
**Why**: FR-015: the claim and the request are at most 20 s apart. After the second read only the request itself is left.
**Rejected**: holding the transaction open during the GitHub request (blocks the board).

## R9 Pace per coordinator and project

**Decision**: `Limits` stays the project's and keeps the phase limits, `return_overflow`, `fast_path_label` and `no_checks_green`. The four values move out of it into a new type `Pace`; `KanbanOverride::resolve` gives both, and the board carries only `Limits`. `apply_to` gets the task's limit of failed attempts, `ReviewClock::is_due` the hours, `auto_start_target` reads `auto_start` and `max_waiting_in_plan` from the `Candidate`. `waiting_in_plan` does not change.
Two more readers take `Item.max_ci_bounces`: what a returned worker is told (`board.rs`, `max_ci_bounces` beside `bounces`) and `Loaded::moved` in `board_store.rs`, which cuts `failure_log` to that length for the question. `list_queue`'s `rules` and `ProjectBoard.rules` show the project's own `Pace`.
**Why**: `Limits` without the fields makes a forgotten reader a compile error.
**Rejected**: a copy of `Limits` per coordinator (would make the phase limits look like a coordinator's).

## R10 Model and effort

**Decision**: `choice` takes the task's, the coordinator's and the project's values and the default of Settings apart, resolves each with R1 and refuses a named one only when the task or the project has a value and it differs from the one in force. `create_worktree` and `create_session` pass the coordinator's values, which `keeps_project_value` leaves out today.
**Why**: FR-027, FR-028. Model and effort are not part of a pod's hash, so no pod changes.

## R11 Memory and processor

**Decision**: the task's sizes are an optional field `taskSizes` of the `DaemonInstance` resource. One pure function lays them over the project's `WorkerSettingsSpec`. The operator does it where it reads the project's values (`executor.rs`, `project_values`), so the pod, its hashes and `worker.toml` see one result; the orchestrator does it on the `Cluster` of one worker, after `Cluster::read` has noted the project's own values. A new `InstanceApi::set_task_sizes` patches the resource. The driver of a worker keeps in memory the value that the API server took last and patches when the stored one differs; a changed value wakes it, and after a restart it patches once.
**Why**: everything #2996 does for a project's value follows by itself: the next pod gets it, a running one stays, a waiting one is asked for again, a killed one restarts after its turn. The first patch after a restart covers a crash between the store and the patch.
**Checked in the code**: `reconcile.rs#plan` updates the workload of a worker whose pod is not placed whenever the hash of the values differs, without a turn (test `a_pod_that_is_not_placed_gets_the_template_and_values_of_now_without_a_slot`). The orchestrator's role may patch `daemoninstances` (`provisioner-crd-rbac.yaml`), and `set_worker_settings` patches one field of the spec already. `IMMUTABLE_RULE` of the CRD does not compare a field it does not name, so the patch is accepted; its message and the test `the_immutability_rule_covers_every_field_but_suspended` have to name `taskSizes`, and a new rule keeps it to workers.
**Too old**: a CRD without the field drops it from the patch and the answer shows that, as `set_worker_settings` finds out today. An operator that does not know it does not repeat it in the status (`status.taskSizes`), although it has seen that generation. Both give `not_applied`. The hash that a daemon reports cannot tell this: it also differs while a value waits for the next pod.
**Rejected**: a `WorkerSettings` object per task (a second object to clean up and to keep in step with the project's); writing the pod directly (the operator would replace it); comparing with the resource at each look (one more read of the cluster per worker and look, and a patch each time under an old CRD).

## R12 Source of the project's approval

**Decision**: a registered project's `require_approval` always counts as the project's value; the installation default "required" holds for a project that is not registered.
**Why**: the column is `NOT NULL DEFAULT 1`, so "never set" cannot be told from "required", and changing that would be a data migration. The values are the same.

## R13 Where the controls are

**Decision**: a desk view `settings`, opened from the coordinator's overflow menu in every layout, for the coordinator; a dialog opened by a *Settings* button on the card for a task. Both use one component per setting with `ChoiceGroup`, which shows all choices at once.
**Why**: "What has no column or tab in a layout is a view from the overflow menu" (`docs/development/ui-design-rules.md`, *Coordinator desk*), so no new tab is needed. `ChoiceGroup` takes one press less than `SelectField` (SC-004).
**Rejected**: a fourth desk tab (changes the approved layout); all controls on the card (up to six per card, against R-PRIN-1 and R-CARD-1).
**Decided** (user, 2026-12-30): the button on the card, not an item in the card's menu (one press more everywhere) and not the controls on the card. It deviates from `R-CARD-1`; SC-004 allows four presses on a phone.
