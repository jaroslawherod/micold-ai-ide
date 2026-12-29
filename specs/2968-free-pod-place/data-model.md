# Data model (#2968)

## `worker_pods`, migration `0046`

| Column | Type | Meaning |
|---|---|---|
| `pod` | TEXT NOT NULL DEFAULT `present` | `present`, `suspending`, `away`, `resuming` |
| `away_since` | BIGINT NULL | since when it has had no pod |
| `active_at` | BIGINT NULL | when a turn was last seen in it |
| `wanted_since` | BIGINT NULL | somebody wants its pod and it has not come back |
| `by_hand` | INTEGER NOT NULL DEFAULT 0 | **Start session** brings or brought it back; it stays until 10 idle minutes |
| `received` | TEXT NULL | JSON array of the repository labels it was given; NULL: unknown |

`wanted_since` with `by_hand = 0` is the board's (M2): set while the row's task asks for the pod and lacks only the place, cleared
when it asks no more or lacks a slot too. A pod write from the board's tick expects `pod = away`.

`by_hand` and `wanted_since` are cleared when the pod is given back after it was `present`, on a hold, on a closed unit and on the third
failure; the board's `resuming` write and a board that wants the session of a `present` row set `by_hand = 0`. A counted failure
below three and a come-back without room keep both. `active_at` is set when a row becomes `present`, so the 10 idle minutes start there.

`attempts` is reset when a pod becomes due (`present` -> `suspending`) and when a user starts the session; it counts the come-back's
failures, and `attempts = 3` with `pod != present` means the come-back gave up. `unsaved` and
`checked_at` hold the last read, and are what is shown and lost while the pod is away.

## Transitions of `pod`

| From | When | To | Effect |
|---|---|---|---|
| `present` | due (*State table*) and unsaved read or 20 s over | `suspending` | `GiveBack` |
| `suspending` | instance `Suspended`, current generation, `podLeft: false` | `away` (sets `away_since`, frees the quiet time when `on_node`) | |
| `away` | wanted and admitted | `resuming` | `BringBack` |
| `away` | unit over, nothing unsaved; or discard | state `Releasing` | `Remove` |
| `resuming` | linked and session runs; from the board (`by_hand = 0`) also when none is due | `present` (clears `wanted_since`, `attempts`) | |
| `resuming` | counted failure, `attempts < 3` | `resuming` | `BringBack` |
| `resuming` | third failure, no room, hold, unit ended during the come-back | `suspending` | `GiveBack` |
| any | instance absent or volume gone | state `Releasing`, lost (#2915 FR-024) | `Remove` |

Places: every row but `away` is a claim. Rows with `wanted_since` hold places back from other starts (plan *Design* 6).

## State table

One source of truth for the driver (`worker_place`) and the board (`room.rs`, `host_room.rs`). *Wants* is `wants_session`: PLAN or
IMPLEMENT, holds a slot, no pending move, report read, no lost cause (`BounceLimit`, `WorkerFailed`, `WorkerStopped`, `WorkspaceLost`).
*Asks* is: waits for a slot after a hold, pause or return, or wants, and its worker would have something to do once it has the room.
`-` means any. The first matching line holds. *Parked* is the unit's parked flag of an open task, nothing else; *ended* is a unit that
is over, whether or not its task was on hold then; *on hold* is said of an open task only. A BLOCKED item that asks (a return, or a
wanted session) follows the `asks` lines as any other, except that its slot is never given up (plan *Design* 3, *Slot without a pod*):
without it the item would ask no more.

| Row | Item and unit | Driver | Board |
|---|---|---|---|
| `Starting` (no unit yet) | holds a slot | as #2915 | need `Has`; no pod rule applies |
| no row, or need unknown | - | nothing | as today |
| any, unit over and nothing unsaved | ended | `Releasing` | nothing |
| `present` | wants, parked or not | never due; `by_hand` set to 0 | need `Has` |
| `present`, `by_hand = 1` | does not want (`Kept`, or parked) | due after 10 minutes without a turn | need `Has`; `leave()` stops no session |
| `present` | on hold (any unit state, any block) | due once the session ended or away for the bound | nothing |
| `present`, `Kept` | ended | due at once | nothing |
| `present` | open, unit `Failed` or `Stopped` | nothing (out of scope) | as today |
| `present` | open, unit `Running`, parked, does not want (waits for slot, dependency, checks, review, approval, merge; `BounceLimit`) | due with no turn, or away for the bound | need `Has` |
| `present` | open, not parked (working, or an unanswered question) | nothing | need `Has` |
| `suspending` | - | `GiveBack` until `away`; `wanted_since` untouched | need `Unreachable`; in `gone`, so a slot of a wanting, unblocked item is given up |
| `away` | on hold | nothing until the resume | clears a `wanted_since` with `by_hand = 0` |
| `away`, `attempts = 3` | open, BLOCKED `WorkerFailed` | nothing until **Start session** | a slot it still holds (`Slot::Taken`) is dropped (`AfterHold`); asks nothing |
| `away`, `by_hand = 1`, wanted | open or ended | admits `ComeBack` after coordinators and first tasks | does not write the row; counts it reserved; a slot an unblocked item holds and wants is given up |
| `away`, `by_hand = 0` | does not ask (checks, review, merge, paused and not ready; BLOCKED or not) | nothing | clears `wanted_since` |
| `away`, `by_hand = 0` | asks, lacks only the place | nothing | sets `wanted_since`; a held slot is given up |
| `away`, `by_hand = 0` | asks, lacks a slot too | nothing | clears `wanted_since`; a held slot is given up |
| `away`, `by_hand = 0` | asks, admitted | nothing | writes `resuming` |
| `away` | in CI or REVIEW/SHIP, not on hold, with an answer to read that came after it was parked (#2899) | as `by_hand = 1`, wanted | writes that wish once (`pod_for_answer`); `by_hand` is 0 again once the worker is not parked |
| `resuming` | open and on hold, or the unit ended during the come-back | `suspending`, wish cleared | nothing |
| `resuming` | otherwise: open (wants or parked), or ended with a **Start session** wish | `BringBack`; never due; failures and no room as above | need `Has`; `bring_back` starts and tells an open one |

## `DaemonInstance` status (CRD, M1)

| Field | Type | Meaning |
|---|---|---|
| `podLeft` | boolean, optional | a pod of the instance has not ended, terminating included; absent: may be, never counted free |

## The board (M2, not stored)

`Step::Pod`: admitting an ask that takes a pod place for an item that holds its slot. `PoolRoom.reserved` (M1): places held for
waiting **Start session** come-backs. `Rooms.gone` (M2): tasks whose worker's row has `pod` `away` or `suspending`.
