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
| `holds_slot` | bigint 0/1, default 1 | 0 while the item is paused for its dependency (FR-019); such an item is not counted |
| `issue_repository`, `issue_number` | text, bigint, null | the item's GitHub issue (FR-020) |
| `fast_path` | bigint 0/1 | it skipped PLAN |
| `reported_at` | bigint, null | Unix milliseconds of the worker's last report of its PRs |
| `no_checks_since`, `no_checks_told` | bigint, null | the 10 minute event of FR-018 |

`phase` replaces `state` and `cause` for every reader. `state` stays because it is `NOT NULL`; the same statement writes
it (`todo` is `queued`, a started phase is `running`, `rejected` is `failed`) and nothing reads it.

Placement on upgrade (FR-003), in this order:

| From | To |
|---|---|
| `queued` | `todo` |
| `blocked` | `todo` plus a `task_blocks` row with the old cause |
| `running`, its unit linked to a monitor in state `open` | `ci`, `reported_at` = `updated_at` in milliseconds |
| any other `running` | `implement` |
| `done`, `failed`, `cancelled` | the same |

`phase_since` is `updated_at` and `holds_slot` is 1. Nothing is stopped and no limit is checked.

New tables:

- `board_versions (tenant_id, version)`: the lock row of every board transaction (research R2).
- `board_moves (tenant_id, seq, task_id, from_phase, to_phase, cause, at)`: one row per move (FR-005).
- `task_blocks (tenant_id, task_id, cause, detail, since)`, key `(tenant_id, task_id, cause)`: an item is BLOCKED while
  it has a row.
- `task_plans (tenant_id, task_id, body, plan_version, recorded_at, comment_id, posted_version, posting_at, post_error,
  next_try_at)`: the latest plan and the state of its comment. `posting_at` is the claim of the run that posts it.

`project_registry.kanban` (text, null): the project's overrides as JSON.

`pr_monitors.facts_at` (bigint, default 0): Unix milliseconds at which the last successful read of the PR started; an
unreadable cycle leaves it. A stored result moves an item on only when `facts_at >= reported_at`.

## Migration 0027 (M2)

- `units.parked_at` (bigint, null): the runtime stopped the session because its item needs none.
- `units.resume_started_at` (bigint, null): the claim of the run that resumes or replaces the session, stale after 60 s;
  `units.resume_failures` (bigint, default 0): resumes that were not live in time; at 3 the session is replaced.
- `units.brief_due` (bigint 0/1): the session is a new one and has not got the brief and the plan yet. The unit stays
  parked until a send of them, or of the pointer to a resumed one, succeeded.
- `units.replace_known` (text, JSON, null): the sessions that were in the workspace before one was made to replace the
  worker's, so that a run after a crash or a lost answer finds that one and takes no session of a user.
- `queue_tasks`: `bounces` (bigint, default 0); `failure_log` (text, JSON: the summaries since the last reset, at most
  `max_ci_bounces`); `return_evidence` (text, JSON, null: below); `machine_wait` (bigint 0/1);
  `plan_invalid` (text, null: why the plan does not hold, until the next plan is recorded);
  `follow` (text, JSON, null; BUG-3155, FR-039): `more` (more pull requests follow the current part), `done_void`
  (that was said after the latest successful `done`), `parts` (how many merged with more to follow), `part_at`
  (seconds) and `merged` (the pull requests of the last one). A pull request of an earlier part has `part: true` in
  `return_evidence`, and no rule reads it.
- `pr_monitors`: `check_details` (text, JSON: name, link), `checks_at` (text: newest start of a failed check), `changes_review` (text,
  JSON: id, link), `mergeable` (text), `merge_state` (text), `draft` (bigint 0/1).

`failed_head` and `failing_checks` keep their meaning, so events of #2778 stay as they are.

`return_evidence` holds, per PR and per kind, everything that has caused a return. Entries are added, never replaced by
another kind, and cleared only on "back to TODO". `green` is no evidence but the head the item last entered REVIEW/SHIP
with; another head there is a new commit (REVIEW/SHIP to CI), and an item without it, from M1, stays.
`reported` is the head it was last reported with, when that report was judged on a read: a known failure of another head
means that the branch went back to it, and returns the item again:

```json
{ "web#12": { "checks": { "<head>": "<newest failed check start>" }, "reviews": ["<review id>"],
              "conflicts": ["<head>"], "refused_merges": ["<decision id>"], "green": "<head>",
              "reported": "<head>" } }
```

A session that replaces another changes no schema: `units.session_id`, `messages.to_session` of the unit's
unacknowledged messages, `messages.from_session` of its open questions and `message_state.pointer_pending` are updated in
one transaction.

## Migration 0037 (BUG-2886)

- `units.stop_due` (bigint 0/1): the unit of a finished item is parked and its session is still to be stopped.

## Migration 0028 (M3)

- `task_decisions (tenant_id, id, task_id, kind, by_user, by_name, note, heads, decided_at, void_at, void_cause,
  merging_at, merging_pr, finished_at, error)`: `kind` is `approve`, `auto`, `changes`, `reject_close` or `reject_todo`;
  `auto` is the runtime's own under FR-049 and has no `by_user`; `heads` is JSON, one `{repository, number, head, result?,
  result_at?, reason?, refused_facts?, ready?, tries?}` per PR shown (`ready` is `due`, `done`, `already` or `failed` with its reason: FR-056; `tries` is `{count, at}` of the requests that failed in a row, for the wait before the next), where `result` is `merged`, `refused` or `closed` and stays when the
  decision is voided; `refused_facts` are the PR facts of a refusal, so the request is sent again only when they change.
  `merging_at` and `merging_pr` are the claim and the hold of one merge request. `finished_at` is set when the last PR is
  merged, or with the move of any other kind; a PR of a rejected item is closed until its entry says `closed`. A unique
  index on `(tenant_id, task_id)` where `void_at` and `finished_at` are null makes the first decision win. A user's
  decision finishes an open `auto` one first (`finished_at`, with no result), unless `merging_at` is set.
- `queue_tasks`: `attempt` (bigint, default 1), `reject_note` (text, null), `review_reminded_at` (bigint, null),
  `merged_without_approval` (bigint 0/1); `review_since` (bigint, null) and `review_waited` (bigint, default 0): the clock
  of the reminder (`ReviewClock`), which stands while the item is paused for its dependency (FR-046).
- `project_registry.require_approval` (bigint 0/1, default 1): FR-049; not part of the `kanban` overrides, because only the
  owner may change it.
- `pr_monitors.review_required` (bigint 0/1): GitHub waits for a review. The merge methods are read when a merge is sent, and
  the head of a merged PR is the one it was merged at, so neither has a column.

## Types (`micold-core`)

```text
Phase       = Todo | Plan | Implement | Ci | ReviewShip
Ending      = Done | Failed | Cancelled | Rejected
ItemState   = Open { phase, holds_slot, want: Option<Want>, blocks: Set<BlockCause> } | Ended(Ending)
Want        = { to: Phase, cause: MoveCause, since }
MoveCause   = Started | FastPath | Planned | Reported | Green | Merged | PartMerged (return, BUG-3155)
            | ChecksFailed | ChangesRequested | Conflict | PlanInvalid          (returns)
            | Withdrawn                                              (voids an approval, #3158)
            | NewHead | Behind | RejectedToTodo | Rejected | ...endings
BlockCause  = Question | Dependency | ProjectUnselected | ProjectRemoved                (M1)
            | BounceLimit | WorkerFailed | WorkerStopped | WorkspaceLost | PrClosed     (M2)
WaitCause   = Phase(Phase) | Machine | Checks | NoChecks | GithubUnreadable(CiReason) | Dependency | Decision
            | GithubReview | GithubRule | MergeRefused | Draft
Limits      = { plan, implement, ci, review_ship, max_ci_bounces, return_overflow,
                review_reminder_hours, fast_path_label, no_checks_green }
```

An ended item has no `want` and no blocks by construction. `WaitCause` is derived for display and never stored.

## Rules

| Rule | Where |
|---|---|
| `count(phase)` = open items of the project in it with `holds_slot`, of every coordinator, waiting and BLOCKED ones too | `Occupancy` |
| `bound(implement) = limit + return_overflow`; any other phase: its limit | `Limits::bound` |
| pull: `count < limit` and `plan + implement` over all projects `< global_cap` | `start_check` |
| forward: `count < limit`; return: `count < bound`; no other way in but the closed chain | `settle` |
| ready: the dependency is DONE, or in REVIEW/SHIP with `holds_slot`; an item without one is always free to go on | `ready` |
| an item enters REVIEW/SHIP only when its dependency is ready | `settle` |
| `holds_slot` becomes 0 when the dependency is not ready and the item is green in CI or in REVIEW/SHIP; 1 on entering a phase, or, when the dependency is ready and `count < limit`, in REVIEW/SHIP or CI (a slotless CI item otherwise stays at 0 and is not counted) | `settle` |
| a merge needs: approval or `require_approval` off; not BLOCKED; `holds_slot`; dependency DONE; green; GitHub reports no missing review and no blocked merge | `observe`, `merge_gate.rs` |
| no move, ending or void while the item's decision has `merging_at` | `observe` |
| a claim is taken by an update that requires it to be null or older than 60 s | `db/board.rs` |
| a move clears `want`, sets `phase_since`, adds a `board_moves` row | `db/board.rs` |
| a return needs evidence that `return_evidence` does not hold | `observe` |
| `bounces` + 1 on `ChecksFailed` from CI or REVIEW/SHIP; 0 on the user's answer or on green, in IMPLEMENT too when the item is reported again (BUG-2936) | `observe` |
| an approval is void on a new head and on every move out of REVIEW/SHIP; its results stay | `db/board.rs` |
| a merged PR is "without approval" when no decision, void or not, has `merged` for that PR and head, no claim is open, and the project requires an approval | `observe` |
| `review_reminded_at` is cleared on entering REVIEW/SHIP | `db/board.rs` |
| a session's `in_turn` (stored by its daemon) is set when a turn begins, and when its process ends or its record is loaded with an agent run still running; it is cleared when the turn ends and by a switch between terminal and structured. A process that starts while it is set, also a respawn after a crash, turns it into `interrupted_at`, unless that is set, in the lock section that registers the process, so that no turn of the new one is taken for the old; a new turn and a clean exit clear `interrupted_at`; a requested stop turns it back into `in_turn`, so the next start marks and tells it anew. Each change of the two, and each start and end of an agent run, is written at once, whatever `was_running` says (BUG-2995) | daemon catalog, `register_proc`, `swap_primary` |
| a session's `state_since` (live, in its summary) is when its activity signal or `paused_on_user` last changed; input, output and shell tabs do not move it (BUG-2995) | daemon `state.rs` |
| one `worker_interrupted` for each unit and `interrupted_at`; one `worker_idle` or `worker_waiting` for each unit and `state_since` (BUG-2995) | `unit_supervision.rs` |
| `worker_unreachable` for a worker on a shared daemon only when the last of `worker_unreachable` and `worker_back` about the unit is not `worker_unreachable`; `worker_back` only when it is (BUG-2995) | `messages.rs` |
| a pointer to a coordinator that was made is typed or parked, and a parked one stays until it is typed, nothing is outstanding or the coordinator is removed; one to a worker is dropped after 600 s, with its flag. While one is outstanding no other is made for its reader (BUG-2995) | every caller of `deliver_pointers`, `UnitSupervisor::observe`, `outbox.rs` |
| when a coordinator's session is back (reachable again, another session, or a new `interrupted_at`) and a message to it is outstanding, one pointer is parked, once for each time (BUG-2995) | `board_tick` in `queue.rs` |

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
`global_cap`, each optional. `require_approval` is no key here: it has no install-wide default (FR-049).
