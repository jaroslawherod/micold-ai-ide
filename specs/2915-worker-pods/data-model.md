# Data model: each worker runs in its own pod (#2915)

One migration, `worker_pods`, in `crates/micold-daemon/migrations/{postgres,sqlite}/`, with the next free number when M1 merges
(PR #2880 takes 0030). M2 adds columns in a second one only if M1 could not foresee them; the ones below are all made in M1.

## `worker_pods`: one row per worker pod

Created when a start is accepted, deleted when everything of the pod is gone. No agent-facing form carries it: `instance`
names a daemon (#2778 FR-013).

| Column | Type | Meaning |
|---|---|---|
| `tenant`, `unit_id` | text, key | the unit's id, chosen when the start is accepted (R2). No foreign key to `units`: the unit row comes later |
| `coordinator` | text | the coordinator that started it |
| `project`, `branch`, `worktree` | text | what `project / worktree` resolves to while there is no unit row |
| `task_id` | text, null | the queue task; null for a direct `create_worktree` |
| `start_id` | text | one per start; the key of its one message (FR-007) |
| `state` | text | see *States* |
| `step` | text, null | while `starting`: `pod`, `clone`, `workspace`, `session` |
| `instance` | text, null | the provisioned daemon's row id of the current attempt; null between attempts |
| `attempts` | int | failed attempts of this start, 0 to 3 |
| `cause`, `cause_detail` | text, null | last cause key (`worker.pod.*`) and its plain words; never a secret, never a daemon's name |
| `online_at` | int, null | when the current attempt's daemon came online: the 10-minute clone bound runs from it |
| `briefed` | bool | the first prompt was sent |
| `running_since`, `unlinked_since` | int, null | as for a coordinator |
| `over` | text, null | why the unit is over: `closed`, `deleted`, `removed`. Null while it is not |
| `over_at` | int, null | the 10-minute bound of the last turn runs from it (FR-017) |
| `confirmed_by` | text, null | the user who confirmed the loss: a release with it is finished without a check (FR-021) |
| `unsaved` | json, null | the last `UnsavedWork` read, for the row and the audit entry |
| `checked_at` | int, null | when it was read |
| `created_at`, `updated_at` | int | |

Rules the store enforces: at most one row per `unit_id`; an insert is refused when the places are taken (see *Places*), in the
same transaction; every later write names the state it expects (`put_if`, as `coordinator_runtime` does), so a cancel or a confirmed
discard wins over the driver's tick.

### States

```text
             accepted
                |
                v        3rd failure, final cause, no room, cancelled
             starting ------------------------------------------------+
                | session runs                                        |
                v                                                     |
   +------> running <----------> unreachable (M2)                     |
   |            |  \                 |    \                           |
   |            |   \ over           |     \ lost, or discarded       |
   |            |    v               | over \                         v
   |            |  checking <--------+       +-------------------> releasing --> (row deleted)
   |            |    |  \                                             ^
   |            |    |   \ unsaved, or could not be read              |
   |            |    |    v                                           |
   |            |    |   kept -- saved and idle, or discarded --------+
   |            |    +------------ nothing unsaved -------------------+
   |            +----------------- lost, or the coordinator removed --+
```

- `starting` to `starting`: a failed attempt. The instance is removed and seen gone, then the next one is made. The row, and
  with it the place, stays.
- `checking` includes ending the session: after its turn, or 10 minutes after `over_at`.
- `releasing` is left only when the instance, its claim and its secrets are gone and the registration is revoked. The place counts
  until then.
- There is no way from `releasing` back, and none from `kept` to `running`: a session started again in a kept pod leaves the row
  `kept` (its unit stays over).

## `UnsavedWork`

`crates/micold-core/src/orchestrator/unsaved.rs`, serialized in the protocol, the client API and the row.

| Field | Meaning |
|---|---|
| `read` | `read` or `unknown` (with why: offline, not supported, timed out, git failed). `unknown` has no lists |
| `repositories[]` | `label` and, for each: |
| `.files`, `.files_total` | up to 50 paths with their state (changed, untracked), and the full count |
| `.commits`, `.commits_total` | up to 50 of short id and subject, and the full count |
| `.stashes`, `.stashes_total` | up to 20 messages, and the full count |

`is_empty()` is true only for `read` with all totals 0. Paths and subjects are data from a repository: bounded to 200 characters,
control characters replaced, shown as text only.

## Changes to records that exist

| Record | Change |
|---|---|
| `queue_tasks` | `last_start` (null, `failed`, `no_room`) and `start_cause`; cleared when a new start is accepted (R7) |
| `capacity_versions` | unchanged; one bump per change |
| `capacity_judged` (new) | `coordinator`, `version`: the last version this coordinator was judged at, sent or not (R7) |
| `room_backoff` (new) | one row per tenant: `step` (0 to 4: 5, 10, 20, 40, 60 minutes), `due_at`, null when none is due |
| `coordinator_runtime` | no column. New cause keys `coordinator.pod.no_place` and the kept `…unschedulable`, `…quota_exceeded`, now as waits. `waiting_since` is `series_started_at`, or `updated_at` of the loss for a recovery |
| `units` | no column. `stopped` with a `worker_pods.over` is over; without one it is not (FR-033) |
| Board (`micold-core` `board.rs`) | `MoveCause::StartFailed` exists; new `MoveCause::NoRoom` and `MoveCause::StartCancelled`; new `BlockCause::Unreachable` and `BlockCause::WorkLost` (M2). Both new returns to TODO are no bounce |

## Places (`micold-core/src/orchestrator/places.rs`)

```text
taken    = | names of the template's instances in the cluster, deleting ones included
             ∪ names wanted by worker_pods, coordinator_runtime and provisioned rows |
           + worker_pods rows with no instance (between attempts, or not made yet)
waiting  = dedicated coordinators, starting or recovering, with no instance, longest first
hold     = waiting is not empty, or a recovering coordinator's instance has a room reason
```

| Asked by | Granted when |
|---|---|
| a coordinator | `taken < limit` and it is the first of `waiting` |
| a worker's start | `taken < limit` and no `hold`. Else `no_capacity`, with the limit and its value, or with the waiting coordinator as the cause (it names no coordinator of another user) |
| a worker's next attempt | it holds its place already; with `hold` it makes none and ends `NoRoom` |

The template or the cluster cannot be read: a start is refused `no_capacity` with that cause, never admitted on a guess.

## Invariants the tests hold

1. The number of `worker_pods` rows, coordinators' and owners' instances of the template is never above its limit.
2. A claim is deleted only from `releasing`, and `releasing` is entered only by: a failed or cancelled start, an empty `UnsavedWork`
   that was read after the session ended, a `confirmed_by`, or a loss.
3. A row in `running`, `unreachable` or `kept` has exactly one instance.
4. A coordinator's `capacity_judged` never goes back.
