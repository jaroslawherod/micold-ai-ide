# Feature Specification: The owner sees each step

**Feature Branch**: `claude/project-thread-2xqk4c`

**Created**: 2026-12-29

**Status**: Draft

**Input**: Issue #3061, "M2: The owner sees each step" (parent epic #3059), quoted in full in `autopilot.yml`.
It builds on #3060 (`specs/3060-project-flows/`) and #2900 (`specs/2900-attach-unreported-pr/`), both merged.

## Words used here

*Flow*, *action*, *step*, *layer*, *combined flow*, *harness repository*, *preset* and *hand-off* mean what they mean in
[#3060](../3060-project-flows/spec.md), *Words used here*. Beside them:

- **Step result**: what the worker's flow program says of one step of the task: passed, failed, stopped, did not apply,
  skipped, or under way; with the time, and for a step that is bound to a commit the commit of each repository.
- **Required step**: a step that must have passed before a pull request report is accepted (FR-008).
- **Pull request report**: a call that makes the runtime take a pull request as the task's own and move the task on to
  CI, as #2900 defines *Report*. A pull request that is **only monitored** (#2900) is not reported.
- **The pull request's commit**: the newest commit of the pull request on GitHub when the report is made.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A pull request without its review does not go on (Priority: P1)

A worker opens a pull request and reports it, but the project's review never ran for that commit. The report is
refused, and the answer names the review. The task stays in Implement. The worker runs the review, reports again, and
the task goes to CI.

**Why this priority**: today only the worker's instructions say that the check and the review come first (#3060
FR-008). A worker that forgets one is noticed by nobody. This is the acceptance line the issue asks a test for.

**Independent Test**: Run a task through the real orchestrator and daemon with a worker that skips the review and
reports its pull request. Read the answer, the column of the task and its card; then let the review pass and report again.

**Acceptance Scenarios**:

1. **Given** a task whose flow has a check and a review, and whose check passed for the pull request's commit while the
   review never ran, **When** the worker reports the pull request, **Then** the report is refused, the answer names the
   review and the commit, and the task stays in Implement.
2. **Given** scenario 1, **When** the review has passed for that commit and the worker reports again, **Then** the
   report is accepted and everything goes on as after a report today.
3. **Given** the check and the review passed for one commit and the worker pushed another one, **When** it reports the
   pull request, **Then** the report is refused and names both steps, with the commit they passed for and the pull
   request's commit.
4. **Given** the review's last result for the commit is *failed* or *stopped*, **When** the worker reports, **Then** the
   report is refused and the answer names the step and that result.
5. **Given** a review that the project's files skip with a reason, or a step whose conditions do not match this task,
   **When** the worker reports, **Then** that step does not hold up the report.
6. **Given** a task that came back to Implement because of failed checks, a review or a conflict, **When** the worker
   reports the pull request again with a new commit, **Then** the same rule holds for the new commit.
7. **Given** a refused report, **When** the pull request's checks turn green, **Then** the task still stays in Implement,
   and nothing is merged or made ready for review.
8. **Given** a refused report, **When** the worker ends its turn, **Then** what the runtime tells the worker or its
   coordinator about that turn end names the missing steps, and does not merely ask for the report that was refused.

---

### User Story 2 - The card shows what ran (Priority: P1)

The owner opens the board and sees on a task's card which steps the task has, what came of each, and for which commit.

**Why this priority**: it is the first half of the issue's goal. Without it the owner learns what ran only from the text
the worker writes.

**Independent Test**: Run a task whose flow has a step that passes, one that fails first, one that does not apply and one
that is skipped. Read the card at each point, in two windows.

**Acceptance Scenarios**:

1. **Given** a started task with a flow, **When** the owner looks at its steps, **Then** each step of the flow is there in
   the order in which it runs, under its action, with its result or as not reached yet.
2. **Given** a worker that begins a step, or ends one, **When** the owner has the card open, **Then** the card shows it
   without a reload.
3. **Given** a check that passed, **When** the owner reads it, **Then** the commit it passed for is beside it; **When**
   the task's pull request has a newer commit, **Then** the card says that the result is for an older one.
4. **Given** a step that failed twice and then passed, **When** the owner reads it, **Then** it shows as passed, with the
   number of failed attempts.
5. **Given** a step that is skipped by the project's files or did not apply, **When** the owner reads it, **Then** the
   card says which of the two it is, and why.
6. **Given** a step at which the flow stopped to ask the coordinator, **When** the owner reads the card, **Then** it says
   that the flow stands there, and the reason.
7. **Given** a refused pull request report, **When** the owner reads the card, **Then** it says that the pull request was
   not accepted and names the missing steps; this goes with the next report that is accepted.
8. **Given** a task that is Done, **When** the owner reads its card, **Then** the steps are still there, those of the
   hand-off included.
9. **Given** a user with the role viewer, **When** they read the card, **Then** they see the same steps.

---

### User Story 3 - The project settings show the combined flow (Priority: P2)

The owner opens a project's settings and sees what its flow combines to: each action with its steps, the layer each one
comes from, what is skipped and why, and every mistake in the files.

**Why this priority**: today this needs a checkout and a command. A mistake shows only once a start was refused. The
first two stories are useful without it.

**Independent Test**: Open the settings of a project without files, of one with its own steps, and of one with
mistakes; compare with the `show` and `check` commands for the same commit.

**Acceptance Scenarios**:

1. **Given** a project with its own steps, **When** its settings are opened, **Then** each action is listed in order with
   its steps, and each step with its kind, its layer (framework, preset or project) and its conditions.
2. **Given** a project without flow files, **When** its settings are opened, **Then** they show the light preset and say
   that the project has no files of its own.
3. **Given** files with several mistakes on the default branch, **When** the settings are opened, **Then** all of them are
   shown with file, line and reason, in the text a refused start gives, and no combined flow is shown as if it were in
   force.
4. **Given** an action that the project skips, **When** the settings are opened, **Then** the action is listed as skipped
   with its reason.
5. **Given** a project whose `.micold/prompts/worker.md` replaces the worker's instructions, **When** the settings are
   opened, **Then** they say that this file is in force instead of the actions before the merge, and list the hand-off.
6. **Given** a change of the files that was merged after the settings were opened, **When** the owner asks for the flow
   again, **Then** the new state is shown with its commit.
7. **Given** a default branch that cannot be read, **When** the settings are opened, **Then** they say so with the reason,
   apart from a mistake in the files, and never show the light preset instead. The rest of the settings works.
8. **Given** a running task that started before the files changed, **When** the owner compares, **Then** the settings show
   the flow the next task gets, and the card the steps of the task's own flow.

### Edge Cases

- **No steps**: a task whose worker follows a project's own text (`worker.md` that replaces) has no steps before the
  merge. Its pull request report is accepted as today, and its card lists the hand-off alone. This repository's own tasks are
  of this kind until M3.
- **Nothing required**: when a project skips `review` and names no check, no step is required and the report is accepted.
- **Upgrade**: a task that started without a stored flow, or whose worker runs a release that cannot tell step results, is
  never held up by this feature. Its card says that its steps are not known, not that they are missing.
- **Several repositories**: a required step counts for a pull request when it passed for that pull request's commit in that
  pull request's repository. Each repository's commit is told apart on the card.
- **Several pull requests one after the other**: after a merge with more to follow, the steps begin anew. The card shows the
  latest result of each step.
- **A result still on its way**: a step that passed before the worker reported its pull request counts, also when the
  runtime hears of it a moment later. The report is not refused for that.
- **Connection lost**: results from the time when worker and runtime could not reach each other arrive once they can. Until
  then the card shows the last known state.
- **Lost or restarted**: the steps on the card outlive a restart of the orchestrator and a new pod of the worker. When the
  worker's own record is lost it begins its flow anew, and the results of the new run replace the old ones.
- **A task that starts again**: its card shows the steps of the new start. A late result of the worker before it changes nothing.
- **Two workers at once**: a worker can tell results of its own task only.
- **The same result twice**, or an older one after a newer one, changes nothing.
- **GitHub does not tell the pull request's commit**: the report is not accepted, the answer says that the commit could not be
  read and that the worker should report again, and it names no step as missing.
- **More commits after an accepted report**: the task is not pulled back. The card shows that the results are for an older
  commit (story 2, 3); CI and the owner's approval judge the new one.
- **A repeated report** of a pull request that is already accepted, for the same commit, stays accepted.
- **A refused report of a task that is already past Implement** leaves the task where it is.
- **A report of success that names pull requests** (`report_done`) is stored as today; a pull request in it that lacks a
  required step does not count as reported, and the answer names the step.
- **A success report without a pull request** needs no step and ends the task as today.
- **Long flows and long texts**: a flow of the largest allowed size stays readable; a name, path or reason without a space
  wraps. A reason longer than a stated limit is cut, and says so.
- **Text from a worker or a file** is shown as text, never as markup or a link to follow.
- **Browsers**: card and settings behave the same in Chromium, Firefox and Safari, on a phone's width too, and in both languages
  of the client.

## Requirements *(mandatory)*

### Functional Requirements

**Step results**

- **FR-001**: For every task with a stored flow whose worker can tell them, the runtime MUST know of each step its result
  (passed, failed, stopped, did not apply, skipped, under way or not reached), the time, the number of failed attempts in
  the current visit of its column, the reason where there is one, and for each step of `check` and `review` the commit in
  each repository.
- **FR-002**: Step results MUST come from the worker of the task's current start only. A result from another worker or an
  earlier start, a repeat, and an older result after a newer one MUST change nothing.
- **FR-003**: Step results MUST be stored with the task and outlive a restart of the orchestrator, a new pod and the end of the
  task. They MUST go when the task goes. A new start of the task MUST begin with none.
- **FR-004**: A step result MUST NOT carry the output of a command, the value of a variable, or a step's instructions.
- **FR-005**: The worker MUST NOT have to make an extra call for each step beside those its flow asks for today: a step the
  worker did through its flow MUST NOT count as missing because it forgot to tell the runtime.

**The report of a pull request**

- **FR-006**: A pull request report MUST be refused while a required step has not passed for the pull request's commit. The
  refusal MUST name every such step with its action, what is known of it (never ran, failed, stopped, or passed for another
  commit, and which), the pull request's commit, and what to do next.
- **FR-007**: A refused report MUST change nothing about the task: it stays in its column and keeps its place, no
  attempt is held against it, and the pull request counts at most as only monitored (#2900). It MUST NOT be merged or
  made ready for review because of it.
- **FR-008**: Required steps MUST be all steps of the actions `check` and `review`, those before and after them included,
  except a step whose conditions do not match and an action the project's files skip. A step with conditions that the
  worker's flow never came to MUST count as missing, since nobody has looked whether it applies.
  [NEEDS CLARIFICATION: Are only the steps of check and review required, which are the ones bound to a commit, or also those of
  the other actions before the report (build, write-plan, a project's own step around open-pr), which would have to have passed
  in this visit for any commit?]
- **FR-009**: The rule MUST hold for the first report and for each later one, and for each call that counts as a pull request
  report today. [NEEDS CLARIFICATION: Is there a way past a required step that cannot pass, and who has it: nobody, the
  coordinator by its own watch call for the task, or the owner alone?]
- **FR-010**: A step result that the worker had before it made the report MUST be taken into account, whichever of the two
  reaches the runtime first.
- **FR-011**: When the pull request's commit cannot be read, the report MUST NOT be accepted; the answer MUST tell this apart
  from a missing step and say that the report can be made again.
- **FR-012**: A task without a stored flow, without required steps, or whose worker cannot tell step results, MUST have its
  reports accepted as today.
- **FR-013**: While a report stands refused, the reminder to the worker and the notice to the coordinator at a turn's end
  (#2900 FR-004, FR-009) MUST name the missing steps. How often each is sent does not change.

**The card**

- **FR-014**: The card of a task MUST give the task's steps in the order of its own stored flow, grouped by action, each with
  its name and its result as FR-001 has it, with words and not by colour alone. An action without a step MUST be shown as skipped
  with its reason, or as having nothing to do.
- **FR-015**: A result that is bound to a commit MUST show it, and MUST say so when the task's pull request in that
  repository has another commit.
- **FR-016**: While a report stands refused, the card MUST say so and name the missing steps, visible without opening
  anything. This MUST go with the next accepted report and when the task leaves the start it belongs to.
- **FR-017**: A change of a step MUST reach every open window without a reload.
- **FR-018**: A task whose steps are not known MUST say that, and a task that never started MUST show no steps.

**The project settings**

- **FR-019**: A project's settings MUST show its combined flow as the next start would get it: each action in order with its
  column, its steps in order, each step's kind, layer and conditions, and the reason of each skip; and the commit the files
  were read from.
- **FR-020**: They MUST say when the project has no flow files, and when a `.micold/prompts/worker.md` is in force, as an
  addition or as a replacement.
- **FR-021**: When the files have mistakes, they MUST show every mistake in the text and with the limits of a refused start
  (#3060 FR-022), in place of the combined flow. For the same commit the settings, a start and the `check` command MUST
  name the same mistakes, except a variable that only the project's workers can lack.
- **FR-022**: When the files cannot be read, they MUST say so with the reason, told apart from a mistake, and MUST NOT show
  the light preset.
- **FR-023**: Everyone who may see the project's settings MUST be able to read this part. It MUST change nothing: not the
  files, not a task, and not whether a refused task may start. The user MUST be able to read the state again without a
  reload of the page.
- **FR-024**: Reading the flow MUST NOT run anything of the project's: no command, hook or module.

**What stays as it is**

- **FR-025**: Step results MUST NOT replace a gate: approval, merge, CI, holds and the board's limits stay as they are, and no
  passed step approves or merges anything.

**Tests and documentation**

- **FR-026**: An end-to-end test through the real orchestrator and daemon MUST show that a skipped review holds the task in
  Implement, that the answer names the missing step, and that the task goes on once the review has passed. End-to-end tests MUST
  also cover the card's steps, and the settings of a project with its own steps and with a mistake.
- **FR-027**: The user guide MUST describe the steps on the card, when a pull request report is refused and what to do then,
  the flow in the project's settings, and that step results are what the worker says and no proof.

### Key Entities

- **Step result**: belongs to one step of one start of one task; the result, the time, the failed attempts, the reason, and
  the commit in each repository where the step is bound to one.
- **Refused report**: the pull request, its commit, and the steps that are missing. One task has at most one for each pull request.
- **Combined flow of a project**: what the next start would get, with its commit; or the mistakes; or why it could not be read.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In every tested case where a required step has not passed for the pull request's commit, the task does not reach
  CI, and the answer names each missing step and no other.
- **SC-002**: In every tested case where all required steps passed for the pull request's commit, the first report is accepted.
- **SC-003**: The end of a step is on the card in every open window within 5 seconds while worker and runtime are
  connected.
- **SC-004**: For the same commit, the settings and the `show` command agree on every action, step, order, layer, condition and
  reason of a skip, in 100% of the tested projects.
- **SC-005**: For every kind of mistake in #3060 FR-020 the settings show the file, line and reason that a refused start gives.
- **SC-006**: From the card alone, without the worker's conversation or a pull request text, the owner can tell for each
  step whether it ran, what came of it and for which commit.
- **SC-007**: No task that runs while this feature is installed is stopped by it for want of results that its worker cannot tell.
- **SC-008**: The combined flow is shown within 10 seconds of opening the settings when GitHub answers normally; the other
  settings are usable meanwhile.

## Out of Scope

- Proof against a worker that tells a wrong result. CI and the owner's approval stay the gates.
- Editing the flow or its files in the client, and showing the text of a step's instructions, rubric or scripts there.
- Running, repeating or skipping a step from the card.
- Pulling a task back from CI or review because of commits that came after an accepted report.
- Requiring steps for a success report without a pull request.
- A history of all earlier runs of a step; the card has the latest result and the count of failed attempts.
- The steps of this repository's own autopilot (M3, #3062), and the flow without the board (M4, #3063).
- Requiring steps through a status check on GitHub.

## Assumptions

- The flow program that a worker already asks for each step keeps a record of results and commits (#3060,
  `contracts/runner.md`, *Journal*). The plan decides how the runtime gets it; FR-005 rules out a report that a worker has
  to remember.
- The worker's flow program already leads back to `check` and `review` for a new commit. A refusal therefore meets mainly a
  worker that left its flow, and it can always go on by running the missing step.
- "The card lists the steps" is met when the card shows where the flow stands and gives the whole list in place or one press away;
  a card on a full board has room for little. FR-016 stays visible at once. The UI design settles the form.
- "Project settings" is the project's card under Settings › Projects, where board limits and worker settings are today.
- The settings read the files with the project's GitHub access and the limits a start has.
- The results of a task are as visible as the task itself; the card shows nothing a user of the project cannot read today
  in the worker's transcript.
- #2900 is done: a pull request whose report was refused can still be only monitored, so its state stays readable.
