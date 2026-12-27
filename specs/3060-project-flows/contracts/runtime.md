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
| `flow_mistakes` | `start_task` | Every mistake as `<file>:<line>: <reason>`, a line each, and the commit |
| `flow_unreadable` | `start_task` | What could not be read, and that a later start tries again |
| `task_finished` (**provisional**, FR-034) | `send_session_input`, `answer_question` and any other path that stores a message for a worker | The task is Done and its hand-off is over; make a new task for more work |

Events in the coordinator's inbox: `start_refused` as today for auto-start, once for each reason;
`not_ready` with what is missing; `issue_left_open` and `hand_off_given_up`, each once.

## Link between orchestrator and daemon

- `PutTaskFlow { task, digest, bundle }`, answered with `TaskFlowStored { task, digest }` or an error. Sent before
  the session starts, and again when a daemon reports a task without that digest. At most 1 MiB, far below
  `MAX_FRAME_LENGTH` (16 MiB).
- The session start names the digest. A daemon without it refuses the start; it never starts the worker with
  other instructions.
- A daemon that does not know the message (an older image) makes the start fail with the version it needs.

## Arguments the daemon adds for a worker with a flow, on each launch

`--append-system-prompt <worker.md + index + addition>` · `--plugin-dir /opt/micold-flow/seed/cache/micold/micold-flow/<version>` ·
`--plugin-dir <frozen folder>` · `--agents <agents>` · `--mcp-config <frozen folder>/mcp.json`

With `form: replacement` the prompt is that text, filled, and the hand-off's index comes with the hand-off prompt.
A launch test pins that no argument passes 128 KiB.

## Client API

`Task.flow_refusal?: FlowRefusal` beside `start_refusal`. Generated into `client-api.ts`.
