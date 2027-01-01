# Data model: Other projects can use the flow

New unless marked. SQL is one migration, `0047_task_flows.sql`, for `sqlite` and `postgres`.

## In the framework (Python)

| Entity | Fields | Rules |
|---|---|---|
| FlowFile | `framework` (major), `preset`, `actions: {Action: ActionEntry}` | [contracts/flow-files.md](contracts/flow-files.md) |
| ActionEntry | `before[]`, `after[]`, `replace?`, `skip?` | `replace` and `skip` exclude each other; `skip` is a text that is not empty |
| StepRef | `step` or `run`, `paths[]?`, `labels[]?`, `flow?` | exactly one of `step`, `run` |
| Step | `name`, `kind`, content, `env[]`, `harness?`, files | the kind decides which harness keys may stand |
| Layer | `framework`, `preset`, `project` | order within before and after |
| Mistake | `file`, `line?`, `where?` (action or step), `reason` | text form `file:line: reason` |

## Bundle: the combined flow of a task

Made by `micold-flow combine`, stored and passed on whole. Fields: [contracts/bundle.md](contracts/bundle.md).
Rust type `micold_core::coordination::task_flow::TaskFlow`. It does not change after it is stored.

## Task context: the facts of a task at its start

Rust type `micold_core::coordination::task_flow::TaskContext`; the runner reads the same JSON.

| Field | From | Rules |
|---|---|---|
| `format` | | 1 |
| `task`, `start` | the board | `start` is `start_no` below |
| `issue` | the queue's issue, with the repository's GitHub name | null without one |
| `labels` | GitHub, one read before the judge, the one that also decides the fast path | failed read: the start is refused |
| `fast_path` | the board | |
| `repositories[]` | the project's repositories: `label`, `base`, `harness` | `base`: the setting of that repository in the project, else GitHub's answer; none: refused |

It is fixed with the bundle, stored in the same row, sent in the same message, and does not change.

## `task_flows` (orchestrator)

| Column | Meaning |
|---|---|
| `tenant_id`, `task_id` | primary key; one row for a task |
| `start_no` | counts the starts of the task; a worker of an earlier start never gets this row |
| `harness` | label of the harness repository at the start |
| `commit_sha` | the commit all files were read from |
| `framework`, `release`, `digest` | major and release of the program (research.md R3), and SHA-256 of `bundle` followed by `context` |
| `bundle` | the JSON document, at most 1 MiB |
| `context` | the task's facts, JSON ([contracts/bundle.md](contracts/bundle.md), *Task context*) |
| `created_at` | Unix seconds |

Written in the transaction of `start_task::claim`, on both ways through `admit`: a task is never claimed without
its row (research.md R5). Replaced by the next start of the task, removed with the task.

## `queue_tasks.flow_refusal` (JSON, null without one)

Beside today's `start_refusal`, which stays for missing access. Rust type `FlowRefusal`, in
`micold-core/src/platform/client_api/`, so that no platform code imports a domain for it:

| Variant | Fields | Set by | Cleared by |
|---|---|---|---|
| `mistakes` | `commit`, `mistakes[]` (never empty; at most 100 and 32 KiB, a text of one at most 1 KiB), `more` (how many beside them, absent for none) | a refused start | the next start that succeeds |
| `unreadable` | `reason` (`not_on_github`, `no_answer`, `refused`, `not_found`, `labels_unread`, `check_failed`), `detail` | a refused start | same |
| `not_ready` | `missing[]` (texts) | `report_not_ready` | same |

A later refused start replaces the value. The client type is generated (`client-api.ts`).

## `task_hand_offs` (orchestrator)

| Column | Meaning |
|---|---|
| `tenant_id`, `task_id` | primary key |
| `state` | `due`, `running`, `ended`, `given_up` |
| `tries` | 0 to 2; a prompt that was typed and a start that failed both count |
| `due_since` | since when this try waits for its session; moved on while there is no room; once it is over, when it ended |
| `prompted_at` | when the prompt of this try was delivered; the time limit counts from it |
| `outcome`, `note` | what the worker reported, or why it was given up |
| `told` | whether its end is settled: the issue was read and is closed, or the coordinator was told |

Transitions, `hand_off::step(hand_off, observation, now) -> hand_off`. The effects are not returned: each follows from the stored
state, so a restart between the two loses none. An open hand-off keeps its unit; one that is over is told while `told` is 0:

| From | Observation | To | Effects |
|---|---|---|---|
| none | the item moved to Done by merge or by `DoneWithoutPr`, and has a stored flow | `due`, `due_since` = now | |
| `due` | the session waits for room | `due`, `due_since` = now | |
| `due` | the start failed: the resume or the new session was refused, or was not live 60 s after it was asked for (`RESUME_SECS`) | `tries + 1`; `due` with `due_since` = now when `tries < 2`, else `given_up` | on `due`: the next start makes a new session in the same workspace; on `given_up`: tell the coordinator, close the unit |
| `due` | 30 minutes passed since `due_since`: never idle, or its daemon does not answer | the same | the next start resumes the same session; one that is live is kept and waited for; on `given_up` as above |
| `due` | the session is live, idle and has room | `running`, `tries + 1` | type the hand-off prompt |
| `running` | `report_hand_off` without `changes_needed` | `ended` | the task is Done; read the issue; tell when open; close the unit |
| `running` | `report_hand_off` with `changes_needed` | removed | the task returns to IMPLEMENT (#3159) |
| `running` | the time limit passed, the session failed, or its turn ended without a report | `due` with `due_since` = now when `tries < 2`, else `given_up` | on `due`: the same conversation goes on, resumed when its session ended, and a new session takes its place only when its daemon does not know it any more; on `given_up`: tell the coordinator, close the unit |
| `due` | its pod was given back (#2968): asked for once in each try, then on its way | the same; `due_since` = now while every place is taken | its driver brings the pod back, with three attempts; the session follows from there |
| `due` | the pod gave up its three attempts in this try | `tries + 1`; `due` with `due_since` = now when `tries < 2`, else `given_up` | on `due`: the next try asks for the pod again, in the same conversation; on `given_up` as above |
| `due` | the workspace is lost | `given_up` | tell, close |
| `ended`, `given_up` | anything | same | |

In the rows, `tries < 2` is read after the count. So every state but the last two has an exit by time: a hand-off
ends within 2 hours, not counting the wait for room. That wait has no limit, as for any worker today.

- A session that stands at a permission prompt or a question for the user is in its turn: no end of it, and nothing is typed.
- A turn that ends while the worker waits for an answer, or has a message to read that came after the prompt, has not ended the
  hand-off. What was unread before the prompt is named in it and does not count. The two times are whole seconds, so a message
  of the same second as the prompt counts as before it, also when the prompt does not name it: it does not keep the hand-off
  open, and is told with the other unread ones when the hand-off ends.
- A look that fails for one hand-off, or finds another worker in its worktree, leaves the others alone, and its time runs on.
- A hand-off that is over while its unit is parked and its session starts or runs sets `units.stop_due` and, as the moment of
  that start, `resume_started_at`: the session is stopped once it is idle, also one that comes up within 5 minutes (`LATE_SECS`).

A rejected, cancelled or failed item gets no row. Several pull requests give one row, since the item moves to
Done once.

### The pod of a worker with a hand-off

A worker whose task waits for its checks, a review or the merge gives its pod back (#2968 M2, `specs/2968-free-pod-place/data-model.md`,
*State table*), so it may have none when its task is Done. The driver sees such a task as `TaskSeen::HandsOff`, beside the lines there:

| Row | Driver | Who writes the row |
|---|---|---|
| `present` | the pod stays; `by_hand` is 0 again | |
| `away` | as one that a person wants: takes the next place, after coordinators and first tasks | `hand_offs.rs` writes the wish, once in each try, and runs a failed unit again |
| `resuming` | back also with its session down, which the hand-off resumes or replaces; not when a person asked for it | |
| not `present`, wanted, and `units.person_since` is set, when the unit ends | `Kept`, and the pod comes all the same, also with nothing unsaved in it | |

What is unsaved takes a while to be read. After it `person_since` is read again, so that a session a person started meanwhile keeps its pod.

A pod that comes back for the hand-off is there once its daemon is linked and its session is listed, also when that is down and the board had not parked it. A restart of a session whose pod is away is
refused, so it does not set `person_since`, and it leaves the time of an earlier start as it was.

## Changed records

- `MoveCause` (existing enum in `coordination/board.rs`): `NotReady`.
- Unit record: `person_since: Option<i64>` (R10), and a column on `units`. Set when a person starts the session of a unit whose
  task is Done, also by a prompt or a review for one that is down; cleared when they end it, also while its daemon does not
  answer, once it is seen down for a minute, or when the runtime brings it back for the hand-off.
- `LaunchSpec` on the daemon: the digest of the task's flow, as text, when it has one.
- Daemon files under `<data_dir>/task-flows/<task>/`: `<digest>.bundle.json` and `<digest>.context.json` (the two texts
  as they were stored), `<digest>/` (frozen, read-only, made to match them at each launch, what already does staying in place), `<digest>.journal.json` and
  `<digest>.workspace` (the folders the worker runs in, one a line); removed with the workspace.
