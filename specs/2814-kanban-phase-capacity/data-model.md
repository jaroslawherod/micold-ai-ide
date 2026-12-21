# Data model: Workers manage work as a kanban with phase capacity

Storage is the orchestrator's SQL store, both dialects. Every table has `tenant_id` first in its key.

## Migration 0026 (M1)

`queue_tasks`, added columns:

| Column | Type | Meaning |
|---|---|---|
| `phase` | text | `todo`, `plan`, `implement`, `ci`, `review_ship`, `done`, `failed`, `cancelled`, `rejected` |
| `phase_since` | bigint | Unix seconds the item entered its phase |
| `want` | text, null | the phase the item is ready for and waits to enter |
| `want_cause` | text, null | why (`MoveCause`) |
| `want_since` | bigint, null | since when; the waiting order of FR-008 |
| `issue_repository`, `issue_number` | text, bigint, null | the item's GitHub issue (FR-020) |
| `fast_path` | bigint 0/1 | it skipped PLAN |
| `reported_at` | bigint, null | the worker's last report of its PRs |
| `no_checks_since`, `no_checks_told` | bigint, null | the 10 minute event of FR-018 |

`phase` replaces `state` and `cause` for every reader. `state` stays because it is `NOT NULL`; the same statement writes
it (`todo` is `queued`, a started phase is `running`, `rejected` is `failed`) and nothing reads it.

Placement on upgrade (FR-003), in this order:

| From | To |
|---|---|
| `queued` | `todo` |
| `blocked` | `todo` plus a `task_blocks` row with the old cause |
| `running`, its unit linked to a monitor in state `open` | `ci`, `reported_at` = `updated_at` |
| any other `running` | `implement` |
| `done`, `failed`, `cancelled` | the same |

`phase_since` is `updated_at`. Nothing is stopped and no limit is checked.

New tables:

- `board_versions (tenant_id, version)`: the lock row of every board transaction (research R2).
- `board_moves (tenant_id, seq, task_id, from_phase, to_phase, cause, at)`: one row per move (FR-005).
- `task_blocks (tenant_id, task_id, cause, detail, since)`, key `(tenant_id, task_id, cause)`: an item is BLOCKED while
  it has a row.
- `task_plans (tenant_id, task_id, body, plan_version, recorded_at, comment_id, posted_version, post_error, next_try_at)`:
  the latest plan and the state of its comment.

`project_registry.kanban` (text, null): the project's overrides as JSON.

## Migration 0027 (M2)

- `units.parked_at` (bigint, null): the runtime stopped the session because its item needs none.
- `queue_tasks`: `bounces` (bigint, default 0); `failure_log` (text, JSON: the summaries since the last reset, at most
  `max_ci_bounces`); `return_evidence` (text, JSON, null); `machine_wait` (bigint 0/1).
- `pr_monitors`: `check_details` (text, JSON: name, link), `checks_key` (text: newest check start), `changes_review` (text,
  JSON: id, link), `mergeable` (text), `merge_state` (text), `draft` (bigint 0/1).

`failed_head` and `failing_checks` keep their meaning, so events of #2778 stay as they are.

## Migration 0028 (M3)

- `task_decisions (tenant_id, id, task_id, kind, by_user, by_name, note, heads, decided_at, void_at, void_cause,
  merging_at, finished_at, error)`: `kind` is `approve`, `changes`, `reject_close` or `reject_todo`; `heads` is JSON, one
  `{repository, number, head}` per PR shown. A unique index on `(tenant_id, task_id)` where `void_at` and `finished_at`
  are null makes the first decision win.
- `queue_tasks`: `attempt` (bigint, default 1), `reject_note` (text, null), `review_reminded_at` (bigint, null),
  `merged_without_approval` (bigint 0/1).
- `pr_monitors`: `merge_methods` (text), `merged_head` (text, null).

## Types (`micold-core`)

```text
Phase       = Todo | Plan | Implement | Ci | ReviewShip
Ending      = Done | Failed | Cancelled | Rejected
ItemState   = Open { phase, want: Option<Want>, blocks: Set<BlockCause> } | Ended(Ending)
Want        = { to: Phase, cause: MoveCause, since }
MoveCause   = Started | FastPath | Planned | Reported | Green | Merged
            | ChecksFailed | ChangesRequested | Conflict | PlanInvalid          (returns)
            | NewHead | RejectedToTodo | ...endings
BlockCause  = Question | Dependency | ProjectUnselected | ProjectRemoved                (M1)
            | BounceLimit | WorkerFailed | WorkerStopped | WorkspaceLost | PrClosed     (M2)
WaitCause   = Phase(Phase) | Machine | Checks | NoChecks | GithubUnreadable(CiReason) | Dependency | MergeRefused
Limits      = { plan, implement, ci, review_ship, max_ci_bounces, return_overflow,
                review_reminder_hours, fast_path_label, no_checks_green }
```

An ended item has no `want` and no blocks by construction. `WaitCause` is derived for display and never stored.

## Rules

| Rule | Where |
|---|---|
| `count(phase)` = open items of the project in it, of every coordinator, waiting and BLOCKED ones too | `Occupancy` |
| `bound(implement) = limit + return_overflow`; any other phase: its limit | `Limits::bound` |
| pull: `count < limit` and `plan + implement` over all projects `< global_cap` | `start_check` |
| forward: `count < limit`; return: `count < bound`; needed: always | `settle` |
| needed: reached by `after` from an open item in a REVIEW/SHIP that is at or over its limit, and not ended | `needed` |
| a move clears `want`, sets `phase_since`, adds a `board_moves` row | `db/board.rs` |
| `bounces` + 1 on `ChecksFailed` from CI or REVIEW/SHIP; 0 on the user's answer or on green | `observe` |
| an approval is void on a new head and on every move out of REVIEW/SHIP | `db/board.rs` |
| `review_reminded_at` is cleared on entering REVIEW/SHIP | `db/board.rs` |

## Configuration

```toml
[kanban]
global_cap = 8
[kanban.limits]
plan = 3
implement = 2
ci = 6
review_ship = 10
[kanban.rules]
max_ci_bounces = 3
return_overflow = 1
review_reminder_hours = 24
fast_path_label = "fast-path"
no_checks_green = false
```

Ranges: limits 1 to 100, `global_cap` 1 to 1000, `return_overflow` 0 to 10, `max_ci_bounces` 1 to 20,
`review_reminder_hours` 1 to 720, `fast_path_label` 1 to 50 characters. An override holds the same fields but
`global_cap`, each optional.
