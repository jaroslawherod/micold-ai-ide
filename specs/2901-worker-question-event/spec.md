# Feature Specification: A worker turn that ends with a question is surfaced to the coordinator at once

**Feature Branch**: `task-b25c31ed`

**Created**: 2026-12-28

**Status**: Draft

**Input**: Issue #2901: "Workers ask questions in terminal text instead of ask_coordinator. The runtime only flags the worker stuck after about 900 s, so the question waits unseen. In: detect a turn that ends with a question while no question is open, and tell the coordinator through a distinct event that carries the question text."

## Terms

- **Worker**: a session that the runtime started for a coordinator and that is still running for it.
- **Turn end**: the moment at which a worker finished its turn by itself and stands ready for input. A turn that was interrupted, failed or was cut off by a restart has no turn end in this sense.
- **Closing text**: the last text the worker wrote in the turn, as its CLI reports it at the turn end.
- **Closing question**: the question with which the closing text ends as FR-002 says; a statement may follow it in the same paragraph.
- **Open question**: a question the worker asked with `ask_coordinator` that has no answer yet, whether the coordinator or the user is to answer it.
- **Question event**: the new event of this feature, `worker_question`.
- **Idle notice**: the existing event `worker_idle`. It says that a worker ended its turn with its task in PLAN or IMPLEMENT unfinished and no open question. It comes after 30 seconds of quiet, carries nothing the worker wrote, and can wait longer while the runtime looks for an unreported pull request (#2900).

## Clarifications

### Session 2026-12-28

- Q: Does a question count as ending the turn when a statement such as a recommendation follows it in the last paragraph ("Should I merge? I recommend yes.")? → A: Yes, on one line or on several; the event carries the whole paragraph. A missed question waits unseen, which is the problem of the issue, while a needless event costs one message. The plan recorded on the issue counts any line of the last paragraph that ends with a question mark; where the worker breaks its lines must not decide it. _(agent-resolved: issue #2901, Goal and recorded plan; .claude/skills/speckit-autopilot/tasks/ask.md, whose question format puts the recommendation after the question)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The coordinator reads the question at once (Priority: P1)

A worker writes "Should I also migrate the old records?" at the end of its turn and does not call `ask_coordinator`. Within seconds the coordinator has an event that holds this question and says how to answer. It answers, and the worker goes on.

**Why this priority**: this is the whole problem of the issue: a worker waits for an answer nobody knows is needed.

**Independent Test**: let a worker's turn end with a question in its closing text. Read the coordinator's inbox within 10 seconds, answer as the event says, and see the worker start a turn.

**Acceptance Scenarios**:

1. **Given** a worker with no open question, **When** its turn ends with a closing question, **Then** within 10 seconds its coordinator's inbox holds one `worker_question` event that names the worker and its task and carries the question text, and the coordinator is woken as for other events.
2. **Given** scenario 1 happened, **When** the worker stays idle for as long as the test runs, **Then** no second question event and no idle notice comes for that turn end.
3. **Given** scenario 1 happened, **When** the coordinator sends the worker an answer with `send_session_input`, as the event tells it to, **Then** the worker starts a turn, and a closing question at the end of that turn raises a new event.
4. **Given** a worker whose task is in any phase, or that has no task in a queue, and that is not parked, **When** its turn ends with a closing question and no open question, **Then** scenario 1 holds.
5. **Given** a closing text whose question is followed by a list of choices, **When** the turn ends, **Then** the event carries the question and the choices.
6. **Given** a closing text whose last paragraph is "Should I merge? I recommend yes.", **When** the turn ends, **Then** scenario 1 holds and the event carries both sentences.

---

### User Story 2 - No event without an unseen question (Priority: P1)

A worker ends its turn with a statement, or has asked properly with `ask_coordinator`. The coordinator gets no question event, and everything else goes as today.

**Why this priority**: most turn ends are of this kind. An event for each would wake the coordinator for nothing and hide the real questions.

**Independent Test**: end turns with a statement, with a question only in an earlier paragraph, with no text, and with an open question. Compare the coordinator's inbox with that of today.

**Acceptance Scenarios**:

1. **Given** a closing text that ends without a question, **When** the turn ends, **Then** no question event comes, and the idle notice comes when and as it does today.
2. **Given** a worker with an open question, **When** its turn ends, with or without a closing question, **Then** no question event comes for that turn end, also not after the open question is closed.
3. **Given** something was sent to the worker after its turn ended, **When** the runtime looks at that turn end, **Then** no question event comes for it.
4. **Given** a worker that stands at a permission prompt or a question form, or whose turn was interrupted, failed or was cut off, **When** the runtime looks at it, **Then** no question event comes, and the existing events come as today.
5. **Given** a parked worker, or a session that is no worker, **When** its turn ends with a closing question, **Then** no question event comes.

---

### User Story 3 - The event is told apart from the others (Priority: P2)

The coordinator can tell by the event itself that the worker asks something and how to answer, without the worker's output and without mixing it up with `stuck` or `worker_idle`.

**Why this priority**: the event is of use only when the coordinator reacts to it in the right way: the answer goes to the worker's session, as there is no open question to answer.

**Independent Test**: raise the event, `stuck` and `worker_idle` in turn, and compare their types and hints. Read the user guide and the coordinator's list of events for the new one.

**Acceptance Scenarios**:

1. **Given** a question event in the inbox, **When** the coordinator reads it, **Then** its type is `worker_question`, its text is marked as the worker's words, and its `next` hint says to answer with `send_session_input` and to ask the user when the decision is the user's.
2. **Given** a worker that is silent in its turn for the silent window, **When** the runtime notices, **Then** the event is `stuck`, as today.

### Edge Cases

- **No closing text**: a turn that ended with a tool call and no text has no closing question.
- **A statement after the question in the same paragraph** ("Should I merge? I recommend yes.", on one line or on two): the question counts, and the event carries the whole paragraph, so also the recommendation. An accepted cost: a question the worker answers itself ("Why did it fail? The cache was stale.") or quotes in its last paragraph raises the event too.
- **A question followed by another paragraph** that is no list of choices ("Let me know."): no closing question. The idle notice comes as today.
- **A question mark in code or inside a word**: one in a code block or in inline code (`foo()?`), or one with more of the same word after it (`/list?page=2`), does not count.
- **A code block after the question** ("Shall I run this?", then the command): it is treated as a list of choices is. The question counts and the event carries the block. A list of choices and then a code block after the question count too.
- **A list with one question among statements**: it counts only when the last item holds a question, or the paragraph before the list does.
- **Emphasis, quotes and brackets** after the question mark ("**Proceed?**") do not hide it.
- **Other scripts**: the question marks `？` and `؟` count as `?` does.
- **Several questions at the end**, as a list or as lines of the last paragraph: one event that carries all of them.
- **A very long question**: it is cut as FR-004 says, and the cut never breaks a character.
- **A question without a question mark**: not recognised. The idle notice comes as today.
- **A rhetorical or polite question** ("Anything else?"): it raises the event. The runtime does not judge the meaning.
- **A background agent of the worker still runs at the turn end**: the question event comes all the same, as the worker did ask.
- **An unreported pull request of a task in IMPLEMENT (#2900)**: at a turn end with a question event the runtime does not look it up and does not remind the worker, as it does not while a question is open. The next turn end without a question does.
- **Several workers of one coordinator ask at once**: each has its own event. A worker of another coordinator is told to that one only.
- **The worker starts a new turn before the runtime looked**: no event for the ended turn. An accepted limit: a turn that the CLI began by itself, as when background work ended, is not known to the runtime until it uses a tool or ends. When the runtime could not look before that turn, as during an outage of the storage, the event for the ended turn can come during it; its question is still unanswered then.
- **The coordinator is in a turn**: the event waits in its inbox, and it is told of it as of other events.
- **The storage or the task board cannot be read at the turn end**: the runtime tries again while the worker stands at that turn end.
- **The orchestrator restarts**: a question event that was raised is not raised again and still replaces the idle notice; one that was not raised yet comes after the start.
- **A background agent uses a tool before the runtime looked**: the session counts as working again and the question is dropped, so no event comes for that turn end. An accepted limit: it needs a first look that could not tell the question.
- **The worker's daemon restarts after the turn ended**: the closing question is not known any more. An accepted limit: when the question event had not come yet, it never comes, and only the idle notice can come, as today. When it had come, the idle notice can come beside it.
- **A daemon of an older version, or a session that runs in terminal mode**: no closing text is known, so everything goes as today.
- **Clients**: the feature has no screen, so browsers do not differ.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: When a worker's turn ended with a closing question, the worker has no open question and is not parked, the runtime MUST store one `worker_question` event for the worker's coordinator, in any phase of its task and also without a task, within 10 seconds of the turn end. When the storage or the task board cannot be read, the 10 seconds count from when it can be read again; after a restart of the orchestrator, from when it watches the worker again. A restart of the worker's daemon before the event was raised ends this duty.
- **FR-002**: The closing text MUST count as ending with a question exactly when its closing part holds a question. The closing part is the last paragraph. When the text ends with a list, it is the last item of the list and the paragraph directly before the list; when it ends with a code block, the block is left out and the closing part is that of the text before it, so a list before the block counts with the paragraph directly before the list. A part holds a question when a sentence in it ends with a question mark, whether or not other sentences follow: after the mark comes a space, a line end or the end of the text, and marks of emphasis, closing quotes and closing brackets between them are ignored. The mark `？` needs no space after it. A question mark in a code block or in inline code never counts.
- **FR-003**: The event MUST name the worker, and its task when it has one, and carry the question text, marked as the worker's words: the whole paragraph or list that holds the question, with what the worker wrote in it after the question, and the list and code block after it.
- **FR-004**: The question text in the event MUST have at most 2,000 characters, the mark of a cut included. A longer one MUST be shortened with a mark at each cut, and MUST keep the end of the last question up to its question mark, also when that question alone is longer than the limit.
- **FR-005**: The event's `next` hint MUST say that the answer goes to the worker with `send_session_input`, and that a decision of the user is to be asked of the user.
- **FR-006**: The runtime MUST NOT raise the event for a turn end at which the worker had an open question, after which something was sent to the worker, or after which the worker is in a turn again, as far as the runtime knows of that turn (Edge Cases).
- **FR-007**: The runtime MUST NOT raise the event for a turn that was interrupted, failed or was cut off, for a worker at a permission prompt or a question form, for a parked or ended worker, or for a session that is no worker.
- **FR-008**: The runtime MUST raise at most one question event per turn end, also over a restart of the orchestrator.
- **FR-009**: A turn end with a question event MUST NOT also raise the idle notice, start the lookup of an unreported pull request or remind the worker of one, as long as the worker's daemon was not restarted.
- **FR-010**: Neither the 30 seconds of quiet before the idle notice nor a lookup of a pull request MUST delay the question event.
- **FR-011**: The event MUST wake the coordinator in the way the idle notice does.
- **FR-012**: At every turn end without a question event, `worker_idle`, `worker_waiting`, `worker_interrupted`, `stuck` and `context_full` MUST come when and as they do today.
- **FR-013**: Secrets that the runtime masks in the worker's transcript MUST be masked in the question text. The question text MUST NOT be written to a log.
- **FR-014**: The user guide's list of worker events and the coordinator's own list of events MUST name `worker_question`, what it means and how to answer it.

### Out of scope

- What workers are told about asking (#2894): they are still told to use `ask_coordinator`. The role prompts stay as they are but for one entry in the coordinator's list of events (FR-014): that list explains each event, and says of `worker_idle` that the worker asked nothing.
- Turning the question into an open question that `answer_question` or `escalate_question` accepts.
- Judging whether a question matters, or finding questions without a question mark.
- Sessions in terminal mode.
- Counts of full contexts (#2892), automatic compaction (#2891), the GitHub access of sessions (#2816), and the coordinator view (#2890).

### Key Entities

- **Turn end**: one end of a worker's turn, with its time and, when there is one, its closing question. It is told of once.
- **Question event**: a message of the runtime to one coordinator about one turn end of one worker: the worker, its task, the question text and what to do next.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 100% of the tested turn ends with a closing question and no open question, the coordinator has the question within 10 seconds, while the daemon and the storage work. Before, it had a notice without the question's text after 30 seconds or more in PLAN and IMPLEMENT, and none in the other phases.
- **SC-002**: In 0 of the tested turn ends without a closing question or with an open question does a question event come.
- **SC-003**: However long a tested worker waits after its question, its coordinator gets exactly one event for that turn end, as long as the worker's daemon is not restarted.
- **SC-004**: In every tested case of User Story 2 the coordinator's messages equal those without this feature.
- **SC-005**: In every tested case the event holds the question text in full, or shortened as FR-004 says, so that the coordinator can answer without reading the worker's output.

## Assumptions

- Workers of a coordinator run in the structured mode, whose turn end reports the closing text. A CLI that reports none keeps today's behaviour.
- A question that ends the turn is meant for whoever drives the worker. The coordinator passes on what only the user can decide.
- Today a worker that ended its turn is told of by the idle notice in PLAN and IMPLEMENT only, and in the other phases not at all.
- The event adds a message to the coordinator's inbox and changes neither the task's phase nor its slot.
