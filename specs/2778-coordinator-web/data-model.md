# Data model: Coordinator in the web client

Feature 2778. New and changed records. Built ones are marked (built) and not repeated.

## Stored (orchestrator, SQLite and PostgreSQL, five migrations)

`0021_project_repositories.sql` (M1) holds `project_repositories` and `project_placements.repository`;
`0022_units_workspace_reservations.sql` (M2) holds `units.session_id`, `units.workspace`,
`placement_reservations` and `project_settings_warnings`; `0023_coordinator_messages.sql` (M3) holds
`messages` and `message_state`; `0024_queue_tasks.sql` (M5) holds `queue_tasks` and
`capacity_versions`; `0025_pr_monitors.sql` (M6) holds `pr_monitors` and `pr_monitor_units`. Each
exists in `migrations/{sqlite,postgres}`; each depends only on the ones before it (0024 and 0025 do not
depend on each other).

### `project_repositories` (0021, M1; FR-080, FR-081, FR-097)

| column | type | note |
|---|---|---|
| `tenant_id`, `project`, `id` | TEXT, PK `(tenant_id, project, id)` | `project` FK `project_registry.identity`; `id` runtime-set |
| `label` | TEXT | `repository_label`, unique per project, never renumbered |
| `url` | TEXT NULL | NULL only for a migrated project that had no URL (deviation, R16: reachable only through an existing placement, resolves no token); `AddProjectRepository` requires one (`invalid_repository_url`) |
| `default_branch` | TEXT NULL | unset: the repository's own default |
| `added_seq` | BIGINT | order of adding; the first added is the default harness |
| `harness` | BOOLEAN | exactly one true per project (checked in the transaction of every change) |

Unique `(tenant_id, project, url)` (`duplicate_repository`); `repository_in_use` is a lookup across
projects on add only, so two migrated projects may share a URL. `project_placements` gains `repository`
TEXT (the repository id; migration fills the project's one repository). **Migration:** for each
`project_registry` row, insert one repository from `repository_url` and `default_branch` (label from the
URL, else from the identity), `harness = true`, `WHERE NOT EXISTS` a repository of that project; set
`project_placements.repository` where NULL. Second run: no row changes. Rules: remove the last
repository is `last_repository`; remove the harness is `harness_repository` (FR-097);
`SetProjectHarness` clears and sets in one transaction.

### `units` (built, 0017): `workspace` (0022, M2; FR-016, FR-097)

`workspace` TEXT NULL, JSON `{repositories: [{id, label, url}], harness: <id>, sources: {settings, mcp,
claude_md, skills: <id>}, anchored_denies: [<rule>]}`, written once when the start is handled; a
one-repository unit stores its one repository as harness and empty `anchored_denies`. Never sent to a
client (it holds no daemon, but paths are internal).

### `project_settings_warnings` (0022, M2; FR-095)

| column | type | note |
|---|---|---|
| `tenant_id`, `project`, `key` | PK | `key` = kind plus its arguments (`skill_clash:<skill>:<harness>:<other>`, `unparsed:<repo>:<file>`, `ignored:<repo>:<item>`): one row per distinct warning |
| `kind` | TEXT | `skill_clash`, `unparsed_file`, `ignored_item` |
| `args` | TEXT | JSON: repository labels, skill or file name; never a daemon or outside path |
| `last_seen` | BIGINT | time of the latest workspace that produced it (upsert) |

Listed newest first by `ListProjectWarnings`.

### `units` (built, 0017): `session_id` (0022, M2)

| column | type | note |
|---|---|---|
| `session_id` | TEXT NULL | the unit's current session; set when `record_unit` accepts a session and again on restart in the same worktree (R7). Never sent to the client with a daemon. |

### `placement_reservations` (0022, M2)

A claim on a daemon's start-gate headroom while a start is in flight (FR-012).

| column | type | note |
|---|---|---|
| `tenant_id`, `id` | TEXT, PK | `id` runtime-set (UUID) |
| `daemon_id` | TEXT | the candidate holding the claim; never sent to a client |
| `unit_key` | TEXT | the coordinator and `project / worktree` the start is for; one open reservation per key |
| `created_at` | BIGINT | unix seconds |
| `expires_at` | BIGINT | `created_at + 120`; a reservation past it counts for nothing |

Lifecycle: inserted before the worktree is created; deleted when the start is confirmed, when it
fails (before the retry on the next candidate), or when it expires. The start flow also holds the
claim in memory for the fast path; the row is the source of truth. On orchestrator start, every row
is deleted (a restart releases all reservations; the interrupted start is retried by its caller or
refused as `no_capacity`, never left holding headroom). Headroom for a daemon is its start-gate
capacity minus its unexpired rows.

### `messages` (0023, M3)

| column | type | note |
|---|---|---|
| `tenant_id`, `id` | TEXT, PK | `id` runtime-set (UUID) |
| `kind` | TEXT | `question`, `answer`, `done` (FR-030), `event` (FR-073; M3 stores and delivers it, M5 and M6 produce the types) |
| `seq` | BIGINT | per tenant, runtime-set, strictly increasing |
| `created_at` | BIGINT | unix seconds |
| `coordinator_id` | TEXT | FK `coordinators`; the coordinator the message belongs to |
| `from_session` | TEXT | runtime-set from the caller; a user answer stores `user:<user id>` |
| `to_session` | TEXT NULL | agent-set; `NULL` = the coordinator's own session |
| `unit_id` | TEXT NULL | FK-less; the asking unit |
| `request_id` | TEXT | agent-set for a question (the id a worker waits on); an answer carries its question's id |
| `reply_to` | TEXT NULL | message id |
| `subject` | TEXT | at most 200 bytes |
| `body` | TEXT | at most 16 KiB, else `too_large`; longer text is a file path in the state area |
| `options` | TEXT NULL | JSON array of strings (question) |
| `outcome` | TEXT NULL | `succeeded` / `failed` (done) |
| `prs` | TEXT NULL | done: JSON list `{project, repository, number}` (FR-030); event: the one PR |
| `event_type` | TEXT NULL | event: `ci_failed`, `review_changes`, `pr_merged`, `pr_closed`, `pr_unreadable` (M6), `task_blocked`, `capacity_free` (M5); a text, so a later type needs no migration |

Unique `(tenant_id, coordinator_id, from_session, request_id, kind)`: a replayed mutation finds its
row (FR-033). Index `(tenant_id, coordinator_id, seq)`.

An `event` row has `from_session` = `runtime`, `to_session` the recipient (a worker's session, or
NULL for the coordinator), `subject` the event type and PR (`ci_failed #12`), `body` the failing
check names or the reason, and `request_id` keys the transition, not its content: `<event_type>:<project>/<repository>#<number>:v<version>:<recipient>`,
where `version` is the monitor's `version` after the transition (a `task_blocked` event:
`task_blocked:<task id>:v<version>:coordinator`, `version` the task's; a `capacity_free` event:
`capacity_free:<coordinator>:v<capacity version>`, the tenant's `capacity_versions` counter, and none is
stored while an earlier `capacity_free` of that coordinator has no `acked_at`). Two transitions of the same
type on one head (reason `no_token`, then `rate_limited`, then `no_token`; `changes_requested`,
`approved`, `changes_requested`; a task blocked, cleared and blocked again by another dependency) differ in
`version`, so each is stored; a replay of one transition recomputes from the same stored record, finds the
same `version` and so the same key, and is a no-op, which is the "sent once" rule (FR-073, FR-077). Events are never questions: they have no `message_state.answered_by`; they use `acked_at`
and `pointer_pending` like an `answer`, and a worker's `read_inbox` lists its copies under `events`.
`asker gone` (FR-074) is `asker_gone_at` set on the worker's copy when its session has ended.

### `message_state` (0023, M3): mutable facts beside the immutable `messages`

| column | type | note |
|---|---|---|
| `tenant_id`, `message_id` | PK | |
| `escalated_at` | BIGINT NULL | question escalated to the user (FR-032) |
| `answered_by` | TEXT NULL | `coordinator` or `user:<id>`; set once, first answer wins (FR-033) |
| `answer_id` | TEXT NULL | the `answer` message |
| `dismissed_at` | BIGINT NULL | `asker gone` question dismissed (FR-036) |
| `asker_gone_at` | BIGINT NULL | |
| `acked_at` | BIGINT NULL | reader acknowledged (an answer or done read by its reader) |
| `pointer_pending` | BOOLEAN | a pointer was typed and not acknowledged (FR-034, FR-035) |

First-answer-wins is a conditional `UPDATE message_state SET answered_by = $1 ... WHERE message_id =
$2 AND answered_by IS NULL`; zero rows is `already_answered` (the winner is then read and named).

### `queue_tasks` (0024, M5)

| column | type | note |
|---|---|---|
| `tenant_id`, `id` | TEXT, PK | `id` runtime-set (UUID) |
| `coordinator_id` | TEXT | FK `coordinators`; the queue the task is in |
| `project` | TEXT | registry identity, exactly one (FR-060); judged against the selection at enqueue and at `start_task` (FR-062); the repository set is read at `start_task` (FR-084) |
| `title` | TEXT | at most 200 bytes |
| `brief` | TEXT | the worker's first prompt, at most 16 KiB (`too_large`), not blank (`empty_brief`); never in a feed row |
| `position` | BIGINT | dense per coordinator among unfinished tasks; a reorder rewrites them in one transaction |
| `after_task` | TEXT NULL | one task id of the same queue (FR-061) |
| `state` | TEXT | `queued`, `running`, `done`, `failed`, `cancelled`, `blocked` (FR-060) |
| `cause` | TEXT NULL | when `blocked`: `dependency`, `project_unselected`, `project_removed` |
| `version` | BIGINT | starts at 1, +1 at every state or `cause` change, in the same transaction; keys a `task_blocked` event |
| `unit_id` | TEXT NULL | set when the start created the unit; the unit's key `coordinator + project / task-<short id>` is what a boot step finds |
| `created_at`, `updated_at`, `started_at` | BIGINT | unix seconds |

`capacity_versions (tenant_id PK, version BIGINT)`: +1 in the transaction of every capacity transition
(unit end, start-gate or daemon change, reservation released, coordinator turned `running`); keys
`capacity_free` (FR-062).

Index `(tenant_id, coordinator_id, state, position)`. The 200-task cap (FR-060) is checked on
enqueue inside the same transaction (count of `queued`, `running`, `blocked`; `queue_full`).
**Claim:** `UPDATE queue_tasks SET state='running', started_at=$now WHERE tenant_id=$1 AND id=$2 AND
state='queued'`; one row affected wins (at most once, FR-062). A failed start before the unit exists
sets `running` back to `queued` where `unit_id IS NULL`. **Boot:** each `running` task with no
`unit_id` is linked to the unit of its key or reset to `queued`; this runs before the first sweep.

```
Task:  queued --start_task (claim)--> running --unit ends--> done | failed          (task_final_state, FR-063)
       queued --cancel--> cancelled
       queued --after-task failed or cancelled--> blocked(dependency)
       queued --project leaves selection or registry--> blocked(project_unselected | project_removed)
       blocked --set_task_after clears or changes the edge | project selected again--> queued
       blocked --cancel--> cancelled
       any unfinished --coordinator removed--> cancelled (queued, blocked); running: unit ends done (FR-068)
```

`running` is never cancelled from the queue (`task_running`), and `set_task_after` on a `running`
or finished task is refused `task_running` or `task_finished`. A cancelled dependency blocks its
dependents; clearing the edge makes them `queued`.

Pure functions in `crates/micold-core/src/orchestrator/queue.rs` (table-tested):
`start_check(task, tasks, selection) -> Result<(), StartRefusal>` (`unknown_task`, `task_running`,
`task_finished`, `task_blocked`, `task_waiting {after}`, `project_not_assigned {project}`; the last also
moves the task to `blocked(project_unselected)`); `capacity_free_for(coordinators, tasks) ->
Vec<(CoordinatorId, Vec<TaskSummary>)>` (only `running` coordinators, FR-068; only `queued` tasks not
waiting on another; queue order; empty lists dropped); no function picks a task to start (D13); `edge_check(tasks, task, after) -> Result<(), UnknownTask | DependencyCycle>`;
`task_final_state(unit_end, latest_done_outcome) -> done | failed` (FR-063: `close_unit` with a
latest `succeeded` is `done`; `failed` or no `done` is `failed`; unit `failed`/`stopped` without
`close_unit` is `failed`; coordinator removal follows the same latest-done rule); `blocked_by(tasks)`
(which dependents a finished task blocks, with their cause).

### `pr_monitors` (0025, M6)

| column | type | note |
|---|---|---|
| `tenant_id`, `id` | TEXT, PK | `id` runtime-set (UUID) |
| `coordinator_id` | TEXT | the registrant, and the one that gets the coordinator's copies |
| `project` | TEXT | registry identity |
| `repository` | TEXT | repository id of the project (FR-070); a migrated or one-repository project's one repository |
| `number` | BIGINT | the PR number |
| `state` | TEXT | `open`, `merged`, `closed` (FR-071) |
| `ci` | TEXT | `none`, `pending`, `passing`, `failing`, `unknown` |
| `ci_reason` | TEXT NULL | when `unknown`: `no_token`, `no_access`, `token_refused`, `rate_limited`, `unavailable` |
| `failing_checks` | TEXT NULL | JSON array of names, when `failing` |
| `review` | TEXT | `none`, `approved`, `changes_requested` |
| `head_sha` | TEXT NULL | the commit the record describes |
| `url` | TEXT NULL | the pull request page on GitHub as GitHub reports it |
| `version` | BIGINT | starts at 1, +1 in the transaction of every stored transition (an event is stored with the record that carries it); keys the `event` messages |
| `ended_at` | BIGINT NULL | set by FR-075; the record stays until the coordinator is removed |
| `read_at`, `created_at` | BIGINT | |

Unique `(tenant_id, project, repository, number)` where `ended_at IS NULL`: one monitor per PR (FR-070); a
second registration finds it (same coordinator: no change; another coordinator: `pr_watched_elsewhere`, from `watch_pr` and
from `report_pr`; a `report_done` carrying a PR of another coordinator's monitor is still stored and
links nothing, its result says `pr_link: not_linked`; R15). FR-070 names the code.
A closed and reopened PR is a new registration (its monitor ended on close).

`pr_monitor_units` `(tenant_id, monitor_id, unit_id)`, PK of all three: the units linked to the PR
(FR-073). A `report_pr` or a `done` carrying a PR adds a row; `watch_pr` adds none. The monitor ends
when it is `merged` or `closed`, when every linked unit is `done` and at least one is linked, or when
its coordinator is removed (FR-075).

The sent-event marks (FR-077) are the `event` messages' unique keys (above), not a column here. The
poller keeps no state outside this table: on boot every open monitor is read once and
`pr_transitions(previous, read)` yields only changes since the stored record.

`pr_transitions(previous: PrRecord, read: PrRead) -> Vec<PrEvent>` and `ready_to_close(unit_state,
pr_state) -> bool` are pure functions in `crates/micold-core/src/orchestrator/pr_monitor.rs`; the
check status and review decision reductions are the built `CheckStatus` and `ReviewState`
(`crates/micold-core/src/pull_request.rs`, feature 040), extended with failing check names.

## State machines

```
Question:  pending --escalate--> pending(escalated)      (flag only, never a lock)
           pending | pending(escalated) --answer (first)--> answered
           pending | pending(escalated) --asker stops / coordinator removed--> asker_gone
           asker_gone --dismiss--> dismissed
Answer:    stored --pointer typed--> pointed --read_inbox ack--> acked   (replayed while not acked)
Done:      stored --pointer typed--> pointed --read_inbox ack--> acked   (the latest done governs the child)
```

### An answer after `done` (FR-037)

A `done` is delivered once: its pointer goes to the coordinator's session (`to_session` NULL) and
`read_inbox` with `ack` ends it. When an answer is stored for a question whose asking unit already
has a `done` message (latest `done.seq` greater than the question's `seq`), the answer is still
stored, `answered_by` is set as usual (the question closes, FR-033), but it is **not** pointed at
the asker: no pointer is typed for the asker (`pointer_pending` stays false for it). The coordinator's pointer line counts it as
"answered after done" and `read_inbox` lists it under `notices` with the question, the answer and
who answered; `ack` clears it (the same `acked_at`). The finished worker's `read_inbox` never
returns it (the reader of an answer is `to_session`, and the rule rewrites it to the coordinator
session only for this case). A table test covers: answer before done (worker reads it), answer
after done (coordinator reads it, worker does not), answer after done and after a coordinator
restart (still one notice), and a second answer (`already_answered`).

Pointer rule (FR-034/035): when a message is stored for a session and `pointer_pending` is false
for that reader, type one pointer and set it; `read_inbox` with `ack` clears it. Edge triggered; no
timer.

## Derived (not stored)

### Child state (FR-025), `child_state(...)` in `micold-core::orchestrator::child_state`

Inputs: unit state, session state and its permission-prompt attention, latest `done` (outcome,
pr), pending question flags. The ready-to-close flag (FR-076, M6) is computed beside it by
`ready_to_close(unit_state, pr_state)` and is independent of the state below. Precedence, first
match wins:

1. a question escalated and unanswered, or session at a permission prompt: `waiting_on_user`
2. unit `failed`, or latest done `failed`: `failed`
3. unit `stopped`: `stopped`
4. latest done `succeeded` with a pull request and unit not `done`: `ready_for_review`
5. unit `done`: `done`
6. otherwise `working`

A session that ended after sending `done` does not turn the unit `stopped` or `failed` (FR-026): the
unit-state transition rule consults the latest done before it records a stop.

### Coordinator needs-you count

Count of pending questions with `escalated_at` set, plus pending questions of a coordinator whose
runtime is not `running` (FR-032).

## Wire types (generated into `packages/protocol/src/generated/client-api.ts` from Rust)

All in `crates/micold-core/src/client_api/messages.rs`; none has a daemon field (FR-013, FR-023).

- `ProjectRow` (built) gains `repositories: Vec<RepositoryRow { id, label, url, default_branch, harness }>`
  (M1); `ProjectWarning { kind, args, last_seen }` answers `ListProjectWarnings` (M1, filled from M2).
- `CoordinatorView { id, name, projects: Vec<ProjectSelection>, runtime: CoordinatorRuntime,
  needs_you: u32 }` where `ProjectSelection { identity, available: bool, repositories: u32 }` (`available` false =
  removed from the registry, spec Data edge case). The `implicit` coordinator is never listed.
- `CoordinatorRuntime { state, cause: Option<CoordinatorCause>, attempts: u32, session:
  Option<String> }`: a daemon-free projection of the built `CoordinatorRuntimeView`, built on the
  server (a pure `project_runtime` function with a table test). **Dropped fields:** `cause_detail`
  (free text such as `the session did not start: {error}` can name a daemon), `placement` and
  `backup` (they say a pod is dedicated or which one backs it up). `state` is the built state enum.
  `CoordinatorCause` is an enum, `start_failed | lost | session_ended | unavailable | waiting |
  owned | unknown`, mapped on the server from the `coordinator.pod.*` key (see *Cause strings*); the
  raw key never reaches the client. The built `GetCoordinatorRuntime` answer is not changed and is
  not used by the new views. The SC-004 scan serializes every `CoordinatorView` and fails on a
  daemon, pod or node identifier, on `cause_detail`, `placement`, `backup`, and on any
  `coordinator.pod.` string.
- `ChildRow { unit, session, project: String (identity), workspace: Vec<String> (repository labels), state:
  ChildState, last_activity: u64, prs: Vec<PrRef { repository: String (label), number: u64 }>, ready_to_close: bool (M6; false before),
  question: Option<String> (request id), task: Option<String> (M5; the task that started it) }`.
- `TaskRow { id, coordinator, project: String (identity), title, state: TaskState, cause:
  Option<BlockedCause>, after: Option<String>, position: u32, unit: Option<String>, created_at }`
  (M5; no brief, no daemon). `TaskState`: `queued | running | done | failed | cancelled | blocked`;
  `BlockedCause`: `dependency | project_unselected | project_removed`.
- `PrRow { coordinator, project: String (identity), repository: String (label), number: u64, state: PrState, ci: CiState,
  ci_reason: Option<CiReason>, failing_checks: Vec<String>, review: ReviewDecision, head: Option<String>
  (short sha), url: Option<String>, units: Vec<String> }` (M6). `PrState`: `open | merged | closed`;
  `CiState`: `none | pending | passing | failing | unknown`; `CiReason`: the five reason classes.
  `url` is the GitHub page (FR-079); no token, no daemon.
- `ChildState`: `working | waiting_on_user | ready_for_review | done | failed | stopped`.
- `QuestionRow { request_id, coordinator, asker_session, asker_unit, subject, body, options,
  created_at, escalated: bool, status: pending | answered | asker_gone | dismissed, answered_by:
  Option<Answerer>, answer: Option<String> }`; `Answerer { kind: coordinator | user, name:
  Option<String> }`.
- Snapshot gains `coordinators: Vec<CoordinatorView>`, `children: Vec<ChildRow>`, `questions:
  Vec<QuestionRow>` (M3, M4), `tasks: Vec<TaskRow>` (M5) and `prs: Vec<PrRow>` (M6); each
  collection arrives with its milestone and an older client ignores the unknown one.

### Feed shape (the built `ChangeKind` is not widened)

`ChangeKind` stays `SessionState | DaemonStatus | Upsert { entity, after_key } | Remove { entity }`.
The feature adds rows to the two row enums in `messages.rs`:

- `Entity` gains `Coordinator(CoordinatorView)` (M1), `Question(QuestionRow)` (M3), `Child(ChildRow)` (M4),
  `Task(TaskRow)` (M5) and `Pr(PrRow)` (M6);
- `EntityRef` gains tuple variants holding a `String`, as the built ones do (`Daemon(String)`):
  `Coordinator(String)` (the id), `Child(String)` (the unit), `Question(String)` (the request id),
  `Task(String)` (the task id), `Pr(String)` (`<project>/<repository>#<number>`).
  `order.ts` `LIST` and the `value.id` key need a per-entity key (id, unit, request_id, id,
  project/repository#number).

A coordinator create, selection change, runtime change or `needs_you` change is an `Upsert` of
`Entity::Coordinator`; its removal is `Remove { Coordinator }`, and it also removes that
coordinator's `Child`, `Question`, `Task` and `Pr` rows (one `Remove` each, in the same `seq` run). A child or
question that changes is an `Upsert` of its entity; a child is removed only when its unit is
deleted. `Upsert` of an unknown row appends it (`after_key` absent); a known row is replaced in
place.

**Ordering.** The reducer's rule that a change never moves an existing row stands
(`packages/protocol/src/order.ts`, `applyChanges`): the feed gives each list its first position
(`after_key` = the previous row's id for a new row, last when absent) and never reorders. The
orders the spec asks for are applied by the client when it selects: children by last activity
(FR-021) and the inbox, "needs you" first (FR-032), are sorted in `child.ts` and
`needsYouQuestions`, not by feed position; the queue by `position` (`queue.ts`; a reorder is an
`Upsert` of each changed task); coordinators in the sidebar by name. `order.ts` and
`applyChanges` get a case each for the five entities (keyed by `id`, `request_id`, `unit`, `id`, `project/repository#number`), with
the same reducer tests as the built entities, plus a test that a changed `last_activity` does not
move a row in the store and does move it in the sorted selector.

Refusal codes added to the client API: `already_answered` (names `answered_by` and `answer` in the
refusal's detail), `request_mismatch`, `too_large`, `not_found`, `forbidden` (built),
`question_closed`; queue (M5): `queue_full`, `empty_brief`, `unknown_task`, `dependency_cycle`,
`task_running`, `task_finished`, `task_blocked`, `task_waiting`, `no_capacity`, `project_not_assigned`
(built in M2); PR (M6): `pr_watched_elsewhere`, `not_in_unit`, `unknown_repository`, `unknown_pr`,
`invalid_pr`; repositories (M1): `invalid_repository_url`, `duplicate_repository`, `repository_in_use`,
`unknown_repository`, `last_repository`, `harness_repository`, `unknown_project`. There is no
`mcp_server_conflict`, `invalid_repository_settings` or `empty_projects` (withdrawn, R17, D12).

## Cause strings (FR-007)

The built runtime's `cause` is a `coordinator.pod.*` key. The server maps it to the
`CoordinatorCause` enum (above) with a pure `cause_of(key)`; the client maps the enum to a string
key with `coordinatorCauseKey(cause) -> coordinator.cause.*` (not `causeKey`: that name is taken by
`apps/client/src/features/settings/ProvisionedDaemons.tsx`, which maps provisioning causes). A test
enumerates the core `PodCause` keys (`crates/micold-core/src/orchestrator/coordinator_pod.rs`), not
the fallback, and fails when a key has no explicit row:

| runtime cause | daemon-free key | English text |
|---|---|---|
| `coordinator.pod.not_enrolled`, `.unschedulable`, `.quota_exceeded`, `.failed`, `.no_template` | `coordinator.cause.start_failed` | could not start |
| `coordinator.pod.lost` | `coordinator.cause.lost` | lost, recovering |
| `coordinator.pod.listener_not_running` (a start that is waiting) | `coordinator.cause.waiting` | waiting to start |
| `coordinator.pod.owned` | `coordinator.cause.owned` | running under another owner |
| `coordinator.pod.session_ended` | `coordinator.cause.session_ended` | its session ended |
| `coordinator.pod.retention_keep` | `coordinator.cause.unavailable` | cannot start right now |
| any other / none (only a key the enumerating test does not know) | `coordinator.cause.unknown` | stopped for an unknown reason |

`cause_detail` is never in a new answer or rendered (it can name a daemon); it stays in the orchestrator log.
