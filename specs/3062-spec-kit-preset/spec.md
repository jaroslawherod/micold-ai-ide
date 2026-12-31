# Feature Specification: Autopilot becomes a preset

**Feature Branch**: `claude/project-thread-ituxf5`

**Created**: 2026-12-31

**Status**: Draft

**Input**: Issue #3062, "M3: Autopilot becomes a preset" (parent epic #3059), quoted in full in `autopilot.yml`; the approved design
of the epic; and the later decision that the framework lives in this repository's `flow/` folder.

## Words used here

The words of [#3060](../3060-project-flows/spec.md) (*flow*, *column*, *action*, *step*, *fresh agent*, *preset*, *combined flow*,
*hand-off*) keep their meaning. New here:

- **Spec Kit preset**: the second preset of the framework, `spec-kit`, beside `light`. It holds what today's autopilot does.
- **Today's skill**: `speckit-autopilot` in this repository, with its flows, tasks, rubrics, rules and scripts.
- **Named flow**: one of the ways a task can go through the actions (FR-002). A task has one.
- **Design task**: a task whose pull request holds a feature's documents: specification, plan and task list with milestones.
- **Milestone task**: a task whose pull request builds one milestone of a merged design.
- **Own step**: a step that makes sense in this repository only.
- **Boardless run**: a run of today's skill without the Micold board: a Claude cloud thread, or a local session.
- **Install**: a running Micold, with the framework version its images hold.

## Clarifications

### Session 2026-12-31

- Q: Does a feature that fits one pull request also start with a design task of its own? → A: Yes, always; its documents merge first (FR-004) _(agent
  decision of the coordinator session; the owner can change it)_
- Q: How often may a failed check be run again, and with a wait before it (D7 of #2675)? → A: For CI trouble twice, each at once; the third failure
  asks the owner as the board does today. For a known flaky test once. For code never (FR-009) _(agent decision of the coordinator session; the owner
  can change it)_
- Q: What makes a failure *known* flaky in a project without a triage step of its own? → A: Only the project's own record or an open issue that names
  it; what merely looks unrelated is code (FR-009) _(agent-resolved: ci/flakes.yaml, every entry needs an issue; #2675, D3 and D4)_
- Q: What happens with a failure that is code, but not of this change? → A: It is not repeated and not fixed unasked; the coordinator is asked with
  the evidence (FR-009) _(agent-resolved: #2675, D7, "including reds outside the flow's code"; FR-008)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A bug goes through the board with the preset (Priority: P1)

The owner gives the coordinator of a Spec Kit project an issue labelled as a bug. The worker chooses the bug flow from the labels,
plans, writes a failing test, fixes the fault, has a fresh reviewer read the diff, and reports its pull request. The owner sees
on the card which flow was chosen and each step.

**Why this priority**: It is the smallest complete use of the preset: labels, a named flow, reviews by flow, triage and hand-off. All
other flows are variations of it.

**Independent Test**: In a small non-Rust project that states only the preset, run a labelled bug through the real orchestrator and
daemon to a merged pull request, and compare the steps given to the worker with those the show command lists for the bug flow.

**Acceptance Scenarios**:

1. **Given** a project that names the preset and an issue with a bug label, goal, scope and acceptance, **When** its task runs, **Then** the
   bug flow is chosen, its steps and no step of another flow are given, and the task reaches a merged pull request.
2. **Given** an issue with a contradiction of FR-003, for example two flow labels, **When** the worker chooses, **Then** the coordinator
   is asked once, with a recommendation, and no plan is written before the answer. **Given** `flow:bugfix` beside `enhancement`
   and a text that fits `bugfix`, **Then** nothing is asked and the flow is `bugfix`.
3. **Given** an issue without a type or flow label and with a clear text, **When** the worker chooses, **Then** it chooses by the text
   and writes the flow label of its choice to the issue.
4. **Given** a bug whose specification turns out to be wrong or to miss the behaviour, **When** the worker sees it, **Then** the plan is reported
   invalid, the flow is chosen anew, and the card and the issue's flow label name the new flow.
5. **Given** a review of the preset that finds faults, **When** they are fixed, **Then** a fresh reviewer reads the new commit, and after
   the third review with faults the coordinator is asked (#3060 FR-009).
6. **Given** a task that needs a decision only the owner can take, **When** the worker reaches it, **Then** the question goes to the
   coordinator with options and a recommendation; the worker never merges and never turns on auto-merge.

---

### User Story 2 - A feature goes through the board as a design task and milestone tasks (Priority: P1)

The owner gives the coordinator a feature. The first task writes and reviews the documents and ends with their pull request. After its
merge the coordinator queues one task for each milestone, one at a time: the next one when the one before is done. The last one also
closes the specification, and its hand-off closes the issue.

**Why this priority**: Today's feature flow opens several pull requests in one run, which the board cannot do. Without this split the
preset serves only small work.

**Independent Test**: Run a feature with two milestones through the real orchestrator and daemon: three tasks, three merged pull requests,
one closed issue.

**Acceptance Scenarios**:

1. **Given** a feature without a merged design, **When** its task runs, **Then** the design flow is chosen, the documents are written by the
   Spec Kit skills, each of specification, plan and task list is read by a fresh reviewer, and one pull request holds them all and no
   product code.
2. **Given** the design is merged, **When** its hand-off ends, **Then** the issue is open, and the coordinator has the list of milestones in
   their order, each with what a milestone task needs as its brief.
3. **Given** that list, **When** the coordinator acts on it, **Then** it queues a task of the same issue for the first milestone and no other;
   **When** the hand-off of that task has ended, **Then** the coordinator has been told the next milestone and queues it, also in a project whose
   tasks start by themselves.
4. **Given** a milestone task, **When** it runs, **Then** the milestone flow is chosen, it builds only its milestone, both reviews of a milestone
   (correctness and conformance) pass for the pull request's commit, and the pull request is reported.
5. **Given** one milestone is left, **When** its task is queued, **Then** all others are merged, also those added on the way, and it is
   the closing one (FR-007); **When** it runs, **Then** its pull request also holds what closes the specification: the check for
   unbuilt work, the test audit and the closed status.
6. **Given** the check of scenario 5 finds unbuilt behaviour, **When** it does not fit the pull request, **Then** a further milestone is
   named to the coordinator, that one is now the closing one, and the specification and the issue stay open until it is done.
7. **Given** a doubt in the specification that the repository settles, **When** the documents are written, **Then** the worker answers it
   with its evidence; only what is left goes to the coordinator, in one batch.
8. **Given** a design task whose coordinator or owner is slow to answer, **When** the worker has written what does not depend on the
   answer, **Then** its work is committed and it goes on from there after the answer.
9. **Given** a feature that fits one pull request, **When** it runs, **Then** it is a design task and then one milestone task, which is the closing
   one: two pull requests, the documents merged first.

---

### User Story 3 - Another project chooses the preset (Priority: P1)

A developer of a project that uses Spec Kit writes one flow file with `preset = "spec-kit"`. Nothing is copied from Micold's
repository. Its next task follows the preset, with the project's own check command.

**Why this priority**: It is an acceptance line of the issue, and it proves that nothing of this repository is left in the preset.

**Independent Test**: Take a fresh project in another language with Spec Kit installed from Spec Kit's own releases, add the one file, run
the published check and show commands, then a task.

**Acceptance Scenarios**:

1. **Given** a project with Spec Kit and a flow file of three lines, **When** the check runs, **Then** it passes, and show lists for each named
   flow its steps in order with the layer *preset*.
2. **Given** a project without Spec Kit, or without a skill that the preset uses, **When** a start is asked for or the check runs,
   **Then** it is refused, naming each missing skill, the preset that needs it, and where the guide says how to install it.
3. **Given** a project that replaces, skips or adds a step for one named flow, **When** a task of that flow runs, **Then** the change
   applies, and tasks of the other flows are as before.
4. **Given** a project that wants one preset step to differ, **When** the developer copies it, **Then** the copy, its use and the check work as
   for a step of `light` (#3060 FR-026).
5. **Given** an install that is older than this feature, **When** a project names the preset, **Then** the start is refused with the unknown
   preset named, and tasks that run are not affected.
6. **Given** a project without a flow file or with `light`, **When** a task runs, **Then** nothing is different from before this feature.

---

### User Story 4 - This repository is an ordinary user (Priority: P2)

This repository states the preset and its own steps under `.micold/flow/`: its scoped checks, the review of visual changes, its
documentation check and its pull request titles. Today's replacement of the worker's instructions is gone.

**Why this priority**: It removes the double maintenance and is the condition for the proof on the owner's board, but it needs the preset of
stories 1 to 3 in the owner's install first.

**Independent Test**: Run check and show on this repository's default branch in its CI, and start a task of a copy of its flow files in the
end-to-end tests.

**Acceptance Scenarios**:

1. **Given** the switch is merged and the install has the preset, **When** a task of this repository starts, **Then** its combined flow
   has the preset's steps and the own steps, each shown with its layer.
2. **Given** a change under the client's sources, **When** the worker reaches the review, **Then** the visual review runs as a required step;
   **Given** a change elsewhere, **Then** it does not apply.
3. **Given** a change to the flow files that has a mistake, **When** its pull request is checked, **Then** this repository's CI fails with the text of
   the check.
4. **Given** the switch turns out bad, **When** its commit is reverted on the default branch, **Then** the next task starts as before the switch,
   without a new install.

---

### User Story 5 - Boardless runs go on until M4, from one copy (Priority: P2)

A cloud thread is given an issue of this repository. It runs today's skill to a merged pull request, as before. What moved to
the framework, the skill reads from there.

**Why this priority**: The owner's daily work runs this way. Breaking it is worse than a delay of the move.

**Independent Test**: The suites of today's skill pass; a list of its files says for each where it went; a cloud thread run after
the move reaches a merged pull request.

**Acceptance Scenarios**:

1. **Given** the move is merged, **When** a boardless run works a bug, chore, feature or epic, **Then** it goes through the same phases and
   gates as before the move.
2. **Given** a rubric that both the preset and today's skill use, **When** it is changed, **Then** it is changed in one file and both use the new
   text.
3. **Given** a pull request that puts a second copy of a moved file back into this repository, **When** its CI runs, **Then** it fails and
   names both files.
4. **Given** a file of today's skill that nothing uses any more, **When** the move is merged, **Then** the file is gone, and so are its
   tests and documentation.

---

### User Story 6 - The owner compares the preset with today's skill (Priority: P3)

After one bug and one feature went through the owner's board, the owner reads one page: tokens and review rounds for each task beside those of
comparable runs of today's skill, and what follows from it.

**Why this priority**: It decides whether the preset is good enough for M4 to remove the skill, but needs all other stories first.

**Independent Test**: With the recorded data of one finished board task and one ledger of today's skill, produce both rows in the
same units; anyone who repeats it gets the same numbers.

**Acceptance Scenarios**:

1. **Given** finished runs of today's skill, **When** the baseline is written, **Then** it has at least three bug runs and three feature runs, or
   all there are, each with its tokens by kind and its review rounds, and where the numbers came from.
2. **Given** a finished board task, **When** its numbers are asked for, **Then** tokens and review rounds come from what the runtime recorded,
   not from what the worker remembers.
3. **Given** a feature that ran as several tasks, **When** it is compared, **Then** its tasks are added up, and each is listed too.
4. **Given** the runs on the owner's board have not happened, **When** the page is read, **Then** it says so; it holds no estimate in their place.

---

### User Story 7 - Red checks are triaged, not guessed (Priority: P3)

A check of the pull request fails. Before the worker changes anything, the failure is classed as the code, a known flaky test or trouble
of CI itself, and what happens next follows from the class.

**Why this priority**: #2719 is a condition of this milestone. The issue allows building it here instead, and it is useful without the
board's other changes.

**Independent Test**: Return a task with stored logs of each class and compare what the worker is given to do.

**Acceptance Scenarios**:

1. **Given** a project whose own step gives a verdict on failed checks, **When** the task comes back for red checks, **Then** the
   worker acts on that verdict; **Given** a project without one, **Then** the preset's step decides from the logs.
2. **Given** the class *code*, **When** the worker acts, **Then** it does not run the check again before a fix.
3. **Given** a failure that an open issue or the project's record names as flaky, **When** the worker acts, **Then** the check is repeated once, and a
   second failure is handled as *code*; **Given** one that nothing names, **Then** it is *code* from the start.
4. **Given** the class *CI trouble*, **When** the check is repeated, **Then** the worker ends its turn and no worker waits for the result; **When** it
   fails again and brings the task to the project's limit of failed attempts, **Then** the board asks the owner as today, and the evidence of each
   repeat stands on the pull request; **When** the allowed repeats are used up below that limit, **Then** the worker asks the coordinator with the
   evidence.
5. **Given** checks of several classes failed, **When** one is *code*, **Then** all are handled as *code*.
6. **Given** a check that was asked to run again, **When** the report is made while GitHub still shows only the old failure, **Then** the report is
   refused as today, the task stays in Implement, and neither a repeat nor a failed attempt is counted; the worker reports again once the new run is
   listed.
7. **Given** the default limit of failed attempts and a first failure by *CI trouble*, **When** the check fails after each repeat, **Then** it was
   repeated twice, each at once, and the third failure makes the board ask the owner.
8. **Given** the class *code* and the same failure on the default branch without this change, **When** the worker acts, **Then** it changes nothing
   for it and asks the coordinator with the evidence.

---

### User Story 8 - An epic goes through the board as a plan (Priority: P2)

The owner gives the coordinator an epic. Its task writes a plan with milestones into the epic, has it reviewed, and creates one issue for each
milestone. The epic stays open and carries the list. Each issue is later a task of its own.

**Why this priority**: The larger work of this repository starts this way, but nothing in stories 1 to 3 needs it.

**Independent Test**: Run an epic through the real orchestrator and daemon with a stand-in for GitHub: a reviewed plan in the epic, one issue for
each milestone, an open epic, no pull request. Run its hand-off again: no new issue. Then run the issues' tasks: the last one closes the epic.

**Acceptance Scenarios**:

1. **Given** an epic labelled `flow:plan`, **When** its task runs, **Then** the plan with its milestones stands in the epic, the rest of the
   epic's text is unchanged, a fresh reviewer has read it by the rubric for an epic's plan, and there is no pull request.
2. **Given** a review that finds a fault in the plan, **When** the issues of the epic are looked at, **Then** none was created; they are created only after
   a later review finds none.
3. **Given** an epic labelled `plan:file`, **When** its review passes, **Then** a pull request holds the plan, and the issues are created only after its merge.
4. **Given** the hand-off stopped after some of the issues, **When** it runs again, **Then** the missing ones are created and none twice.
5. **Given** all issues are created, **When** the hand-off ends, **Then** the epic is open, lists each issue in order of dependency, and the
   coordinator is told.
6. **Given** an epic that is one deliverable, **When** the worker sees it, **Then** no plan and no issue is written, and the flow is chosen anew.
7. **Given** an epic with two issues, **When** the hand-off of the first one's task closes its issue, **Then** the epic's status line reads
   `milestones: 1/2` and the epic is open; **When** that of the second closes the last, **Then** it reads `2/2`, the epic's acceptance lines are
   checked, and the epic is closed with a comment that lists the result and the merged pull requests.
8. **Given** the last issue of an epic is closed and an acceptance line of the epic does not hold, **When** the hand-off ends, **Then** the epic is
   open, what is left exists as a further issue of the epic and stands in its list, and the coordinator is told.

### Edge Cases

- **Empty input**: an issue without labels and with an empty text is not ready (#3060 FR-013). A project that states the preset and nothing
  else gets it unchanged; its check action does nothing until the project names a command.
- **A task without an issue**: labels cannot choose; the flow is chosen by the brief. A feature or an epic without an issue goes back to To do
  with the reason, because its documents and later tasks are held together by the issue's number.
- **A label that changes while a task runs**: the flow chosen stays, as the labels of the start count (#3060 FR-004).
- **Fast path**: a task that skips Plan still has its flow chosen before it builds.
- **An epic**: its task ends with a success report without a pull request, unless the plan is to be a file of the repository. The steps for
  a pull request then do not apply, and nothing waits for one; the hand-off runs all the same (FR-026).
- **A design that is rejected or changed after it was merged**: a further design task of the same issue. No milestone is queued until it is
  merged; then the new list counts. A running milestone keeps its brief and its coordinator is told.
- **A milestone task that ends without a merge** (rejected, cancelled, failed): no hand-off runs and no next milestone is named. The
  coordinator is told of the end as for any task, and queues this milestone again or asks the owner.
- **A hand-off that was given up**: it named no next milestone. The coordinator is told of it (#3060 FR-031) and reads the next milestone and its brief
  from the merged task list.
- **A milestone that no longer fits the default branch**: the plan is reported invalid with the reason; the coordinator decides between
  a changed brief and a new design task.
- **Two tasks of one feature at once**: only when the owner asks for it, and never with the closing one. Each ticks only its own milestone, and a
  conflict in the shared task list is resolved by keeping both.
- **Two features at once**: their documents never share a folder, because it carries the issue's number.
- **A worker whose context fills up, or whose session starts again**: every phase of a design leaves its result committed, so nothing that was reviewed
  is written again.
- **A step that fails to start because a model it states is not available**: it counts as could not run, and the coordinator is asked with the
  step and the model named.
- **The switch before the upgrade**: this repository's flow file reaches the default branch while an install without the preset runs. Every start is
  refused with the reason. FR-020 keeps this from happening by accident.
- **A worker of this repository that runs across the switch** keeps the flow it started with, also today's replaced instructions.
- **The size limits of a flow** (#3060): the preset together with an ordinary project's own steps stays within them; a project that passes
  them is told as for `light`.
- **Browsers**: the name of the chosen flow and the longer lists of steps read the same in Chromium, Firefox and Safari and at a phone's width.

## Requirements *(mandatory)*

The names of the preset, of its flows and labels, and the files a project writes are what developers use. They are part of this
specification.

### Functional Requirements

**The preset**

- **FR-001**: The framework MUST offer a second preset, `spec-kit`. `light` MUST stay the default, and a project that uses `light` or
  has no flow file MUST get the same steps as before.
- **FR-002**: The preset MUST have these named flows. `choose-flow` MUST choose exactly one before anything is planned or built:

  | Flow | For | Its pull request holds |
  |---|---|---|
  | `bug` | broken behaviour that no specification covers, or whose specification is right and stays as it is | a test that failed first, and the fix |
  | `bugfix` | broken behaviour that its specification describes wrongly or misses, or counts as built when it is not | the bug record, the corrected specification, test and fix |
  | `design` | a feature without a merged design | specification, plan and tasks with milestones |
  | `milestone` | one milestone of a merged design | its code, tests and ticked tasks; the closing one (FR-007) also what closes the specification |
  | `chore` | CI, build, tools, tests, documentation: nothing a user sees | the change |
  | `plan` | an epic | none, or the plan as a file when the issue asks for it |

- **FR-003**: The choice MUST follow, in this order, and the first that decides wins: what the brief names; the `flow:*` label; the type
  label; the text. A type label counts only when there is no `flow:*` label. The labels are today's:

  | Label | Means |
  |---|---|
  | `flow:bug`, `flow:bugfix`, `flow:chore`, `flow:plan` | the flow of that name |
  | `flow:feature` | `milestone` when the design is on the default branch, else `design` |
  | `plan:issue`, `plan:file` | for `plan`: where the plan is kept; the issue when neither is there |
  | `bug` | `bug` or `bugfix`: `effort:low` means `bug`; `effort:high` means `bugfix` when a specification owns the behaviour, else ask; without either, the text decides between the two |
  | `enhancement` | as `flow:feature` |
  | `documentation`, `chore` | `chore` |
  | `effort:low`, `effort:high` | no flow, except beside `bug` as above; for a `chore`, `effort:high` lifts the size limit, as today |
  | any other | nothing |

  These are contradictions, and MUST be asked, once and before a plan: two `flow:*` labels; both `effort:*` labels; without a `flow:*`
  label, two type labels that mean different flows; a flow named by the brief or a label that plainly does not fit the text (a `bug` that
  asks for new behaviour, a `chore` that changes what a user sees); a text that fits two flows, or a bug where it is unclear which
  specification owns it. What the brief names over a label, and `flow:*` over a type label, is no contradiction. A brief that names a flow
  settles two `flow:*` labels too.

  The design of a feature is on the default branch when the task list there has milestones. When all of them are merged, nothing
  is left to build: unless the brief asks for a further design, the worker MUST ask the coordinator, and MUST NOT design again by the
  label alone.

  After the choice the issue MUST have exactly one flow label, the one of the chosen flow: `flow:feature` for `design` and
  `milestone`, else the flow's own name. `choose-flow` alone writes it, also after an answer or a change of flow, and leaves type and
  effort labels as they are.
- **FR-004**: Every feature without a merged design MUST start with a design task of its own, also one that fits one pull request. Its documents MUST
  be merged before a milestone task of it is queued. No task writes the documents and builds the feature in the same pull request. A small feature has
  one milestone, which is then the closing one (FR-007).
- **FR-005**: The actions of the preset MUST do the following. What is not said here is as in `light`:

  | Action | In the preset |
  |---|---|
  | `ready` | as `light`; a missing type or flow label is no reason to refuse, and it writes none |
  | `choose-flow` | FR-003 |
  | `write-plan` | the plan that the chosen flow asks for; for `design` what will be specified and which questions are open; for `plan` which questions about the epic are open |
  | `review-plan` | a fresh reviewer with a rubric for the plan |
  | `build` | the steps of the flow. `design`: specification, clarification, plan and tasks by the Spec Kit skills, each document with a fresh review by its own rubric before the next one is begun. `milestone`: the Spec Kit skill that implements, test first. `bug`, `chore`: test first for code. `bugfix`: the Spec Kit bug skills, a review of the patch, then as `bug`. `plan`: FR-026 |
  | `check` | nothing until the project names its command |
  | `review` | by flow: correctness for all that change code; also conformance to the milestone for `milestone`; a check of truth and completeness for documents alone; for `plan` FR-026 |
  | `open-pr` | today's rules for title and text, without this repository's own |
  | `on-red` | FR-009 |
  | `hand-off` | as `light`; for `design` and for further milestones FR-007; for `plan` FR-026; for an issue of an epic FR-027; the use of tokens is named in the comment when the runtime has it |

- **FR-026**: The `plan` flow MUST do the following, and no step of it writes code or builds a milestone:
  - `build` writes the plan of the epic: goal, scope, what is out, order, risks, decisions with their evidence, and at most 12
    milestones. Each has a goal, acceptance, the tests that prove it, a flow other than `plan`, an effort and the earlier milestones it depends
    on. The plan stands in a marked part of the epic's text, and everything outside it stays unchanged; or in a file when the issue asks for one.
  - `review` has a fresh reviewer read the plan where it stands, by today's rubric for an epic's plan. Faults are fixed and read again as in every review.
  - `hand-off` creates one issue for each milestone, with labels, parent and dependencies, only after a review without
    faults, and, when the plan is a file, only after its pull request is merged. It runs also when there is no pull request. When it runs again,
    also after a stop half way or for a changed plan, it creates only what is missing and never an issue twice.
  - The epic stays open, with the plan, the list of its issues and the status line `milestones: 0/<total>` in it. This is an exception to #3060
    FR-029: the hand-off of a `plan` task does not check the epic's acceptance lines and files no issue for a line that does not hold, because nothing
    is built yet. They are checked by the hand-off that closes the epic's last issue (FR-027).
  - An epic that turns out to be one deliverable gets no plan: the flow is chosen anew.
- **FR-027**: When a hand-off of the preset, of any flow, closes an issue that belongs to an epic with a finished plan, it MUST afterwards bring the
  epic up to date, as today's skill does:
  - It counts the closed ones among the issues in the epic's list and writes the status line `milestones: <closed>/<total>`. This step
    changes nothing else in the epic.
  - When all are closed it checks each acceptance line of the epic against the default branch and comments the result with the merged pull requests.
    When all hold it closes the epic. Else the epic stays open, what is left is filed as a further issue of the epic and added to its list, and the
    coordinator is told. The check is new against today's skill, which closes the epic unchecked; it is the one that `plan` leaves out (FR-026).
  - The count is read after the own issue was closed, so of two hand-offs at once the later one sees all. Nothing is closed, commented or filed twice,
    neither when a hand-off runs again nor when two run at once and both see all issues closed. An issue without an epic, or whose epic has no
    finished plan, changes nothing here.
- **FR-006**: What today's flow for an epic, bug, bugfix, feature and chore requires as proof (a failing test first, the reviews and their rubrics, at most
  three rounds, evidence for each acceptance line, the test audit at the end) MUST be required by the preset too. A requirement
  that is dropped or replaced by the board MUST be listed in the design with its reason.
- **FR-007**: After a design is merged its hand-off MUST leave the issue open and give the coordinator the milestones in order, each with its name and
  its brief. The coordinator MUST have one milestone task of a feature on the board at a time, unless the owner says otherwise: it queues the next one
  only when the one before is Done and its hand-off has ended or was given up. So each starts from a default branch that holds all earlier ones. This
  needs nothing new of the board: `after` is not used between milestones, because it names one task only and lets the later one start when that is in
  CI, before its merge (#2814 FR-017). The hand-off of every milestone task but the closing one MUST leave the issue open and tell the coordinator the
  next milestone with its brief, from the task list on the default branch. After a hand-off that was given up, also that of the design, the
  coordinator MUST take both from that task list itself, so nothing rests on what it remembers. The next milestone is the first one that is neither
  merged nor on the board; one that is on the board already MUST NOT be named or queued again. All these tasks are of the same issue, and one task
  MUST stay one pull request in each repository. The *closing* milestone is the one that is queued when no other is left; its brief says so. Its pull
  request also closes the specification, and its hand-off closes the issue as in #3060 FR-029. When a milestone is added while the closing one runs,
  the added one becomes the closing one and takes over the closed status and the closing of the issue; the earlier one then does neither.
- **FR-008**: The preset MUST NOT merge, approve, wait for CI, hold, or close another task; these stay with the runtime and the owner. What
  today's skill asks its user MUST go to the coordinator, with options, a recommendation and the evidence, in one batch where possible.
- **FR-009**: `on-red` MUST class each failed check as code, known flaky or CI trouble before anything is changed or repeated, and act as in story 7.
  *Known flaky* MUST mean that the project's own record or an open issue names this test or check with this failure; one that only looks unrelated to
  the change is not. *CI trouble* MUST rest on a line of the log that shows a runner, network or service that failed. What cannot be told MUST be
  *code*. A *code* failure that is on the default branch too, without this change, MUST go to the coordinator with the evidence; the task does not fix
  it unasked. A project MUST be able to give the verdict by a step of its own; this repository MUST do so with its existing triage. This MUST take the
  place of #2719. The worker MUST NOT wait for the result of a repeat: it asks for the repeat, writes the class and its evidence on the pull request,
  reports once GitHub lists the new run (queued is enough), ends its turn, and the runtime watches the checks as always. A report that still reads the
  old failure is refused (#2814 FR-018); the worker then reports again and MUST NOT ask for another repeat. Repeats are counted for each check and
  commit, also across returns of the task. A check that fails after a repeat is a new failure and MUST count toward the project's limit of failed
  attempts like any other (#2814 FR-035: with the default of 3, the third failure marks the task blocked, asks the owner and starts no worker). So the
  board's limit always wins over the number of repeats: a project with a lower limit, or a task that already failed for its code, gets fewer. When the
  owner lets the worker go on, the repeats for *CI trouble* start anew; those for *known flaky* do not. *Code* MUST never be repeated before a fix. A
  check MUST be repeated at most once for *known flaky* and at most twice for *CI trouble*, each time at once, without a wait before it. So with the
  default limit the third failure for *CI trouble* makes the board ask the owner, and the runtime needs nothing new. A longer outage reaches the owner
  each time.
- **FR-010**: Nothing in the preset MAY name this repository, its languages, tools, folders or scripts, or assume more than Git, GitHub, Claude Code and
  Spec Kit. CI MUST check this.
- **FR-011**: The Spec Kit skills themselves MUST come from the project. When one that the preset uses is missing, the start and the check MUST refuse, naming
  every missing skill, for the flows of the preset together. The user guide MUST say what to install and from where.
- **FR-012**: Conditions of a project's entries MUST accept the preset's flow names, and refuse a name the chosen preset does not have. The check, show, copy,
  the refused start and the settings MUST work for the preset as they do for `light`, and give the same text in all places.
- **FR-013**: A step MUST be able to rest on work that earlier steps of the same task left in the repository, and the preset MUST leave every finished phase
  committed, so that a worker that starts again repeats no phase that has passed for unchanged documents.

**What the owner sees**

- **FR-014**: The card of a task MUST name the chosen flow, once it is chosen. Steps that belong only to other flows MUST NOT stand among those that
  ran or are to come. A pull request report MUST never be refused because of a step of another flow.
- **FR-015**: The project's settings MUST show for each step of the preset the flow it belongs to, and layer and conditions as before.

**This repository**

- **FR-016**: This repository MUST state the preset and hold under `.micold/flow/` only its own steps: its scoped checks for what changed, the review of
  visual changes by its design rules, its documentation check, its triage of failed checks, and its rules for pull request titles. The replaced
  worker's instructions MUST go; what in them is not said by the runtime or the preset, and holds here only, may stay as an addition.
- **FR-017**: Each file of today's skill, of the scripts it uses and of the issue-writing skill MUST be listed once, as one of: moved to the
  framework; own step; done by the runtime on the board and kept for boardless runs until M4; or dropped. The list MUST be complete, and a test MUST
  hold it to the files that exist.
- **FR-018**: What moved MUST exist once. Boardless runs MUST use it where it now is. A second copy is allowed only where a boardless run needs
  another text until M4; the list MUST name it with its reason. CI MUST refuse any other.
- **FR-019**: Boardless runs, in cloud threads and locally, MUST go on to work with all flows, gates and one feature in several pull requests as
  before. The runs that are under way when the move is merged MUST be able to finish.
- **FR-020**: The preset MUST be released before this repository states it. The switch MUST be a change of its own that can be reverted alone, and its
  pull request MUST NOT be merged before the owner's install is known to have the preset. Nothing else of this feature may wait for that.
- **FR-021**: This repository's CI MUST run the check on its own flow files, with the framework of the same commit.

**Proof and comparison**

- **FR-022**: End-to-end tests through the real path (web client, orchestrator and daemon) MUST cover:
  - each named flow from its label to its end: `bug` and `chore` to the merged pull request; `bugfix` to the merged pull request with the bug record
    and the corrected specification; a feature as `design` task, two `milestone` tasks and one closed issue; `plan` to an open epic with its issues,
    once in the issue and once as a file, and its hand-off run twice; then the tasks of an epic's two issues, to the status line after each and the
    closed epic, and once to an epic that stays open because an acceptance line does not hold (FR-027). Each compares the steps given with those of
    the show command (SC-002);
  - a milestone that is on the board only after the one before it was merged and its hand-off ended, also with auto-start on, and a milestone that is
    added on the way and is built before the issue closes; and a hand-off that was given up, after which the next milestone still follows (FR-007);
  - a design whose review finds a fault; a contradiction that is asked; a flow label that wins over a type label; the change of flow of story 1
    scenario 4; red checks of each class, with CI trouble that fails up to the project's limit and a report that still reads the old failure (story 7
    scenarios 3, 4 and 6 to 8);
  - in the web client: the name of the chosen flow on the card, and that no step of another flow stands there (FR-014); the flow of each step in the
    project's settings (FR-015);
  - a project without Spec Kit that is refused; a project that chooses the preset with only the published files; and a task with this
    repository's own flow files.

  Each test MUST fail when the behaviour it covers is taken away.
- **FR-023**: Tokens by kind and review rounds MUST be available for every finished board task, from what the runtime recorded, in the units of the
  reports of today's skill.
- **FR-024**: The comparison MUST be written down in this feature's folder: the baseline of story 6 with its sources, how each number is counted on
  both sides, the rows of the runs on the owner's board, and a conclusion. Until those runs happened their rows MUST say so.
- **FR-025**: The user guide MUST describe the preset: how to choose it, what to install, its flows and labels, what a feature looks like on the
  board, and what a project usually adds. The contributor documentation MUST say where this repository's own steps are and that today's skill serves
  boardless runs until M4.

### What is proved where

The end-to-end tests here use a stand-in for the model. They prove which steps a worker is given, in which order, with which texts, and what the board
does with its reports. They cannot prove that a real model follows the texts well, nor what that costs. So:

| Acceptance line of the issue | Proved in this feature's pull requests | Left for the owner's running stack |
|---|---|---|
| One bug and one feature of this repository go through the board to main | FR-022, with this repository's own flow files | Both real runs, after the install has the preset and the switch is merged |
| Tokens and review rounds compared and written down | The baseline, the way of counting, FR-023 on recorded data | The rows of the two runs, and the conclusion |
| Nothing that moved is left in a second copy | Fully: FR-017, FR-018 | - |
| Another project can choose the preset without copying | Fully: FR-010, FR-022 with published files only | - |
| Nothing breaks for boardless runs (FR-019, SC-007; the exception in the third line) | The suites of today's skill, the complete list (FR-017), and a test that every file a boardless run reads is where the skill looks for it, also for a run whose branch is from before the move | Nothing on the board. The first bug or chore run and the first feature milestone run in a cloud thread after the move. The milestones of this feature that follow the move are such runs; the bug or chore run is the next one of the owner's daily work |

The issue MUST stay open until both real runs on the board and the two boardless runs are recorded on it, each by its pull request. A boardless run that misses a
file is a fault of this feature and is fixed first. The other flows of boardless runs are proved by the suites alone. The work that needs no owner's stack does not wait for them.

### Key Entities

- **Preset**: its name, its named flows, and for each action its default steps, each for all flows or for some.
- **Named flow of a task**: which one, chosen when and by what (brief, label, text or answer).
- **Milestone list**: what a design hands to the coordinator: in order, for each milestone its name and brief; the last one left closes.
- **List of moved files**: for each file of today's skill its kind (FR-017), where it is now, and the reason where it is kept.
- **Comparison row**: a run or task, its flow, tokens by kind, review rounds, and the source of the numbers.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A labelled bug and a feature with two milestones each get from issue to closed issue on the board with no step by hand but the owner's
  approvals and answers.
- **SC-002**: For each of the six named flows, 100% of the steps given to a worker, and their order, equal what the show command lists for that flow.
- **SC-003**: A project that already uses Spec Kit starts using the preset by adding one file of at most three lines.
- **SC-004**: The number of moved texts and scripts with a second copy in this repository, outside the listed exceptions, is 0; and 100% of today's
  files are in the list.
- **SC-005**: This repository's flow files hold no step that would make sense unchanged in another project.
- **SC-006**: No task of a project with `light` or without files gets another step, text or result than before this feature.
- **SC-007**: After the move the first boardless run of each kind that is started (bug or chore, and feature milestone) reaches its merged pull
  request without a missing file.
- **SC-008**: The comparison has at least three baseline runs for each of bug and feature (or all there are) and, when the issue is closed, one real
  board run of each, all in the same units.
- **SC-009**: Undoing the switch takes one reverted commit, and the next task then starts by the old rules.

## Out of Scope

- Running the preset without the board, waiting for CI and merging there, and removing today's skill (M4, #3063).
- Teaching the board tasks with several pull requests in sequence for one feature.
- New columns or actions, and presets that a project defines or takes from elsewhere.
- Installing or updating Spec Kit in a project, and changing its skills.
- Command line tools other than Claude Code; trackers other than GitHub issues for an epic's tasks.
- Turning the owner's approval on or off for this repository. The standing leave of cloud threads to merge does not carry over to the board.
- Making the preset cheaper than today's skill. It is measured here; what follows from it is new work.

## Assumptions

- #3021, #2724 and #2725 are closed, so nothing dead is moved, the baseline exists and verdicts are recorded. #2719 is open and is built here (FR-009); it is
  closed as replaced when this ships.
- A project that wants Spec Kit installs it, with the two extensions the flows use (tests first, bug records), from their own sources. The approved
  design says so ("every project needs it installed first" is why `light` is the default).
- The milestones of a feature share its issue, as today, and an issue with more tasks stays open (#3060, Edge Cases). An epic still gets one issue for
  each milestone.
- The closing of a specification goes into the closing milestone's pull request, not one of its own: one pull request fewer, by the owner's rule to bundle work.
- Named flows replace today's effort levels where these choose a flow. `effort:*` beyond that is a matter of the harness of steps and the
  coordinator's settings.
- Local sessions count as boardless runs: M4 alone removes today's skill, so what only they use (waiting, merging, resuming) stays until then.
- The ledger of today's skill is not used on the board; the runtime has the state, step results and tokens (#3061, #3141).
- The issue-writing skill stays in use for sessions outside a task; what the preset shares with it exists once.

### Concerns the plan must settle

Known at specification time, and not requirements:

1. **Several flows in one preset.** A preset names one default step for an action today, and the only flow name is `default`. Steps by flow, the checks of flow
   names, the card and required steps (#3061 FR-008) must agree on it. Stored flows and journals of running tasks must stay readable.
2. **A flow without a pull request** (`plan`): the runner always leads to `open-pr` and waits for its report, and a hand-off follows a merge.
3. **Changing the flow** after a plan was reported invalid: whether the runner accepts a second choice.
4. **Where models are stated.** A step with a model runs as a fresh agent, which may not start further agents. Today planning runs on a strong model and
   building on a cheaper one, in agents that start reviewers. The plan must say what runs in the conversation.
5. **Size**: the limits for one flow (files, index, agents) with six named flows in it.
6. **Reading moved files in a boardless run**: the folder is in this checkout, but not on a branch from before the move.
7. **Review rounds** of a finished task: the card keeps the attempts of the current visit only.
8. **How the coordinator learns** the next milestone from a hand-off and queues it without a rule that only this preset knows (FR-007).
9. **Pull requests**: as few as the order of FR-020 allows, each milestone with an end-to-end test that would have caught its faults.
