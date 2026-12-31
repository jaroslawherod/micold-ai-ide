# Feature Specification: The owner sees each step

**Feature Branch**: `claude/project-thread-2xqk4c`

**Created**: 2026-12-29

**Status**: Closed 2026-12-31 — shipped in PRs #3246, #3308

**Input**: Issue #3061, "M2: The owner sees each step" (parent epic #3059), quoted in full in `autopilot.yml`.
It builds on #3060 (`specs/3060-project-flows/`) and #2900 (`specs/2900-attach-unreported-pr/`), both merged.

## Words used here

*Flow*, *action*, *step*, *layer*, *combined flow*, *harness repository*, *preset* and *hand-off* mean what they mean in
[#3060](../3060-project-flows/spec.md), *Words used here*. Beside them:

- **Step result**: what the worker's flow program says of one step of the task: passed, failed, stopped, did not apply,
  skipped, left out, or under way; with the time, and for a step that is bound to a commit the commit of each repository.
- **Left out**: the task does not go through the action: the actions of Plan on the fast path, and `on-red`, `on-changes` and
  `on-conflict` as long as the task did not come back for that reason. *Not reached* is a step the task still comes to.
- **For a commit**: a result of a step of `check` or `review` holds for the commit that was there when it was found, and only
  when no worktree of the task had uncommitted files then.
- **Used attempts**: the attempts #3060 counts toward its limit of three at one step; not all of them are failures.
- **Required step**: a step that must have passed before a pull request report is accepted (FR-008).
- **Refused report**: a pull request report that was not accepted because a required step is missing. It **stands** until FR-016
  ends it.
- **Pull request report**: a call that makes the runtime take a pull request as the task's own and move the task on to
  CI, as #2900 defines *Report*. A pull request that is **only monitored** (#2900) is not reported.
- **The pull request's commit**: the newest commit of the pull request on GitHub when the report is made.

## Clarifications

### Session 2026-12-29

- Q: Are only the steps of `check` and `review` required for a pull request report, or also those of the other actions before
  it? → A: Only those of `check` and `review`, the steps before and after them included (FR-008) _(agent-resolved:
  specs/3060-project-flows/spec.md FR-008, "opened only after `check` and `review`"; issue #3061, Acceptance, "missing for its
  commit": only these two are bound to a commit)_
- Q: Is there a way past a required step that cannot pass, and who has it? → A: Nobody has one for a running task. The step
  is tried again after the coordinator's answer, or the project's files are corrected and the work is started again (FR-009)
  _(agent-resolved: issue #3061, Acceptance, which names no exception; specs/3060-project-flows/spec.md FR-005, a skip
  stands in the project's files with a reason, and FR-009)_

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
5. **Given** a review that the project's files skip with a reason, and a project's own step before it that never ran, **When**
   the worker reports, **Then** the report is refused and names the step before the review, and not the review.
6. **Given** a task that came back to Implement because of failed checks, a review or a conflict, **When** the worker
   reports the pull request again with a new commit, **Then** the same rule holds for the new commit.
7. **Given** a refused report of a pull request that was never accepted, **When** its checks turn green, **Then** the task
   still stays in Implement, and nothing is merged or made ready for review.
8. **Given** a refused report, **When** the worker ends its turn, **Then** what the runtime tells the worker or its
   coordinator about that turn end names the missing steps, and does not merely ask for the report that was refused.
9. **Given** a review with a replacing step that passed for the pull request's commit, so that the default review did not run,
   **When** the worker reports, **Then** the default review does not hold up the report.
10. **Given** a step of `check` with a condition on paths that did not apply for one commit, and a new commit that the flow
    has not looked at, **When** the worker reports, **Then** the report is refused and says that the step did not apply for
    the older commit. **When** the flow has found for the new commit that it does not apply, **Then** it holds up nothing.
11. **Given** a check that passed while a file was not committed, **When** the worker reports the commit without that file,
    **Then** the report is refused and says that the check passed with uncommitted files.
12. **Given** a task that came back from CI with a pull request that was accepted before, **When** the new report of it is
    refused, **Then** the task stays in Implement and the pull request stays the task's own, with its state on the card as
    before.
13. **Given** an accepted report of a task that still waits in Implement for its place in CI, **When** the worker pushes a
    commit without a review and its new report is refused, **Then** the task does not go to CI until the refusal has ended.
14. **Given** a task with a pull request in each of two repositories, one refused and standing, **When** the report of the other
    is accepted, **Then** the task stays in Implement, and the answer and the card name the refused one. **When** that one is
    accepted too, or closed, **Then** the task goes to CI without another report of the first.
15. **Given** a review that cannot pass, **When** the coordinator has the pull request watched for the task, **Then** that call
    is refused as the worker's report is, with the same steps named, and the task stays in Implement.
16. **Given** a project's own step after `open-pr` that failed, and a check and a review that passed for the pull request's commit,
    **When** the worker reports, **Then** the report is accepted, and the card shows that step as failed.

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
4. **Given** a step that failed twice and then passed, **When** the owner reads it, **Then** it shows as passed, with two of
   three attempts used. **Given** a check that never failed and ran again for a new commit, **Then** the card does not call the
   used attempt a failure.
5. **Given** a step that is skipped by the project's files or did not apply, **When** the owner reads it, **Then** the
   card says which of the two it is, and why; for a default step whose replacing step passed, that this step took its place.
6. **Given** a step at which the flow stopped to ask the coordinator, **When** the owner reads the card, **Then** it says
   that the flow stands there, and the reason.
7. **Given** a refused pull request report, **When** the owner reads the card, **Then** it says that the pull request was
   not accepted and names the missing steps; this goes once that pull request is accepted.
8. **Given** a task that is Done, **When** the owner reads its card, **Then** the steps are still there, those of the
   hand-off included.
9. **Given** a user with the role viewer, **When** they read the card, **Then** they see the same steps.
10. **Given** a task on the fast path that never came back, **When** the owner reads its card, **Then** the actions of Plan are
    shown as left out for the fast path, `on-red`, `on-changes` and `on-conflict` as only for a task that comes back, and
    none of them as not reached.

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
- **Nothing required**: when a project skips `review`, names no check and puts no step before or after either, no step is
  required and the report is accepted.
- **A task that goes back to Plan from the fast path**: the actions of Plan are no longer left out; they show as not reached until
  they run.
- **Uncommitted files**: a check or a review that ran beside uncommitted files says nothing about the commit alone. Card and
  refusal say so, and the step runs again once the files are committed or gone.
- **Upgrade**: a task that started without a stored flow, or whose worker runs a release that cannot tell step results, is
  never held up by this feature. Its card says that its steps are not known, not that they are missing.
- **Several repositories**: a required step counts for a pull request when it passed for that pull request's commit in that
  pull request's repository. Each repository's commit is told apart on the card. A refused one holds the whole task in Implement
  (story 1, 14).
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
- **A refused report of a task that is already past Implement** leaves the task where it is, and the card shows the refusal.
  The task goes on with its accepted pull requests, as it does today beside one that nobody reported.
- **A wrong number**: a refused report of a pull request that is not the task's (of another branch, never accepted for the task) or
  that another coordinator has watched holds up nothing. The answer says so, and the worker reports the right one.
- **A refused pull request that is given up**: once it is closed, or a newer one of the same repository is accepted, it holds up
  nothing, also when it is reported again after that.
- **A report of success that names pull requests** (`report_done`) is stored as today; a pull request in it that lacks a
  required step does not count as reported, and the answer names the step. The task does not end by it while that refusal stands.
  When FR-011 applies to one of its pull requests, nothing of it is stored and it can be made again.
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
  (passed, failed, stopped, did not apply, skipped, left out, under way or not reached), the time, the used attempts in
  the current visit of its column, the reason where there is one, and for each step of `check` and `review` the commit in
  each repository and whether files were uncommitted then. A step or action that the task does not go through MUST be *left
  out* with its reason, never *not reached*.
- **FR-002**: Step results MUST come from the worker of the task's current start only. A result from another worker or an
  earlier start, a repeat, and an older result after a newer one MUST change nothing.
- **FR-003**: Step results MUST be stored with the task and outlive a restart of the orchestrator, a new pod and the end of the
  task. They MUST go when the task goes. A new start of the task MUST begin with none.
- **FR-004**: A step result MUST NOT carry the output of a command, the value of a variable, or a step's instructions.
- **FR-005**: The worker MUST NOT have to make an extra call for each step beside those its flow asks for today: a step the
  worker did through its flow MUST NOT count as missing because it forgot to tell the runtime.

**The report of a pull request**

- **FR-006**: A pull request report MUST be refused while a required step has not passed for the pull request's commit. The
  refusal MUST name every such step with its action, what is known of it (never ran, under way, failed, stopped, passed or did not
  apply for another commit, and which, or passed or did not apply with uncommitted files), the pull request's commit, and
  what to do next.
- **FR-007**: A refused report MUST change nothing about the task: it stays in its column and keeps its place, and no
  attempt is held against it. A pull request that was never accepted for the task MUST count at most as only monitored
  (#2900), and MUST NOT be merged or made ready for review because of the report. One that was accepted before MUST stay the
  task's own. While a refused report stands, a task in Implement MUST NOT go to CI, neither by the report of another pull
  request nor by one that was accepted earlier, and MUST NOT end as Done by itself. Those reports MUST be kept and take effect when no refusal stands any more;
  a held task MUST NOT block other tasks from taking a place in CI.
- **FR-008**: Required steps MUST be all steps of the actions `check` and `review`, those before and after them included,
  except:
  - a step whose conditions the worker's flow found not to match for the pull request's commit;
  - the action's own step when the project's files skip the action. The steps before and after it stay required (#3060 FR-002);
  - the default step of an action when a replacing step of it passed for the pull request's commit. As long as a replacing step is
    itself missing, the refusal MUST name that step and not the default one.

  A step with conditions that the flow never came to for that commit MUST count as missing, since nobody has looked whether it
  applies.
  Steps of other actions, those a project puts around `open-pr` included, MUST NOT hold up a report. The card shows them
  (FR-014).
- **FR-009**: The rule MUST hold for the first report and for each later one, and for each call that counts as a pull request
  report today.
  That includes the coordinator's own call that has a pull request watched for the task. Nobody MUST be able to waive a
  required step for a running task: not the worker, not the coordinator, and not a user in the client. For a step that cannot
  pass, the refusal and the user guide MUST name what can be done:
  - the worker asks its coordinator, as after three failed attempts (#3060 FR-009), and after the answer the step may be tried
    again;
  - when the step itself is wrong, it is corrected in the project's files, or its action skipped there with a reason. The tasks
    started after that follow it; a running one keeps its own flow, so its unit is closed and its work queued again.

  What a person can do on GitHub does not change.
- **FR-010**: A step result that the worker had before it made the report MUST be taken into account, whichever of the two
  reaches the runtime first.
- **FR-011**: When the pull request's commit cannot be read, the report MUST NOT be accepted; the answer MUST tell this apart
  from a missing step and say that the report can be made again. The same holds when the worker's results cannot be asked for.
- **FR-012**: A task without a stored flow, without required steps, or whose worker cannot tell step results, MUST have its
  reports accepted as today.
- **FR-013**: While a report stands refused, the reminder to the worker and the notice to the coordinator at a turn's end
  (#2900 FR-004, FR-009) MUST name the missing steps. How often each is sent does not change.

**The card**

- **FR-014**: The card of a task MUST give the task's steps in the order of its own stored flow, grouped by action, each with
  its name and its result as FR-001 has it, with words and not by colour alone. A skipped action MUST be shown as skipped with
  its reason, beside the steps before and after it where it has any; an action without a step as having nothing to do. Used
  attempts MUST NOT be called failures.
- **FR-015**: A result that is bound to a commit MUST show it, and MUST say so when the task's pull request in that
  repository has another commit, or when files were uncommitted.
- **FR-016**: While a report stands refused, the card MUST say so, and name the pull request and the missing steps, visible without
  opening anything. A refusal MUST end when that pull request is accepted, merged or closed, when a newer pull request of the
  same repository is accepted, and when the task leaves the start it belongs to; not by the report of another repository's pull
  request. A refused report stands only for an open pull request that is the task's own: one of the task's branch (#2900), or one
  that was accepted for it before.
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

- **Step result**: belongs to one step of one start of one task; the result, the time, the used attempts, the reason, and
  the commit in each repository where the step is bound to one, with whether files were uncommitted.
- **Refused report**: the pull request, its commit, and the steps that are missing. One task has at most one for each pull request.
- **Combined flow of a project**: what the next start would get, with its commit; or the mistakes; or why it could not be read.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In every tested case where a required step has not passed for the commit of a pull request that a worker reports,
  a task in Implement does not reach CI while that refusal stands, and the answer names each missing step and no other.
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
- Running, repeating or skipping a step from the card, and waiving a required step for a running task.
- Pulling a task back from CI or review because of commits that came after an accepted report.
- Requiring steps for a success report without a pull request.
- A history of all earlier runs of a step; the card has the latest result and the used attempts.
- The steps of this repository's own autopilot (M3, #3062), and the flow without the board (M4, #3063).
- Requiring steps through a status check on GitHub.

## Assumptions

- The flow program that a worker already asks for each step keeps a record of results and commits (#3060,
  `contracts/runner.md`, *Journal*). The plan decides how the runtime gets it; FR-005 rules out a report that a worker has
  to remember.
- The worker's flow program already leads back to `check` and `review` for a new commit. A refusal therefore meets mainly a
  worker that left its flow, and it can always go on by running the missing step.
- "The card lists the steps" is met when the card shows where the flow stands and opens the whole list from its menu, where every
  action of a card is (`docs/development/ui-design-rules.md`, R-CARD-1); a card on a full board has room for little. FR-016 stays
  visible at once.
- "Project settings" is the project's card under Settings › Projects, where board limits and worker settings are today.
- The settings read the files with the project's GitHub access and the limits a start has.
- The results of a task are as visible as the task itself; the card shows nothing a user of the project cannot read today
  in the worker's transcript.
- #2900 is done: a pull request whose report was refused can still be only monitored, so its state stays readable.
