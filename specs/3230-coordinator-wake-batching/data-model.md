# Data model: Wake a coordinator only when it can act, and group inbox events

Migration `0051_wake_classes.sql`, for `sqlite` and `postgres`, in `crates/micold-orchestrator/migrations/`.

## `message_state` (extended)

| Column | Meaning | Set by |
|---|---|---|
| `pointer_pending` (exists) | Worker's inbox: as today. Coordinator's inbox: a line that was typed told of this message | `type_line`, after typing, on every message in the inbox; cleared by the acknowledgement, as today |
| `listed_at BIGINT NULL` (new) | When `read_inbox` last returned it to the coordinator | `read_inbox`, for every message it returns |
| `withdrawn_at BIGINT NULL` (new) | When it left the inbox as out of date; set once, never cleared | the look (`stuck`), `announce` and `board_tick` (`capacity_free`) |

`MessageState` and `StatePatch` in `micold-core/src/coordination/message.rs` get both fields. `StatePatch.listed_at` overwrites, `withdrawn_at` keeps the first time.

No row is changed by the migration. A message from before the update has `listed_at` null: with `pointer_pending` it counts as told of, else as waiting with the age of its `created_at`.

### Derived, never stored (`micold-core/src/coordination/wake.rs`, new)

| Name | Rule, for the coordinator's inbox |
|---|---|
| in the inbox | `message::inbox(all, None)`: not acknowledged, not withdrawn (new), not a closed question, not `asker_gone_at` |
| waiting | in the inbox, not told of, not returned |
| due | waiting, and its class is *now*, or `now - created_at` is more than 60 (*grouped*) or 1800 (*quiet*) |
| outstanding | some message in the inbox is told of and not returned |
| first line | something is due and nothing is outstanding |
| can be repeated | in the inbox, and: not returned and (told of or past its due time), or returned and not *quiet* |

### States of a coordinator's message

```text
stored ─► waiting ─► told of ─► returned ─► acknowledged
             │           │          ▲
             └───────────┼──────────┘   (returned without a line)
   any state before acknowledged ─► withdrawn (stuck, capacity_free) or closed (question)
```

An acknowledgement of a withdrawn message changes nothing and succeeds.

## `WakeClass` and `CoordinatorEvent` (new, `wake.rs`)

- `WakeClass`: `Now`, `Grouped`, `Quiet`. `GROUPED_SECS = 60` and `QUIET_SECS = 1800` are constants (FR-010).
- `CoordinatorEvent`: one variant for each event type in the spec's table; `as_str`, `parse`, `ALL`, and `class(body)`.

## `capacity_offers` (new)

| Column | |
|---|---|
| `tenant_id TEXT`, `message_id TEXT`, `task_id TEXT` | primary key together |
| `coordinator_id TEXT` | whose offer it is; index with `tenant_id` |
| `phase TEXT` | the phase the task would enter |
| `held` (boolean as in the other tables) | whether the last look before the acknowledgement knew that a task of the offer could be started; true when written, the same in all rows of an offer (research R10) |

One row for each task of a `capacity_free` that still counts for FR-015. Written with the message, deleted as research R9 says. An offer from before the update has no rows, so its tasks can be told once more.

**Covered**: a list of (task, phase) for a coordinator is covered when one `message_id` has all of them, its rows are `held`, and its message is acknowledged and not withdrawn.

## In memory

| Where | New | After a restart |
|---|---|---|
| `Wakes` row for each coordinator | `owed`; the last typing: session, time, number | a line that is due is found by the stored state; a repetition is found again after 30 seconds at rest |
| `Wakes` | the coordinators a line is being typed for | empty |
| the capacity watch (`messages.rs#watch_worker_exits`), which passes `board_tick` whether no room is known | when the process started; the daemons that were online since then (research R10) | starts anew, so for 15 minutes at most no room can mean that it is not known |
| `Outbox` | the coordinators that were asked for (research R5) | empty; the first tick looks at all |
| `UnitSupervisor` row for each unit | `active_at`, `ended_at` | filled by the daemon's next report |
