# Feature Specification: A task that waits for IMPLEMENT shows it and its position, and its worker goes on by itself

**Feature Branch**: `task-a7a32059`

**Created**: 2026-12-28

**Status**: Closed 2026-12-29 — shipped in the pull request of #2903; quickstart part B (by hand) was not done

**Input**: Issue #2903: "Tasks in PLAN wait silently for phase_open when IMPLEMENT is full (limit 2); nobody can see they wait or where they stand, and some workers do not resume. In: show 'waiting for IMPLEMENT' with queue position on the board and in the worker's own view; phase_open reliably resumes the waiting worker. Out: role-context prompts (#2894), context_full counts (#2892), auto-compact (#2891), GitHub access (#2816), coordinator view (#2890). Acceptance: the board and the worker's whoami/plan answer show the wait and the position; when a slot frees, the next waiting worker resumes without manual input."

## Terms

- **Place**: one of the slots that a project's limit gives a phase (#2814).
- **Waits for IMPLEMENT**: the state of a task whose card says today "Paused: waits for a free place in IMPLEMENT". What the board shows decides, also when the task lacks something else as well. Most such tasks are in PLAN with a recorded plan; a task that returns to IMPLEMENT, or was resumed after a hold there, can wait for it too.
- **Position**: 1 for the task of a project that waits for IMPLEMENT and is first in the order in which places are given, 2 for the next, and so on. The order is the existing one (#2956 FR-013, #2814 FR-008).
- **Go-on event**: the existing event `phase_open`, which tells a worker that its task moved from PLAN to IMPLEMENT.
- **Reminder line**: the line typed into a worker's session that says it has unread messages. It starts a turn of a worker that stands idle.

## Clarifications

### Session 2026-12-28

- Q: The reminder line was typed, but the worker did not read the event (its session restarted, or its turn ended before): does the runtime leave it at that? → A: No. It types one more, by the rule that coordinators already have. Effect: FR-010, FR-012, User Story 1 scenario 6. _(agent-resolved: specs/2814-kanban-phase-capacity/spec.md#FR-038; bugs/BUG-2995.md)_
- Q: Does a task that moves to IMPLEMENT at once, when its plan is recorded, get other messages than today? → A: No. The answer tells the worker to go on, and what is sent beside it stays as it is; FR-009 is about moves after a wait. _(agent-resolved: specs/2814-kanban-phase-capacity/contracts/mcp-tools.md#record_plan; crates/micold-orchestrator/src/coordination/board.rs#tell_move)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The waiting worker goes on by itself (Priority: P1)

A worker recorded its plan while IMPLEMENT was full and ended its turn. When a place frees and its task is next, it starts a turn, reads the go-on event and implements its plan. Nobody types anything.

**Why this priority**: a worker that does not go on holds a place in IMPLEMENT and does nothing until a person notices.

**Independent Test**: fill IMPLEMENT, let a second worker record its plan, end the first task, and see the second worker start a turn. Repeat with each disturbance of the scenarios below.

**Acceptance Scenarios**:

1. **Given** a worker whose task waits for IMPLEMENT at position 1, **When** a place there frees, **Then** the task moves to IMPLEMENT and within 60 seconds its worker is in a turn and has the go-on event to read, without input from a user or the coordinator.
2. **Given** scenario 1, but the worker's session could not be reached when the task moved and is reachable again after more than 10 minutes, **When** it is reachable again, **Then** the worker is told within 60 seconds.
3. **Given** a worker that was sent the reminder line for an earlier message and did not read it, **When** its task moves to IMPLEMENT, **Then** the worker is sent a reminder line for the go-on event all the same.
4. **Given** scenario 1, but the orchestrator restarts after the move and before the worker was told, **When** it is up again, **Then** the worker is told within 60 seconds.
5. **Given** a worker that has read its go-on event, **When** time passes or the orchestrator restarts, **Then** it is not told of that move again.
6. **Given** a worker that was sent the reminder line for its go-on event and is in no turn with the event unread, because its session restarted or its turn ended too early, **When** 60 seconds have passed in that state, **Then** it was sent one more reminder line.

---

### User Story 2 - The board shows the place in the line (Priority: P1)

A user opens the board and sees on each card that waits for IMPLEMENT that it waits, and at which position.

**Why this priority**: it is half of the issue's acceptance: today the card says that it waits, but not whether it is next or fourth.

**Independent Test**: fill IMPLEMENT, let two more tasks have their plans recorded, and read both cards. End one task and read them again.

**Acceptance Scenarios**:

1. **Given** a full IMPLEMENT and two tasks of the project in PLAN with recorded plans, **When** the user looks at the board, **Then** both cards say that they wait for a place in IMPLEMENT, one with position 1 and the other with position 2.
2. **Given** scenario 1, **When** a place frees, **Then** within 5 seconds of the move the first card is in IMPLEMENT without the wait and the second shows position 1, in every open window.
3. **Given** a task in PLAN with a recorded plan at position 1 that is not marked to run first, **When** another task returns to IMPLEMENT and has to wait, **Then** the returning task shows position 1 and the other position 2.
4. **Given** a task that waits for something else (a place in another phase, checks, a dependency, room on the machine), **When** the user looks at its card, **Then** it reads as it does today, with no position.

---

### User Story 3 - The worker sees its own wait (Priority: P1)

A worker that records its plan while IMPLEMENT is full is told in the answer that its task waits for IMPLEMENT, and at which position. It can ask again with `whoami`.

**Why this priority**: the other half of the acceptance. Today the answer says "IMPLEMENT has no room, or a question of yours is open", so the worker cannot tell which.

**Independent Test**: fill IMPLEMENT, record a plan as a second worker, compare the answer and then `whoami` with the board.

**Acceptance Scenarios**:

1. **Given** a full IMPLEMENT, **When** a worker records its plan, **Then** the answer says that the task is still in PLAN, that it waits for a place in IMPLEMENT, its position, that the worker is to end its turn, and that it is told when it may go on.
2. **Given** a worker whose task waits for IMPLEMENT, **When** it calls `whoami`, **Then** the answer has, beside what it has today, the phase of its task, the wait and the position, as the board shows them at that moment.
3. **Given** a worker with an open question, **When** it records its plan, **Then** the answer says that the open question holds the task, and names no wait for a place and no position.
4. **Given** a worker whose task is blocked for another reason, such as a dependency that was cancelled, **When** it records its plan, **Then** the answer names that reason, and neither a question nor a position.
5. **Given** a worker whose task moved to IMPLEMENT at once, **When** it reads the answer or calls `whoami`, **Then** they name IMPLEMENT and no wait.
6. **Given** a session that is no worker of a task, **When** it calls `whoami`, **Then** the answer is that of today.

### Edge Cases

- **Tasks that are passed over**: one that is blocked (an open question included), on hold, or whose dependency is not ready does not wait for IMPLEMENT. It has no position and is not counted in that of others.
- **A blocked task that returns to IMPLEMENT**, as after failed checks while a question is open: its card shows the block and no position, yet it gets a place before the tasks in PLAN, as today. So the task at position 1 may see one more place go to another.
- **A task in TODO**, also one that would start in IMPLEMENT: it has no position and is not counted, as the board does not show it as waiting for IMPLEMENT.
- **A resumed task that also lacks room on its machine**: while IMPLEMENT has no place for it, it waits for IMPLEMENT and has a position. Once only the machine lacks room, the board shows that wait, as today, and the task has no position and is not counted.
- **A task that also lacks another kind of room**, such as one under the limit over all projects: it keeps its position, and a task behind it may go first, as today (#2956 FR-013).
- **The position gets worse**: a task that returns or is marked to run first goes before the others. The position is where the task stands now, not a promise.
- **Several coordinators with tasks in one project**: they share the places of the project, so they share one line and its positions. Another project has its own line.
- **No place although one is free**: when a free place is kept for a task that runs first, the others go on waiting and keep their positions.
- **The limit is raised**, or a task in IMPLEMENT is cancelled, held or moves on: each frees a place as the end of a task does, and User Story 1 holds.
- **Several places free at once**: each task that moved has its worker told.
- **The worker is still in the turn in which it recorded the plan** when its task moves: it is told as in User Story 1, and is not stopped for good by the parking of waiting workers.
- **The task leaves IMPLEMENT, is put on hold, or ends before its worker could be told**: the runtime stops trying for that move. After a hold, the resume tells the worker, as today.
- **The worker's session is gone for good** (it failed or its workspace is lost): the existing recovery and marks of the board apply; this feature adds none.
- **The orchestrator does not answer `whoami`** of a session that may be a worker's: the call still answers within 5 seconds with what it has today, and says that the task's state could not be read.
- **Parts of different versions**: a client or daemon that gets no position shows the wait as today, without one.
- **Browsers**: the change is one more part of an existing text, so browsers do not differ.

## Requirements *(mandatory)*

### Functional Requirements

**Position**

- **FR-001**: Every task that waits for IMPLEMENT MUST have a position, and no other task MUST have one. The positions of a project's waiting tasks MUST be 1, 2, 3 and so on without gaps, in the order in which the runtime gives places in IMPLEMENT.
- **FR-002**: The board, the answer to a recorded plan and `whoami` MUST give the same wait and position for the same state of the board.
- **FR-003**: This feature MUST NOT change which task gets a place, or when.

**Board**

- **FR-004**: The card of a task that waits for IMPLEMENT MUST say so together with its position, wherever the board shows what a task waits for, and MUST show a changed position in every open window within 5 seconds. The other waits MUST read as today.
- **FR-005**: The new text MUST exist in every language the web client supports, and a screen reader MUST read the wait and the position together.

**Worker's view**

- **FR-006**: The answer to a recorded plan whose task stays in PLAN MUST say what holds it, as the board shows it: the wait for IMPLEMENT with its position, or else each cause for which the task is blocked, an open question among them, or that it is on hold.
- **FR-007**: `whoami` of the worker of an open task MUST add the task's phase and, while it waits for IMPLEMENT, the wait and the position. For a session that is known to be no such worker it MUST answer as today.
- **FR-008**: When the state of the task cannot be read for a session that may be a worker's, `whoami` MUST still give today's answer within 5 seconds and say that the state is not known.

**Going on**

- **FR-009**: When a task moves from PLAN to IMPLEMENT after a wait, its worker MUST be sent a reminder line for the go-on event, and be in a turn within 60 seconds while its session can be reached and its machine has room, without input from anyone.
- **FR-010**: While the reminder line could not be typed, the runtime MUST keep trying, however long it takes and over a restart of the orchestrator, until it is typed, the worker has read the event, or the task has left IMPLEMENT, is on hold or is over. When the line was typed and the worker is then in no turn, and at no prompt for the user, with the event unread, the runtime MUST send one more within 60 seconds. It MUST NOT send a third for that move, unless the orchestrator or the worker's session restarted since.
- **FR-011**: An earlier message that the worker was reminded of and did not read MUST NOT keep back the reminder line for the go-on event.
- **FR-012**: A worker MUST have at most one go-on event for each move, and MUST NOT be sent a reminder line for one it has read.

**Documentation**

- **FR-013**: The user guide MUST say where the wait and the position are shown and what the position means.

### Out of scope

- The prompts that tell workers their role (#2894), counts of full contexts (#2892), automatic compaction (#2891), GitHub access (#2816) and the coordinator view (#2890).
- The order in which places are given, the limits, and auto-start (#2910).
- Positions for other phases, for tasks in TODO and for room on a machine.
- Telling a waiting worker that its position changed: it is told once, when it may go on.
- How long other messages to a worker are kept trying; only the go-on event is in scope.

### Key Entities

- **Wait of a task**: what the task waits for; for a place in IMPLEMENT now also the position. It is worked out from the board each time and not stored.
- **Go-on event**: one message to one worker about one move into IMPLEMENT, with whether the worker read it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 100% of the tested runs in which a place frees, those of User Story 1 included, the next waiting worker is in a turn within 60 seconds of the move, or of its session being reachable again, with 0 inputs from a person or the coordinator.
- **SC-002**: In 100% of the tested boards every task that waits for IMPLEMENT shows a position, the positions have no gap and no repeat, and the task at position 1 is the one that gets the next place, except where an edge case above lets another task go first or the task's own state changes first.
- **SC-003**: In every tested state the board, the plan answer and `whoami` agree on the wait and the position.
- **SC-004**: In 0 of the tested runs is a worker told again of a move whose event it has read.

## Assumptions

- "The worker's own view" of the issue is what its acceptance names: the answer to the recorded plan and `whoami`.
- The board's existing words for the wait stay; the position is added to them. The issue's "waiting for IMPLEMENT" names the state, not the exact text.
- One line per project is the natural reading of "queue position", because the limit of IMPLEMENT is set per project.
- A waiting worker's session is parked after its turn (#2814 FR-030), and the resume tells it of its unread messages. That stays; FR-009 to FR-012 also cover workers that are not parked when their task moves.
- The coordinator's task list takes what a task waits for from the same source as the board, so it may carry the position too. Nothing here depends on it.
- The cause of "some workers do not resume" is not proven yet. Two losses are suspected from reading the code: a reminder line that could not be typed is given up after 10 minutes, and an unread earlier message keeps the new one back. The plan starts with a failing test for each.
