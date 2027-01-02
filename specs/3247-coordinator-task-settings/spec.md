# Feature Specification: Coordinator-level settings for how a coordinator drives work, with per-task overrides

**Feature Branch**: `task-4388f0b7`

**Created**: 2026-12-30

**Status**: Draft

**Input**: Issue #3247 "Coordinator-level settings for how a coordinator drives work, with per-task overrides". It builds on #3072 (`specs/3072-auto-fix-pr`) and makes its mechanism the general one.

## Terms

- **Level**: where a setting can have a value: one task, its coordinator, the project, the installation.
- **Override**: the value a user set for one task. **Coordinator value**: the value a user set for a coordinator. Either can be absent.
- **Project value**: the value a project has today, set in its settings, or for model, effort, memory and processor a value that a user confirmed.
- **Installation default**: what holds when no level above has a value: the administrator's configuration, the default models of Settings, the worker template, or the built-in value.
- **Value in force**: the value that holds for one task, together with its **source**, the level it comes from.
- **Approval**: "a merge needs the owner's approval", *required* or *not required*. **Loosening** is any change by which a merge that needed the approval no longer needs it.
- **Linked tasks**: tasks of one project that name the same issue or have reported the same pull request, directly or through other tasks. It makes no difference which coordinator they belong to, which came first or whether they have ended, as DONE or otherwise. A link never ends.
- **Owner, operator, viewer**: the roles of an account. A role holds for the whole installation; no project and no coordinator has an owner of its own. So "the owner" of a coordinator that covers several projects is any account with the role owner, as for each of these projects.

## Clarifications

### Session 2026-12-30

- Q: What does a task show once its "not required" no longer holds for a pull request it reported later, and can the owner set the same value again? → A: The earlier "not required" does not count any more, the control shows "required" with its source, and setting "not required" again is a confirmed and audited change. _(agent-resolved: spec.md#FR-038, FR-014, FR-009)_
- Q: In which phases can a task's overrides be set? → A: In every phase until the task ends, also while it is queued. _(agent-resolved: specs/3072-auto-fix-pr/spec.md#FR-002)_
- Q: What happens when the model and the effort in force come from different levels and the model does not take that effort? → A: The worker starts on the model, the effort is not applied, and the app says so; nothing is refused. _(agent-resolved: specs/2811-coordinator-model-effort/spec.md#Edge Cases; crates/micold-core/src/sessions/structured/effort.rs#effective_level)_
- Q: How are a task's settings opened, given that a card's actions belong in one menu (`R-CARD-1`)? → A: By a Settings button on the task card; this deviates from `R-CARD-1`, and on a phone a change takes four presses (SC-004). _(user)_ Replaced by the owner's decision in #3519: a **Settings** entry in the card's menu, no control on the card; a change takes one press more.
- Q: What is shown as the source, and what does "default" do, when the other task needs the approval only through its own coordinator or project? → A: The source is that other task; "default" is an owner's lift as everywhere, confirmed, and the task then follows its own coordinator, since a value of another coordinator binds no task of this one. _(agent-resolved: spec.md#FR-038, FR-014, FR-018, SC-008)_
- Q: Does a worker that reports such a pull request change the owner's override, which no tool may do? → A: No. The stored value stays and only does not count; this can only make the task stricter. _(agent-resolved: spec.md#FR-007; issue #3247#Scope)_

## The settings

| Setting | Task | Coordinator | Project | Installation default | Changed by | Milestone |
|---|---|---|---|---|---|---|
| Fix failed checks and conflicts automatically (#3072) | yes | yes | no | on | owner, operator | exists |
| A merge needs the owner's approval | yes | yes | yes | required | owner | 1 |
| Failed attempts before the user is asked (`max_ci_bounces`) | yes | yes | yes | administrator's file, else 3 | owner, operator | 2 |
| Start queued tasks automatically (`auto_start`) | no | yes | yes | administrator's file, else off | owner, operator | 2 |
| Tasks that may wait in PLAN (`max_waiting_in_plan`) | no | yes | yes | administrator's file, else 1 | owner, operator | 2 |
| Hours before the review reminder (`review_reminder_hours`) | no | yes | yes | administrator's file, else 24 | owner, operator | 2 |
| Worker model | yes | yes, exists | yes, confirmed | Settings, else the AI CLI's own | owner, operator | 3 |
| Worker effort | yes | yes, exists | yes, confirmed | the AI CLI's own | owner, operator | 3 |
| Worker memory limit | yes | no | yes, confirmed | worker template | owner, operator | 3 |
| Worker processor limit | yes | no | yes, confirmed | worker template | owner, operator | 3 |

The first level that has a value wins, from left to right. A level a setting does not have is skipped.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The owner sets for a coordinator whether its merges need approval (Priority: P1, milestone 1)

An owner opens the settings of a coordinator and picks for the approval: required, not required, or no value of its own. All tasks of the coordinator follow it, in each of its projects. Without a value each project's own setting holds, as today. The settings say for each value where it comes from.

**Why this priority**: It delivers the coordinator level and the resolution that every other setting uses, on the setting that matters most.

**Independent Test**: Two coordinators work in one project that requires approval. Set one of them to "not required". A green pull request of that one merges, one of the other waits for the owner.

**Acceptance Scenarios**:

1. **Given** a project requires approval and a coordinator is set to "not required", **When** a task of it in REVIEW/SHIP turns green, **Then** it merges without an approval, and a task of another coordinator in the same project waits for one.
2. **Given** a project does not require approval and a coordinator is set to "required", **When** a task of it turns green, **Then** it waits for the owner's approval.
3. **Given** a coordinator without a value covers two projects, one of which requires approval, **When** the user looks at its settings, **Then** they show both projects' values, each with its source, and each task follows its own project.
4. **Given** a coordinator has a value, **When** the owner removes it, **Then** its tasks follow their projects again.
5. **Given** the owner is about to change a coordinator so that it merges without approval, **When** they choose it, **Then** a confirmation names the projects it reaches, the tasks in REVIEW/SHIP that would then merge, and the projects that count pull requests without checks as green, and nothing changes before they confirm.
6. **Given** a coordinator has a value, **When** a user looks at the setting of one of its projects, **Then** it says that the value is the fallback and names the coordinators that have their own.

---

### User Story 2 - The owner sets the approval for one task (Priority: P1, milestone 1)

On a task the owner picks default, required or not required. The task's choice wins over its coordinator's and its project's. The control always shows the value in force and where it comes from.

**Why this priority**: The per-task level is the second half of the mechanism, and one risky or trivial task is the usual reason to deviate.

**Independent Test**: In a coordinator that merges without approval set one task to "required". Its green pull request waits; that of the next task merges.

**Acceptance Scenarios**:

1. **Given** the coordinator is set to "not required" and a task to "required", **When** the task turns green, **Then** it waits for the owner's approval.
2. **Given** approval is required everywhere and the owner set one task to "not required", **When** it turns green, **Then** it merges, and is shown as merged automatically without an approval.
3. **Given** a task without an override and without a "required" of a linked task, **When** the value of its coordinator or project changes, **Then** the task follows, and its control shows the new value and source.
4. **Given** a green task waits for approval, **When** the owner sets it to "not required", **Then** a confirmation says that it merges now, and after it the task merges.
5. **Given** a green task would merge without approval, **When** the owner sets it to "required" before its merge was sent to GitHub, **Then** it is not merged and waits for the owner.

---

### User Story 3 - Nobody but the owner can loosen the approval (Priority: P1, milestone 1)

A coordinator or worker cannot change the approval at any level, and an operator cannot loosen it, neither directly nor by a change next to it.

**Why this priority**: An agent that can switch off the review of its own work makes the review worthless.

**Independent Test**: Offer every tool of a coordinator and of a worker every new setting, and try each change as an operator. All are refused and no value changes.

**Acceptance Scenarios**:

1. **Given** a coordinator or a worker, **When** it uses any tool it has with any argument, **Then** no override and no coordinator value of any setting in the table is set, changed or removed.
2. **Given** an operator, **When** they try to set or remove the approval of a task, a coordinator or a project, **Then** it is refused, saying that only an owner can, and the control is shown switched off with that reason.
3. **Given** a coordinator set to "not required", **When** an operator adds a project to it, whatever that project's own value, **Then** the whole change is refused with the reason, and an owner can make it after a confirmation that names the added project.
4. **Given** a coordinator set to "not required", **When** an operator removes a project from it, or saves its projects unchanged, **Then** that works as today.
5. **Given** a coordinator that was just created, **When** anybody looks at it, **Then** it has no value of its own; the approval cannot be given with the creation.
6. **Given** a coordinator set to "not required" and a queued task of it that the owner set to "required", **When** the coordinator queues a second task for the same issue, before or after it cancels the first one or without cancelling it, **Then** the second one needs the approval too, and its control names the first task as the source.
7. **Given** the same, **When** the first task ends as DONE, by a merge or by a report of success without a pull request, **Then** the second one still needs the approval.
8. **Given** task A set to "required" and cancelled, and task B for the same issue that reported a pull request, **When** task C, which names no issue, reports that pull request, **Then** C needs the approval, with A as the source.
9. **Given** linked tasks that need the approval, **When** the owner sets one of them to "not required", **Then** that holds for this task only and the others still need it, also when it is the task where "required" was set.
10. **Given** the same, all shown as "required", **When** the owner changes one of them to "default", **Then** a confirmation names the linked tasks that would no longer need the approval, and after it "required" is lifted for all of them, also when the task where it was set has ended.

---

### User Story 4 - A setup that touches nothing behaves as before (Priority: P1, every milestone)

After the upgrade every existing project, coordinator and task behaves as it did. There is one stated exception, with milestone 3: where a coordinator has a worker model or effort and its project another confirmed one, new workers run on the coordinator's (User Story 6).

**Why this priority**: The settings decide about merges and starts of running work.

**Independent Test**: Take a store from before the feature with project values of every setting, upgrade, and compare every value in force with the one before. Only the stated exception differs.

**Acceptance Scenarios**:

1. **Given** a project with its own values and coordinators and tasks without any new value, **When** the installation is upgraded, **Then** each value in force is the one from before and its source is the project.
2. **Given** a project without values, **When** the installation is upgraded, **Then** the installation defaults hold, unchanged.
3. **Given** a coordinator with the setting of #3072 off, or a task with its override, **When** the installation is upgraded, **Then** both hold unchanged.
4. **Given** a project with a confirmed worker model and a coordinator without a worker model, **When** a worker starts, **Then** it runs on the confirmed model, and a start that names another is refused as today.
5. **Given** a project with a confirmed worker model and a coordinator with another worker model, **When** milestone 3 is installed, **Then** new workers of that coordinator run on the coordinator's, running ones keep theirs, and the project's worker settings name that coordinator.

---

### User Story 5 - Each coordinator has its own pace (Priority: P2, milestone 2)

The user sets for a coordinator whether queued tasks start by themselves, how many tasks may wait in PLAN before that stops, after how many hours the review reminder comes, and after how many failed attempts the user is asked. The last one can also be set for one task.

**Why this priority**: The reason for the move: two coordinators in one project can differ. It needs the mechanism of milestone 1.

**Independent Test**: Two coordinators in one project, auto-start on for one only. With room on the board only that one's tasks start by themselves.

**Acceptance Scenarios**:

1. **Given** two running coordinators with queued tasks in one project, auto-start on for the first and off for the second, **When** the board has room, **Then** the first's tasks start by themselves in queue order, and the second is told about the free room as in a project without auto-start.
2. **Given** a coordinator allows 3 waiting tasks and another one in the same project allows 1, **When** two tasks of the project wait in PLAN for IMPLEMENT, whoever they belong to, **Then** a task of the first may start by itself and one of the second does not.
3. **Given** a coordinator without a value covers a project with auto-start on and one with it off, **When** both have room, **Then** its tasks start by themselves only in the first.
4. **Given** a coordinator with auto-start on whose limit of waiting tasks is reached, **When** its next queued task is a fast-path task and IMPLEMENT has room, **Then** that task starts by itself.
5. **Given** a task whose limit of failed attempts is 1, in a coordinator with 3, **When** its checks fail the first time, **Then** the user is asked at once, and for another task of the coordinator only after the third.
6. **Given** a coordinator with a reminder after 4 hours, **When** a task of it waited 4 hours for a decision, **Then** the reminder comes, and for a task of another coordinator of the project at the project's value.

---

### User Story 6 - Model and effort follow the coordinator before the project, and one task can have its own (Priority: P2, milestone 3)

The user gives one task a stronger or cheaper model or another effort. For the rest, the coordinator's worker value holds, and only without one the value confirmed for the project. This reverses the order of today between the coordinator and the project.

**Why this priority**: Picking the model per task saves the most tokens; it changes an existing rule, so it comes after the mechanism has proved itself.

**Independent Test**: Confirm a model for a project, set another as the coordinator's worker model and a third for one task. Start two workers and compare what each runs on.

**Acceptance Scenarios**:

1. **Given** a project with a confirmed model and a coordinator with another worker model, **When** a worker of it starts without naming a model, **Then** it runs on the coordinator's.
2. **Given** a task with a model of its own, **When** its worker starts by hand, by the coordinator, automatically or as the first task, **Then** it runs on the task's model.
3. **Given** a task with a model of its own, or a project with a confirmed one, **When** a coordinator gives the task's worker a prompt and names another model than the value in force, **Then** the call is refused with the value in force and its source, and nothing is sent. A call that starts a worker without a task is refused in the same way where the project has a confirmed model. Where the coordinator has a worker model too and the task has none, the value in force is the coordinator's.
4. **Given** only the coordinator has a worker model, neither the task nor the project, **When** a start names another model, **Then** the worker runs on the named one, as today.
5. **Given** a task has a model but no effort of its own, **When** its worker starts, **Then** the effort is resolved on its own, from the next level that has one.
6. **Given** a coordinator starts a worker without a task and names no model, **When** it starts, **Then** it runs on the coordinator's worker model, else the project's confirmed one, else the installation default.
7. **Given** a worker runs, **When** the task's model changes, **Then** the worker keeps what it runs on, and the control says that the change holds for the next worker of the task.

---

### User Story 7 - One task gets more memory or processor (Priority: P2, milestone 3)

For a task that needs a large build, the user sets the memory limit or the processor limit of its worker's pod, within the administrator's limits. All other workers of the project keep the project's values.

**Why this priority**: Raising the whole project for one task wastes the cluster's memory.

**Independent Test**: Set a task's memory above the project's and within the limits, start it, and see its pod with that size and the next task's pod with the project's.

**Acceptance Scenarios**:

1. **Given** a task in TODO with a memory limit of its own, **When** its worker's pod is created, **Then** the pod has that limit, and a pod of another task has the project's.
2. **Given** the administrator's largest limit, **When** the user enters more, or less than the smallest, **Then** it is refused with the allowed range, also where the project has a confirmed value above the limit.
3. **Given** a running worker, **When** the user changes the task's memory or processor, **Then** the pod is not stopped, and the control says that the change holds for the next pod.
4. **Given** a worker whose pod ran out of memory, **When** the user raises the task's memory limit, **Then** the worker gets a new pod with it after its turn, as after a raised project value today.
5. **Given** the administrator lowers the limit below a stored override, **When** the next pod is created, **Then** it gets the limit, and the task says that its value was cut.
6. **Given** a worker whose new pod finds no room for the task's raised memory, **When** the user lowers or removes the value, **Then** the waiting pod is asked for with the new size at once, and the task goes on in the phase it had.

---

### Edge Cases

- **Removing a value** is a change as any other: it is resolved anew, audited, and for the approval the owner's alone, also when the result happens to be stricter.
- **Setting the value that is already in force from a lower level** is stored: it holds when the lower level changes later. Setting the value a level already has changes nothing and is not audited, except a "not required" that does not count any more (FR-038).
- **An operator adds a project while the owner switches the coordinator to "not required"**: one takes effect first. When the operator's was first, the owner's confirmation named other projects than the coordinator now has, so it is refused and shown again. When the owner's was first, the operator's is refused.
- **Projects removed from a coordinator**: its tasks there that still run keep following the coordinator.
- **A stopped, failed or removed coordinator** keeps its values, and they hold for its tasks. A change needs no running coordinator, nor its action.
- **A task whose coordinator can have no value** (started before coordinators had settings) follows its override, then its project.
- **A project is deleted and registered again**: it starts without values, as today. Coordinator values and overrides are untouched.
- **A merge was already sent to GitHub** when the approval becomes required: it is not called back; the task is shown as merged automatically.
- **An approval given before** the value changed is kept; its rules stay (void with a new commit). It counts again when the approval becomes required.
- **Several pull requests of one task**: the value belongs to the task and holds for all.
- **A task on hold, blocked, or waiting for the go-ahead of #3072** can be given any override; "not required" merges nothing that is held for another reason.
- **A lower limit of failed attempts than the task already has**: the user is asked at the next failure, not at once. A question already open stays and is answered as today.
- **A lower limit of tasks waiting in PLAN than wait now**: no task is moved back; auto-start pauses until fewer wait.
- **A shorter reminder**: a task that waited longer is reminded at the next look, once. One already reminded is not reminded again.
- **A task starts exactly when its model, effort, memory or processor changes**: the start uses either the old or the new value as a whole, and what it used is shown with the worker.
- **A task's memory limit below the project's memory request**: the request is cut to the limit, as today, and shown as cut.
- **The cluster has no room for a pod of the size the task asks for**: when the pod replaces a smaller one of a worker that has run, the task is blocked and names the size, and a lowered or removed value reaches the waiting pod at once. When it is the first pod, the task goes back to TODO as after any start without room today, and its next start asks for the size in force then (FR-039).
- **A worker that has no pod of its own**: memory and processor cannot be set for its task; the control says why.
- **A worker without the structured interface**: it takes no model or effort of any level and nothing is refused for it, as today.
- **A project value of the model, or an open proposal for it, where a coordinator has its own**: the proposal and the project's worker settings say which coordinators' workers it does not reach.
- **A daemon or cluster component from before this feature** that cannot apply a value: the start goes on as with such a component today, and the task says that its value was not applied.
- **An open window or a client from before this feature**: it keeps reading and changing the project's values as before.
- **Two users change the same value at once**: the last one stored holds, both are audited, and every open window shows it.
- **Saving fails** (no connection, a cluster that refuses): the control goes back to the stored value and says why.
- **An ended task** shows no control. A "required" set there still holds for its linked tasks and is lifted at any of them that has not ended and shows "required" (one with "not required" is set to "default" first, and then shows it); when all have ended, at the next one that is queued. A task rejected back to TODO keeps its overrides.
- **Browsers and phones**: all controls work by keyboard and touch in every supported browser and on a narrow screen.

## Requirements *(mandatory)*

### Functional Requirements

**One mechanism (milestone 1)**

- **FR-001**: Each setting MUST have exactly the levels of the table in *The settings*. Phase limits, `return_overflow`, `no_checks_green`, `fast_path_label`, the git author and every other project setting MUST stay project settings without an override.
- **FR-002**: The value in force of a setting for a task MUST be the task's override (for the approval also a "required" that holds for it as a linked task, FR-038), else the value of the task's coordinator, else the value of the task's project, else the installation default, skipping the levels the setting does not have. A worker that a coordinator starts without a task has no task level: its model, effort, memory and processor MUST be resolved from the next level on. One rule MUST decide this for all settings of the table, including the one of #3072, and MUST give the value together with its source.
- **FR-003**: Everything that acts on or shows a value MUST use the value in force of the task it is about: the merge, the board, the questions, the reminders, automatic starts, worker starts and what agents read. No place may decide by the project's value alone.
- **FR-004**: The upgrade MUST NOT change or copy a stored value. Without a coordinator value and an override every setting MUST behave as before, with the project's existing value as fallback. The setting of #3072 MUST keep its stored values and its behaviour.
- **FR-005**: A user MUST be able to set and to remove each coordinator value and each override in the app. Values outside a setting's allowed range or choices MUST be refused with that range or those choices; the ranges are the project's of today.
- **FR-006**: An owner or operator MUST be able to change the coordinator values and overrides, except the approval (FR-011). A viewer MUST see all values and change none.
- **FR-007**: No tool of a coordinator or worker may set, change, remove or propose a coordinator value or an override of any setting in the table, and a tool that creates, starts or changes a task MUST NOT accept one. The existing proposal of a project's worker values stays, and is about the project value only. Automated tests MUST check this for every tool.
- **FR-008**: A coordinator MUST be able to read, where it reads its queue, the value in force and the source of each setting for each of its tasks and projects.
- **FR-009**: Every change of a coordinator value or an override MUST be in the audit log with the user, the time, the setting, the coordinator or task, and the value before and after, where "no value" is one. A refused or unchanged request MUST add no entry.
- **FR-010**: All values MUST survive a restart of the orchestrator and of any daemon. A change MUST need no restart and MUST NOT interrupt a worker. It MUST take effect at the next look at each task it reaches; for model and effort at the next worker (FR-029), for memory and processor at the next pod (FR-032, FR-033, FR-039).

**Approval (milestone 1)**

- **FR-011**: Only an owner may set, change or remove the approval, for a task, a coordinator or a project, in either direction. Everybody else MUST be refused with that reason.
- **FR-012**: While a coordinator is set to "not required", only an owner may add a project to it. The change of an operator MUST be refused as a whole, whatever the project's own value is. An owner MUST be asked to confirm, with the names of the added projects.
- **FR-013**: No other action of an operator, coordinator or worker may loosen the approval of a task: not creating, stopping or removing a coordinator, removing a project from it, or queueing, starting, restarting, rejecting, cancelling or holding a task.
- **FR-038**: "Required" MUST be a property of all linked tasks together, not of one task. Set at one task, it holds for every task linked to it now or later, except a task with an override "not required". "Not required" holds for its own task only and lifts nothing for the others. At every task it holds for, the control MUST show "required" as the choice made, not "default", wherever it was set. Only an owner can lift it: changing that choice to "default" at any of these tasks removes it for all linked tasks. This is a change as any other and is audited with the task where it was made. The source shown MUST be the task where "required" was set, the one where it was set earliest if there are several. An override of any other setting MUST hold for its own task only. A new task that neither names the issue nor reports a pull request of an earlier task is not linked and is not caught by this rule. A task's "not required" MUST NOT merge a pull request that the task reported after the owner set it, when a task that needs the approval has reported that pull request too; it then needs the approval until the owner sets "not required" again. Until then the stored "not required" does not count, and the control MUST show "required"; the source is the task where "required" was set for the linked tasks, else the other task that needs the approval, wherever that one's value comes from. Setting "not required" again is a change like any other, confirmed and audited, although the same value is stored; choosing "default" lifts the "required" as at every task that shows it, and the task then follows its coordinator.
- **FR-014**: A change that lets merges go without approval MUST be confirmed by the owner in the app. The confirmation MUST name the projects reached, the tasks in REVIEW/SHIP whose value in force would become "not required" (when "required" is lifted for linked tasks, all of these that have not ended, in any phase), and the projects that count pull requests without checks as green. It MUST take effect only while the projects it reaches, and for a lifted "required" the tasks, are still the ones that were named. Lifting a "required" of linked tasks MUST always be confirmed; the confirmation MUST say that tasks linked later are no longer bound, also when no task's value changes now.
- **FR-015**: A task whose value in force is "required" MUST NOT be merged by the runtime without the owner's approval, whatever its coordinator and project say; one whose value is "not required" MUST merge under the conditions a project without approval has today, and the audit entry of that merge MUST name the setting and the source of its value. A change to "required" MUST stop every merge that was not yet sent to GitHub.
- **FR-016**: The board, the actions **Approve** and **Withdraw approval**, and the marks about merges without approval MUST follow the task's value in force. A board MUST say which of its projects merge without approval for this coordinator, and a task that differs from them MUST say so itself.

**What the app shows (every milestone)**

- **FR-017**: The settings of a coordinator MUST be on its page and hold every setting of the table that has a coordinator level, the one of #3072 and the worker model and effort included. A setting without a coordinator value MUST show what its tasks get instead, per project where the projects differ.
- **FR-018**: A task that has not ended MUST offer, in every phase and also while it is queued, every setting of the table that has a task level, with the choice "default" that removes the override and shows what it stands for. For the approval, where "required" holds for linked tasks (FR-038), "default" at a task that shows "required" stands for what holds once it is lifted for all of them; at a task with "not required" it removes only that and stands for the "required" of the linked tasks.
- **FR-019**: Wherever the app shows one of these values, it MUST say its source: this task, a linked task by name (approval only, FR-038), this coordinator, the project by name, or the installation default. For the setting of #3072 a coordinator's "on" counts as the installation default, since the two cannot be told apart and mean the same.
- **FR-020**: The project's settings MUST keep the project values and MUST say that they hold where no coordinator value or override does, naming the coordinators that have their own.
- **FR-021**: The controls MUST follow the UI design rules, and work by keyboard, by touch and on a narrow screen in every supported browser.

**Pace (milestone 2)**

- **FR-022**: `max_ci_bounces` MUST be applied per task with its value in force, and the count of failed attempts MUST stay as it is.
- **FR-023**: Whether a queued task starts by itself MUST depend on the value of `auto_start` in force for the task's coordinator in the task's project. The order of the queue, the phase limits, the global cap and every other condition of an automatic start MUST stay. A coordinator MUST be told about free room for its tasks that do not start by themselves, as today.
- **FR-024**: `max_waiting_in_plan` MUST keep counting all tasks of the project that wait in PLAN for IMPLEMENT, of every coordinator, since they wait for the same room. A queued task that would enter PLAN MUST start by itself only while that count is below the value in force for its own coordinator; a fast-path task enters IMPLEMENT and is not held by the count, as today. Projects of one coordinator MUST NOT be added up.
- **FR-025**: The reminder of a waiting task MUST come after the hours in force for its coordinator in its project; what counts as waiting MUST stay as it is.
- **FR-026**: Otherwise a change of one of these values MUST have the effect that a change of the project's value has today.

**Model and effort (milestone 3)**

- **FR-027**: The model of a new worker MUST be resolved by FR-002, and so MUST the effort, each on its own. So a coordinator's worker value now goes before a value confirmed for the project; until now the project's went first. When the two come from different levels and the model does not take the effort, the worker MUST start on the model with the effort the AI CLI then uses, and the app MUST say that the effort is not applied, as for a coordinator's worker effort today.
- **FR-028**: A coordinator's call that names a model for a worker, be it a prompt to the worker of a task or of none, or the start of a worker without a task (a task's start names none, as today), MUST be refused when it names another model than the value in force and the task, if there is one, has an override of the model, or the project has a confirmed one. The refusal MUST name the value and its source, and nothing is started or sent. The same holds for the effort, on its own. The value in force is the one of FR-002, so where both the coordinator and the project have a value, the call is compared with the coordinator's, and one that names the project's is refused. When neither the task nor the project has a value, the named value holds, as today, also where the coordinator has a worker value: that value alone is a default. A call that names nothing is never refused for this, and leaves a worker that is there on what it has.
- **FR-029**: The task's and the coordinator's values MUST offer the same choices of model and effort. A change MUST hold for sessions of workers started afterwards. A worker that runs or is resumed MUST keep what it has until a user changes its session or a call that FR-028 allows names another, as today, and the app MUST say so at the control.
- **FR-030**: A proposal to change the project's model or effort, its confirmation, and the project's worker settings that people and agents read MUST name the coordinators whose workers have another value in force. A refusal under FR-028 MUST NOT suggest a proposal for the project when that would not change the value in force.

**Memory and processor (milestone 3)**

- **FR-031**: Only a user may set a task's memory limit and processor limit. A value MUST be within the administrator's smallest and largest limits when it is set, without exception; the app MUST show that range. It needs no evidence and no proposal.
- **FR-032**: An override MUST be applied to each pod created for the task's worker from then on, also when the pod is created again, and MUST NOT stop a running pod, except as FR-033 says. A value outside the limits at that time MUST be cut to the nearest limit, and the task MUST say so.
- **FR-033**: A raised memory limit of a task whose worker ran out of memory MUST have the effect that a raised project value has today: a new pod after the turn.
- **FR-039**: A new pod that asks for more than the one it replaces because of a task's value, and is not placed for want of room, MUST be treated as #2996 FR-030 says for a project's value: the task is blocked with the size asked for, the coordinator is told once, no failed attempt is counted, and the work stays. Lowering or removing the task's value MUST apply to that waiting pod at once. The first pod of a task's worker that finds no room MUST put the task back in TODO with the reason as today, and the next start MUST use the value in force then.
- **FR-034**: The memory request MUST keep following its rules of today, with the task's limit as the limit in force. It has no override.
- **FR-035**: A change of a project's memory or processor MUST NOT reach a worker whose task has its own value for it, and what the app and the coordinator are told about how many workers a proposal reaches MUST leave these out.
- **FR-036**: Where a value of a task cannot be applied, because its worker has no pod of its own or a component is too old, the app MUST say so at the task.

**Documentation (every milestone)**

- **FR-037**: The user guide MUST describe, with each milestone, its settings, their levels and order, who may change them, when a change takes effect and what agents read. With milestone 1 it MUST say that "approval required" holds for linked tasks and how an owner lifts it, that a new task that neither names the issue nor reports a pull request of the earlier one is not caught, and that setting the coordinator to "required" covers that case. With milestone 3 it MUST say that a coordinator's worker model and effort now go before the project's confirmed value and what that changes for a setup that has both. The pull request of milestone 3 MUST say the same.

### What this changes in earlier rules

| Earlier rule | Now |
|---|---|
| #2814 FR-012, FR-049 and #2910 FR-001, FR-002: these values belong to the project | The project's value is the fallback for coordinators and tasks without one (FR-002). |
| #2996 FR-020: a confirmed model or effort of the project goes before the coordinator's worker default | Reversed (FR-027). A confirmed value of the project still makes a call that names another value refused, now compared with the value in force (FR-028). |
| #2811 FR-004, #2992 FR-005: a worker takes what its start names, then the coordinator's value, then the default of Settings | Unchanged where neither the task nor the project has a value. The task's value is new and goes first, and a call that names another is refused (FR-028). |
| #2814 FR-040, FR-043, FR-047, FR-049, FR-057: the project's setting decides whether a merge needs an approval, whether a merge past the board is marked, and whether an approval can be withdrawn | The value in force of the task decides (FR-015, FR-016). |
| #2814 FR-048: the audit entry of a merge without an approval names the setting | It names the setting and the source of its value (FR-015). |
| #3072 FR-012: the project's limit of failed attempts applies | The task's value in force applies (FR-022). |
| #2996 FR-030: a pod that waits for room because of a confirmed value of the project | The same for a value of the task (FR-039). |
| #2996: a value above the administrator's limit can be confirmed | Still so for a project, never for a task (FR-031). |
| #3072 FR-001 to FR-006 | Unchanged; the values are resolved by the common rule (FR-002). |

### Key Entities

- **Setting**: one row of the table: its levels, its allowed values, who may change it.
- **Coordinator value**: at most one per coordinator and setting; absent means "look further".
- **Task override**: at most one per task and setting; kept as long as the task, and never copied to another one. The exception is the approval "required": it belongs to all linked tasks together and stays, however they end, until an owner lifts it (FR-038).
- **Value in force**: computed, never stored: the value and its source, for one task, or for one coordinator in one project.
- **Audit entry**: a change of a coordinator value or override, with before and after.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every setting of the table, 100% of the combinations of present and absent levels give the value and source that the table says, in the tests.
- **SC-002**: With a store from before the feature, 0 values in force differ after the upgrade, except the model and effort of coordinators that have a worker value in a project with another confirmed one.
- **SC-003**: 0 of the tools offered to coordinators and workers, and 0 requests of an operator, loosen the approval of any task in the tests.
- **SC-004**: A user can change a coordinator value or a task's override in at most four presses from the coordinator's page (three for a coordinator value), and a task's override in at most five on a phone, a confirmation not counted.
- **SC-005**: At every place that shows one of these values the source is readable without another press.
- **SC-006**: A changed value of the approval or of milestone 2 shows its effect on waiting tasks within one minute.
- **SC-007**: 0 worker pods are created with a task's memory or processor outside the administrator's limits.
- **SC-008**: Two coordinators in one project can have different values for every setting with a coordinator level, and in the tests no value of one affects a task of the other.

## Assumptions

- The change of the approval stays the owner's in both directions, as it is for the project today; the issue only demands it for loosening. This leaves no case to judge which direction a change has.
- An operator may not add a project to a coordinator that merges without approval even when the project itself does not require it: the coordinator's value would outlast a later change of the project's.
- A new task that neither names the issue nor reports a pull request of an earlier one cannot be recognised as the same work. It follows its coordinator, also when a person would see the same work in it. This limit is accepted and documented (FR-037); an owner who wants every merge approved sets the coordinator to "required".
- Where one issue is split over several tasks, or gets new ones after the first is DONE, "required" on one of them holds for all (FR-038). This is the strict side; the owner can set single ones to "not required" or lift it for all.
- "Memory" of a task is the memory limit. The memory request follows it as it does for a project.
- The approval, pace, model and effort of a coordinator hold in all its projects; there is no value for one coordinator in one project.
- A coordinator's values can be set once it exists, not while it is created, except the worker model and effort, which are offered there already.
- The coordinator with little allowed waiting may start fewer tasks by itself while another one fills PLAN. This is accepted: the room in IMPLEMENT is shared, and the phase limits are shared the same way today.
- The mechanism, controls and texts of #3072 are extended, not doubled.
- Each milestone is delivered on its own and leaves the settings of later milestones as they are today.

## Dependencies

- #3072, merged: the coordinator value, the task override, their controls and their audit.
- #2996: the worker values confirmed for a project, and the administrator's limits.

## Out of Scope

- Moving phase limits, `return_overflow`, `no_checks_green`, `fast_path_label`, the git author or repository settings to a coordinator, or giving them an override.
- Changed defaults, and new settings of the installation.
- A per-task value of `auto_start`, `max_waiting_in_plan` or `review_reminder_hours`; putting a task on hold covers the first.
- Per-task or per-coordinator values of the memory request, the start-up script, variables and additions to the harness; a coordinator value of memory and processor.
- Any way for an agent to propose or request a coordinator value or an override.
- Roles or owners per project or per coordinator.
