# Research: position in the wait for IMPLEMENT, and the go-on event

## R1. Where a go-on event gets lost

Found by reading the code; the first tests have to confirm each.

| Loss | Code |
|---|---|
| A line that could not be typed is dropped after 600 s | `outbox.rs` `PARKED_SECS`, `take_due`: also clears `pointer_pending` |
| An earlier unread message with a line outstanding keeps the new line back | `messages.rs` `pointer_of` with `needs_pointer` |
| A typed line is not acted on, and nobody types another | only coordinators have that (`coordinator_wakes.rs`, BUG-2995) |

A parked worker is not affected: `board_sessions.rs` `bring_back` retries until its words were sent. A restart is covered while
the line is marked outstanding: `queue.rs` `boot` parks it again.

## R2. How the losses are closed

**Decision**: one look over the unread go-on events. An event with `pointer_pending = false` has no line, whatever the reason,
so it gets one; an event whose line was typed and whose worker rests gets one more.

**Rationale**: the state that is stored already says which case it is. One rule covers both losses, a crash between storing an
event and marking it, and a restart. Other messages keep their behaviour.

**Alternatives rejected**:
- No limit in `Outbox` for go-on lines: the pointer does not know its event, and the second loss stays.
- Force a line in `tell_phase_open`: covers the second loss only, and not after a restart.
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

The clarification keeps its messages as they are. **Decision**: the query leaves out a move in the same second in which the plan
was recorded. A place that frees in that very second falls under today's path, which types the line into the turn that runs.

**Alternatives rejected**: a mark in the event's body (a boot tells the event again with the same key, and a different body is
refused as `request_mismatch`); a column on the move.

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

The issue asks that `phase_open` "reliably resumes the waiting worker". A line that was typed into a session that restarted, or
whose turn ended early, leaves the worker resting: the same failure. The addition is one more line for this event only; other
messages stay out of scope. So it is within the issue.
