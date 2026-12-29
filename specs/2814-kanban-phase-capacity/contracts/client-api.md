# Contract: client API additions (`/api/ws`)

Requests extend `RequestBody`, answers `ServerBody`, in `crates/micold-core/src/client_api/messages.rs`; classes are in
`classify.rs`; TypeScript is generated. Every refusal code has an i18n key. No answer names a daemon.

| Request | Answer | Class | Refusals | M |
|---|---|---|---|---|
| `GetTaskPlan { task }` | `task_plan { task, body, recorded_at }` | Read | `not_found` | M1 |
| `UpdateProject { project, patch: { kanban } }` (extended) | `project_registry` | Write | built ones; `invalid_kanban` naming the field | M1 |
| `UpdateProject { project, patch: { require_approval } }` (extended) | `project_registry` | Write; this field owner only | `forbidden` for an operator | M3 |
| `RemoveTaskDependency { task }` | `task` | Write | `not_found`, `not_blocked` (it is not BLOCKED by its dependency) | M2 |
| `DecideTask { task, decision, heads, note? }` | `task` | Write; `approve` owner only | `forbidden`, `not_found`, `not_in_review`, `heads_changed`, `already_decided` (who, what), `note_required`, `too_large` | M3 |
| `WithdrawApproval { task }` (#3158, FR-057) | `task` | Write; owner only | `forbidden`, `not_found`, `already_merged`, `merge_under_way`, `not_approved`, `merges_without_approval` | M3 |
| `RetryMerge { task }` | `task` | Write | `not_found`, `not_approved` | M3 |

`decision` is `approve`, `request_changes`, `reject_close` or `reject_todo`. `heads` is `[{ repository, number, head }]`,
exactly the PRs and full commits the dialog showed; it is empty when none is open, which only `approve` refuses. A note is at most 16 KiB and required for all but `approve`.
`patch.kanban` replaces the project's overrides whole; `{}` returns to the defaults. `Write` is owner and operator; a
viewer is refused `forbidden`. A patch with `require_approval` from an operator changes nothing at all. `ReorderQueueTask`
and `CancelQueueTask` keep their contract for items in TODO.

`RemoveTaskDependency`, `DecideTask`, `WithdrawApproval`, `RetryMerge`, `patch.kanban` and `patch.require_approval` exist neither in the
daemon link protocol nor as an agent tool; the enumeration test covers them.

## Feed rows

`TaskRow` (entity `Task`): `state` and `cause` are removed. Added:

| Field | Meaning | M |
|---|---|---|
| `phase` | a phase or an ending | M1 |
| `phase_since` | Unix seconds | M1 |
| `holds_slot` | false while the item is paused for its dependency; it is not counted then | M1 |
| `blocks` | `[{ cause, detail? }]` | M1 |
| `waiting` | `WaitCause` with its data, absent when nothing holds the item | M1 |
| `issue` | `{ repository, number, url? }` | M1 |
| `fast_path` | bool | M1 |
| `plan` | `{ recorded_at, posted, post_error? }`; the text is read with `GetTaskPlan` | M1 |
| `session` | the worker's session, for the transcript link | M1 |
| `returning`, `bounces`, `parked` | | M2 |
| `decision` | `{ kind, by?, at, merging, error? }`; kind `auto` has no `by` | M3 |
| `review_overdue`, `merged_without_approval` | | M3 |

`WaitCause` gains in M3 `decision`, `github_review`, `github_rule`, `merge_refused` and `draft`: the first thing the merge
of an item in REVIEW/SHIP needs.

`ProjectBoard` (new entity, keyed by project; snapshot list `project_boards`): the effective limits and rules, which of
them are the project's own, `global_cap`, and from M3 `require_approval`. Upserted when a value changes. Counts are not in
it: the client counts the `Task` rows, all of which are in the snapshot.

`QuestionRow` gains `user_only` (bool, left out when false): no agent can answer it; the client shows it on the Chat tab too
(BUG-2936).

`PrRow` gains `checks: [{ name, url? }]` for the failing checks and `head_full`, the commit `DecideTask` needs (M2, M3).
`ChildRow.state` follows the phase: `working` in CI, `ready_for_review` in REVIEW/SHIP, never `stopped` while parked.

## Contract scenarios (FR-062, research R12)

`packages/protocol/tests/vectors/board-scenarios.json` is a list of `{ name, seed, steps }`. `seed` holds the rows a backend
starts with. A step is `{ role, send, answer, changes }`: a request as JSON, the exact answer or refusal, and the exact feed
changes. Values a backend makes up (ids, times, `seq`) are written as `"$name"`: the first use binds, later uses must match.
A step can also be `{ push: [changes] }`, for what the runtime does without a request.

| Reader | Checks |
|---|---|
| `crates/micold-core/tests/client_api_vectors.rs` | every frame parses as its Rust type and prints back the same JSON; every variant of `Phase`, `Ending`, `BlockCause`, `WaitCause`, every request and every refusal in this file occurs at least once, by an exhaustive `match` |
| `crates/micold-daemon/tests/orchestrator/ws_board_contract.rs` | a real orchestrator, store and `/api/ws`, seeded with the rows, answers every `send` as written; `push` steps are skipped |
| `packages/protocol/tests/mockBoardContract.test.ts` | the fake backend, seeded with the same rows, answers every `send` as written; the real client decodes every frame to what the fake gives the app |

The three run in the existing CI jobs `test` and web client, on every pull request that touches either side.
