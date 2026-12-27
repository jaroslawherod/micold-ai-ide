# Data Model: monitor an unreported pull request

## Stored: link of a monitor to a unit (`pr_monitor_units`)

| Column | Type | Meaning |
|---|---|---|
| `only_monitored` | BIGINT NOT NULL DEFAULT 0 | 1: a lookup linked it, and it was not reported since |

Links stored before the migration are reports: 0.

| Event | No link | Mark 1 | Mark 0 |
|---|---|---|---|
| `register` with a unit (`report_pr`, `watch_pr` with a task, `report_done`) | insert, 0 | 0, new `linked_seq` | unchanged |
| `monitor_only` (a lookup found it) | insert, 1 | unchanged | unchanged |

The new `linked_seq` makes it the latest link, as a report of a pull request that was not linked would be. Both refuse a pull request with an open monitor of another coordinator (`Registered::Elsewhere`).

A marked link is not in `Facts::prs` and not in `readiness`. It is in `links()`, `get_pr`, `list_prs` and the poller's reads.

## Stored: the reminder

A runtime event `unreported_pr` in the worker's inbox under the request id `<unit>:unreported:<repository>#<number>`. The messages keep one per request id for good, so the bound of FR-005 needs no state of its own. The head is not part of the id.

## In memory: the lookup of a unit (`turn_lookup`, kept in the supervisor's row)

`Option<{ key, since, over }>`; the key is that of the idle notice, `<unit>:idle:<since>`.

| State | Observation | New state | Effect |
|---|---|---|---|
| none, or another key | `Due`, awaits a report | asking since now | `LookUp` |
| none, or another key | `Due`, awaits none | unchanged | `Tell` |
| asking, younger than 25 s | `Due` | unchanged | `Hold` |
| asking, 25 s or older | `Due` | over | `Tell` |
| over | `Due` | unchanged | `Tell` |
| asking, same key, fit, younger than 25 s | `Found` | unchanged | `Go` |
| any other | `Found` | unchanged | `Drop` |
| same key | `Ended` | over | none |
| none, or another key | `Ended` | unchanged | none |

Fit: the unit is not parked, its session is in no turn, and the spell last seen of it is the lookup's.

`Tell` sends the idle notice as today. After a reminder it comes no sooner than 30 s later, by the check that exists: a message sent to the worker less than 30 s ago holds the notice back. A restart loses this state: the lookup may run once more.

## Derived: `awaits_report(task)`

`wants_session(task)`, the phase is IMPLEMENT, and no pull request in `Facts::prs` is open.
