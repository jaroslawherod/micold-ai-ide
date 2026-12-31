# Feature Specification: Other projects can use the flow

**Feature Branch**: `claude/project-thread-ktcp82`

**Created**: 2026-12-27

**Status**: Closed 2026-12-29 — shipped in PRs #3077, #3134, #3188 and the close PR (tdd-verify FAIL for the order of tests and code
alone, which history cannot repair: decision D110; its one vacuous assertion is removed)

**Input**: Issue #3060, "M1: Other projects can use the flow" (parent epic #3059), quoted in full in
`autopilot.yml`; the approved design of the epic; and #2947, "A message to the parked worker of a DONE
item is stored, not delivered", which this feature settles.

## Words used here

- **Flow**: what a worker does for one task, from the issue to the end of the task.
- **Column**: a column of the board. The columns are fixed: To do, Plan, Implement, CI, Review and ship,
  Done.
- **Action**: one of 13 named moments in the flow (FR-001).
- **Step**: one piece of work that runs at an action. It is a command, a prompt, a skill or a review.
- **Harness of a step**: the model, effort, tools, skills, MCP servers and time limit the step runs with.
- **Fresh agent**: an agent that starts for one step, without the worker's conversation.
- **Preset**: a complete set of default steps. This feature ships one, **light**.
- **Project's flow files**: the flow file and the step folders in the project's repository.
- **Combined flow**: what results from the framework's, the preset's and the project's steps, with every
  text and script they use.
- **Harness repository**: the repository of a project whose settings apply to the whole workspace; in a
  project with one repository, that one.
- **Hand-off**: the worker's last turn, after the merge, or after the success report of a task without a pull
  request.

## Clarifications

### Session 2026-12-27

- Q: What do this repository's own workers follow until M3 moves the autopilot into the framework? → A: Today's
  instructions, kept by a file that replaces the worker's instructions, and no flow file (FR-019)
  _(agent-resolved: issue #3060#Scope, "Out: moving today's autopilot (M3)")_
- Q: Where do the actions of To do run, when that column has no worker? → A: At the beginning of the worker's
  session, before the plan, while the board shows the task in Plan (Assumptions) _(agent-resolved:
  docs/user-guide/coordinators.md#board, "The task waits until the coordinator starts it")_
- Q: Is the framework's new repository public or private? → A: Public _(user)_. Replaced on the same day: there is
  no new repository
- Q: Can the framework live in this repository? → A: Yes: one repository, unless there is a real reason against it.
  None was found (FR-027) _(user)_
- Q: What happens to a coordinator's message to a worker whose hand-off has ended? → A: It is refused with a
  reason (FR-034) _(user)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A project without any file goes from issue to merge (Priority: P1)

An owner adds a project in any language to Micold, writes nothing into its repository, and gives its
coordinator an issue. The worker follows the light preset: it checks that the issue is ready, writes a
short plan, builds, has a fresh reviewer read the diff, and opens a pull request. The owner approves, and
the runtime merges as it does today.

**Why this priority**: Every project starts here. It proves that the preset is complete and that the
worker gets it at all; each other story changes this one.

**Independent Test**: Run a task of a small non-Rust project without flow files through the real
orchestrator and daemon to a merged pull request, and read which actions the worker was given.

**Acceptance Scenarios**:

1. **Given** a project whose default branch holds no flow files, **When** its coordinator starts a task,
   **Then** the worker gets the actions of the light preset in their order, except as FR-017 says for a
   file that replaces the worker's instructions, and the task reaches a merged pull request.
2. **Given** the same project, **When** its issue lacks a goal, scope or acceptance lines, **Then** no
   plan is written, the task is back in To do, and the card and the coordinator are told what is missing.
3. **Given** scenario 2 in a project with auto-start on and room on its board, **When** the task is back in
   To do, **Then** the runtime does not start it again by itself, its worker's unit is closed, the next
   task of the queue can start, and the task starts again when its coordinator starts it.
4. **Given** the same project, which names no check command, **When** the worker reaches the check,
   **Then** the flow goes on to the review, and the worker's report says that no check was named.
5. **Given** the light preset's review finds a fault, **When** the worker has fixed it, **Then** a fresh
   reviewer reads the new commit before the pull request is opened.
6. **Given** the pull request is open, **When** its checks fail, a reviewer asks for changes, or it
   conflicts with its base, **Then** the worker runs `on-red`, `on-changes` or `on-conflict` when the task
   comes back to Implement, and reports the pull request again.

---

### User Story 2 - A project defines its own steps (Priority: P1)

A developer of a small non-Rust project writes a flow file and a step folder: a review step with its own
model, effort, tools and instructions; a command that replaces the check; and one more step after the
review. The next task of the project runs them in order.

**Why this priority**: This is the goal of the issue: today a project that wants one different step must
restate the worker's whole instructions.

**Independent Test**: In the project of story 1, add the files to the default branch, start a task, and
compare the order of the steps, and the setup of the reviewer, with what the files say.

**Acceptance Scenarios**:

1. **Given** a project that replaces `check` with a command, replaces `review` with its own review step
   and puts a step after the review, **When** a task runs, **Then** its command runs, then its reviewer,
   then the step after it, then the pull request is opened; the default review does not run.
2. **Given** the review step names a model, an effort, a list of tools and instructions, **When** it runs,
   **Then** it runs as a fresh agent with exactly that model, effort, tools and instructions, and it has
   no tool that edits files.
3. **Given** a command step that exits with 1, **When** the worker has fixed the cause, **Then** the step
   runs again and the flow goes on once it exits with 0.
4. **Given** a command step that exits with 2 or passes its time limit, **When** it ends, **Then** the
   flow stops at that step and the coordinator is asked, with the name of the step and the end of its
   output.
5. **Given** a step that applies only to some paths, labels or flow, **When** a task does not match all
   conditions given, **Then** the step does not run and the worker's report says that it did not apply.
6. **Given** the project skips `review` with a reason, **When** a task runs, **Then** no review runs, and
   steps the project put before or after `review` still do.
7. **Given** a review step that states only a rubric, **When** it runs, **Then** it runs as a fresh agent
   with the documented defaults, not in the worker's conversation.
8. **Given** a review that has a shell tool, **When** a file of the worktree or the commit is different
   after it, **Then** its verdict does not count and the attempt has failed.
9. **Given** a prompt step without a harness and one that states a model, **When** they run, **Then** the
   first runs in the worker's conversation and the second as a fresh agent with that model.
10. **Given** a project whose default branch has an addition to the worker's instructions
    (`.micold/prompts/worker.md`), with or without flow files, **When** a task starts, **Then** its worker
    gets the actions of the combined flow and the addition, and an edit of the addition on the worker's
    branch changes nothing in its run.
11. **Given** a project without a flow file whose `.micold/prompts/worker.md` replaces the worker's
    instructions, **When** a task runs, **Then** its worker gets that text and no action before the merge,
    and after the merge the light preset's `hand-off`.
12. **Given** a worker of a project with the light preset, **When** its first message and its instructions
    are read together, **Then** each action is described once and nothing in them contradicts the combined
    flow.

---

### User Story 3 - The rules of a running task do not change (Priority: P1)

The owner relies on the flow of the default branch. A worker that edits the flow, a step, or a skill a
step uses changes nothing in its own run, and a task that is under way is not changed by a merge of
somebody else.

**Why this priority**: Without it a worker could remove its own review, and the project's rules would
hold only by the worker's good will.

**Independent Test**: Let a worker's branch edit the review step, and separately merge a change of the
flow while a task runs; in both cases the steps that run are those of the start.

**Acceptance Scenarios**:

1. **Given** a running task, **When** its worker edits the flow file, a step's instructions or script, or
   a skill a step uses on its branch, **Then** every later step of this task runs as it was at the start.
2. **Given** a running task, **When** a changed flow is merged into the default branch, **Then** the task
   keeps the rules it started with, and a task that starts afterwards gets the new ones.
3. **Given** a task whose rules were fixed at its start, **When** its session is resumed, its pod is
   replaced or the orchestrator restarts, **Then** the same rules hold.
4. **Given** the worker's pull request changes the flow files, **When** it is merged, **Then** the change
   applies to the next task that starts, not to this one's hand-off.

---

### User Story 4 - A mistake stops the start and says where (Priority: P2)

A developer mistypes the name of an action, or a step names an MCP server the project has not set up. The
task does not start. The card names the file, the line and the reason.

**Why this priority**: A flow that quietly drops a mistyped step is worse than none, but stories 1 to 3
deliver value before it.

**Independent Test**: Put each kind of mistake on the default branch, ask for a start, and read the card
and the coordinator's answer.

**Acceptance Scenarios**:

1. **Given** a flow file with an unknown action, **When** a start is asked for, **Then** no worker
   starts, the task stays in To do, and the card and the coordinator's answer name the file, the line and
   the unknown name.
2. **Given** a step that names an MCP server the project has not set up, **When** a start is asked for,
   **Then** it is refused and the card names the step and the server.
3. **Given** a refused task, **When** the files are corrected on the default branch and the task is
   started again, **Then** it starts and the reason leaves the card.
4. **Given** files with several mistakes, **When** a start is refused, **Then** all of them are named, not
   only the first.
5. **Given** a default branch that cannot be read at the start, **When** a start is asked for, **Then**
   it is refused with that reason; the worker never gets the light preset instead.
6. **Given** a command that states a model, a review that names an editing tool, a skip of `hand-off`, or
   a `.micold/prompts/worker.md`, addition or replacement, with an unknown placeholder, **When** a start is
   asked for, **Then** it is refused and the card names the step, action or file and the reason.

---

### User Story 5 - A developer checks the files before they are merged (Priority: P2)

A developer changes the project's flow and runs the check on their own machine, sees the combined flow
with the layer of each step, and copies a default step into the project to change it. The project's CI
runs the same check on the pull request.

**Why this priority**: It keeps mistakes off the default branch, where they stop every start of the
project.

**Independent Test**: Run the three commands in a checkout without Micold and in a CI job, on the files of
story 4 and on correct ones.

**Acceptance Scenarios**:

1. **Given** a checkout with a mistake of story 4, **When** the developer runs the check, **Then** it
   fails and names the same file, line and reason that the card would.
2. **Given** the same checkout in the project's CI, **When** the job runs the check, **Then** the job
   fails with the same text.
3. **Given** correct files, **When** the developer asks for the combined flow, **Then** they see every
   action with its steps in order, the layer each step comes from (framework, preset or project), and the
   reason of each skip.
4. **Given** a default step the project does not have, **When** the developer copies it into the project,
   **Then** the step folder is there, the check passes, and the combined flow behaves as before until the
   project uses the copy.
5. **Given** a step folder of that name already in the project, **When** the developer copies the default
   step, **Then** nothing is overwritten and the command says why.

---

### User Story 6 - The worker finishes the task after the merge (Priority: P2)

After the merge the worker gets one more turn. It checks each acceptance line of the issue against the
default branch, files what is left as follow-ups, and closes the issue. Then its unit is closed.

**Why this priority**: Today the worker is stopped when its task is done, so what its instructions say
about finishing never happens and somebody closes the issue by hand.

**Independent Test**: Merge a task's pull request through the board and, separately, on GitHub; the issue
is closed with a comment on each acceptance line. Then send the worker a message.

**Acceptance Scenarios**:

1. **Given** a task whose last pull request was merged, by the runtime or by a person on GitHub, **When**
   the merge is seen, **Then** the worker gets its hand-off turn in the same conversation, comments on the
   issue how each acceptance line was checked, and closes the issue.
2. **Given** an acceptance line that does not hold on the default branch, **When** the hand-off ends,
   **Then** the issue is open, the comment names the line, a follow-up issue exists, and the coordinator
   is told.
3. **Given** a hand-off that is under way, **When** the board is read, **Then** the task is in HANDOFF (#3159), takes
   no place in a column, and holds up no task that comes after it.
4. **Given** a hand-off that fails, or does not end in its time, **When** the runtime gives up, **Then**
   the task is Done, the coordinator is told that the hand-off is not finished, and the unit is closed.
5. **Given** a task that was rejected, cancelled or ended as failed, **When** it ends, **Then** there is no
   hand-off.
6. **Given** a worker whose hand-off has not ended, **When** the coordinator sends it a message, **Then**
   the worker gets it.
7. **Given** a worker whose hand-off has ended, **When** the coordinator sends it a message, **Then** the
   message is never silently stored; FR-034 says what happens.
8. **Given** a finished task whose session a person started again by hand, **When** the runtime looks at
   finished tasks, **Then** it does not stop that session, also when its hand-off has ended and all its work
   is saved, and the session is not marked as parked.
9. **Given** a pod that was kept for unsaved work and whose session a person started by hand, **When** the
   work is saved, **Then** the pod stays while that session runs, and it is removed once the person has
   ended the session.
10. **Given** a task without a pull request, **When** its worker reports success, **Then** the task is in
    HANDOFF and takes no place, a task that comes after it can start, and the worker then gets its hand-off
    turn; **When** that hand-off is given up, **Then** the task is Done and the coordinator is told.
11. **Given** a project that replaces `hand-off` with a step that leaves the issue open, **When** the
    hand-off ends, **Then** the coordinator is told that the issue is open.

---

### User Story 7 - A project with several repositories (Priority: P3)

A project has several repositories. The flow files of its harness repository apply to its tasks.

**Why this priority**: Fewer projects have several repositories, and the rule follows the one that holds
for settings, skills and MCP servers today.

**Independent Test**: A project with two repositories, both with flow files; only the harness repository's
run.

**Acceptance Scenarios**:

1. **Given** a project with two repositories and flow files in the harness repository, **When** a task
   starts, **Then** those apply, whichever repository the task changes.
2. **Given** flow files in another repository only, **When** a task starts, **Then** the light preset
   applies.
3. **Given** the owner picks another harness repository while a task runs, **When** the task goes on,
   **Then** it keeps its rules; the next task that starts gets those of the new one.
4. **Given** the harness repository has an addition to the worker's instructions, **When** a task starts,
   **Then** its worker gets the addition, which it does not today.

### Edge Cases

- **Empty input**: a flow file that is empty or states no framework version is a mistake, not "no files".
  A flow file with only the version and the preset gives the preset unchanged. A step folder that no
  action uses is a warning and does not stop a start.
- **Version**: a project that states a major version of the framework the install does not have is refused
  at the start, and the reason names both versions.
- **Contradictions**: `replace` and `skip` on one action, `skip` without a reason, or `skip` of an action
  that cannot be skipped (FR-005) are mistakes.
- **Fast path**: a task that skips the column Plan runs no Plan action, and no step a project attached to
  one. All other actions run.
- **A step that never passes**: after the third failed attempt at the same step for a task's current visit
  to a column, the worker stops and asks its coordinator. So does a review that finds faults three times.
- **A step that changes files after the review**: the check and the review run again for the new commit;
  this counts toward the same three attempts.
- **A command that calls the project's own code** (`make test`): the command line is fixed, but the target
  it calls is the product under change and comes from the worker's branch. The documentation says so and
  points to a script in the step folder for what must not change.
- **Two tasks at once**: two tasks of one project may run under different rules, when the files changed
  between their starts. Neither sees the other's.
- **Files that change while they are read**: all files of one start come from one commit.
- **Files that reach outside**: a step that names instructions or a script outside its own folder, by a
  path or a link, is a mistake.
- **Very large files**: files over a stated size are refused at the start like any other mistake.
- **Retries**: a start that was refused for the files, or a task that `ready` sent back (FR-013), is not
  tried again and again by the runtime; the coordinator is told once for each reason. Other tasks start as
  before.
- **Hand-off without an issue**: the worker checks the brief instead and closes nothing.
- **Hand-off with work left in the issue**: an issue that has more tasks stays open; the comment says what
  is done.
- **Hand-off when GitHub refuses**: a token that may not close the issue leaves it open and the
  coordinator is told.
- **An issue GitHub closed by itself** through the text of the pull request: the hand-off still checks the
  lines, and opens the issue again when one does not hold.
- **No room for the hand-off**: the worker waits for room on its machine like any resumed worker; its pod
  is kept until the hand-off ended or was given up.
- **Several pull requests in one task**: the hand-off starts once, after the last one is merged.
- **Upgrade**: a task that started before this feature was installed has no fixed flow. It finishes with
  the instructions it started with.
- **Browsers**: the reason on the card reads the same in Chromium, Firefox and Safari, on a phone's width
  too, and long paths wrap.

## Requirements *(mandatory)*

The flow file, the step folders, the exit codes and the three commands are what a project's developers
read and write. Their form is therefore part of this specification.

### Functional Requirements

**Actions and steps**

- **FR-001**: The flow MUST consist of these actions, in this order, in the board's existing columns:

  | Column | Actions |
  |---|---|
  | To do | `ready`, `choose-flow`, `prepare` |
  | Plan | `write-plan`, `review-plan` |
  | Implement | `build`, `check`, `review`, `open-pr` |
  | Implement, when the task comes back | one of `on-red`, `on-changes`, `on-conflict` |
  | Done, after the merge, or after the success report of a task without a pull request | `hand-off` |

  A project MUST NOT be able to add a column or an action.
- **FR-002**: For each action a project MUST be able to put steps **before** it, put steps **after** it,
  **replace** it, or **skip** it with a reason. An action MUST run as: its before steps, the action, its
  after steps; within before and within after, first the framework's, then the preset's, then the
  project's. Steps before and after a skipped or replaced action MUST still run.
- **FR-003**: A step MUST be one of four kinds, and MUST pass only as follows:

  | Kind | Passes when |
  |---|---|
  | command | it exits with 0. 1: the worker fixes the cause and the step runs again. 2 or any other code: it could not run, and the coordinator is asked. |
  | prompt | the worker reports it done |
  | skill, by name | the worker reports it done |
  | review, by a rubric | a fresh reviewer that did not write the change and has no editing tool (FR-006) gives the verdict *clean* for the current commit |

  A step of any kind that passes its time limit could not run, and the coordinator is asked.
- **FR-004**: A before, after or replace entry MUST name a step, and MAY carry conditions on changed
  paths, issue labels and the chosen flow. The step MUST run only when all conditions given match. Paths
  are matched against what the task has changed when the step is reached, labels against those the issue has
  when the task starts. A command of one line MUST be
  possible without a step folder. A replacing step whose conditions do not match leaves the action as it
  was.
- **FR-005**: `write-plan`, `build`, `open-pr`, `on-red`, `on-changes`, `on-conflict` and `hand-off` MUST
  NOT be skippable. They can be replaced. Every skip MUST have a reason. An owner's fast-path label
  keeps its meaning (Edge Cases).
- **FR-006**: A step folder MUST be able to state the step's kind, its instructions, rubric or command, its
  scripts, the names of the variables it needs, and its harness. The kind MUST decide where a step runs and
  which harness it may state:

  | Kind | Runs | Harness it may state |
  |---|---|---|
  | command | as a process the worker starts, never as an agent | time limit only |
  | prompt, skill | in the worker's own conversation when it states no harness or only a time limit; as a fresh agent when it states any part other than the time limit | all of it |
  | review | always as a fresh agent | all of it |

  A fresh agent MUST run with exactly what the step states; what it leaves out has a documented default.
  An **editing tool** is one that writes files, or starts another agent. A review MUST NOT name one, and
  its default tools hold none. A shell tool is not an editing tool, because a reviewer reads the diff and
  runs tests with it. A review after which the commit, or a file that Git does not ignore, is different
  MUST count as a failed attempt, whatever its verdict.
- **FR-007**: A command step MUST get the task, the issue, the column, and the base and head commit as
  environment variables whose names start with `MICOLD_FLOW_`.
- **FR-008**: The pull request MUST be opened only after `check` and `review`, where they are not skipped,
  passed for the commit it is opened with. After `on-red`, `on-changes` and `on-conflict` the same holds
  before the pull request is reported again. In this feature the worker's instructions carry this rule;
  the runtime does not prove it (Out of scope).
- **FR-009**: After three failed attempts at one step, the worker MUST stop and ask its coordinator.
- **FR-010**: A project's files MUST NOT be able to change who approves or merges, holds, the limits of
  the board, or who answers an owner's question. All steps MUST run in the worker; neither the
  orchestrator nor a coordinator runs a project's command.

**The light preset**

- **FR-011**: A project without flow files, and a project that names the preset `light`, MUST get
  the following, except as FR-017 says for a file that replaces the worker's instructions:

  | Action | Default |
  |---|---|
  | `ready` | the issue has a goal, scope and acceptance lines; without an issue, the brief says what is to be done |
  | `choose-flow` | there is one flow |
  | `prepare` | nothing |
  | `write-plan` | a short plan in Markdown |
  | `review-plan` | nothing |
  | `build` | follow the plan; for code, the test first |
  | `check` | nothing, until the project names its command |
  | `review` | a fresh reviewer reads the diff |
  | `open-pr` | rules for title, text and draft state |
  | `on-red` | decide whether the code, a flaky test or CI is at fault, then act |
  | `on-changes` | answer each comment of the review |
  | `on-conflict` | merge the default branch in, check again |
  | `hand-off` | check the acceptance lines on the default branch, file follow-ups, close the issue |

- **FR-012**: The default steps MUST have the same form as a project's steps, and nothing in the preset may
  assume a programming language or a tool other than Git, GitHub and Claude Code.
- **FR-013**: When `ready` does not pass, the task MUST go back to To do with the reason on the card, and
  its coordinator MUST be told; no plan is recorded and no attempt is held against the task. The worker's
  unit MUST be closed and its pod be free to go. The runtime MUST NOT start the task by itself again,
  through auto-start or as **First**, until its coordinator starts or moves it or the owner presses **Run
  first** again, as for a start that failed today. Other tasks start as before.

**Where the rules come from**

- **FR-014**: The flow file MUST be `.micold/flow/flow.toml` and a step folder
  `.micold/flow/steps/<name>/` in the harness repository. Both MUST be read from its default branch, all
  from one commit, never from a worker's branch.
- **FR-015**: At the start of a task the combined flow and the commit it was read from MUST be stored with
  the task, before its worker runs, with everything a step needs: instructions, rubrics, scripts, the
  skills it uses, the MCP servers it uses, and the text of the default steps.
- **FR-016**: Every step of a running task MUST run from what was stored. An edit on the worker's branch,
  a change of the default branch, another choice of harness repository, a resume, a new pod and an update
  of the framework MUST NOT change it. A new start of a task that went back to To do reads the files again.
- **FR-017**: A project's own additions to the worker's instructions (`.micold/prompts/worker.md`), which
  are read from the worker's own worktree today and are not found in a workspace of several repositories,
  MUST follow FR-014 to FR-016 as well. In both of its forms an unknown placeholder is a mistake (FR-020).
  The file has two forms today, and both MUST keep working:
  - An **addition** MUST reach the worker together with the combined flow.
  - A file that **replaces** the worker's instructions (its first line is `<!-- micold: replace -->`) MUST,
    in a project without a flow file, take the place of every action but `hand-off`, which then runs as in
    the light preset. FR-005 and FR-008 do not hold for such a project. Beside a flow file it is a mistake
    (FR-020). The show command MUST say that such a file is in force.
- **FR-018**: The text the runtime itself gives a worker, in its instructions and its first message, MUST
  NOT contradict the combined flow, and MUST NOT repeat what an action already says.
- **FR-019**: Until M3 this repository MUST hold no flow file. It MUST hold a `.micold/prompts/worker.md`
  that replaces the worker's instructions (FR-017) with today's text, without its section on finishing after
  the merge, which `hand-off` takes over. Its workers so keep running today's autopilot, which this feature
  does not change.

**Mistakes**

- **FR-020**: A start MUST be refused when the files have a mistake: a syntax error; an unknown action,
  operation, key, kind, preset or condition; a part of the harness that the step's kind may not state, or a
  review that names an editing tool (FR-006); a named step, file or skill that does not exist; a file
  outside the step's folder; a forbidden or unreasoned skip; a contradiction, a flow file beside a file
  that replaces the worker's instructions included (FR-017); a
  `.micold/prompts/worker.md`, addition or replacement, with an unknown placeholder; a framework version the install does not have; or a missing MCP server or variable
  (FR-021).
- **FR-021**: A start MUST be refused when a step names an MCP server that the harness repository's
  default branch does not set up, or a variable that a worker of the project would not have. A step's
  files MUST NOT hold secrets; the documentation says to name a variable instead.
- **FR-022**: A refusal MUST name every mistake with its file, line where there is one, and reason. The
  card MUST show it on the task in To do, the coordinator MUST get the same text as the answer to its
  start, and it MUST go with the next start that succeeds. A start by the runtime itself is refused in the
  same way and tells the coordinator once.
- **FR-023**: When the default branch, a file on it or the labels of the task's issue cannot be read, the start
  MUST be refused with that reason, told apart from a mistake in the files. Only a default branch that was
  read and has no flow file gives the light preset.

**Commands**

- **FR-024**: There MUST be a command that **checks** a project's files. It MUST apply the same rules and
  give the same text as a start, exit with a failure on a mistake, and work in a checkout and in CI without
  a running Micold. A developer of any project, and its CI, MUST be able to get this command and those of
  FR-025 and FR-026 without access to a private repository. What only Micold can know (whether a variable is
  set for the project's workers) the check MUST list as not verified, not as passed.
- **FR-025**: There MUST be a command that **shows** the combined flow of a checkout: each action, its
  steps in order, their conditions, the layer of each step and the reason of each skip.
- **FR-026**: There MUST be a command that **copies** a default step into the project's step folders. It
  MUST NOT overwrite, and MUST say how to put the copy in use.
- **FR-027**: The framework MUST live in this repository, in one place and in a folder of its own, and MUST be part
  of the worker's image as it is at the commit the image is built from. A worker MUST NOT fetch it at its
  start. It MUST be released with the application, under the application's version and licence; it MUST NOT have
  releases of its own.

**After the merge**

- **FR-028**: When a task's last pull request is merged, by the runtime or by a person, its worker MUST get
  one hand-off turn, in the same conversation where that is still possible, with the `hand-off` action and
  the steps before and after it.
- **FR-029**: The hand-off MUST check each acceptance line of the issue against the default branch, comment
  the result on the issue, and close the issue when all lines hold and no other work of it is left.
  Otherwise the issue MUST be open at the end and what is left MUST exist as an issue. A step that replaces
  `hand-off` takes over this work. Whichever step ran, when the issue is open after the hand-off, the
  coordinator MUST be told. The hand-off ends with a report that says whether the pull requests are merged,
  whether changes of the task are still needed and whether the issue is closed, open or none; with changes needed the
  task MUST return to IMPLEMENT, and else it is Done (#3159).
- **FR-030**: During the hand-off the task MUST be in HANDOFF (#3159), take no place in a column and hold up no other
  task. The unit MUST be closed, and its pod be free to go, when the hand-off ended or was given up, unless
  a person's session runs in it (FR-035).
- **FR-031**: A hand-off MUST have a time limit. One that fails or passes it MUST be tried once more, and
  then be given up: the task is Done, and the coordinator is told that it is not finished.
- **FR-032**: When the worker of a task without a pull request reports success, the task MUST move to
  HANDOFF at once, and the hand-off MUST then run as after a merge: FR-028 to FR-031 and FR-033 hold for
  it unchanged. A rejected, cancelled or failed task MUST get none.
- **FR-033**: A message to the worker of a finished task MUST be delivered while its hand-off has not
  ended.
- **FR-034**: After the hand-off, a message to that worker MUST be refused at once with a reason: the task is
  finished, and more work needs a new task. It MUST NOT be stored, and MUST NOT reopen the task. The same
  holds while a person's hand-started session still runs there.
- **FR-035**: The runtime MUST NOT stop a session of a finished task that a person started by hand, and
  that session MUST NOT stay marked as parked. A pod in which such a session runs MUST be kept, and holds
  its place as every kept pod does, until the person ends the session or discards the pod. After that
  today's rule applies: the pod is removed once everything in it is saved. This changes today's rule, by
  which saving alone removes it.

**Tests and documentation**

- **FR-036**: End-to-end tests through the real orchestrator and daemon MUST cover: the non-Rust project of
  story 2, the edit on the worker's branch of story 3, the project without files of story 1, a refused
  start with its card, the hand-off, a message to a worker after its hand-off, and a session of a finished
  task that a person started by hand and that keeps running.
- **FR-037**: The user guide MUST describe the actions, the form of the files with an example, the commands
  with a CI example, what a worker's branch can and cannot change, the hand-off, and when the pod of a
  finished task is removed.

### Key Entities

- **Flow file**: the major version of the framework, the preset, and for each action what is put before or
  after it, what replaces it, or why it is skipped.
- **Step**: a name, a kind, instructions or a rubric or a command, scripts, and an optional harness.
- **Layer**: where a step comes from: framework, preset or project.
- **Combined flow of a task**: the ordered steps of every action with their content, the commit the
  project's files were read from and the framework version. It belongs to one start of one task and does not
  change.
- **Start refusal for the files**: the mistakes found, each with file, line and reason.
- **Hand-off**: whether it is due, under way, ended or given up, and how often it was tried.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A project in a language other than Rust, with no flow file, takes an issue to a merged pull
  request with no step done by hand but the owner's approval.
- **SC-002**: In the project of story 2, 100% of the steps run in the order the show command gives, and the
  reviewer's model, effort, tools and instructions equal those in the files.
- **SC-003**: In every case of story 3 the number of steps that ran differently from the start is 0.
- **SC-004**: For every kind of mistake in FR-020 and FR-021 no worker starts, and the start and the check
  command give the same file, line and reason. The one exception is a variable, which the check command
  lists as not verified.
- **SC-005**: A developer changes one default step of a project (copy, edit, use, check) by touching only
  files under `.micold/flow/`, without restating any other part of the worker's instructions.
- **SC-006**: After each merge the issue is closed with a result for each acceptance line, or it is open
  and the coordinator was told why; no merged task ends in neither state.
- **SC-007**: No message to the worker of a finished task is stored without its sender being told or the
  worker getting it.
- **SC-008**: Reading and checking the files adds at most 5 seconds to a start when GitHub answers
  normally.

## Out of Scope

- The steps of a task on its card or in the project's settings, and refusing a pull request whose required
  step is missing (M2, #3061). The card shows only the reason of a refused start.
- Proof against a worker that reports a step wrongly. CI and the owner's approval stay the gates.
- Moving today's autopilot into the framework, and the Spec Kit preset (M3, #3062).
- Running the flow without the board (M4, #3063).
- Columns or actions of a project's own; command line tools other than Claude Code.
- A project's files turning off the owner's approval, or merging.
- Settings for a project's variables or secrets: a step may use only what workers get today.

## Assumptions

- The actions of To do run at the beginning of the worker's session, before it plans, because steps run
  only in the worker (FR-010) and To do has no worker. The board shows the task in Plan meanwhile, as for
  every started task today.
- An MCP server is "set up" when the harness repository's `.mcp.json` on the default branch names it, or
  the runtime gives it to every worker. This is why the check command can find the mistake without Micold.
- Limits not given by the issue are defaults: three attempts at a step (as many as failed checks return a
  task today) and two tries of a hand-off. The plan sets the time limits and the size limit and documents
  them.
- Approval, merge, holds, the board's limits and the pull request watch stay as they are.
- One task is one pull request. A task with several repositories still has one in each it changes.
- #3007 is merged (1817bc0); new operations follow its use-case form.

### Concerns the plan must settle

Known at specification time, and not requirements:

1. **The framework's place.** It lives in this repository (FR-027), which is public and whose images are built from
   it (constitution, *Distribution*). The plan must name the folder, and say by which way another project gets the
   commands (FR-024) without the rest of this repository, and without disturbing the application's releases.
2. **Loading from the image.** That a framework packed into the worker's image is loaded into a worker's
   session, at the fixed version, is not proven. Prove it with the real Claude Code before anything is
   built on it. Settings in a repository alone do not install a plugin.
3. **Protection of skills and scripts.** Agents given at launch win over those in the worktree. For skills
   and scripts a step uses, an equal protection must be found and shown by a test.
4. **Language.** The design proposes a Python program for combining and checking. The constitution
   (Principle V) asks for core logic in Rust, and the start and the check command must give the same result
   (FR-024). The plan must name one implementation for both or justify an exception.
5. **Size.** The feature is more than one day of work; the plan splits it into milestones.

### Facts checked in the code (1817bc0)

- The worker's extra instructions are read from the session's own directory, so a worker's branch can
  change them, and in a workspace of several repositories they are not copied to the root
  (`micold-daemon/src/platform/state.rs`, `role_prompt_launch_for`; `workspaces/workspace_root.rs`).
- The unit of every item that is done is closed at once, whoever merged it, so the *Handoff* of
  `micold-core/prompts/worker.md` cannot run after a merge (`micold-orchestrator/src/coordination/merge_gate.rs`,
  `clear_away`).
- A task that starts in Plan gets a fixed text about `record_plan` after its brief
  (`coordination/operations/start_task.rs`, `first_prompt`).
- The card already shows a stored reason for a refused start, today only for missing access
  (`start_refusal`, `AccessRefusal`).
