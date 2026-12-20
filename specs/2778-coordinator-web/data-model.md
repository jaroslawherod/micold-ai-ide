# Data model: Coordinator in the web client

Feature 2778. New and changed records. Built ones are marked (built) and not repeated.

## Stored (orchestrator, SQLite and PostgreSQL, migration `0021_coordinator_messages.sql`)

### `units` (built, 0017): one nullable column added

| column | type | note |
|---|---|---|
| `session_id` | TEXT NULL | the unit's current session; set when `record_unit` accepts a session and again on restart in the same worktree (R7). Never sent to the client with a daemon. |

### `messages`

| column | type | note |
|---|---|---|
| `tenant_id`, `id` | TEXT, PK | `id` runtime-set (UUID) |
| `kind` | TEXT | `question`, `answer`, `done` (FR-030) |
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
| `pr` | BIGINT NULL | done |

Unique `(tenant_id, coordinator_id, from_session, request_id, kind)`: a replayed mutation finds its
row (FR-033). Index `(tenant_id, coordinator_id, seq)`.

### `message_state`: mutable facts beside the immutable `messages`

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

## State machines

```
Question:  pending --escalate--> pending(escalated)      (flag only, never a lock)
           pending | pending(escalated) --answer (first)--> answered
           pending | pending(escalated) --asker stops / coordinator removed--> asker_gone
           asker_gone --dismiss--> dismissed
Answer:    stored --pointer typed--> pointed --read_inbox ack--> acked   (replayed while not acked)
Done:      stored --pointer typed--> pointed --read_inbox ack--> acked   (the latest done governs the child)
```

Pointer rule (FR-034/035): when a message is stored for a session and `pointer_pending` is false
for that reader, type one pointer and set it; `read_inbox` with `ack` clears it. Edge triggered; no
timer.

## Derived (not stored)

### Child state (FR-025), `child_state(...)` in `micold-core::orchestrator::child_state`

Inputs: unit state, session state and its permission-prompt attention, latest `done` (outcome,
pr), pending question flags. Precedence, first match wins:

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

- `CoordinatorView { id, name, projects: Vec<ProjectSelection>, runtime: CoordinatorRuntimeView,
  needs_you: u32 }` where `ProjectSelection { identity, available: bool }` (`available` false =
  removed from the registry, spec Data edge case). The `implicit` coordinator is never listed.
- `ChildRow { unit, session, project: String (identity), worktree: String (label), state:
  ChildState, last_activity: u64, pr: Option<u64>, question: Option<String> (request id) }`.
- `ChildState`: `working | waiting_on_user | ready_for_review | done | failed | stopped`.
- `QuestionRow { request_id, coordinator, asker_session, asker_unit, subject, body, options,
  created_at, escalated: bool, status: pending | answered | asker_gone | dismissed, answered_by:
  Option<Answerer>, answer: Option<String> }`; `Answerer { kind: coordinator | user, name:
  Option<String> }`.
- Snapshot gains `coordinators: Vec<CoordinatorView>`, `children: Vec<ChildRow>`, `questions:
  Vec<QuestionRow>`; `ChangeKind` gains `coordinator`, `child`, `question` (upsert, and delete for
  a removed coordinator).

Refusal codes added to the client API: `already_answered` (names `answered_by` and `answer` in the
refusal's detail), `request_mismatch`, `too_large`, `not_found`, `forbidden` (built),
`question_closed`.

## Cause strings (FR-007)

`CoordinatorRuntimeView.cause` is today a `coordinator.pod.*` key. A pure mapping in the client,
`causeKey(cause) -> coordinator.cause.*`, with a test that every `coordinator.pod.*` key the
orchestrator can emit maps to a daemon-free string:

| runtime cause | daemon-free key | English text |
|---|---|---|
| `coordinator.pod.not_enrolled`, `.unschedulable`, `.quota_exceeded`, `.failed`, `.no_template` | `coordinator.cause.start_failed` | could not start |
| `coordinator.pod.lost` | `coordinator.cause.lost` | lost, recovering |
| `coordinator.pod.session_ended` | `coordinator.cause.session_ended` | its session ended |
| `coordinator.pod.retention_keep` | `coordinator.cause.unavailable` | cannot start right now |
| any other / none | `coordinator.cause.unknown` | stopped for an unknown reason |

`cause_detail` is never rendered (it can name a daemon); it stays in the orchestrator log.
