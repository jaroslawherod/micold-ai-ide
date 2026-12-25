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
| `step` | text, null | while `starting`: `pod`, `clone`, `workspace`, `session`; null between two attempts, while the last one's instance is removed |
| `instance` | text, null | the provisioned daemon's row id of the current attempt, stored before that instance is made; between attempts it stays until that instance is seen gone, then null |
| `attempts` | int | failed attempts of this start, 0 to 3 |
| `cause`, `cause_detail` | text, null | last cause key (`worker.pod.*`) and its plain words; never a secret, never a daemon's name |
| `online_at` | int, null | when the current attempt's daemon came online: the 10-minute clone bound runs from it |
| `briefed` | bool | the first prompt was sent; a tick that finds `running` without it sends it |
| `running_since`, `unlinked_since` | int, null | as for a coordinator |
| `over` | text, null | why the unit is over: `closed`, `deleted`, `removed`. Null while it is not |
| `over_at` | int, null | the 10-minute bound of the last turn runs from it (FR-017) |
| `confirmed_by` | text, null | the user who confirmed the loss: a release with it is finished without a check (FR-021) |
| `unsaved` | json, null | the last `UnsavedWork` read, for the row and the audit entry |
| `checked_at` | int, null | when it was read |
| `created_at`, `updated_at` | int | |

Rules the store enforces: at most one row per `unit_id`; an insert is refused when the places are taken (see *Places*), in the
same transaction; it is refused too when the project is no longer in the registry, or when the coordinator's runtime row, read
in that transaction, is `removing` or `removed` (the removal's transaction holds the same place lock); every later write names the state it expects
(`put_if`, as `coordinator_runtime` does), so a cancel or a confirmed discard wins over the driver's tick. The unit, the item,
the message and the audit entry that belong to a change of `state` are written in the same transaction as the row (plan *Design
3*).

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
- A task named by a row in `starting` has no unit and is not in TODO. `queue::boot` leaves it alone; it puts back only a task with no
  unit and no such row (R2).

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
| `provisioned_daemons` | `role` and `parent`, both null for a daemon that an owner added: for whom the daemon was made (`coordinator`, or `worker` with its coordinator). They choose how long a start may wait for room (R4) and fill the instance's `role` and `parent` |
| `queue_tasks` | `last_start` (null, `failed`, `no_room`) and `start_cause`; `told_at` (null: its coordinator was not told that it can start it). All three are cleared by a claim and by a refusal `no_capacity`; the quiet time clears none (R7) |
| `capacity_versions` | unchanged, and not read where worker pods are made (R7) |
| `room_backoff` (new) | one row per tenant: `step` (0 to 4: 5, 10, 20, 40, 60 minutes) and `quiet_until`, null when nothing is silenced (R7) |
| `project_registry` | no column. In the transaction of `delete_project` a `worker_pods` row that names the project, in any state, is `StillPlaced`, as a placement is. The insert of a `worker_pods` row reads the project's row in its own transaction: gone means refused `unknown_project` |
| `coordinator_runtime` | no column. New cause keys `coordinator.pod.no_place` and the kept `…unschedulable`, `…quota_exceeded`, now as waits. `waiting_since` is `series_started_at`, or `updated_at` of the loss for a recovery |
| `units` | no column. `stopped` with a `worker_pods.over` is over; without one it is not (FR-033) |
| Board (`micold-core` `board.rs`) | `MoveCause::StartFailed` exists; new `MoveCause::NoRoom` and `MoveCause::StartCancelled`; new `BlockCause::Unreachable` (M2). A lost worker (M2) uses `BlockCause::WorkspaceLost`, which exists. Both new returns to TODO are no bounce |

## Places (`micold-core/src/orchestrator/places.rs`)

```text
taken    = | names of the template's instances in the cluster, deleting ones included
             ∪ names wanted by worker_pods, coordinator_runtime and provisioned rows |
           + worker_pods rows with no instance (between attempts, or not made yet)
waiting  = dedicated coordinators, starting or recovering, with no instance, longest first
hold     = waiting is not empty, or a recovering coordinator's instance is not placed (no status yet, or a room reason)
```

| Asked by | Granted when |
|---|---|
| a coordinator | `taken < limit` and it is the first of `waiting` |
| a worker's start | `taken < limit` and no `hold`. Else `no_capacity`, with the limit and its value, or with the waiting coordinator as the cause (it names no coordinator of another user) |
| a worker's next attempt | it holds its place already; with `hold` it makes none and ends `NoRoom`, without a quiet time |

The template or the cluster cannot be read: a start is refused `no_capacity` with that cause, never admitted on a guess.

## Invariants the tests hold

1. The number of `worker_pods` rows, coordinators' and owners' instances of the template is never above its limit.
2. A claim is deleted only from `releasing`, and `releasing` is entered only by: a failed or cancelled start, an empty `UnsavedWork`
   that was read after the session ended, a `confirmed_by`, or a loss.
3. A row in `running`, `unreachable` or `kept` has exactly one instance.
4. In a state in which `accept` refuses a task for want of room, the look of R7 does not tell that task.
5. No sequence of failed, roomless, refused and cancelled starts without another change names a task whose last start failed, and names
   a task after a start that found no room in the cluster at most once per quiet time.
6. Where worker pods are made, a started item without a unit has exactly one row, in `starting`, except inside `accept`. A boot changes neither.
7. At every commit the state of a row and its message agree: no state that has a message without it, and none twice.
