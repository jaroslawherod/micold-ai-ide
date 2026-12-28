# Contract: runtime interfaces

## Tools of the `micold` MCP server (worker role)

| Tool | Arguments | Answers and refusals |
|---|---|---|
| `report_not_ready` | `missing: [text]` (1 to 20), `request_id?` | The item is in To do and the unit closed. `wrong_phase` once a plan was recorded; `on_hold` |
| `report_hand_off` | `outcome: finished \| left`, `body`, `request_id?` | The hand-off ended. `no_hand_off` when none runs |

Both are added to the catalog, to `tools.rs` of the daemon, and to the worker's prompt, which
`role_prompt_contract.rs` checks.

## Refusals a coordinator reads

| Code | From | Text |
|---|---|---|
| `flow_mistakes` | `start_task` | Every mistake as `<file>:<line>: <reason>`, a line each, and the commit; past 100 mistakes or 32 KiB how many more there are |
| `flow_unreadable` | `start_task` | What could not be read (files, labels, a default branch), and that a later start tries again |
| `task_finished` (FR-034) | `send_session_input`, `answer_question` and any other path that stores a message for a worker | The task is Done and its hand-off is over; make a new task for more work |

Events in the coordinator's inbox: `start_refused` as today for auto-start, once for each reason;
`not_ready` with what is missing; `issue_left_open` and `hand_off_given_up`, each once.

## Link between orchestrator and daemon

- `PutTaskFlow { task, digest, bundle, context }`, `bundle` and `context` as the JSON texts that were stored
  ([bundle.md](bundle.md)), answered with `TaskFlowStored { task, digest }` or an error. Sent before
  the session starts, and again when a daemon reports a task without that digest. At most 1 MiB, far below
  `MAX_FRAME_LENGTH` (16 MiB). The daemon computes the digest itself and refuses another one.
- The session start names the digest. A daemon without it refuses the start; it never starts the worker with
  other instructions.
- A daemon that does not know the message (an older image) makes the start fail with the release it needs. A newer
  one reads every earlier format of the major (bundle.md, *Formats*), so a new pod goes on with a running task.
- The message carries `TaskId`, which `protocol/messages.rs` already imports, and texts. `FlowRefusal` is defined in
  `platform/client_api/` and made by `coordination`. No line is added to `platform-imports.baseline`.

## Arguments the daemon adds for a worker with a flow, on each launch

`--append-system-prompt <worker.md + index + addition>` · `--plugin-dir /opt/micold-flow/seed/cache/micold/micold-flow/<version>` ·
`--plugin-dir <frozen folder>` · `--agents <agents>` · `--mcp-config <frozen folder>/mcp.json`

`<version>` is the daemon's own version, never the bundle's `release`. For a bundle of an older format major it is
the folder of that major's program (bundle.md, *Formats*).

Environment: `MICOLD_FLOW_DIR`, `MICOLD_FLOW_CONTEXT`, `MICOLD_FLOW_JOURNAL`, `MICOLD_FLOW_REPOS`,
`MICOLD_FLOW_LAUNCH`, and `BASH_MAX_TIMEOUT_MS` by the settings file ([runner.md](runner.md), *Long commands*).

With `form: replacement` the prompt is that text, filled, and the hand-off's index comes with the hand-off prompt.
`check` and `combine` hold both long texts under the limit of one argument (flow-files.md, *Limits*). A launch test
starts a real process with a flow exactly at both limits, full of quotes, line ends and non-ASCII characters, and
finds the texts unchanged in it; one byte more is a mistake of `check`.

## Between the daemon's platform code and the flow

`platform` imports no domain. `platform/task_flows.rs` (new) defines the trait `TaskFlows`: `put(task, digest,
bundle, context)`, `launch(task, launch id, worktrees) -> Option<LaunchParts>` (arguments, environment, settings
`env`) and `remove(task)`. `coordination/task_flows.rs` implements it, and `runtime.rs` hands it to the state when
the daemon starts. `state.rs` and `server.rs` only call the trait. It has three callers and a stand-in in the
tests of the state, so it is no interface for one caller (constitution, IX, rule 5).

## Client API

`Task.flow_refusal?: FlowRefusal` beside `start_refusal`. Generated into `client-api.ts`.
