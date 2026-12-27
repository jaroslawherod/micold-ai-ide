# Data model (#2968)

## `worker_pods`, migration `0042`

| Column | Type | Meaning |
|---|---|---|
| `pod` | TEXT NOT NULL DEFAULT `present` | `present`, `suspending`, `away`, `resuming` |
| `away_since` | BIGINT NULL | since when it has had no pod |
| `active_at` | BIGINT NULL | when a turn was last seen in it |
| `wanted_since` | BIGINT NULL | somebody wants its pod and it has not come back |
| `by_hand` | INTEGER NOT NULL DEFAULT 0 | a user asked, so it stays until 10 idle minutes |
| `received` | TEXT NULL | JSON array of the repository labels it was given; NULL: unknown |

`wanted_since` with `by_hand = 0` is the board's (M2): set while the row's task asks for the pod and has none, cleared when it asks
no more. A pod write from the board's tick expects `pod = away`.

`attempts` is reset when a pod is given back and when a user starts the session; it counts the come-back's failures. `unsaved` and
`checked_at` hold the last read, and are what is shown and lost while the pod is away.

## Transitions of `pod`

| From | When | To | Effect |
|---|---|---|---|
| `present` | due (plan *Design* 2) and unsaved read or 20 s over | `suspending` | `GiveBack` |
| `suspending` | instance `Suspended`, current generation, `podLeft: false` | `away` (sets `away_since`, frees the quiet time when `on_node`) | |
| `away` | wanted and admitted | `resuming` | `BringBack` |
| `away` | unit over, nothing unsaved; or discard | state `Releasing` | `Remove` |
| `resuming` | linked and session runs; from the board (`by_hand = 0`) also when none is due | `present` | |
| `resuming` | counted failure, `attempts < 3` | `resuming` | `BringBack` |
| `resuming` | third failure, no room, hold, unit closed | `suspending` | `GiveBack` |
| any | instance absent or volume gone | state `Releasing`, lost (#2915 FR-024) | `Remove` |

Places: every row but `away` is a claim. Rows with `wanted_since` hold places back from other starts (plan *Design* 6).

## `DaemonInstance` status (CRD, M1)

| Field | Type | Meaning |
|---|---|---|
| `podLeft` | boolean, optional | a pod of the instance has not ended, terminating included; absent: may be, never counted free |

## The board (M2, not stored)

`Step::Pod`: admitting an ask that takes a pod place for an item that holds its slot. `PoolRoom.reserved` (M1): places held for
waiting **Start session** come-backs.
