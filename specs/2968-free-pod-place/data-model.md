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

`attempts` is reset when a pod is given back and when a user starts the session; it counts the come-back's failures. `unsaved` and
`checked_at` hold the last read, and are what is shown and lost while the pod is away.

## Transitions of `pod`

| From | When | To | Effect |
|---|---|---|---|
| `present` | due (plan *Design* 2) and unsaved read or 20 s over | `suspending` | `GiveBack` |
| `suspending` | instance `Suspended`, no pod | `away` (sets `away_since`, frees the quiet time when `on_node`) | |
| `away` | wanted and admitted | `resuming` | `BringBack` |
| `away` | unit over, nothing unsaved; or discard | state `Releasing` | `Remove` |
| `resuming` | linked and session runs or none due | `present` | |
| `resuming` | counted failure, `attempts < 3` | `resuming` | `BringBack` |
| `resuming` | third failure, no room, hold, unit closed | `suspending` | `GiveBack` |
| any | instance absent or volume gone | state `Releasing`, lost (#2915 FR-024) | `Remove` |

Places: every row but `away` is a claim.
