# Operations as use cases

An operation of a product domain is one use case, in one file of that domain. The session
operations were the first to be written this way (#3000), the coordinator's followed (#3007).

## The five rules

The [constitution](https://github.com/jaroslawherod/micold-ai-ide/blob/main/.specify/memory/constitution.md),
Principle IX, makes them binding:

1. **Entry points only translate.** The web socket, the agent tools and the daemon link parse a
   request, call one use case and format the answer.
2. **A use case names only the interfaces it uses.**
3. **Work that runs over time is a step function** in `micold-core`: state and observation in, new
   state and effects out.
4. **`platform` never imports a domain.** Only `runtime.rs` wires domains together.
5. **No interface for one caller and one implementation** unless a test needs to replace it.

## The session operations

They are in `crates/micold-orchestrator/src/sessions/`:

| File | Operation | Interface it asks for |
|---|---|---|
| `create_session.rs` | create and start a session | `CreateHost` |
| `end_session.rs` | kill a session and delete its record | `EndHost`, `TaskRelease` |
| `stop_session.rs` | stop a session's process and keep its record | `StopHost` |
| `restart_session.rs` | restart with what the project maps now | `RestartHost` |
| `rename_session.rs` | set or clear the display name | `RenameHost` |
| `prompt_session.rs` | deliver a prompt | `PromptHost` |

`host.rs` has the one interface they share, `SessionHost`: open a conversation with a daemon and
get its catalog. `fleet/directory.rs` implements the interfaces over the daemon link, and its
`LinkDirectory` methods call the use cases, so the web client's requests (`platform/ws.rs`) and the
coordinator's tools (`coordination/coordinator_calls.rs`) run the same rule.

A use case's test implements its interfaces on a small struct and hands it a catalog. It needs no
daemon and nothing of the other operations.

## The coordinator's operations

They are in `crates/micold-orchestrator/src/coordination/operations/`, one file per operation, each
with a test of its rule:

| Operations | Files |
|---|---|
| the queue | `enqueue_task`, `list_queue`, `start_task`, `start_capacity`, `reorder_task`, `set_task_after`, `remove_dependency`, `cancel_task` |
| holds and the first task | `hold_task`, `resume_task`, `run_task_first`, `clear_task_first` |
| messages | `ask_coordinator`, `answer_question`, `escalate_question`, `dismiss_question`, `read_inbox`, `record_parent_input`, `report_done`, `close_unit` |
| a worker's plan | `record_plan`, `report_plan_invalid` |
| pull requests | `report_pr`, `watch_pr`, `list_prs`, `get_pr` |
| workers | `create_worktree`, `delete_worktree`, `create_session`, `start_session`, `send_session_input`, `get_session`, `list_sessions`, `read_session_output`, `neighbourhood` |

`auto_start` starts the next task by the operation that a coordinator's own `start_task` is.

Two entry points call them. `coordination/coordinator_calls.rs` serves the tools of a coordinator and
its workers. `platform/ws.rs` serves the web client through `Coordinating` (`coordination/web.rs`),
which the runtime wires to coordination and the daemons. Both type the pointers that an operation
returns into the sessions of their readers.

- **Who asks** is an argument: `Asker` names whose tasks may be named, `OrderedBy` who is noted for a
  hold or a first mark. The rule does not depend on the way the request came.
- **The daemons** are asked over the small interfaces of `coordination/daemons.rs`, such as
  `SendPrompt` or `ReadSession`. `fleet/directory/for_coordination.rs` implements them. No operation
  names `LinkDirectory`; a test implements the one or two it needs.
- **An operation is a plain function that blocks**, since the stores block. One that asks a daemon
  takes the runtime's `Handle`; the entry point runs it off the runtime. The exceptions are async and
  block off the runtime themselves: `start_task`, `auto_start` and the two that create a worktree.
- **What runs over time** decides from what is seen and then acts: a start is admitted, tried, and
  then linked or put back (`start_task`). The look at the board runs it again.

## Refusals

A use case refuses with an `ApiError`: a reason and a sentence. The web client gets both as they
are. A coordinator's tool gets the same reason as its call's code, but not every sentence: a
coordinator is never told a daemon's name, a host path or a token's id. So
`session_refusal` (`coordination/operations/workers.rs`) passes the sentence only for a reason in
`FIXED_REFUSALS`, and otherwise says to look in the orchestrator's log, which gets the original. Add
a reason there only when every place that raises it writes fixed text.

Where the two differ:

- `not_found` is always "no such session" for a coordinator.
- A daemon that is unreachable or does not answer in time is `unit_unreachable`.
- A failure of a disk, of git or of the orchestrator itself stays `internal`.
- So does an error with no reason and no code of the two above (the daemon needs an update, the
  project is busy), where the web client gets a typed code.

An operation of the coordinator refuses with a `CoordinatorCallError`, and a user and a coordinator
get the same code and sentence for the same reason
(`the_web_client_and_a_coordinator_are_refused_alike` in `tests/hold_and_first.rs`). The exceptions
are part of the two contracts:

- A task that is not there is `unknown_task` for a coordinator and `not_found` for the web client
  (`Asker::no_task`). For a coordinator that is also a task of another one's queue.
- A blank answer, or both or neither of `text` and `option`, is `invalid_answer` for the web client
  and `invalid_argument` for a coordinator.
- A question that only the user answers is refused to a coordinator (`user_only`). The user answers a
  proposal by its own request, so `answer_question` refuses that with `use_the_proposal`.
- `run_task_first` refuses a coordinator that names another one's task in `hold`. For a user such a
  task is one of the board's.

The daemon's own agent tools run in the daemon, which does not build on the orchestrator. A refusal
they share with the web client is a constant in `micold-core`
(`sessions::naming::ROOT_NOT_RENAMABLE`).

## A service per domain

The orchestrator keeps one database. Each domain has a service over its own tables:

| Service | Owns |
|---|---|
| `TokenService` (`trackers/tokens.rs`) | GitHub tokens: rows and value files |
| `ProjectService` (`workspaces/service.rs`) | the project registry, setup commands, Jira tokens |
| `CoordinationService` (`coordination/service.rs`) | coordinators, units, queues, messages, pull request monitors, workers |
| `UpstreamService` (`access/upstreams.rs`) | upstream credentials |

A service reads other domains through their services: `ProjectService` takes the tokens at `open`,
and `CoordinationService` is handed the projects and the tokens by `read_from`. `Services` in
`platform/runtime.rs` is the wiring; an operation that spans domains, such as changing a project,
which the coordinators hear of, or importing a daemon's migration, is written on it.

A test of a domain's own rules opens only that domain:

| Rules under test | The test opens |
|---|---|
| tokens | `TokenService::open` |
| coordination's own data (queue changes, parked messages, pull request monitors, default models) | `CoordinationService::open` (`coordination::service::alone`); an operation that reaches for projects or tokens panics there |

`ProjectService` cannot open without the tokens, so a project test opens both. A test of a rule that
spans domains opens what it spans: creating a coordinator or changing its projects reads the
registry, a clone order takes the URL owner's token, and `update_project` runs on `Services`.

A change that must be stored together is one database transaction in one store, also when it
touches another domain's table: removing a token deletes the projects' mappings to it with it.

## The import check

`scripts/checks/check-platform-imports.py` refuses a new import of a product domain from any
`crates/*/src/platform` file but `runtime.rs`, by the item's full path. Today's imports are listed in
`scripts/checks/platform-imports.baseline`. When you take one out, run the script with `--update`.
Never add an entry by hand to pass the check.
