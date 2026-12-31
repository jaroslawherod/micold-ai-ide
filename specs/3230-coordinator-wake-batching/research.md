# Research: Wake a coordinator only when it can act, and group inbox events

Paths are below `crates/`. `C` = `micold-core/src/coordination`, `O` = `micold-orchestrator/src/coordination`.

## What the code does today

| Fact | Where |
|---|---|
| Every sender stores through `messages::store` or `messages_store::tell_in`, then `pointers_of` makes a `Pointer` when no unacknowledged message has `pointer_pending` | `O/messages.rs`, `O/messages_store.rs` |
| `pointer_pending` is set on one message of a line only, before the line is typed, and cleared by the acknowledgement. A question that was answered or closed keeps it, and so blocks later lines | `O/messages.rs#pointer_of`, `C/message.rs#needs_pointer` |
| A line that could not be typed is parked in `Outbox`, and a loop types it every second (`PARKED_RETRY`), beside the capacity watch, whose tick of 2 seconds can wait for worker starts | `O/outbox.rs`, `O/queue.rs#retry_parked`, `O/messages.rs#watch_worker_exits` |
| The repetitions (session back, 30 seconds at rest) are found by `coordinator_wakes::look`, called from `board_tick` | `O/coordinator_wakes.rs`, `O/queue.rs#board_tick` |
| `capacity_free` has two senders: `announce` where workers have pods of their own (every 10 seconds, memory `queue_tasks.told_at`), and `emit_capacity_free` otherwise (on a capacity transition, memory `capacity_refusals`) | `O/announce.rs`, `O/queue.rs` |
| `stuck` has the request id `<unit>:stuck:<last activity>`. Its body holds the seconds of silence, so a second one is no replay but a mismatch | `O/unit_supervision.rs#on_report` |

## R1: Where the class is defined

**Decision**: a new enum `CoordinatorEvent` with one variant for each type of event, and `class_of(&NewMessage) -> WakeClass`, both in the new `C/wake.rs`. The functions that make an event for a coordinator take the enum. Those for a worker keep taking text. A question, a `done` and an answer are *now* by their kind. A stored type that the enum does not know is *now*.

**Rationale**: a new type cannot be sent to a coordinator without a variant, and the `match` that gives the class has no wildcard, so the build fails and names it. `CoordinatorEvent::ALL` is what the test compares the guide with.

**Rejected**: a table of strings beside today's constants, with a test that scans the sources: it misses a type written in place, as `stuck` and `context_full` are. A class passed by each sender: FR-002 wants one place.

## R2: The class of `worker_back` and `worker_no_room`

**Decision**: read it from the JSON body. `worker_no_room` has `task` today (null: *grouped*). `worker_back` gets the new field `resumed`. A message without the field was stored before the update: it is *grouped* when its `next` starts with "its session did not resume", else *quiet*. A body that cannot be read makes the event *grouped*.

**Rejected**: a column for the class: it would freeze the class at the time of storing, and older rows have none.

## R3: When an event is due

**Decision**: computed, not stored. *Now*: at once. The others: when `now - created_at` is **more than** 60 or 1800 whole seconds.

**Rationale**: `created_at` is stored, so no restart moves the time (FR-011), later events cannot move it (FR-004), and old messages need no migration. Times are whole seconds; "more than" makes sure that no line comes in the 60th second, at the cost of at most one second of the ten in FR-006.

**Rejected**: a `due_at` column (a second truth). Timers in memory (lost on a restart).

## R4: What a message has to remember

**Decision**: for the coordinator's inbox `pointer_pending` now means "a typed line told of it" and is set on every message in the inbox. Two new columns: `listed_at` (when `read_inbox` last returned it) and `withdrawn_at`. "A line is outstanding" is derived: some message **in the inbox** was told of and not returned. For a worker's inbox nothing changes.

**Rationale**: one call of `read_inbox` ends the outstanding line even when nothing is acknowledged (FR-012). A withdrawn event and a closed question are not in the inbox, so they hold nothing back, without any code at the places that close a question. A question that `release_answer` opens again is in the inbox again with its marks.

**Rejected**: a new `told_at` column (one more, with the meaning `pointer_pending` nearly has). A row for each coordinator with "line outstanding" (has to be cleared in every place that closes, withdraws or acknowledges).

## R5: Who types a coordinator's line, and when it is marked

**Decision**: one function, `coordinator_wakes::type_line`, types every line of a coordinator. It reads the inbox again, asks the pure `wake::line`, types, and marks **after** the line was typed. It is called right after a message is stored (through `deliver_or_park`) and by the loop of R6. A coordinator's pointer is never parked: `Outbox::park` only notes its coordinator as *asked*, and R6 tries an asked one each second. The note stays until a line was typed or `wake::line` gives none. A set of coordinators "being typed for" lets a second caller step back instead of typing twice; it notes the coordinator as asked, so that nothing is lost when the typing under way fails.

**Rationale**: today the mark is set first, so a parked line has an old count and tells of messages that came later without marking them. Marking after typing makes the spec's *Told of* literally true. After a stop between the two, that one line is typed once more after the start: no order of typing and marking can exclude both a lost and a double line, and the double one is harmless. Today's boot types every outstanding line again anyway. FR-011 and SC-005 name this exception. The boot then needs no line for coordinators (`untyped` keeps the workers).

**Rejected**: mark first and park (today): needs a kind of line in `Pointer`, a refresh of the count and a rule for when a parked line is still wanted. A claim in a database transaction: the orchestrator is one process (`Outbox` and `Wakes` depend on that already), and a claim cannot span the typing.

## R6: Where the look runs

**Decision**: a loop of its own, `coordinator_wakes::watch`, spawned beside `retry_parked`, with a tick each second (`PARKED_RETRY`). Each tick handles the asked coordinators (R5). The first tick and then every second one (2 seconds, as today) also run `coordinator_wakes::look` over all live coordinators; it leaves `board_tick`. The loop only reads and judges. Each `type_line` runs as a blocking task of its own, and the loop does not wait for it.

**Rationale**: many *now* events reach their coordinator through `Outbox::park` alone (`worker_idle` and `worker_question` in `unit_supervision.rs`, for example) and are typed by the retry of 1 second today; FR-003 lets that not become slower. `send_prompt` can wait for a session to start or for a slow daemon, so typing inside the loop, or in one loop with the workers' pointers and `go_on::look`, would let one daemon delay every other coordinator past the 10 seconds of FR-006. The capacity watch waits for worker starts and slow daemons too.

**Rejected**: staying in `board_tick`, or moving into `retry_parked` (no bound). Looking at all coordinators each second (twice today's reads, for nothing). A time limit on each typing (a line that was cut off may have been typed). A timer for each event (nothing is saved: the look is needed for the repetitions).

## R7: The repetitions of FR-009

**Decision**: the messages that can cause a repetition are, in the inbox: not returned and (told of or due), or returned and not *quiet*. `Row` keeps today's rules (back; 30 seconds at rest; once for each message) over this set, with three changes:

- `owed`: a repetition that could not be typed stays owed until a line is typed or the set is empty.
- A line typed into the same session after the last look that showed it away settles "back", so that a line typed as soon as the session answers is not followed by a second one. For a turn that was cut off, a line typed after the cut does. A typing gets a number, and a look only judges by those from before its list of sessions.
- The mark "reminded" outlives a line for another message. Today a parked pointer clears it, which was harmless while only one line could be outstanding.

Kept as on `main`: after a restart of the orchestrator, a session that is first seen away and then up counts as back. A line that was typed and not read before the restart is then repeated once. FR-011 speaks of what waits, not of such a line. No end-to-end test covers it.

A first line (R4) wins over a repetition in the same look, and is the only one that marks. While the session is not up, the look types nothing.

## R8: When a `stuck` is out of date

**Decision**: the look withdraws an unacknowledged `stuck` before it judges lines, by a pure rule over the start of the silence (from the request id) and what `UnitSupervisor` knows: the unit does not run or is parked, or its session ended or was restarted after that, or its last activity is later by more than a second (#3349: a daemon reports one instant of activity as one second or the next). `Row` of the supervisor gets `active_at` and `ended_at`. A new `stuck` is not told while an earlier one of the unit began at or after the worker's last activity, within the same second of tolerance.

**Rationale**: a look compares states, so it also withdraws after a restart of the orchestrator, as soon as the daemon reports. The second rule covers a later report that names an earlier last activity than the one told of. `stuck_sent_at` is set as today, so the restart of a stuck worker stays the same (FR-019).

**Rejected**: withdrawing where the activity is reported: every report would read the messages.

## R9: When a `capacity_free` offers nothing new

**Decision**: a table `capacity_offers` with one row for each task of an offer that still counts: message, coordinator, task, phase, and `held` (R10). An offer "covers" a list when it is acknowledged, not withdrawn, `held`, and has every task of the list with its phase. Rows go away when

- the coordinator starts a task or is refused a start: all of its rows;
- a look finds the task not startable for another reason than room: the rows of that task. Room is `StartRefusal::NoCapacity`, `KeptForFirst` and no place for a pod; every other refusal, a failed start, a task that starts by itself and a changed phase are other reasons;
- the offer is withdrawn, or the coordinator is removed.

Both senders keep their conditions of today and skip a list that is covered. One condition is read anew: "no `capacity_free` is unacknowledged" (`unread` in `announce`, `untold` in `emit_capacity_free`) now leaves out withdrawn ones. Nobody acknowledges those, so they would block every later offer. `announce` then sets `told_at` as if it had told.

**Rationale**: the rows are written in the transaction of the message and survive a restart. An offer is compared as a whole, so the union of two offers covers nothing, as FR-015 says. Setting `told_at` keeps today's rule that lasting room is not told twice.

**Rejected**: `told_at` alone (no phase, no offer). Reading earlier offers from the history (nothing says what happened since).

## R10: When a `capacity_free` is out of date

**Decision**: `announce` (every 10 seconds, later when the capacity watch waits for a worker start) and, without pods of their own, `board_tick` judge each unacknowledged offer by the tasks in its body, as its rows may be gone:

| What the look finds | Offer | `held` |
|---|---|---|
| no task passes `start_check`, whatever is known of room | withdrawn | - |
| there is no room, and that is known: `place_free` is false, or no `slot_free` or host room without pods of their own | withdrawn | - |
| a task passes, but room is not known: template or cluster not read; the quiet time after a start without room; or, without pods of their own, no room is seen while a daemon of the registry was not online yet since the start of the orchestrator, for `RESUME_WINDOW` (15 minutes) at most | stays | false |
| a task passes and there is room | stays | true |

The quiet time lasts 5 to 60 minutes, so it does not switch the judgement off; it only makes "there is room" unknown. For this `Looks::look` no longer returns early when the template or the cluster was not read, but calls `announce` with room unknown. An unknown room tells nothing. It forgets `told_at` as if there were room, as the quiet time does today: only of tasks that cannot be started for another reason than room, so that a task that was put on hold and released in that time is offered again. The rows of such a task go too, as R9 says. A withdrawal forgets `told_at` of all tasks of the offer in the same transaction, as a withdrawn offer counts as never sent.

The third cause is the restart: the first look runs before any daemon is linked, and would withdraw every offer that still holds, only to send it anew. `held` is written only when it changes, and never for an acknowledged offer: it keeps what the last look before the acknowledgement found. Without pods of their own the coordinator is marked as refused for capacity again in the same step, and the request id gets the number of withdrawn offers, so that the next room is told.

"Acknowledged while it could be started" is judged by `held`, so by the last look. FR-015 and FR-017 say so. The runtime knows room only from its looks, and an acknowledgement cannot wait for the cluster. No bound is promised for the age of a look, as a worker start can hold it up. A coordinator that tries a start after the room went is refused, which deletes its offers (R9). An offer acknowledged while room is unknown covers nothing: one more offer is cheaper than one that never comes.

**Rejected**: judging room inside `read_inbox`: it would read the cluster on each call. Withdrawing nothing in the quiet time: an offer whose tasks were all cancelled would still type its line. Deleting the rows of an offer only because room is unknown: a cluster that could not be read once would make an offer count as new that the coordinator acknowledges later while it holds.

## R11: The guide and the instructions

**Decision**: a table in `docs/user-guide/agent-tools.md`, *Being told a message is waiting*, one row for each type with its class; a test in `micold-core` compares it with `CoordinatorEvent::ALL` in both directions. The coordinator's instructions are its briefings (`C/briefing.rs`) and the description of `read_inbox` (`micold-core/src/platform/mcp/tools.rs`): both get the sentence of FR-020.
