# Data Model: attach an unreported pull request

## Stored: link of a monitor to a unit (`pr_monitor_units`)

| Column | Type | Meaning |
|---|---|---|
| `only_monitored` | BIGINT NOT NULL DEFAULT 0 | 1: a lookup linked it beside or as a draft, and it was neither reported nor attached since |

Links stored before the migration are reports: 0.

| Event | No link | Mark 1 | Mark 0 |
|---|---|---|---|
| `register` (`report_pr`, `watch_pr` with a task, `report_done`, attach) | insert, 0 | 0, new `linked_seq` | unchanged |
| `monitor_only` (lookup with a draft) | insert, 1 | unchanged | unchanged |

Both refuse a pull request with an open monitor of another coordinator (`Registered::Elsewhere`).

A marked link is not in `Facts::prs` and not in `readiness`. It is in `links()`, `get_pr`, `list_prs` and the poller's reads.

## In memory: the lookup of a unit (supervisor row)

`lookup: Option<(spell key, state)>`; the key is that of the idle notice, `<unit>:idle:<since>`.

| From | To | When |
|---|---|---|
| none, or another key | `Asking { since }` | the notice is due and the task awaits a report |
| `Asking` | `Attaching` | the job found something; same spell, not parked, not working, younger than 25 s |
| `Asking` | `Over` | nothing found, an error, or 25 s passed |
| `Attaching` | `Over` | stored; when attached, the spell counts as told |

The notice is held back in `Asking` and `Attaching`. A restart loses the state: the lookup may run once more.

## Derived: `awaits_report(task)`

`wants_session(task)`, the phase is IMPLEMENT, no question of its worker is open, and no pull request in `Facts::prs` is open.
