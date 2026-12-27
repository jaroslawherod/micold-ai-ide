# Data Model: attach an unreported pull request

## Stored: link of a monitor to a unit (`pr_monitor_units`)

| Column | Type | Meaning |
|---|---|---|
| `only_monitored` | BIGINT NOT NULL DEFAULT 0 | 1: a lookup linked it, and it was neither reported nor attached since |

Links stored before the migration are reports: 0.

| Event | No link | Mark 1 | Mark 0 |
|---|---|---|---|
| `register` (`report_pr`, `watch_pr` with a task, `report_done`, attach) | insert, 0 | 0, new `linked_seq` | unchanged |
| `monitor_only` (every lookup that found one) | insert, 1 | unchanged | unchanged |
| the lookup counts the report | - | 0, new `linked_seq` | unchanged |
| that report was refused or failed | - | - | 1, only for links it cleared |

Both refuse a pull request with an open monitor of another coordinator (`Registered::Elsewhere`).

A marked link is not in `Facts::prs` and not in `readiness`. It is in `links()`, `get_pr`, `list_prs` and the poller's reads.

## In memory: the lookup of a unit (`turn_lookup`, kept in the supervisor's row)

`Option<(spell key, state)>`; the key is that of the idle notice, `<unit>:idle:<since>`.

| From | Observation | To | Effect |
|---|---|---|---|
| none, or another key | `Due`, awaits a report | `Asking { since }` | `LookUp` |
| none, or another key | `Due`, awaits none | unchanged | `Tell` |
| `Asking`, younger than 25 s | `Due` | unchanged | `Hold` |
| `Asking`, 25 s or older | `Due` | `Over` | `Tell` |
| `Asking`, same key, fit, younger than 25 s | `Found` | unchanged | `Go` |
| `Asking`, same key, fit, younger than 25 s | `Attach` | `Attaching` | `Go` |
| any other | `Found`, `Attach` | unchanged | `Drop` |
| `Attaching` | `Due` | unchanged | `Hold` |
| `Asking`, `Attaching`, same key | `Ended` | `Over` | none; when attached, the spell counts as told |
| `Over` | `Due` | unchanged | `Tell` |

Fit: the unit is not parked and the latest observation of its session gave the spell of the job. `Ended` in `Over`, or with another key (a late job), changes nothing and does not count the spell as told.

`Attaching` lasts for two store writes. A restart loses the state: the lookup may run once more.

## Derived: `awaits_report(task)`

`wants_session(task)`, the phase is IMPLEMENT, no question of its worker is open, and no pull request in `Facts::prs` is open.
