# Feature Specification: Wake a coordinator only when it can act, and group inbox events

**Feature Branch**: `task-62c77695` (spec number = issue number)

**Created**: 2026-12-30

**Status**: Closed 2026-12-31 — shipped in PRs #3242 (design), #3258, #3312

**Input**: Issue #3230 "Wake a coordinator only when it can act, and group inbox events". "Each inbox message wakes the
coordinator with an 'N messages, call `read_inbox`' line, and each wake-up re-reads its whole context several times. Many
wake-ups need nothing from it. Wanted: events that need no action wait for the next wake-up, and events that arrive close
together cause one wake-up."

**Decided before this spec** (by the coordinator of this work, 2026-12-30):

- The grouping window is 60 seconds and the maximum age of a quiet event is 30 minutes. Both are fixed. Neither is a setting.

## Background: what exists today

Every message for a coordinator is kept in its inbox until the coordinator acknowledges it. When one arrives, the runtime types
one line, "N messages, call `read_inbox`", into the coordinator's session, unless an earlier line is still unanswered. Only
`compacted` types none. One coordinator session, observed from 26 to 29 December 2026, shows what that costs:

- 336 wake-ups caused 1,196 of its 1,418 requests and 86% of all tokens it read from the cache.
- In 105 of them the coordinator only read its inbox (23% of those tokens).
- 69 carried only `stuck` events (20%), and 52 only `capacity_free` events (11%).

This feature departs from three earlier requirements, and only for the coordinator's inbox:

| Earlier requirement | What changes |
|---|---|
| specs/2778-coordinator-web FR-035: a message types its line when it is stored and no line is outstanding | When the line is typed depends on the message's class (FR-003 to FR-005). There is still at most one line outstanding. The rule that nothing polls no longer holds for messages that wait |
| specs/2814-kanban-phase-capacity FR-038 (added for #2995): each change that a coordinator has to react to wakes it when it is idle, and `compacted` wakes nobody | A change of the class *grouped* wakes it up to 60 seconds later. More events than `compacted` wake nobody by themselves, and each of them, `compacted` too, does after 30 minutes. What it says of a line that was typed and not acted on stays for every message that asks for a reaction. For a quiet event it holds only until `read_inbox` returned it (FR-009) |
| specs/2814-kanban-phase-capacity SC-013: an idle coordinator has begun a turn within 60 seconds of each change of FR-038 | It stays for the class *now*. For *grouped* the window and at most 10 seconds (FR-006) come on top. For *quiet* it no longer holds |

## Clarifications

### Session 2026-12-30

- Q: Does a question that was answered or closed before the coordinator acknowledged it still count as a message in the inbox, and can the line typed for it hold back a later wake-up? → A: No to both. It left the inbox, and a line typed for it holds nothing back, as with a withdrawn event _(agent-resolved: specs/2778-coordinator-web/spec.md#FR-036, crates/micold-core/src/coordination/message.rs#inbox)_
- Q: Does the bound of 60 seconds from a worker's change to the coordinator's turn (specs/2814-kanban-phase-capacity SC-013) still hold for grouped events? → A: No. It stays for the class *now*; a grouped event may take its window and the 10 seconds of FR-006 longer; a quiet one has no such bound _(agent-resolved: specs/3230-coordinator-wake-batching/spec.md#FR-004, the decided window of 60 seconds)_
- Q: What if the orchestrator stops after it typed a line and before it recorded that? → A: That one line may be typed once more after the start. Typing and recording cannot be made one step, and a line too many is better than a lost one (FR-011, SC-005) _(agent-resolved: plan review round 1, F5)_
- Q: By what does the runtime know whether an offered task can be started at the moment of an acknowledgement? → A: By its last look at the room. When that look could not tell, the offer does not count as acknowledged while it held (FR-015, FR-017) _(agent-resolved: plan review round 1, F3 and F6)_

## Terms

- **Coordinator**, **worker**, **task**, **inbox**, **acknowledge**: as specs/2778-coordinator-web uses them. "Inbox" means the
  coordinator's inbox unless it says a worker's.
- **Wake-up**: one line typed into a coordinator's session that tells it to read its inbox.
- **Told of**: a line tells of every message that is in the inbox when it is typed. A line that is typed only to repeat an earlier one (FR-009) tells of nothing new: a message that no line told of before stays a waiting event. A line that FR-006 requires too tells of every message in the inbox.
- **Closed question**: a question that was answered, by the coordinator or by the user, that was dismissed, or whose asker is gone. It is no longer in the inbox, as today, also when nobody acknowledged it.
- **Waiting event**: a message in the inbox that no line told of yet, that `read_inbox` did not return yet and that is not
  withdrawn.
- **Class**: *now*, *grouped* or *quiet*. It says when a waiting event is due.
- **Due**: from this moment the event has to wake its coordinator.
- **Withdrawn**: no longer in the inbox because it is out of date. It is kept in the history.
- **History**: the stored record of every message, also of those that are no longer in the inbox, with the times of what happened to it.

### Which message has which class

*Now*: somebody waits for the coordinator. *Grouped*: the coordinator has something to do or to decide, and a minute does not matter.
*Quiet*: it has nothing to do.

| Class | Messages |
|---|---|
| now | every `question`; `done`; an answer that came after its worker's `done` (a notice); `worker_question`, `worker_waiting`, `worker_idle`, `worker_interrupted`, `not_ready`, `answer_undelivered`, `escalated`, `worker_lost`, `main_ci_failed`, `main_ci_recovered`, `rules_changed`, `state_changed`; every type that this table does not name |
| grouped | `capacity_free`, `stuck`, `context_full`, `item_blocked`, `ci_failed`, `review_changes`, `pr_merged`, `pr_closed`, `pr_unreadable`, `no_checks`, `review_waiting`, `item_decided`, `merged_without_approval`, `bounce_question_closed`, `still_on_hold`, `issue_left_open`, `hand_off_given_up`, `auto_start_failed`, `worker_start_failed`, `worker_failed`, `worker_script_failed`, `worker_kept`, `worker_unreachable`, `worker_waiting_for_room`, `worker_proposal_answered`; `worker_back` of a worker whose session did not resume; `worker_no_room` of a worker without a task |
| quiet | `worker_started`, `worker_back` of a worker that goes on, `worker_put_away`, `worker_no_room` of a worker with a task, `compacted`, `auto_started`, `item_unblocked`, `task_on_hold`, `task_resumed`, `task_first`, `task_first_removed`, `go_ahead_ended` |

Three kinds of message are never in a coordinator's inbox, as today, and have no class: `parent_input`, which is history; the question for
the user's go-ahead, of which the coordinator hears through its `item_blocked`; and the question that a coordinator's own proposal of a
worker setting puts to the user. Both questions go to the user alone.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - What waits for the coordinator still reaches it at once (Priority: P1)

A worker asks a question or reports its task finished. Its coordinator is woken as fast as today, whatever else waits.

**Why this priority**: Saving tokens is worth nothing if workers stand idle for it.

**Independent Test**: Store one message of each type of the class *now* for an idle coordinator with an empty inbox. Each one wakes it at once.

**Acceptance Scenarios**:

1. **Given** an idle coordinator with nothing in its inbox, **When** a worker asks a question, **Then** the coordinator is woken without added delay.
2. **Given** the same coordinator, **When** a worker reports its task done, **Then** the coordinator is woken without added delay.
3. **Given** two quiet and one grouped event wait, **When** a worker asks a question, **Then** one line is typed at once, it counts all four
   messages, `read_inbox` returns all four, and once the coordinator acknowledged them none of the three causes a wake-up of its own.
4. **Given** an event of a type that has no class, **When** it is stored, **Then** the coordinator is woken without added delay.
5. **Given** a line was typed for a question and the user answered the question before the coordinator read its inbox, **When** another worker asks a question, **Then** the coordinator is woken without added delay, and `read_inbox` returns only the second question.

---

### User Story 2 - Events that arrive close together cause one wake-up (Priority: P1)

Three pull requests fail their checks and a place becomes free within a minute. The coordinator is woken once and reads all four.

**Why this priority**: Every wake-up re-reads the whole context several times, however little it tells.

**Independent Test**: Store several grouped events within 60 seconds for an idle coordinator, let the time pass, and count the lines typed.

**Acceptance Scenarios**:

1. **Given** an idle coordinator with nothing in its inbox, **When** a `ci_failed` arrives, then an `item_blocked` 20 seconds and a `capacity_free` 50 seconds after it,
   **Then** nothing is typed before 60 seconds after the first, exactly one line is typed then, and `read_inbox` returns all three.
2. **Given** a grouped event waits, **When** others keep arriving every 10 seconds, **Then** the wake-up still comes 60 seconds after the oldest.
3. **Given** a grouped event waits, **When** the coordinator reads its inbox by itself before the window ends and acknowledges the event, **Then** no line is typed for it.
4. **Given** a grouped event has waited 30 seconds, **When** the orchestrator restarts and is back 10 seconds later, **Then** exactly one line is typed 60 seconds after the event was stored.
5. **Given** a grouped event waits, **When** the coordinator's session restarts and is back before the window ends, **Then** the restart alone types no line, and one is typed when the window ends.
6. **Given** a grouped event became due while the coordinator's session was away, **When** the session is back, **Then** exactly one line is typed.
7. **Given** the coordinator read a grouped event before the window ended and did not acknowledge it, **When** its session restarts, **Then** exactly one line is typed once it is back.

---

### User Story 3 - An event that needs no action wakes nobody, but does not wait for ever (Priority: P1)

A worker starts, another one is back after a restart of its pod. The coordinator is not woken. It reads both the next time that something wakes it, and
after 30 minutes at the latest.

**Why this priority**: In almost a third of the observed wake-ups the coordinator only read its inbox.

**Independent Test**: Store quiet events only, and look at the lines typed before and after 30 minutes.

**Acceptance Scenarios**:

1. **Given** an idle coordinator with nothing in its inbox, **When** `worker_started`, `worker_back`, `worker_put_away` and `compacted` arrive within 10 minutes, **Then** nothing is typed in the 30 minutes after the first.
2. **Given** those four events wait, **When** 30 minutes have passed since the first, **Then** exactly one line is typed and `read_inbox` returns all four.
3. **Given** a quiet event waits, **When** the coordinator calls `read_inbox` for any reason, **Then** the event is in the answer.
4. **Given** `read_inbox` returned a quiet event that the coordinator did not acknowledge, **When** its maximum age passes, **Then** nothing is typed for it, and it stays in the inbox.
5. **Given** a quiet event has waited 10 minutes, **When** the orchestrator restarts, **Then** the event is still in the inbox and wakes the coordinator 30 minutes after it was stored, not later.
6. **Given** a quiet event waits, **When** the coordinator's session restarts, **Then** the event is still in the inbox and the restart types no line for it.
7. **Given** a line was typed for a quiet event that reached its maximum age, **When** the coordinator's session restarts before the inbox was read, **Then** the line is typed once more when the session is back.
8. **Given** a line was typed for a quiet event and the coordinator's turn ended without reading the inbox, **When** a worker asks a question, **Then** the coordinator is woken for it at the latest when today's reminder of an unread message is due, and `read_inbox` returns both.
9. **Given** a line was typed and the coordinator did not read its inbox after it, **When** a quiet event arrives, **Then** that event causes no line in its first 30 minutes, also when the earlier line is typed again meanwhile, and when the inbox is still unread after them, one line is typed for it by the rule of today's reminder.

---

### User Story 4 - The coordinator is not told again what it knows, nor what is no longer true (Priority: P2)

A worker is silent, its coordinator is told once. When the worker goes on before the coordinator read that, the coordinator never hears of it. Room for a worker
that the coordinator saw and left unused is not announced again and again.

**Why this priority**: `stuck` and `capacity_free` alone made up a third of the observed wake-ups. The first three stories delay and group these and do not remove them.

**Independent Test**: Report the same silence twice, let a silent worker go on before the window ends, and take away and give back the same room; count the lines and what `read_inbox` returns.

**Acceptance Scenarios**:

1. **Given** a coordinator acknowledged the `stuck` of a worker, **When** the same silence is seen again, also after a restart of the orchestrator, **Then** no message is stored and nothing is typed.
2. **Given** that worker did something and is silent again for as long, **When** the runtime sees it, **Then** the coordinator gets a new `stuck`.
3. **Given** the `stuck` of a worker is not acknowledged, **When** the worker does something, **Then** the event is withdrawn: `read_inbox` does not return it and no line counts it.
4. **Given** only a `stuck` waits, **When** it is withdrawn before its window ends, **Then** nothing is typed.
5. **Given** a line was typed for a `stuck` and the event was withdrawn before it was read, **When** a worker asks a question, **Then** the coordinator is woken without added delay.
6. **Given** a coordinator acknowledged a `capacity_free` while the offer held and started nothing, **When** the room goes away and comes back for the same tasks, **Then** no message is stored and nothing is typed.
7. **Given** the same, **When** the room comes back and one more task can be started, **Then** the coordinator gets one `capacity_free` that names all of them.
8. **Given** a coordinator started one of two offered tasks, or was refused the start of one, **When** there is room again for a task it was offered before, **Then** it gets a `capacity_free`.
9. **Given** a `capacity_free` is not acknowledged, **When** none of its tasks can be started any more, **Then** it is withdrawn, and once there is room again the coordinator gets a new one.

---

### User Story 5 - Users and agents can look up what wakes a coordinator (Priority: P3)

Someone wonders why a coordinator did not react to an event yet, and finds the event, its class and the times in the agent-tools guide.

**Why this priority**: Without it a waiting event looks like a lost one.

**Independent Test**: Compare the guide with the table of classes in this spec.

**Acceptance Scenarios**:

1. **Given** the agent-tools guide, **When** a reader looks up any event that a coordinator can get, **Then** the guide says whether it wakes the coordinator at once, after up to 60 seconds or not by itself, and names the 30 minutes.
2. **Given** a type of event is added later without a place in the guide's list, **When** the automated checks run, **Then** they fail and name the type.

### Edge Cases

- **Nothing in the inbox**: nothing is ever typed.
- **A coordinator in a turn**: an event that becomes due during a turn is handled as today. If the coordinator reads its inbox in that turn before the event is due, the event does not become due.
- **An event that arrives after a line was typed and before the inbox is read**: the next `read_inbox` returns it, so it needs no line, apart from the repetitions of FR-009 when the coordinator does not read its inbox, and unless everything that line told of and `read_inbox` had not returned has since closed or been withdrawn (FR-012).
- **An event that arrives after the inbox was read, while the coordinator still works on what it read**: it is a waiting event and gets its line by its class. An unacknowledged older message does not hold it back.
- **The coordinator's session is away or stopped for longer than the window or the maximum age**: nothing is lost. When it is back, one line covers everything that is due.
- **A line cannot be typed**: it is typed later, as today, and stays one line.
- **An orchestrator that was down past the time at which events became due**: each coordinator gets one line after the start, not one for each event.
- **Several coordinators**: the events, times and lines of one never change those of another. The same event for two coordinators is judged for each by itself.
- **A worker works again at the moment its `stuck` is read**: the coordinator may get the event. Its acknowledgement of a withdrawn event succeeds and changes nothing.
- **Everything in the inbox was withdrawn or closed after a line was typed**: `read_inbox` returns an empty inbox, which is no error.
- **Messages stored before the update**: they are classified by the same table and their age counts from when they were stored, so what is overdue causes at most one wake-up for each coordinator. Nothing is lost.
- **A removed coordinator**: gets no line.
- **Browsers**: nothing in the client changes, so there is no difference between browsers to cover.

## Requirements *(mandatory)*

### Functional Requirements

**Classes**

- **FR-001**: Every message that enters a coordinator's inbox MUST have exactly one of the classes *now*, *grouped* and *quiet*, as the table in *Which message has which class* says. A type that the table does not name MUST be *now*.
- **FR-002**: The classes MUST be defined in one place, which decides for every message, whichever part of the runtime sends it.

**When a coordinator is woken**

- **FR-003**: An event of the class *now* MUST be due when it is stored. Storing it MUST wake the coordinator as fast as today.
- **FR-004**: An event of the class *grouped* MUST be due 60 seconds after it was stored. Events that arrive later MUST NOT move that time.
- **FR-005**: An event of the class *quiet* MUST be due 30 minutes after it was stored. Before that it MUST NOT cause a wake-up.
- **FR-006**: When a waiting event is due and no line is outstanding that its coordinator has yet to act on by reading its inbox, one line MUST be typed. For *grouped* and *quiet* it MUST be typed at most 10 seconds after the event is due, while the session can take a line. The line counts every message in the inbox, of every class.
- **FR-007**: One line MUST cover everything in the inbox when it is typed, and what arrives before the coordinator reads the inbox: none of these events causes another wake-up of its own, apart from the repetitions of FR-009 and unless everything that line told of and `read_inbox` had not returned has since closed or been withdrawn (FR-012).
- **FR-008**: `read_inbox` MUST return every message that is neither acknowledged nor withdrawn nor a closed question, of every class, also one that is not due. An event that `read_inbox` returned MUST NOT become due any more. It stays in the inbox until it is acknowledged, and FR-009 can still remind of it.
- **FR-009**: The rules by which a line is typed again (the coordinator is back, or its turn ended before it handled its messages: specs/2814-kanban-phase-capacity FR-038) MUST stay for these messages:
  - each message in the inbox, of every class, that a line told of, until `read_inbox` returned it;
  - each message in the inbox, of every class, that became due while an earlier line was outstanding, until `read_inbox` returned it;
  - each unacknowledged message in the inbox of the classes *now* and *grouped* that `read_inbox` returned, whether a line told of it or not.

  A waiting event that is not due, also one that arrived while a line was outstanding, and a quiet event that `read_inbox` returned MUST NOT cause a line by these rules. A line that they type for another message counts it.
- **FR-010**: Both times MUST be the same for all coordinators and projects. There MUST be no setting for them.

**Nothing is lost**

- **FR-011**: A waiting event and the moment at which it is due MUST survive a restart of the orchestrator and a restart of the coordinator's session. Neither restart may lose an event, make it due earlier or later, or cause more than one line for what is due. The only exception: when the orchestrator stops after it typed a line and before it recorded that, this line MAY be typed once more.
- **FR-012**: An unacknowledged message that `read_inbox` returned MUST NOT keep a later event from waking the coordinator. Neither a withdrawn event nor a closed question MUST keep any event from it, also when a line was typed for it that the coordinator did not act on.

**No repeats, nothing out of date**

- **FR-013**: A coordinator MUST get at most one `stuck` for one silence of one worker. A silence is the same one as long as the worker did nothing since it began, also over a restart of the orchestrator.
- **FR-014**: An unacknowledged `stuck` MUST be withdrawn once the runtime learns that the worker did something after the silence began, that its session ended or was started again, or that its unit is closed.
- **FR-015**: A coordinator MUST NOT get a `capacity_free` that offers nothing new. It offers nothing new when all of these hold: it names only tasks, each with the same phase, that one earlier `capacity_free` to this coordinator named; the coordinator acknowledged that one while at least one of its tasks could be started, as the runtime's last look at the room found it (when that look could not tell, it does not count as acknowledged while it held, so the offer may be sent again); and since then the coordinator started no task and was refused no start, and the named tasks became startable again only because room went away and came back.
- **FR-016**: Every `capacity_free` that offers something new MUST still be sent, under the conditions of today.
- **FR-017**: An unacknowledged `capacity_free` MUST be withdrawn once the runtime sees that none of the tasks it names can be started. For FR-015 a withdrawn one counts as never sent.
- **FR-018**: A withdrawn event MUST NOT be returned by `read_inbox`, MUST NOT be counted by a line and MUST NOT cause one. The history MUST still hold it, with the time at which it was withdrawn. Its acknowledgement MUST succeed without effect.

**What stays, and what is written down**

- **FR-019**: What a worker is told, and when, MUST NOT change. Neither MUST the rules by which a worker counts as stuck and is started again.
- **FR-020**: The agent-tools guide MUST list every message that can enter a coordinator's inbox with its class, and explain the window, the maximum age and withdrawn events. The coordinator's own instructions MUST say that an event without a need for action can reach it late and together with others.
- **FR-021**: Automated tests MUST cover each class, the window, the maximum age, a restart of the orchestrator and of the coordinator while events of both waiting classes wait, a line that was typed and not read, a question that was closed after its line was typed, the unchanged and the changed repetition of `stuck` and `capacity_free`, and withdrawal. A test MUST fail when a type of message that the runtime puts into a coordinator's inbox has no class in the table or is missing in the guide.

### Key Entities

- **Inbox message**: a question, done report, notice or event for one coordinator, with its type and the time it was stored. New: whether `read_inbox` returned it, and whether it was withdrawn.
- **Class**: belongs to the kind and type of a message, for `worker_back` and `worker_no_room` also to what the message says. It sets when a waiting event is due.
- **Offer**: what a `capacity_free` names: tasks, each with the phase it would enter. Two offers are compared to tell whether one is new.
- **Silence**: the time since a worker last did something. A `stuck` belongs to exactly one.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every message of the class *now*, an idle coordinator is woken as fast as before this feature, with no added wait.
- **SC-002**: Ten grouped events that arrive within 60 seconds cause exactly 1 wake-up, 60 to 70 seconds after the first, and the coordinator reads all ten in it.
- **SC-003**: However many grouped events arrive, they cause at most 1 wake-up a minute, and quiet events at most 1 in 30 minutes, for each coordinator that reads its inbox and acknowledges what it read when it is woken.
- **SC-004**: Quiet events alone cause 0 wake-ups in the first 30 minutes and exactly 1 at most 10 seconds later.
- **SC-005**: After a restart of the orchestrator or of the coordinator at any moment while events wait, 100% of them are read, and each group causes at most 1 wake-up, apart from the exception of FR-011.
- **SC-006**: The same silence of a worker, or the same unused offer that the coordinator acknowledged while it held, seen 10 times in a row, causes at most 1 wake-up for a coordinator that acknowledges what it read.
- **SC-007**: A silent worker that goes on before its coordinator is woken causes 0 wake-ups.
- **SC-008**: The guide names 100% of the messages that can enter a coordinator's inbox, each with its class.

## Assumptions

- The issue offers its division into classes as a starting point. This spec settles it by one test: does somebody wait for the coordinator, does it have something to do, or neither. `stuck` is *grouped*: it comes after 15 minutes of silence, so another minute costs nothing and gives the worker time to go on.
- `item_blocked` is *grouped* for each of its causes, as the issue says, also when the cause waits for the user: the user sees the question in the client at once.
- An event that needs no action is dealt with once `read_inbox` returned it. Waking the coordinator again because it did not acknowledge it would bring back the cost this feature removes.
- An offer that the coordinator saw while it held and did not use was left on purpose. It can still see in `list_queue` what can be started.
- Only `stuck` and `capacity_free` are withdrawn. Other events that a later one overtakes, such as `worker_unreachable` before `worker_back`, stay as history that the coordinator reads together.
- What counts as a sign of a worker's activity is what #3157 made it (merged on 2026-12-30), including tool calls and subagents that still run.
- 10 seconds for typing a line that is due leave room for the runtime's regular look at its coordinators.

## Out of Scope

- When a busy worker counts as stuck, and when it is started again (#3157).
- The size of context at which a coordinator compacts its conversation (#3229).
- A setting for the window, the maximum age or the classes, for a user or for a project.
- How often and when a worker is woken for its own inbox.
- Fewer requests within one wake-up, and shorter messages.
- Any change in the client.
