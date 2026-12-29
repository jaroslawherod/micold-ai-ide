# Research: position in the wait for IMPLEMENT, and the go-on event

## R1. Where a go-on event gets lost

Found by reading the code; the first tests have to confirm each.

| Loss | Code |
|---|---|
| A line that could not be typed is dropped after 600 s | `outbox.rs` `PARKED_SECS`, `take_due`: also clears `pointer_pending` |
| An earlier unread message with a line outstanding keeps the new line back | `messages.rs` `pointer_of` with `needs_pointer` |
| A typed line is not acted on, and nobody types another | only coordinators have that (`coordinator_wakes.rs`, BUG-2995); `board_sessions.rs` `bring_back` unparks a worker once its words were sent |

The first two do not hit a parked worker: `bring_back` retries until its words were sent. The third does, and the parked worker is
the usual case of User Story 1. An orchestrator restart is covered while
the line is marked outstanding: `queue.rs` `boot` parks it again.

## R2. How the losses are closed

**Decision**: one look over the unread go-on events. An event with `pointer_pending = false` has no line, so it gets one; an event whose line was typed and whose worker rests gets one more.

The resume words of a parked worker are such a line, but today `bring_back` does not mark them. It now sets `pointer_pending` on the
session's unread go-on event after the send and before the unit is unparked. Else the look would type a second line and then a third.

**Rationale**: with that, the stored state says which case it is. One rule covers both losses, a crash between storing an
event and marking it, and a restart. Other messages keep their behaviour.

**Alternatives rejected**:
- The smaller design without a look: `take_due` keeps a worker's pointer while one of its outstanding messages is a `phase_open`;
  `pointer_of` ignores other outstanding lines for a `phase_open`; boot tells such an event through `pointer_again`. It closes the first
  two losses with no new file and no memory. It does not close the third, which is the one that hits a parked worker, and it
  does not stop when the task leaves IMPLEMENT, since the outbox does not know the task (both FR-010).
- Extend `coordinator_wakes::Wakes` to workers: it forgets that it reminded while a line is parked, and types on every return of
  a daemon. A worker could then be sent a third line, which FR-010 forbids.
- A column with the number of lines sent: a migration for a count that FR-010 lets a restart reset.

## R3. Where the look runs

**Decision**: in `retry_parked`, each second, before `deliver_parked`.

**Rationale**: the board's tick waits for worker starts, which can take longer than the 60 seconds; this loop exists because of
that (#2899). The unit's constraint also keeps `board_tick` closed.

**Alternatives rejected**: `board_tick` (both reasons); a task of its own (a second loop with the same period and end).

An event without a line is acted on at the second look that sees it so: between storing an event and marking it there is a
moment in which it looks like that.

## R4. A move at once

The clarification keeps its messages as they are. **Decision**: `record_plan` sees in the result of its own
change whether that change moved the task, and notes the task and `seq` in the `Outbox`. The look skips a noted move and forgets the
note when its event is no longer listed. It copies the notes before it runs the query and forgets only copied ones, so that a note
made meanwhile stays. After a restart the note is gone: at worst one more line for an unread event, which
FR-010 allows.

**Alternatives rejected**: leave out a move in the same second as the plan (times are whole seconds, so a place that frees later in
that second would be a move after a wait that nobody repairs); a mark in the event's body (a boot tells the event again with the
same key, and a different body is refused as `request_mismatch`); a column on the move (a migration).

## R5. Where the position lives

**Decision**: in `WaitCause::Phase`, as an optional field.

**Rationale**: the board row, `list_queue` and `report_pr` already carry `waiting`; one value cannot disagree with itself.

**Alternatives rejected**: a field of `TaskRow` (each other answer needs its own copy); counting in the client (it lacks what
orders the line, and the worker's answers do not come from it).

## R6. How the order is found

**Decision**: read it from `room::asks`, the list `admit` walks.

**Rationale**: a second ordering would drift from the first. `in_queue_order` picks heads repeatedly, so its order is the one in
which places go.

**Alternatives rejected**: sort by `want.since` (ignores first marks, returns and queue positions); simulate `settle` with one
more place at a time (slow, and moves in other phases mix in).

## R7. How `whoami` learns of the task

**Decision**: the daemon asks the orchestrator through the existing `CoordinatorCall`, with a 3-second timeout of its own.

**Rationale**: no change of the link's protocol. The general deadline there is 20 seconds, more than FR-008 allows. An older
orchestrator refuses the unknown name, and the answer then says that the state is not known.

**Alternatives rejected**: route all of `whoami` to the orchestrator (fails when it is down, against FR-008); push task states to
the daemons (a new frame and a copy that can be stale, against FR-002).

## R8. FR-010 and the scope of the issue

The issue asks that `phase_open` "reliably resumes the waiting worker". A waiting worker is normally parked. Once its resume words
were sent it is unparked and nobody looks again, so a session that restarts or ends its turn early rests while it holds a place in
IMPLEMENT: the failure of the issue, on its most common path. The addition is one more line for this event only; other messages
stay out of scope. So it is within the issue. The plan review came to the same result.
