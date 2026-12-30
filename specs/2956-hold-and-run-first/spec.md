# Feature Specification: Put tasks on hold and run one task first

**Feature Branch**: `claude/project-thread-an7a1x` (spec number = issue number)

**Created**: 2026-12-24

**Status**: Closed 2026-12-25 — shipped in PRs #2969, #2980, #2991

**Input**: Issue #2956 "Put tasks on hold and run one task first", verbatim in [Input](#input-issue-2956-verbatim) at the end.
jaro, 2026-12-24: "add ability to pause the work on task with will pause the session. [...] I would like also in such cases put
some work on hold and select CI fix as top prio" and "it should not be limited to only CI tasks but all. sometimes I would like
to start with prioerity some activity and put other things on hold".

**Builds on**: #2814 (board, phases, limits, parked workers), #2910 (auto-start), #2915 (a pod per worker).
**Depends on**: PR #2961, open; see [Dependencies](#dependencies).

## Terms

*Item*, *phase*, *limit*, *slot*, *return*, *parked*, *runtime*, *coordinator* and *worker* mean what they mean in
`specs/2814-kanban-phase-capacity/spec.md` (*Terms*). "Task" and "item" are the same thing here.

- **Hold**: a user's order that a task rests until somebody resumes it. The task is then **on hold** or **held**. It is neither
  BLOCKED (somebody has to act so that it can go on), nor paused (it waits for a free slot and goes on by itself), nor parked
  (its worker is not needed now). A held task can be BLOCKED at the same time.
- **Resume**: take the hold away. From then on the task waits for room like any other, in the order of FR-013.
- **Run first**: mark a task as the one that gets free room before all others. A task with the mark is a **first task**.
- **Room**: everything a task needs to go on: a slot of the phase it goes to, a place under the limit over all projects where
  that limit applies to it, and host room.
- **Host room**: what a live worker session takes on its machine: a place among the sessions the machine admits and, where each
  worker has a pod of its own, one of the pods the installation allows and space for it in the cluster. A pod takes that room for
  as long as it exists, also while its worker is parked.
- **User**: a person with the role owner or operator. A viewer changes nothing.

## Decisions

| # | Question | Answer | Why |
|---|---|---|---|
| D1 | Does a held task keep its slot, as a BLOCKED one does? | **No.** | Told to jaro in the project thread: a held task frees its slot. |
| D2 | Who chooses what goes on hold to make room? | **The user picks the tasks.** Nothing is held without being picked, and picking none is allowed. | Told to jaro in the project thread; issue, *Scope*. |
| D3 | Do tasks that were held to make room go on by themselves when the first task is over? | **No.** A person resumes each. The coordinator is told once that they are still on hold (FR-023). | Issue, *Acceptance*: a held task "is not restarted automatically". |
| D4 | Does "run first" start a task in TODO by itself, also in a project without auto-start? | **Yes.** The user's order is the start. | Issue, *Acceptance*: it "starts it ahead of every other waiting task once room exists". |
| D5 | Is "run first" for tasks in TODO only? | **No, for every unfinished task,** and the mark stays until the task ends, is put on hold (D9), or the mark is taken away. | jaro's case is a task that failed its checks and has to get back into IMPLEMENT before the others. |
| D6 | Ahead of which tasks? | **All tasks that compete for the same room**, of every coordinator and project. | Host room and the limit over all projects are shared by all of them. |
| D7 | Can a user decide on a held task in REVIEW/SHIP? | **Only reject it.** For an approval or a request for changes, resume it first. | An approval that then merges nothing would mislead. Ending a held task must be possible. |
| D8 | Does a held worker's own pod stay, as a parked worker's does? | **No.** The pod is given back and its files are kept. | Issue, *Acceptance*: a held task takes "no host room". |
| D9 | What does a hold do to a first mark? | **It takes the mark away.** A plain resume does not bring it back; "run first" on the held task resumes and marks it. | "Rest" and "go before all others" are opposite orders; the later one counts. |
| D10 | From whom does a waiting first task keep room? | **From every task it does not itself wait for** (FR-017). Of two first tasks, only the one marked last keeps room from the other. | Keeping room also from those that hold the room it lacks would stop the board for ever. |
| D11 | For how long does it keep room? | **Only while tasks of the board have the room it lacks** (FR-018). | Nobody knows when a full cluster, the user's own sessions or a kept pod make room; the others go on until then. |

## Clarifications

### Session 2026-12-24

- Q: May a hold cut off a running turn, so that a build or test run in progress is lost and done again after the resume, or must
  it wait for the end of the turn? → A: It cuts the turn off, and the worker is told so at the resume. jaro, 2026-12-24: the hold
  "will pause the session", to put work on hold while something urgent goes first; a turn can last long, and until its end no
  room would be free. Effect: FR-002, FR-012. _(agent-resolved: issue #2956#Acceptance "worker session stops working";
  docs/user-guide/agent-tools.md `stop_session`: "its processes end", and the conversation can be resumed)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Hold a task and resume it later (Priority: P1)

A user sees a worker busy with something that can wait. They put the task on hold on the board. Its worker's session stops, the
task stays where it is, marked "on hold", and other work can use its room. Later they resume it and the same conversation goes on
in the same workspace.

**Why this priority**: it is the first half of the request, and nothing can make room without it.

**Independent Test**: with IMPLEMENT 1 and one running worker that has an uncommitted file, hold the task: its session has
stopped, the count shows 0/1 and one on hold, and a second task can enter IMPLEMENT. Let the second one leave, resume the first:
the same conversation goes on and the file is unchanged.

**Acceptance Scenarios**:

1. **Given** a task in IMPLEMENT whose worker is in a turn, **When** the user holds it, **Then** the board shows it on hold, with
   who held it and since when, its slot is free at once, and within 30 seconds its session does no more work.
2. **Given** a held task with an uncommitted file, a branch and a pull request, **Then** the file, the branch, the pull request,
   the plan, the transcript and the count of failed checks are as they were, and the transcript can be read.
3. **Given** a held task and room for everything, **When** nobody acts for as long as they like, **Then** the task does not move,
   its session does not start, and it is reported neither as stuck nor as stopped nor as lost.
4. **Given** a held task in IMPLEMENT and a free slot and host room, **When** the user resumes it, **Then** the same conversation
   goes on in the same workspace, its worker is told that it was on hold and goes on, and the mark is gone.
5. **Given** a held task and IMPLEMENT at its limit, **When** the user resumes it, **Then** it shows that it waits for a place in
   IMPLEMENT and takes none; **When** a slot frees, **Then** it goes on without another action, before any task that was not
   started yet.
6. **Given** a task in TODO, **When** the user holds it, **Then** it keeps its position, neither the coordinator nor auto-start can
   start it, and no message names it as startable; **When** the user resumes it, **Then** it can be started as before.
7. **Given** held tasks, **When** the orchestrator restarts, or the machine of a held worker restarts, **Then** each is still on
   hold, in the same phase, and no session of them runs.
8. **Given** a held task whose conversation cannot be resumed any more while its workspace exists, **When** the user resumes it,
   **Then** a new session starts in that workspace with the brief, the plan and what happened meanwhile.
9. **Given** a resumed task that waits for a place in IMPLEMENT because its checks failed, **When** a newer run passes before it
   gets one, **Then** it goes on as a task with green checks, and its count of failed checks is 0 as after any green run.
10. **Given** the coordinator, **When** the user asks it in chat to hold or to resume one of its tasks, **Then** it can do so, the
    effect is the same as on the board, and the board shows that the coordinator did it.

---

### User Story 2 - Run one task first (Priority: P1)

Something urgent comes up: a fix for the checks on main, or anything else. The user chooses "Run first" on its task, sees which
tasks take the room it needs, picks the ones to put on hold, and confirms. The chosen task starts before every other waiting one.

**Why this priority**: it is the other half of the request; hold alone does not say who gets the freed room.

**Independent Test**: with IMPLEMENT 1 taken by a running worker, two tasks waiting in TODO and auto-start on, run the last one
first and pick the running one to hold: the last one starts, the other waiting one does not.

**Acceptance Scenarios**:

1. **Given** room for one more task, tasks A, B and C waiting in TODO in this order, **When** the user runs C first, **Then** C starts
   without a call by the coordinator, with auto-start on or off, and the coordinator is told that it started.
2. **Given** no free room, **When** the user chooses "Run first" on C, **Then** before confirming they see what is full and every
   task that takes the room C needs, with its phase and its coordinator, can pick any number of them, and see whether the
   picked ones free enough.
3. **Given** the user picked A in that list, **When** they confirm, **Then** A is on hold, C is marked "first" and starts as soon as
   the room of A is free, and none of the freed room goes to another task.
4. **Given** the user picked nothing, **When** they confirm, **Then** C is marked "first", shows what it waits for, and starts before
   every other task when room frees by itself.
5. **Given** C keeps room as a first task (FR-018), **When** the coordinator or auto-start tries to start another task that needs
   that room, **Then** that start does not happen; the coordinator's call is refused, naming the first task as the reason.
6. **Given** a first task in CI whose checks fail while IMPLEMENT is full, and other tasks wait to enter IMPLEMENT, **Then** the first
   task gets the next slot in IMPLEMENT.
7. **Given** a held task, **When** the user runs it first, **Then** it is resumed and marked "first" in one action.
8. **Given** a first task whose dependency is not far enough, that is BLOCKED, or whose coordinator is not running, **Then** it shows
   that cause, keeps no room from others, and gets its precedence once the cause is gone.
9. **Given** two tasks marked "first", **Then** the one that was marked last goes before the other, and the board shows the order.
10. **Given** a first task, **When** the user takes the mark away or the task ends, **Then** the order of the others is as without it.
11. **Given** A was held to make room for C, **When** C ends, **Then** A stays on hold and the coordinator gets one message that
    names A as still on hold.
12. **Given** a first task that waits for room, **When** the user holds it, **Then** its mark is gone and the room it waited for
    goes to the others; **When** the user resumes it, **Then** it waits like any other resumed task, without the mark.
13. **Given** a first task whose start failed, **Then** it is in TODO with the cause, still marked, and other tasks take the free
    room; **When** the user runs it first again, **Then** it is started once more, before the others.
14. **Given** a first task whose pod found no space in the cluster, at its start or when it came back after a hold, **Then** the
    task shows the cluster's reason, takes no slot and other tasks go on, also with IMPLEMENT 1; **When** the pod of another
    worker leaves its node, **Then** the first task is tried again before any other start.
15. **Given** two first tasks that both lack a slot and a place for a pod, **When** one of each frees, **Then** the one marked last
    gets both.

---

### User Story 3 - What happens to a held task is not lost (Priority: P1)

While a task rests, its checks fail or a reviewer asks for changes. Nobody is disturbed. When the task is resumed, its worker
gets it.

**Why this priority**: a hold that swallows a failure or a review would lose work, which is what the user wants to avoid.

**Independent Test**: hold a task in CI, let its checks fail and a reviewer ask for changes: nothing starts and the board shows
both. Resume it: it enters IMPLEMENT and its worker reads one message with the failing check and the review.

**Acceptance Scenarios**:

1. **Given** a held task in CI, **When** its checks fail, **Then** it stays in its column on hold, the board shows that its checks
   failed, its count of failed checks does not change and no session starts.
2. **Given** that task, **When** the user resumes it, **Then** it goes to IMPLEMENT as a task that comes back does today, the
   count of failed checks goes up by one as it enters, and its worker reads one message with the pull request, the commit and the
   failing checks.
3. **Given** a held task in CI or REVIEW/SHIP, **When** a reviewer asks for changes on GitHub and it is resumed, **Then** its worker
   reads that review.
4. **Given** a held task whose checks failed and then passed on a newer run, **When** it is resumed, **Then** it goes on as a task
   with green checks, and its worker is not started for the old failure.
5. **Given** a held task whose worker had asked a question, **When** the user answers it, **Then** the answer is kept, no session
   starts, and the worker reads it once the task is resumed.
6. **Given** a message sent to the worker of a held task by its coordinator, **Then** the sender is told that the task is on hold,
   and the worker reads the message once after the resume.
7. **Given** a held task in REVIEW/SHIP that was approved, **Then** nothing merges; **When** it is resumed with the same commits,
   **Then** the approval still holds and it merges as before the hold; with a new commit the approval is void as today.
8. **Given** a held task, **When** somebody merges its last open pull request on GitHub, **Then** the task ends as merged on GitHub,
   as today, and the hold ends with it. (BUG-3155) Not when #2814 FR-039 keeps the task going: it stays on hold.

---

### User Story 4 - Hold, resume and run first on the web board (Priority: P1)

The board shows what is on hold and what runs first, and offers the actions to whoever may change things, in English and Polish.

**Why this priority**: the board is where the user sees that there is no room, and it works also when the coordinator is busy.

**Independent Test**: in the web client with running, waiting, held and first tasks, hold, resume and run a task first by keyboard
alone at phone width; a second window shows each change without a reload; repeat in Polish.

**Acceptance Scenarios**:

1. **Given** a user and an unfinished task of any coordinator on the board, **Then** the task offers "Hold", or "Resume" when it is on
   hold, and "Run first"; a first task offers the way to take that mark away and, while it does not go on, "Run first" again, to
   start it once more after a failed start or to pick more tasks to hold.
2. **Given** a column with 2 working tasks and 1 on hold at limit 2, **Then** its header shows `2/2` and one on hold, in words and
   not by colour alone.
3. **Given** a held task in CI whose checks failed, **Then** the task shows both, and who held it since when.
4. **Given** a resumed task that waits, **Then** it shows for what: a place in the named phase, or room on its machine.
5. **Given** a viewer, **Then** they see the marks and no action, and a request sent past the page is refused.
6. **Given** two windows, **When** a task is held, resumed or marked in one, **Then** the other shows it within 5 seconds.
7. **Given** English, Polish, the longest and the right-to-left test languages, **Then** every new text is translated, readable and
   not cut off.

---

### User Story 5 - Holding a worker with its own pod frees the pod, and no work is lost (Priority: P2)

Where each worker has a pod of its own, pods are the scarce thing. Holding a task gives its pod back, so that an urgent task
gets one, and keeps everything the worker had.

**Why this priority**: without it, a hold makes no room on an installation whose pods are all taken. It comes after US1 because
installations without worker pods do not need it.

**Independent Test**: with room for one worker pod, hold the running worker, which has an uncommitted file, a commit that was not
pushed and a stash; run a second task to its end; resume the first: the file, the commit and the stash are there and the same
conversation goes on.

**Acceptance Scenarios**:

1. **Given** every place for a pod is taken, **When** the user holds a task, **Then** within 60 seconds after its session stopped
   its pod is gone, its files are kept, and a waiting task gets the place.
2. **Given** a held task whose pod was given back, **When** it is resumed and there is a place and a node for it, **Then** the
   pod comes back on the same files and the same conversation goes on.
3. **Given** a held task whose pod was given back and no free place, **When** it is resumed, **Then** it shows that it waits for room
   on a machine, spends no failed attempt, and goes on when there is room.
4. **Given** a task whose worker is still starting, **When** the user holds it, **Then** the start stops, nothing of it is left within
   60 seconds, and the task is in TODO at its old position, on hold.
5. **Given** a held task with unsaved work, **When** its unit is closed, its worktree is deleted by the coordinator or the coordinator
   is removed, **Then** the unsaved work is reported and kept, or confirmed as lost, as for a task that is not on hold.
6. **Given** the kept files of such a closed unit, which have no pod, **When** an owner or operator starts its session to save the
   work, **Then** the pod comes back on the files when there is a place, the row shows that it waits until then, and pod and files
   are gone within 60 seconds after the work is saved and the turn ended; **When** they discard it instead, **Then** no pod is
   needed.
7. **Given** a resumed task and a coordinator that both wait for a place for their pod, **When** one frees, **Then** the
   coordinator gets it.

---

### Edge Cases

**Empty input**

- "Run first" on the only task, with room: it starts at once and nothing is offered to hold.
- Nothing on the board takes the room that is missing (the user's own sessions fill the machine): the list is empty and says that
  the room is taken by sessions outside the board. The task keeps its mark and no room: the others go on, on other machines
  too, and it is first when a place frees (FR-018).
- Every task is on hold: the board shows it, nothing starts, and new tasks can be queued and started.

**Failure**

- The machine of the worker cannot be reached when the task is held: the hold and the free slot count at once, and the task shows
  that its worker could not be stopped yet. It is stopped when the machine is back. Its host room frees then, not before.
- The machine that holds the workspace of a held task is lost: the task is marked BLOCKED with that cause as today, and stays on
  hold. Resuming it does not clear that mark.
- The worker had failed or was stopped before the hold: resuming starts it again when there is room.
- A resumed task finds a slot but no host room: it waits and takes neither, so that it does not block others with a slot it cannot
  use, and shows that it waits for room on a machine (FR-011).
- A pod that comes back after a resume finds no space in the cluster: the task gives its slot and its place back and waits, its
  files are kept, and it is tried again as a first task is (FR-016, FR-029).
- A task that was resumed in CI without a pod has to return while every place for a pod is taken, one of them by a worker that waits
  for a slot in CI: the task gives up its slot in CI, so that the other one goes on and its place can free (FR-029).
- No machine will ever have space for the pod of a first task: it shows the cluster's reason and, new or resumed, holds up nobody
  between the tries, which get as rare as one in 60 minutes (FR-016, FR-018).
- A coordinator waits for space in the cluster, and the pod of a first task cannot be made meanwhile: the first task keeps no slot,
  so that the parked workers go on and their pods can go (FR-018).
- A user tries to start the session of a held task by hand, or to type into it: it is refused with a message that says to resume
  the task. Nothing typed is lost without that message.
- The check of a pull request cannot be read while the task is on hold: as today, and no message is sent about it.

**Concurrency (Principle II)**

- Two users hold, resume or mark the same task at once: the requests are applied one after the other, and holding a held task or
  resuming one that is not on hold changes nothing and is no error. Every window then shows the same state.
- The user holds a task in the moment it moves to another phase: it is on hold in the phase it reached. No move follows the hold.
- The user holds a task whose merge was already sent to GitHub: the merge is not called back. When it succeeds the task is done;
  when it is refused the task stays on hold.
- The worker reports a pull request or a plan in the moment of the hold: a report that arrived first counts; the session makes
  no further one. A report that was not accepted is made again after the resume.
- A task that was picked to be held ended before the user confirms: it needs no hold, the others are held, and the chosen task
  runs first. A task that was not offered is never held.
- A hold and a resume directly after it: exactly one session of the worker runs in the end.
- Sessions that are not part of a held task, also those of the same coordinator, are not interrupted by a hold.

**Rules of the board**

- A task that comes after a held one waits as it would if that one did not move, and names it as on hold. A held task in
  REVIEW/SHIP has no slot, so a task that comes after it does not enter REVIEW/SHIP (#2814 FR-019).
- The user runs a task first that comes after a running one: the task it waits for is in the list, marked as such, and cannot be
  picked. When that one is already on hold, the board says so.
- A first task in TODO needs a slot in IMPLEMENT (fast path), which is free, and a place for a pod, but every place belongs to
  parked workers whose checks failed and who wait for that slot: they get it, one after the other. The first place that frees is
  kept for the first task.
- Every place for a pod belongs to kept pods of closed units and to coordinators: a first task that needs one keeps no slot and no
  place under the limit over all projects from the others, and shows who has the places (FR-018).
- A first task needs a slot in IMPLEMENT and a place under the limit over all projects, and that limit is used up by planned tasks
  that wait for that slot: they get it, and the first place under the limit that frees is kept for the first task.
- A first task waits for a phase from which tasks can only leave by changing places with returning ones (#2814 FR-009): the change
  of places still happens, since it takes no room from the first task.
- A limit is lowered or raised while tasks are on hold: held tasks do not count, so nothing changes for them.
- A resumed task reaches the limit of failed checks as it enters IMPLEMENT: it is BLOCKED and the user is asked, as today.
- A task that is on hold in REVIEW/SHIP longer than the review reminder time: no reminder (FR-005).

**Coordinator and project life cycle**

- The coordinator is stopped or its machine is replaced: its held tasks stay on hold, users can still hold and resume its
  tasks, and its next session is told in its briefing which tasks are on hold and which run first.
- The coordinator is removed: its held tasks end like its other started or waiting tasks do today.
- The project leaves the coordinator's selection: started tasks can be held and resumed; one in TODO is BLOCKED as today.
- Workers that a coordinator starts without a queued task are not on the board and cannot be held (see *Out of scope*).

**Browsers (Principle VI)**: the marks, the actions and the choice of tasks work the same in Chromium, Firefox and WebKit, at
phone width, by keyboard and with a screen reader.

## Requirements *(mandatory)*

### Functional Requirements

**Holding**

- **FR-001**: A user MUST be able to put any unfinished task on hold and to resume it, in every phase: TODO, PLAN, IMPLEMENT, CI
  and REVIEW/SHIP, also when it is BLOCKED or waits for room. An ended task cannot be held. The user can add no condition or end
  date to a hold.
- **FR-002**: When a started task is held, its worker's session MUST stop working within 30 seconds while its machine can be
  reached, also in the middle of a turn, and otherwise as soon as the machine is back. The hold does not wait for the end
  of the turn: it cuts the turn off with everything the session runs (commands, builds, subagents).
- **FR-003**: A hold MUST keep the task's phase, branch, workspace with its uncommitted work, pull requests, plan, conversation,
  history, position in the queue, count of failed checks, approval and open question.
- **FR-004**: From the moment it is held, a task MUST count in no limit of a phase, not in the limit over all projects, and not
  among the tasks that wait in PLAN for auto-start (#2910). Its host room MUST be free as soon as its session has stopped.
- **FR-005**: While a task is on hold the runtime MUST NOT start it, move it, merge it, make its draft pull request ready for
  review, or start or restart its session, and MUST NOT report it as stuck, stopped, failed or lost because its session does not
  run. The only changes are its end (FR-010), new marks and facts about it, and what a person orders. Time on hold, and time in
  which it then waits for a slot (FR-035), MUST NOT count for the review reminder, and none is sent during it.
- **FR-006**: Every attempt to start or continue a held task or its session in another way than resuming it (the coordinator's start,
  auto-start, a session started by hand, a text typed into the session) MUST be refused with a cause that says that it is on hold.
  No message about free room MUST name it.
- **FR-007**: Holds, first marks, their order, who gave them and when, MUST survive a restart of the orchestrator, of the
  worker's machine and of the coordinator, and the loss of the worker's session, on both supported databases.
- **FR-008**: What happens to a held task's pull requests MUST go on being read and shown on the task: checks, reviews, conflicts,
  a merge, a close. It starts no session, moves nothing, counts as no failed check, and sends no message that asks somebody to
  act.
- **FR-009**: A question of a held task's worker MUST stay answerable. The answer, and every message to the worker, MUST be kept
  and read by the worker exactly once after the resume. An agent that sends a message MUST be told that the task is on hold.
- **FR-010**: A held task MUST end, without being resumed first, when it is cancelled in TODO, its unit is closed, its coordinator
  is removed, all its pull requests are merged on GitHub (unless #2814 FR-039 keeps the task going, BUG-3155), or a user rejects it, each with the result it has today. Rejected
  "back to TODO" it stays on hold there. Approving a held task and asking for changes to it MUST be refused with the cause that
  it is on hold; an approval given before stays valid by the existing rules.

**Resuming**

- **FR-011**: On a resume the runtime MUST decide from the facts of that moment which phase the task needs: IMPLEMENT when its
  checks failed, changes were requested or a conflict came up, or a part was merged and more follows (#2814 FR-039,
  BUG-3155); the next phase when it is ready for it; otherwise the phase it is
  in. The task MUST go on there when all the room it needs is free, taking it together, and otherwise wait without a slot and
  without host room, showing what it waits for. It needs host room only where its worker has something to do. A return due at the
  resume follows the rules for returns (overflow, count of failed checks, #2814 FR-014 and FR-035). Otherwise it is admitted only
  below the limit of the phase and, into PLAN or IMPLEMENT, below the limit over all projects.
- **FR-035**: While a resumed task waits for room, it is not on hold: it stays in its column and
  - the phase it needs MUST be decided again with every new check result, review, conflict, plan or answer;
  - its count of failed checks MUST go up only when it enters IMPLEMENT for them, and a green run before that sets it to 0 (as in
    #2814 FR-035);
  - it MUST NOT merge, also when it is approved, until it has a slot in REVIEW/SHIP;
  - in REVIEW/SHIP it MUST offer every decision that a task with a slot offers. An approval given there is kept by the existing
    rules and merges once it has the slot; requested changes make it wait for IMPLEMENT;
  - starting its session by hand, or typing into it, MUST be refused with the cause that it waits for room, and for which. A
    message to its worker is kept and read as in FR-009.
- **FR-012**: When the resumed task needs its worker and has room, the same conversation MUST go on in the same workspace; when that
  conversation cannot be resumed, a new session MUST start in that workspace with the brief, the plan and what is pending. The
  worker MUST read in one message that the task was on hold, whether the hold cut off a turn (what ran then did not finish and may
  have to be done again), and everything that has to be done because of what happened meanwhile: failing checks, requested
  changes, a conflict. A result that a newer one replaced is left out.
- **FR-013**: When several tasks wait for the same room, it MUST go to them in this order: first tasks, the one marked last
  before the others; tasks that return; started tasks without a slot, resumed ones among them, the longest waiting first; then
  the order of #2814 FR-008. Host room MUST be given in the same order. A task that lacks another kind of room as well does not
  hold up those after it, unless it is a first task that keeps room (FR-017, FR-018).
  *Amended by #2904:* the started tasks without a slot include those that gave up their slot because their worker was dead and whose
  worker runs again (2904 FR-011).
- **FR-014**: A resumed task that is BLOCKED MUST take no room until the mark clears, also not for a return, except that a worker
  that had failed or was stopped is started again by the resume, which clears that mark. A task that waits for room after a resume
  can be held again.

**Running first**

- **FR-015**: A user MUST be able to mark any unfinished task as first and to take the mark away. On a held task the mark also
  resumes it. The mark MUST stay through all phases until the task ends, is put on hold, or a person takes it away. A hold takes
  the mark away, and a plain resume does not bring it back. It changes no position in the queue. Marking a first task again makes
  it the one marked last.
- **FR-016**: A first task in TODO MUST be started by the runtime as soon as it can start and there is room, with auto-start on
  or off, with the same effects as a start by its coordinator, and its coordinator MUST be told once. It is started only while
  its coordinator runs. The cap on tasks that wait in PLAN (#2910 FR-006) does not hold it back. A start that fails is reported
  with its cause and is tried again only when a person or the coordinator starts the task or marks it as first again. A start
  that ends because the cluster has no space (#2915 FR-013) is no failed start: the runtime MUST try it again, before any other
  start, as soon as a worker's pod that had a node is released or given back, and otherwise when the silence of #2915 FR-014
  ends (after 5 minutes, later after up to 60). A pod that is released because it found no space frees none: neither a try nor
  the end of the silence follows from it.
- **FR-017**: A first task that waits for room *keeps* one place of every kind of room it needs, until it has them all: a task
  after it in the order of FR-013 MUST get a place of such a kind only when one is left for the first task after that. This
  holds for a start, a return (its overflow too), a move forward and a resume, and for host room that a worker without a queued
  task would take. Of two first tasks only the one marked last keeps room from the other. A start refused for this reason MUST
  name the first task. These are not held up:
  - a task that the first task itself waits for: one that holds a place of a kind of room of which none is free for the first task (a
    slot, a place under the limit over all projects, host room), or one that such a task waits for in turn, also by way of
    another first task;
  - the exchange of #2814 FR-009, a coordinator's own pod (#2915 FR-015) and sessions a user starts by hand.

  So the first task gets each place that frees, and the tasks whose going on frees one are never stopped for it.
- **FR-018**: A first task MUST keep room only while all of this is true, in every phase, whether it is new, returns or was resumed:
  - it lacks nothing but room: no dependency, answer, setting, machine that can be reached or, for its start, running coordinator is
    missing, and it is not BLOCKED;
  - its last start did not fail, or it was started or marked again since (FR-016);
  - its pod did not find the cluster without space, or the next try is due (FR-016, FR-029). Between the tries it holds no slot and no
    place either;
  - no waiting coordinator stops the making of a pod it needs (#2915 FR-015);
  - of every kind of room of which none is free for it, a task on the board holds a place, or a place is being given back. What
    is outside the board does not count: sessions a user started, coordinators, workers without a queued task, kept pods of
    closed units, and anything of a held or ended task on a machine that cannot be reached.

  While one of these is not true, the others go on as if the task had no mark. It keeps the mark, and it is again before all others
  as soon as all are true or the room is there. The task MUST show what it lacks: the condition that is not true, or the full
  kinds of room and the tasks that hold them, with those that wait for a person marked as such. Where
  something outside the board holds a full kind of room, the task MUST say what: sessions a user started, coordinators, workers
  without a queued task, kept pods, or what a held or ended task still has on a machine that cannot be reached. The user can then
  act on those, or hold the tasks that are in the list of FR-019. Running first MUST NOT override a dependency, a limit, a block,
  an approval or a check.
- **FR-019**: Before "run first" is confirmed, also when it is chosen again on a first task that waits, the user MUST see
  whether there is room and, if not, what is full and every task that takes room the chosen one needs: its title, phase,
  coordinator, project, whether a worker is busy on it and whether it is itself marked first (a hold takes that mark away). The
  user picks any number of them, and MUST see whether the picked ones free enough. The task that the chosen one comes after is
  shown and cannot be picked.
- **FR-020**: Holding the picked tasks and marking the chosen one MUST be one action: no other task gets the freed room in between,
  and it is never left half done, also across a restart.

**Coordinator and audit**

- **FR-021**: A coordinator MUST be able, for the tasks of its own queue, to hold, resume, run first and take the mark away, with
  the same effects and refusals as a user, naming the tasks to hold for the first one. Its instructions MUST say to do so only
  when the user asks, and to ask the user which tasks to hold. For a task of another coordinator it is refused. A worker can do
  none of these.
- **FR-022**: The coordinator's list of its tasks and its briefing MUST show which are on hold, since when and by whom, and which
  run first. Its instructions MUST say that a held task is not dead: do not restart, replace or close it.
- **FR-023**: When a user holds, resumes or marks a task on the board, its coordinator MUST get one durable message. When a first
  task ends or loses its mark, its coordinator MUST get one message naming the tasks that were held to make room for it and are
  still on hold; tasks of another coordinator are named to that one.
- **FR-024**: Every hold, resume, mark and removal of a mark MUST be in the audit log with the user or coordinator, the task and the
  time, and a hold given to make room with the task it was given for.

**Board**

- **FR-025**: A held task MUST stay in the column of its phase, marked "on hold" with who held it and since when, beside its other
  marks. A column MUST show the number of held tasks apart from its count. A first task MUST be marked, with its order when
  there are several. None of these marks relies on colour alone.
- **FR-026**: The board MUST offer hold, resume, run first (also again, on a first task that does not go on) and its removal to
  an owner and an operator on every unfinished task it shows, also one of another coordinator and also while the coordinator is
  stopped. The server MUST refuse them to a viewer. All open windows MUST follow without a reload.
- **FR-027**: Every new text MUST exist in every language the web client supports (today English and Polish), with plural forms for
  counts and localized times.

**Workers with a pod of their own**

- **FR-028**: Where a worker has a pod of its own, holding its task MUST give the pod back within 60 seconds after the session
  stopped, so that it takes none of the pods the installation allows, and MUST keep its files, its identity and the access it
  had. The files stay as long as they would without the hold.
- **FR-029**: Resuming such a task MUST bring the pod back on the same files once a place and a node are free, in the order of
  FR-013. Waiting for it is no failed attempt, and no message calls the worker lost, stopped or unreachable meanwhile. A task
  that needs no worker at the resume (its checks run, or it waits for a decision) goes on without a pod. When it needs its
  worker later, also for a return, it takes the slot and the place for the pod together; while there is no place, it gives up
  the slot it has and waits as after a resume (FR-011, FR-035). When the cluster has no space for the pod within the bound of
  #2915 FR-013, the pod is released, the slot and the place are given back, the files are kept, and the task waits without a
  slot in the phase it reached. It is tried again at the times of FR-016, for which this counts like a start that found no
  space; the same failed checks count once, however often it is tried. While a coordinator waits for a place or for space as in
  #2915 FR-015, no worker pod is brought back.
- **FR-030**: The rules for unsaved work of #2915 MUST hold for a held task without starting its pod: what is unsaved is read
  before the pod is given back and reported when the unit is closed, its worktree is deleted or its coordinator is removed. When
  it could not be read, the files are kept and shown as unknown. Files with unsaved work never go without a user's confirmation.
  After the unit is over, an owner or operator MUST be able to
  - start the worker's session to save the work: the pod comes back on the files, waiting for its place like a task that returns
    (FR-013) and taking no slot. When the cluster has no space for it, it is released and tried again as in FR-029. From then on
    it is a kept pod, checked and released as #2915 FR-019 says;
  - discard the files, without a pod, after the confirmation of #2915 FR-019 that lists what is lost or says that it is unknown.
- **FR-031**: Holding a task whose worker is still starting MUST stop the start as cancelling it does (#2915 FR-011), with the
  task back in TODO at its old position and on hold.

**Proof and documentation**

- **FR-032**: Every milestone MUST ship an end-to-end test with a real orchestrator and a real daemon that would fail without it.
  Together they MUST cover: holding a running task, running another one first, resuming the held one, a check that fails during
  the hold, and a restart of the orchestrator during the hold. They need no cluster; only what a cluster alone shows (a pod given back
  and its files kept, FR-028 to FR-030) is tested on one.
- **FR-033**: The web client MUST be tested in the three browser engines against the fake backend, and the fake backend and the
  orchestrator MUST pass the same scenarios for every new request, refusal, mark and cause (#2814 FR-062).
- **FR-034**: The user guide (coordinators) and the coordinator's instructions MUST describe hold, resume and run first in the same
  change that ships them.

### What changes from earlier specifications

| Rule | Now |
|---|---|
| #2814 FR-004, #2910 FR-003: only `start_task` or auto-start takes a task out of TODO | The runtime also starts a task that a user or, on their request, the coordinator marked as first (FR-016). |
| #2814 FR-005, FR-006: the runtime applies a move when its event and the capacity allow it | Not while the task is on hold; the event counts at the resume (FR-008, FR-011). |
| #2814 FR-008: returns first, then tasks that gave up their slot, then the queue | First tasks go before all; resumed tasks are among those that gave up their slot (FR-013). |
| #2814 FR-010, FR-015: a limit counts every item in the phase except those paused for their dependency | Nor those on hold, nor resumed ones that still wait for a slot (FR-004, FR-011). |
| #2814 FR-013, FR-014: a start or a return is admitted when there is room | Not into room that a first task keeps (FR-017, FR-018). |
| #2814 FR-014: a returning item takes its slot also when its machine has no room yet | A resumed task, and a task whose pod was given back, takes the slot only together with the host room it needs (FR-011, FR-029). The latter also gives up the slot it has while there is no place for its pod (FR-029). |
| #2814 FR-015: the limit over all projects never stops a return or a planned item | The limit itself still does not. A first task that waits can hold up both (FR-017), and a resumed task that does not return is admitted only below that limit (FR-011). |
| #2814 FR-016, #2915 FR-014: a coordinator is told of every task that could start | Not of a held one (FR-006), nor of room that is kept for a first task (FR-017). A first task is started by the runtime. |
| #2814 FR-030 to FR-032: a worker is parked when its item needs none | A held task's worker is stopped in every phase, also in a turn (FR-002). |
| #2814 FR-036: a BLOCKED item keeps its slot | Not while it is on hold, nor after a resume until the mark clears (FR-014). |
| #2814 FR-041: decisions in REVIEW/SHIP | On a held task only a rejection (FR-010). |
| #2814 FR-046: a reminder after a time in REVIEW/SHIP; only the pause for a dependency does not count | Time on hold, and time without a slot after the resume, does not count either (FR-005). |
| #2910 FR-004: auto-start takes the first startable task in queue order | First tasks go before the queue order, and auto-start takes no room that one keeps (FR-016 to FR-018). |
| #2910 FR-006: auto-start starts nothing while too many planned tasks wait | The runtime starts a first task all the same (FR-016). |
| #2910 *Assumptions*: "held" means a task that the board will not start for a reason of its own; no hold state | "On hold" is this feature's state. A task that auto-start passes over after a failed start is not on hold. |
| #2915 FR-012 and *Out of scope*: a parked worker's pod takes a place and is not released | Unchanged for parked workers. A held task's pod is given back (FR-028). |
| #2915 FR-008, FR-013: only a start releases a pod that finds no space; the pod of a worker that has run is never released for not being placed | A pod brought back after a hold that finds no space is released, its files are kept, and it is tried again (FR-029). |
| #2915 FR-013, FR-014: a task that found no space waits for the silence to end; then its coordinator is told, or auto-start starts it | A first task is tried again by the runtime, with auto-start on or off and before any other start (FR-016). |
| #2915 FR-014: the silence ends when the pod of a worker that has run is released | Also when a hold gives such a pod back; not when the released pod had no node (FR-016). |
| #2915 FR-015: while a coordinator waits, no worker pod is made for a start | Nor brought back after a resume or to save work (FR-029). |
| #2915 FR-019, FR-028: the worker's session can be started again by hand | Not while its task is on hold (FR-006) or waits for room after it (FR-035). |
| #2915 FR-018, FR-019: a closed unit's unsaved work stays in a kept pod that takes a place | When the unit was closed on hold, only the files stay; the pod comes back when a user asks for it (FR-030). |
| #2915 FR-022: a worker's volume goes with the release of its pod | Giving a held task's pod back is no release: the files stay (FR-028). |
| #2915 FR-033: the pod of a unit that is failed or stopped but not over stays and takes a place | Not while its task is on hold, nor after the resume until it needs its worker (FR-028, FR-029). |
| #2915 FR-034: a worker whose daemon stays unlinked is reported as unreachable and BLOCKED | Not when its pod was given back by a hold. The bound begins anew when the pod is placed again (FR-005, FR-029). |

### Key Entities

- **Hold**: on one task: who gave it (a user or the coordinator), when, and the first task it made room for, if any. At most one
  per task; it ends with the resume or the task.
- **First mark**: on one task: who gave it and when; the latest one goes first.
- **Pending facts**: what the task's pull requests, reviews, questions and messages say since the hold; read at the resume.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In the end-to-end runs, a held worker makes no further change and no further call later than 30 seconds after the hold,
  and in 100% of the resumes its uncommitted files are unchanged and the same conversation goes on.
- **SC-002**: Over all tests with held tasks, 0 of them are started, moved, merged or reported as stuck or lost while on hold,
  across restarts of the orchestrator, the coordinator and the worker's machine.
- **SC-003**: With several tasks waiting for the same room, the first task gets it in 100% of the runs, also with two coordinators
  starting tasks at the same moment and with auto-start on (but for the tasks that FR-017 lets go on and the causes of FR-018).
- **SC-004**: With free host room and all slots taken, an urgent task's worker runs within 60 seconds after the user confirmed
  "run first" with a task to hold; the user needs at most 3 steps from the board: choose the action, pick, confirm.
- **SC-005**: Every failed check, requested change, conflict, answer and message that reached a held task and still stands is read by
  its worker exactly once after the resume.
- **SC-006**: Over generated boards with holds and first marks at any point, no phase is above its limit except by the overflow
  for returns, and every board that waits moves on when something it waits for arrives; a task that waits for a person's resume
  says so. The boards include limits of 1, fast-path first tasks, several first tasks, a full limit over all projects held by
  planned tasks, all places for pods held by parked workers whose checks failed, first tasks, new and resumed, for whose pod the
  cluster has no space, a coordinator that waits for such space, and host room held only by what is not on the board. For each
  first task that keeps room, a test checks that another task holds or is giving back the room it lacks and that FR-017 does not
  hold that task up.
- **SC-007**: A hold, a resume or a mark shows in every open window within 5 seconds.
- **SC-008**: Where workers have pods of their own and all places are taken, a held task's place is free within 60 seconds after its
  session stopped, and after the resume 100% of its uncommitted files, unpushed commits and stashes are there.
- **SC-009**: The new marks, actions and dialog pass the existing accessibility, long-text, right-to-left and screenshot checks in
  both themes on the three browser engines, and no text is missing in English or Polish.
- **SC-010**: An installation without a held or first task behaves as before: the existing board, auto-start and coordinator tests pass
  without a change to what they expect.

## Dependencies

- **PR #2961 (#2936, open)** changes how a task that failed its checks too often goes on, in the same board, queue and message
  code and in the question card. This feature is built on it after its merge and does not specify that path again.
- **#2915 M1 (PR #2924, merged)** is on main: worker pods, kept pods and places. US5 (FR-028 to FR-031) builds on it. #2915 M2 (a
  lost or unreachable worker) comes later; whichever is second makes sure that a held worker counts as neither.
- **#2910 (auto-start)** is on main; FR-016 uses the same way to start a task without the coordinator.

## Assumptions

- "Pausing the session" means that the session's process is stopped and its conversation resumed later, as for a parked worker
  today. A process frozen in memory would keep the host room and would not survive a restart.
- Which of a user's words count as a request to the coordinator is the coordinator's judgement, guided by its instructions.
  The board and the audit log show what it did, and the user can undo each step.
- Holding and running first need no confirmation beyond the choice of tasks, because nothing is lost and each can be undone.
- A held task may stay on hold for as long as the user wants. Its files use storage meanwhile, and the user can end it.
- The existing roles are enough: owner and operator act, a viewer reads.
- Tasks of other coordinators are shown on the board of a project they share; to run a task first in one project, tasks of other
  projects may take the missing room. The list of FR-019 shows them, wherever they are, to the user, who may see them all.

## Out of scope

- Telling the coordinator that the checks on main failed (#2905), and queueing or marking a fix for them automatically.
- The question after too many failed checks and its answer (#2936).
- Holding or running first by a rule, at a time, for a period, or for a whole project or coordinator at once.
- Priorities beyond "first", and changing the order in TODO (it stays).
- Holding sessions a user started by hand, and workers a coordinator started without a queued task.
- Resuming on another machine than the one that has the workspace.
- Giving back the pod of a parked worker that is not on hold.

## Input (issue #2956, verbatim)

````markdown
## Goal

A user running several tasks in a coordinator cannot stop one without losing it, or make room for something urgent such as a CI fix. They want to hold a task, which pauses its worker's session, and to start a chosen task first while other work is on hold, then continue the held work where it stopped.


## Scope

- Holding and resuming a single task in any unfinished phase, from the web board and by the coordinator on the user's request
- Running a chosen task first, with the user choosing which other tasks go on hold to make room
- Holds survive an orchestrator restart and a lost worker session
- Out of scope: automatic detection of CI failures on main (#2905); the bounce_limit answer path (#2936)


## Acceptance

- A held task's worker session stops working, the task keeps its branch, pull requests and history, and it is shown as on hold
- A held task takes no phase slot and no host room, is not started or moved by the runtime, and is not restarted automatically
- Resuming continues the same work in the same workspace once there is room
- Running a task first starts it ahead of every other waiting task once room exists, and holding others frees that room
- A CI failure or review on a held task is kept and reaches its worker when the task is resumed
- The web board offers hold, resume and run first in every supported language
- An end-to-end test covers holding a running task, running another first, and resuming the held one


## Labels

- enhancement
- flow:feature
- effort:default
- area:coordinator
````

**Bugfix**: 2026-12-29 — [BUG-3155](../2814-kanban-phase-capacity/bugs/BUG-3155.md) A merge that #2814 FR-039 takes as a part does not end a held task (US scenario 8, FR-010).
