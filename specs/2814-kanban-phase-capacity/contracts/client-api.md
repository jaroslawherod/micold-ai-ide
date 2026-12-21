# Contract: client API additions (`/api/ws`)

Requests extend `RequestBody`, answers `ServerBody`, in `crates/micold-core/src/client_api/messages.rs`; classes are in
`classify.rs`; TypeScript is generated. Every refusal code has an i18n key. No answer names a daemon.

| Request | Answer | Class | Refusals | M |
|---|---|---|---|---|
| `GetTaskPlan { task }` | `task_plan { task, body, recorded_at }` | Read | `not_found` | M1 |
| `UpdateProject { project, patch: { kanban } }` (extended) | `project_registry` | Write | built ones; `invalid_kanban` naming the field | M1 |
| `RemoveTaskDependency { task }` | `task` | Write | `not_found`, `not_blocked` (it is not BLOCKED by its dependency) | M2 |
| `DecideTask { task, decision, heads, note? }` | `task` | Write | `not_found`, `not_in_review`, `heads_changed`, `already_decided` (who, what), `note_required`, `too_large` | M3 |
| `RetryMerge { task }` | `task` | Write | `not_found`, `not_approved` | M3 |

`decision` is `approve`, `request_changes`, `reject_close` or `reject_todo`. `heads` is `[{ repository, number, head }]`,
exactly the PRs and full commits the dialog showed. A note is at most 16 KiB and required for all but `approve`.
`patch.kanban` replaces the project's overrides whole; `{}` returns to the defaults. `Write` is owner and operator; a
viewer is refused `forbidden`. `ReorderQueueTask` and `CancelQueueTask` keep their contract for items in TODO.

`RemoveTaskDependency`, `DecideTask`, `RetryMerge` and `patch.kanban` exist neither in the daemon link protocol nor as an
agent tool; the enumeration test covers them.

## Feed rows

`TaskRow` (entity `Task`): `state` and `cause` are removed. Added:

| Field | Meaning | M |
|---|---|---|
| `phase` | a phase or an ending | M1 |
| `phase_since` | Unix seconds | M1 |
| `blocks` | `[{ cause, detail? }]` | M1 |
| `waiting` | `WaitCause` with its data, absent when nothing holds the item | M1 |
| `issue` | `{ repository, number, url? }` | M1 |
| `fast_path` | bool | M1 |
| `plan` | `{ recorded_at, posted, post_error? }`; the text is read with `GetTaskPlan` | M1 |
| `session` | the worker's session, for the transcript link | M1 |
| `returning`, `bounces`, `parked` | | M2 |
| `decision` | `{ kind, by, at, merging, error? }` | M3 |
| `review_overdue`, `merged_without_approval` | | M3 |

`ProjectBoard` (new entity, keyed by project; snapshot list `project_boards`): the effective limits and rules, which of
them are the project's own, and `global_cap`. Upserted when a value changes. Counts are not in it: the client counts the
`Task` rows, all of which are in the snapshot.

`PrRow` gains `checks: [{ name, url? }]` for the failing checks and `head_full`, the commit `DecideTask` needs (M2, M3).
`ChildRow.state` follows the phase: `working` in CI, `ready_for_review` in REVIEW/SHIP, never `stopped` while parked.
