# Feature Specification: A dead worker frees its slot and can be restarted in one click

**Feature Branch**: `task-8b961de9`

**Created**: 2026-12-28

**Status**: Draft

**Input**: Issue #2904: "Dead worker sessions (worker_stopped, "machine does not answer") keep their slot, and stale
item_blocked/worker_stopped blocks stay after the session runs again. In: release the slot after a timeout, a one-click
restart, clearing stale blocks when the session runs again."

## Terms

- **Item**, **slot**, **phase**, **BLOCKED**, **on hold**: as in spec 2814 and spec 2956.
- **Dead worker**: the worker of an open item past TODO that failed, was stopped other than by the board itself, whose machine
  does not answer, or whose workspace is gone. The board marks its item BLOCKED with *its worker failed*, *its worker stopped*,
  *its worker cannot be reached* or *its workspace is gone*. A worker without one of these marks is not dead, whether it is
  parked, on hold, waits for an answer or waits for room for its next machine.
- **Dead since**: the moment at which the first of these four marks was set since the worker last ran. A change from one of
  the four causes to another, or a moment without a mark in which the worker does not *run again*, does not move it.
- **Released item**: an item whose slot was taken back because its worker was dead for longer than the timeout. One case does not wait
  for the timeout: a task resumed after a hold that still waits for room holds no slot, and is released as soon as its worker is stopped
  or failed, because nothing else could start that worker again (2956 FR-014).
- **Runs again**: two looks of the board in a row, about 10 seconds apart, find the session of a dead worker live, whoever or
  whatever brought it back. One look that finds it live is not enough. A worker that was marked failed
  while its session was live, and whose session neither ended nor was restarted since, does not run again: it stays failed.
  A worker whose workspace is gone does not run again while it is gone. A parked worker has no session to find: it counts as
  running again once its machine answers and its workspace is there.

## Clarifications

### Session 2026-12-28

- Q: Does an item on a shared daemon (a machine that is no pod of the worker's own) give its slot up when the daemon is offline?
  → A: Yes, after the same 15 minutes. The issue names "machine does not answer" without a limit to pods.
  _(agent-resolved: issue #2904, Goal)_
- Q: Does an item whose workspace is gone give its slot up? → A: Yes, after the same 15 minutes; it has a dead worker.
  _(agent-resolved: issue #2904, Goal; answer of the orchestrator)_
- Q: What does a worker that runs again do while its phase is full? → A: It is parked until a slot frees, as in 2956 FR-011 and
  FR-035. _(agent-resolved: specs/2956-hold-and-run-first/spec.md#FR-011)_
- Q: How and when is a worker on an offline shared daemon marked? → A: With the existing cause *its worker cannot be reached*, once
  the daemon is offline for longer than 180 seconds, the moment at which its coordinator is told already. A daemon that waits for
  an update is not offline. _(agent-resolved: specs/2814-kanban-phase-capacity/spec.md#FR-038;
  crates/micold-orchestrator/src/coordination/messages.rs `UNREACHABLE_SECS`, `LostWatch`)_
- Q: Is a worker that runs again without a slot cut off in its turn? → A: No, it is parked once its turn ends, as every worker whose
  item needs none. _(agent-resolved: specs/2814-kanban-phase-capacity/spec.md#FR-030)_
- Q: Does the mark *its worker cannot be reached* go when the item needs its parked worker no more only because its slot was taken
  back? → A: No, the release never ends the mark it came from. _(agent-resolved: FR-005 of this specification)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A dead worker does not hold up the board (Priority: P1)

A worker stops, fails or loses its machine while nobody watches. Today its item keeps its place in the column, so two dead
workers close IMPLEMENT until a person acts. After 15 minutes the place is free and the next item goes on.

**Why this priority**: It is the harm the issue reports: a dead worker stops work that has nothing to do with it.

**Independent Test**: Fill a phase of limit 1 with an item whose worker is stopped, let 15 minutes pass on a controlled
clock, and see a waiting item enter the phase.

**Acceptance Scenarios**:

1. **Given** IMPLEMENT is `2/2`, one of its workers has been stopped for 15 minutes and an approved plan waits in PLAN,
   **When** the timeout passes, **Then** the count drops, the waiting item enters IMPLEMENT, and the dead item stays in the
   IMPLEMENT column, BLOCKED with the same cause, shown as holding no slot.
2. **Given** the same board, **When** the worker has been dead for less than 15 minutes, **Then** the count is `2/2` and
   nothing enters.
3. **Given** a worker that failed, another whose machine does not answer and a third whose workspace is gone, **When** each has
   been dead for longer than 15 minutes, **Then** each item gives its slot up in the same way.
4. **Given** the global cap over PLAN and IMPLEMENT is reached and one of the counted items has a dead worker, **When** the
   timeout passes, **Then** that item no longer counts against the cap and the coordinator is told of the free slot as for
   any other.
5. **Given** an item BLOCKED only because its worker waits for an answer, **When** hours pass, **Then** it keeps its slot.
6. **Given** a worker whose machine does not answer for 10 minutes and that is then found stopped, **When** 5 more minutes
   pass, **Then** the item gives its slot up: the time counts from the first cause.
7. **Given** a worker that was dead for 14 minutes and ran again, **When** it stops once more, **Then** the 15 minutes start anew.
8. **Given** a released item in IMPLEMENT and a free slot there, **When** its worker is still dead, **Then** the item does not
   take the slot.
9. **Given** a worker in IMPLEMENT on a daemon that it shares with others, **When** that daemon is offline for longer than 180 seconds,
   **Then** its item is BLOCKED with *its worker cannot be reached*, and 15 minutes later it gives its slot up, also in an install
   that waits for such daemons without a limit.
10. **Given** an item in REVIEW/SHIP whose worker is parked on a shared daemon, **When** that daemon goes offline, **Then** the item
    gets no mark, keeps its slot and merges as today.

---

### User Story 2 - A worker that runs again loses its stale marks (Priority: P1)

A person, the coordinator or the machine itself brings the worker back. Its item must stop saying that the worker is stopped,
failed, cannot be reached or has no workspace, and must take part in the board again.

**Why this priority**: With a stale mark the item neither moves nor merges although its worker works, and after story 1 it
would also never get its slot back.

**Independent Test**: For each way of dying and each way of coming back, make the session run again and see the mark go
without any other action.

**Acceptance Scenarios**:

1. **Given** an item BLOCKED with *its worker stopped* or *its worker failed*, **When** its session runs again, **Then** the mark goes
   within one minute, the coordinator gets one message that the item is unblocked, and the worker is told to go on if the item
   needs it.
2. **Given** a failed worker, **When** a person restarts its session so fast that the board never saw it down, **Then** the mark goes too.
3. **Given** an item BLOCKED with *its worker cannot be reached*, **When** its machine answers again and the session is live,
   **Then** the mark goes; **When** the machine answers and the session is found stopped, **Then** the mark says that the worker
   stopped and *dead since* is unchanged.
4. **Given** a released item whose worker runs again and a free slot in its phase, **When** the board looks next, **Then** the item
   holds a slot and moves and merges like any other.
5. **Given** a released item whose worker runs again while its phase is full, **When** a slot frees, **Then** the item takes it
   before new items enter the phase; until then its card says that it waits for a free place, it moves nowhere, and its worker is
   parked once its turn ends. With the slot the worker is resumed and told to go on.
6. **Given** a released item whose worker stopped or failed and that was then put on hold, **When** the user resumes it, **Then** its
   mark goes with the resume, it waits for its place like any resumed item, and its worker is started once it has the place
   (2956 FR-014).
7. **Given** an item with a stopped worker and an unanswered question, **When** the worker runs again, **Then** only the worker's mark
   goes, the question's stays, and the coordinator's message names both.
8. **Given** a released item in IMPLEMENT whose worker runs again, a free slot in IMPLEMENT and a global cap that is reached,
   **When** the board looks, **Then** the item waits; **When** a place under the cap frees, **Then** it takes its slot.
9. **Given** an item BLOCKED with *its workspace is gone*, **When** the workspace is there again, **Then** the mark goes, and a released
   item takes its slot back as in 4 and 5.

---

### User Story 3 - Restart a dead worker from its card (Priority: P2)

The owner sees on the board that a worker stopped or failed, and restarts it from that card without opening the session.

**Why this priority**: The restart exists today, but only behind *Open worker* and the session's menu. The slot is freed
without it; this makes recovery quick.

**Independent Test**: On a board with one stopped worker, choose **Restart worker** on its card and see the worker run and
the card lose its mark.

**Acceptance Scenarios**:

1. **Given** an item BLOCKED with *its worker stopped* or *its worker failed*, **When** an owner or operator opens the card's actions, **Then**
   **Restart worker** is there from the first moment, before and after the timeout.
2. **Given** that card, **When** the user chooses **Restart worker**, **Then** the same session starts again in the same worktree with
   its conversation, no dialog asks anything, and the mark goes as in story 2.
3. **Given** a restart that is refused or fails, **When** the answer arrives, **Then** the card shows why, the item stays BLOCKED and the
   action can be chosen again.
4. **Given** a worker that runs and is not marked failed, is parked, is on hold, or whose only cause is that its machine does not answer or its
   workspace is gone, **When** the actions are opened, **Then** **Restart worker** is not there.
5. **Given** a viewer, **When** they look at the card, **Then** they see the mark and no **Restart worker**.
6. **Given** a task of another coordinator of the same project, **When** an owner or operator opens the card, **Then** the action is there
   as well.

### Edge Cases

**Failure**

- The orchestrator restarts while a worker is dead: *dead since* is kept, so the timeout neither starts anew nor is
  forgotten, and an item that was released stays released.
- The orchestrator restarts while a shared daemon is offline: a mark that was set stays until the daemon answers. The 180 seconds
  before the mark may start anew.
- A shared daemon stays offline so long that its workers count as stopped (2814 FR-038): the cause changes to *its worker stopped*,
  *dead since* does not, and the worker runs again when the daemon is back with a live session.
- An item needs its parked worker again while the worker's shared daemon is offline: it is marked and released like one whose worker ran.
- The orchestrator was away when the timeout passed: the slot is freed at its first look after the start.
- A worker is restarted and dies again before it counts as running again: a mark for its stop or failure never went, and
  *dead since* is unchanged. When it dies after that, the mark is a new one and the 15 minutes start anew.
- The session of a dead worker is gone, or its workspace is: the restart fails with the reason on the card.
- The machine is unreachable and the worker was already stopped: **Restart worker** is offered for the stop, and the request's
  failure is shown.

**Board rules**

- A released item gets failed checks, a conflict or a review that asks for changes: it takes no slot in IMPLEMENT and no place
  over the limit. It goes back once its worker runs again, in the order of returning items.
- A user cancels, rejects or sends a released item back to TODO, or the coordinator closes its unit: that is carried out as for
  any BLOCKED item. A new start from TODO has no trace of the release.
- A released item is put on hold: it is on hold like any other. **Resume** of one whose worker stopped or failed takes the mark
  and the release away and starts the worker when there is room, as 2956 FR-014 says. One whose machine still does not answer,
  or whose workspace is still gone, takes no room after **Resume** until that is over.
- An item waits for a free place with its worker parked, and the worker's machine goes away: it takes no slot until the machine
  answers, and holds up no other item.
- A released item in REVIEW/SHIP keeps its approval, and does not merge until it has a slot again. While it has none, it is
  not ready for the items that come after it (2814 FR-019). That time does not count for the review reminder, and none is sent
  during it, as for time on hold (2956 FR-005).
- A released item's pull request is merged on GitHub by a person: the item is DONE, as today.
- The item is marked to run first: the mark stays, and it asks for a slot only once its worker runs again.
- A project lowered its limit: a released item is in no count, so it never adds to *Over the limit*.

**Concurrency (Principle II)**

- Two dead items give up two slots at once: each waiting item takes one, and none goes over the limit.
- The worker runs again in the same moment as the timeout passes: the item ends either with its slot or as a released one that
  waits, never with a slot while another item took it over the limit.
- Two users choose **Restart worker** at once: one session runs in the end, and both cards show the same state.
- A user restarts the worker while another one looks at the board: the other's card loses the mark without a reload.

**Browsers (Principle VI)**

- The action is in the card's one menu at phone and desktop width, by touch, pointer and keyboard, in every supported browser.
- The page is reloaded while a restart runs: the card shows the state the board has, and the action again if the worker is still dead.

## Requirements *(mandatory)*

### Functional Requirements

**The slot**

- **FR-001**: When the worker of an item has been dead for 15 minutes, the item MUST give up its slot within one minute (a task that waits
  for room after a hold is released at once, see *Released item*). The time
  is fixed and is no setting.
- **FR-002**: The time MUST count from *dead since*, across a change of the cause and a restart of the orchestrator, and MUST start
  anew once the worker ran again.
- **FR-003**: FR-001 MUST hold in every phase that has a limit, also when the item has other causes of BLOCKED. An item with none of
  the four causes of a dead worker MUST keep its slot as spec 2814 FR-036 says.
- **FR-004**: A released item MUST count neither against the limit of its phase nor against the global cap, and its slot MUST be
  given to waiting items and told to coordinators like any slot that frees.
- **FR-005**: A released item MUST stay in its column, BLOCKED with its cause. While its worker is dead it MUST take no slot in any
  phase, also none over a limit, and MUST NOT move forward, return or merge. A decision of a user or the coordinator that ends
  it or sends it back to TODO MUST still be carried out.
- **FR-006**: The board MUST show on the card of a released item that it holds no place, and the column's header MUST leave it out of
  `n/limit` and count it apart, as it does for paused items and items on hold. The coordinator's list of the queue MUST show the same.
- **FR-007**: The release MUST NOT touch the worker's session, worktree, branch, pull request, conversation, or its machine and that
  machine's place.
- **FR-008**: FR-001 MUST hold for each of the four causes of a dead worker, *its workspace is gone* included.
- **FR-018**: An item whose worker is on a daemon without a pod of its own MUST be BLOCKED with *its worker cannot be reached* once
  that daemon is offline for longer than 180 seconds, when its worker is not parked or the item needs its worker now. A daemon that
  waits for an update is not offline. The mark MUST NOT add a message to the one the coordinator gets today (2814 FR-038), and MUST
  stay until the daemon answers or another cause of a dead worker takes its place, also when the install waits for such daemons
  without a limit. An item whose parked worker is not needed MUST get no mark for it. That
  the item gave its slot up does not end its need for the worker.

**Running again**

- **FR-009**: When a dead worker runs again, the causes *its worker failed*, *its worker stopped*, *its worker cannot be reached*
  and *its workspace is gone* MUST go from its item within one minute, whoever or whatever brought it back, whether the item was released or not, whether it was
  on hold in between, and whether or not the board saw the session down. Other causes MUST stay.
- **FR-010**: The coordinator MUST get one message for each worker that runs again after a stop or a failure. It MUST name the cause
  that went and any other cause that still blocks the item. For a machine that answers again, or a workspace that is there
  again, it gets what it gets today. The worker MUST be told to go on when its item holds a slot and needs it now, as today.
- **FR-011**: A released item whose worker runs again MUST take a slot in its phase when one is free and, in PLAN or IMPLEMENT, when
  the global cap has room too. Taking its slot back this way MUST pass neither the limit nor the cap. In the order of 2956 FR-013 it is one of
  the started tasks without a slot, and its waiting time counts from when its worker ran again. It MUST show until then that it waits
  for a free place. A return that is due follows
  the rules for returns instead, which the cap does not stop (2814 FR-014 and FR-015).
- **FR-012**: While a released item whose worker runs again waits for its slot, its worker MUST be parked once its current turn ends,
  and MUST NOT be told to go on before. With the slot the worker MUST be resumed in the same conversation and told to go on when the
  item needs it. While it waits, the rules of 2956 FR-035 for a resumed task that waits for room hold for the item. A parked worker MUST NOT
  count as dead for being parked.

**The restart**

- **FR-013**: The card of an item that is BLOCKED because its worker stopped or failed MUST offer **Restart worker** to owners and
  operators, in its menu of actions, from the moment of the mark. It MUST NOT be offered to viewers, for an item on hold, or for
  a worker that is not stopped or failed.
- **FR-014**: **Restart worker** MUST start the worker's own session again with its conversation and worktree, with one choice and no
  further question. A session of a failed worker that is still live MUST be ended and started again.
- **FR-015**: While the restart of a card is on its way, the same user MUST NOT be able to send it a second time. A refusal or failure MUST
  be shown on the card with its reason, and MUST leave the item BLOCKED with the same cause and
  *dead since* unchanged, also when a live session was already ended for it.
- **FR-016**: The action and every new text MUST exist in each language of the client and be reachable by keyboard and screen reader.

**Earlier rules**

- **FR-017**: The user guide's page on the board MUST describe the release, the way back and **Restart worker**, and the earlier
  specifications MUST be amended as the table says.

### What changes from earlier specifications

| Rule | Now |
|---|---|
| 2814 Q6 and FR-036: a BLOCKED item keeps its slot | Except when its worker has been dead for 15 minutes (FR-001). |
| 2814 FR-010: a limit counts BLOCKED items too | A released item is not counted (FR-004). |
| 2814 FR-014: a return is admitted while there is room | Not for a released item while its worker is dead (FR-005). |
| 2814 FR-036: *its worker cannot be reached* is set for a worker in a pod of its own (2915 FR-034) | Also for a worker on a shared daemon (FR-018). |
| 2814 FR-046: time in REVIEW/SHIP leads to a reminder | Time as a released item does not count, until it has a slot again. |
| 2956 FR-013: started tasks without a slot wait in one group | Released items whose worker runs again are in it (FR-011). |

2956 FR-014 and FR-035, on resuming a task after a hold, stay as they are.

### Key Entities

- **Item**: gains the fact that its slot was given up because its worker was dead, beside paused and on hold.
- **Dead since**: for an item with a dead worker, when that began; it outlives a restart and a change of the cause.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a phase whose every slot is held by a dead worker, waiting items enter within 16 minutes of the marks being set, with no
  action by a person; today they never do.
- **SC-002**: Over every combination of the four causes of death and the ways to run again (**Restart worker**, a restart from the
  session, the machine or the workspace coming back, after a hold), the item has no stale mark one minute after the worker runs.
- **SC-003**: An owner brings a stopped worker back from the board with two choices: the card's menu and **Restart worker**.
- **SC-004**: In no tested order of deaths, returns, restarts and starts does a phase hold more slots than its limit, except the one
  place that spec 2814 already allows a returning item, and in none does a released item take its slot back
  past the global cap.
- **SC-005**: No item without a dead worker loses its slot because of this feature.

## Assumptions

- 15 minutes is the time after which the runtime already calls a silent worker stuck. The recorded plan of the issue fixes it and
  rules a setting out.
- *Cannot be reached* is the mark that the board has today for a worker in a pod of its own, set after its own short grace period.
  A shared daemon gets the same mark after the same 180 seconds. The 15 minutes start with the mark.
- For an unreachable machine no restart is offered, because it could not succeed. Its worker goes on by itself when the machine is
  back, and **Discard** in **Workers** is there for one in a pod of its own when it never will be.
- The right to restart a session is the one that exists: owners and operators.
- A restart from the board does the same as the restart in the session's own menu.
- The marks for a stopped or failed worker already go when it runs again in the common case (#3095). This feature closes the cases
  that are left and keeps the rest true for released items.

## Out of Scope

- Making the timeout a setting, or restarting dead workers without a person or coordinator asking.
- Moving a worker to another machine, or replacing one whose workspace is lost.
- Freeing the machine or the pod place of a dead worker (#2968).
- Role-context prompts (#2894), `context_full` counts (#2892), auto-compact (#2891), GitHub access (#2816), the coordinator view (#2890).
