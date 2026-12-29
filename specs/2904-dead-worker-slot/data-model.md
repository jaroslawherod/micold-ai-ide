# Data model: 2904

## Stored

Migration `0050_dead_since.sql` in `crates/micold-orchestrator/migrations/{sqlite,postgres}`:

| Table | Column | Meaning |
|---|---|---|
| `queue_tasks` | `dead_since BIGINT` | *Dead since*, Unix seconds. Filled from `task_blocks` for `worker_failed`, `worker_stopped`, `workspace_lost`, `unreachable` (R10) |
| `queue_tasks` | `slot_released BIGINT NOT NULL DEFAULT 0` | 1 while the item is released |

`place` in `board_store.rs` reads the slot; every other combination is an error:

| `holds_slot` | `on_hold_at` | `resumed_at` | `slot_released` | `Slot` |
|---|---|---|---|---|
| 1 | - | - | 0 | `Taken` |
| 0 | - | - | 0 | `Paused` |
| 0 | set | - | 0 | `OnHold` |
| 0 | - | set | 0 | `AfterHold` |
| 0 | - | - | 1 | `Released` |

`units.seen_down` and `units.go_on_due` exist; R5 and R8 widen who sets them.

## In the core (`crates/micold-core/src/coordination/board.rs`)

- `BlockCause::DEAD: [Self; 4]` (new): failed, stopped, workspace lost, unreachable.
- `Slot::Released` (new); `Item::dead_since` (new).
- `Facts::back: bool` (new): the worker runs again (R4). `Facts::machine` (new; replaces `unreachable: bool`): `Answers`, `Unreachable` (a pod's
  row), `Away { parked }`, `Unknown`.
- `Observation::back` (new), for `absorb`.

## Transitions

| From | When | To | `dead_since` |
|---|---|---|---|
| any started | one of `DEAD` marks it and `dead_since` is empty | unchanged | now |
| `Taken`, `Paused` | a `DEAD` mark, 900 s after `dead_since` | `Released` | kept |
| `AfterHold` | *stopped* or *failed* | `Released` | kept |
| `Taken`, `Paused`, `AfterHold`, `OnHold` | runs again, no `DEAD` mark | unchanged | cleared |
| `Released` | runs again, no `DEAD` mark | `AfterHold { since: now }` | cleared |
| `Released` | hold | `OnHold` | kept |
| `OnHold` | resume, *stopped* or *failed* | `AfterHold` | cleared (R7) |
| `OnHold` | resume, *unreachable* or *workspace lost* | `AfterHold`, takes nothing while marked | kept |
| `Released` | rejected to TODO | TODO, `Taken` | cleared |
| any | ends | ended | cleared |

`asks_of` in `board/room.rs` gives a `Released` item no ask except the move to TODO. `gate` in `board/decision.rs` answers `NoSlot` for it.
`take_slots` leaves it alone. `Item::enter` keeps nothing of it.
