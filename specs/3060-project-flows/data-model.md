# Data model: Other projects can use the flow

New unless marked. SQL is one migration, `0042_task_flows.sql`, for `sqlite` and `postgres`.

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

## `task_flows` (orchestrator)

| Column | Meaning |
|---|---|
| `tenant_id`, `task_id` | primary key; one row for a task |
| `start_no` | counts the starts of the task; a worker of an earlier start never gets this row |
| `harness` | label of the harness repository at the start |
| `commit_sha` | the commit all files were read from |
| `framework_version`, `digest` | version of the program and SHA-256 of `bundle` |
| `bundle` | the JSON document, at most 1 MiB |
| `created_at` | Unix seconds |

Written in the transaction of `start_task::claim`. Replaced by the next start of the task, removed with the task.

## `queue_tasks.flow_refusal` (JSON, null without one)

Beside today's `start_refusal`, which stays for missing access. Rust type `FlowRefusal`:

| Variant | Fields | Set by | Cleared by |
|---|---|---|---|
| `mistakes` | `commit`, `mistakes[]` (all of them, never empty) | a refused start | the next start that succeeds |
| `unreadable` | `reason` (`not_on_github`, `no_answer`, `refused`, `not_found`, `check_failed`), `detail` | a refused start | same |
| `not_ready` | `missing[]` (texts) | `report_not_ready` | same |

A later refused start replaces the value. The client type is generated (`client-api.ts`).

## `task_hand_offs` (orchestrator)

| Column | Meaning |
|---|---|
| `tenant_id`, `task_id` | primary key |
| `state` | `due`, `running`, `ended`, `given_up` |
| `tries` | 0 to 2 |
| `prompted_at` | when the prompt of this try was delivered; the time limit counts from it |
| `outcome`, `note` | what the worker reported, or why it was given up |
| `told` | whether the coordinator was told of an open issue or a give-up |

Transitions, `hand_off::step(state, observation) -> (state, effects)`:

| From | Observation | To | Effects |
|---|---|---|---|
| none | the item moved to Done by merge or by `DoneWithoutPr`, and has a stored flow | `due` | |
| `due` | the session is live, idle and has room | `running`, `tries + 1` | type the hand-off prompt |
| `running` | `report_hand_off` | `ended` | read the issue; tell when open; close the unit |
| `running` | the time limit passed, the session failed, or its turn ended without a report | `due` when `tries < 2`, else `given_up` | on `given_up`: tell the coordinator, close the unit |
| `due` | the workspace is lost | `given_up` | tell, close |
| `ended`, `given_up` | anything | same | |

A rejected, cancelled or failed item gets no row. Several pull requests give one row, since the item moves to
Done once.

## Changed records

- `MoveCause` (existing enum in `coordination/board.rs`): `NotReady`.
- Unit record: `person_since: Option<i64>` (R10), and a column on `units`.
- `LaunchSpec` on the daemon: the folder and digest of the task's flow, when it has one.
- Daemon files: `<data_dir>/task-flows/<task>/<digest>/` (frozen, read-only) and
  `<data_dir>/task-flows/<task>/<digest>.journal.json`; removed with the workspace.
