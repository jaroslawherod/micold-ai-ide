# Data model

Nothing new is stored. `pointer_pending` of a go-on event is also set when the resume words of a parked worker were sent.

## Wait of a task

`WaitCause::Phase { phase: Phase, position: Option<u32> }` (core; serialised, `position` left out when `None`).

- `position` is `Some(n)`, `n >= 1`, exactly when `phase` is IMPLEMENT and the wait comes from the board's `wait_cause`.
- For one project the positions are 1..=k without gap or repeat.
- Order: that of `room::asks`: first tasks, returns, tasks without a slot, forward moves.
- A blocked or held task, one in TODO, and one that waits for a dependency or its machine have no such wait.

## Unread go-on event

Row of `unread_go_ons()`: `message_id`, `task`, `seq`, `coordinator`, `session`, `line_made` (`pointer_pending`). It exists while
all of these hold, and what no longer holds ends the runtime's trying:

- the event is unread (`acked_at` is null) and its key is `phase_open:{task}:{seq}`;
- `seq` is the task's last move, with cause `planned`, and the task is open in IMPLEMENT;
- the task is not on hold, and no hold note covers `seq`;
- its unit runs, is not parked, and has the session the event is addressed to;

The look skips a move that `record_plan` noted as made at once (`Outbox`, in memory; research R4).

## What a look remembers (`GoOns`, in memory)

Per `message_id`: `without_line: bool`, `quiet_since: Option<i64>`, `reminded: bool`. Rows of events that are no longer listed go. The first row that fits counts.

| Line of the event | Seen | What the look does |
|---|---|---|
| not made, and the outbox holds a line for its session | any look | sets `pointer_pending`: the event shares that line |
| made and parked in the outbox | any | `quiet_since = None`; the outbox tries it each second |
| not made | first look | remembers `without_line` |
| not made | second look in a row | sets `pointer_pending`, parks a line |
| typed | in a turn, at a prompt, down or unknown | `quiet_since = None` |
| typed | in no turn for under 30 s | keeps `quiet_since` |
| typed | in no turn for 30 s, not `reminded` | `reminded = true`, parks one more line |
| typed | `reminded` | nothing |

A line that the outbox gave up on after 600 s is in the row "not made" again, so it is tried without end. `reminded` stays set
over that, so no third line is sent. A restart of the orchestrator starts with an empty table, and its boot parks every
outstanding line: FR-010 allows that. A read event is not listed, and the outbox types no line for a reader with nothing
outstanding.

A line that is still parked when its task leaves IMPLEMENT is not renewed; the outbox drops it after at most 600 s, as it does
for every other message, and types it at most once.
