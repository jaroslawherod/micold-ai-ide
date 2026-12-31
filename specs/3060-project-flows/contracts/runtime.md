# Contract: runtime interfaces

## Tools of the `micold` MCP server (worker role)

| Tool | Arguments | Answers and refusals |
|---|---|---|
| `report_not_ready` | `missing: [text]` (1 to 20, each up to 1 KiB, together up to 12 KiB) | The item is in To do and the unit closed; a repeat gets the same answer, so it has no `request_id`. `wrong_phase` once a plan was recorded; `on_hold`; `too_large`. The next start has a branch that ends in `-r<N>` |
| `report_hand_off` | `prs_merged`, `issue: closed \| open \| none`, `body` (up to 8 KiB), `changes_needed?`, `remaining?` (#3159) | The hand-off ended, or with `changes_needed` the task is back in IMPLEMENT; `handoff_contradicts`; a repeat gets the same answer, so it has no `request_id`. `no_hand_off` when none runs, `too_large` |

Both are added to the catalog, to `tools.rs` of the daemon, and to the worker's prompt, which
`role_prompt_contract.rs` checks.

## Refusals a coordinator reads

| Code | From | Text |
|---|---|---|
| `flow_mistakes` | `start_task` | Every mistake as `<file>:<line>: <reason>`, a line each, and the commit; past 100 mistakes or 32 KiB how many more there are |
| `daemon_too_old` | `start_task` | The release of Micold that the host needs, when no host that could take the task runs flows |
| `flow_refused` | `start_task` | What the host said, when every host that could take the task refused its flow for a reason that does not pass by itself; one that gave no answer is `no_capacity` |
| `flow_unreadable` | `start_task` | What could not be read (files, labels, a default branch), and that a later start tries again |
| `task_finished` (FR-034) | `send_session_input`, `answer_question` and any other path that stores a message for a worker | The task is Done and its hand-off is over; make a new task for more work |

Events in the coordinator's inbox: `start_refused` as today for auto-start, once for each reason;
`not_ready` with what is missing; `issue_left_open` and `hand_off_given_up`, each once, and `work_left`, with
`remaining`, once for a report that closes its issue and names what is left (#3062 FR-027). What was sent to a worker and is
unread when its hand-off ends gives `answer_undelivered`, once each (SC-007).

While the hand-off is open, `send_session_input` to a worker that is not running yet is stored for its next session and
answers with `in_hand_off: true` and `next`.

The prompt of the hand-off names the program as `"$MICOLD_FLOW_PROGRAM"`, which the daemon sets with the variables of
[runner.md](runner.md): a project's own `worker.md` names no program. To such a worker it also brings `index`.

## Link between orchestrator and daemon

- `PutTaskFlow { task, digest, bundle, context }`, `bundle` and `context` as the JSON texts that were stored
  ([bundle.md](bundle.md)), answered with `TaskFlowStored { task, digest }` or an error. Sent before
  the session starts, and again when a daemon reports a task without that digest. At most 1 MiB, far below
  `MAX_FRAME_LENGTH` (16 MiB). The daemon computes the digest itself and refuses another one.
- The session start (`SessionCreate`, `WorkspaceProvision`) names the task and the digest. A daemon without them refuses the
  start; it never starts the worker with other instructions. The daemon keeps both with the session's record.
- The report is `SessionSummary.flow_missing { task, digest }`: a session whose flow this daemon does not have, or no longer as it
  was stored. The orchestrator hands the flow again when the daemon links, before a prompt that resumes the session and before a
  restart of it, when the stored flow of the task still has that digest. A session that waited for it resumes then, so it is
  handed last, after the access of the session. A flow that the daemon refuses keeps no other session from its own.
- The session that replaces one over several repositories is started by `WorkspaceProvision` too, with
  `allow_additional_session`: the daemon has the worktrees and the access before the first launch.
- The daemon refuses a launch, with the reason on the session, when the task's facts name several repositories and it does
  not know their worktrees; when the `--settings` file could not be written; and when the instructions do not fit (below).
  When it starts a crashed process again, such a reason is in its log alone: the try counts as a crash, and after the last one
  the session shows that it was given up.
- After a restart, a daemon that keeps its list of sessions resumes one over several repositories only once `WorkspaceHold` has
  named them, which it does for the task's present session alone; another one in the same root stays down. Until then it makes no
  try, so none is counted, and `list_sessions` in that root says what the session waits for.
- A flow is removed when a worktree of its worker is deleted and no session that is left runs by it.
- A daemon announces `task-flow/1`. One that does not (an older image) makes the start fail with the release it needs: the
  refusal `daemon_too_old` of `start_task`, or the cause of `worker_start_failed` for a worker with a pod of its own. A newer
  one reads every earlier format of the major (bundle.md, *Formats*), so a new pod goes on with a running task.
- The message carries `TaskId`, which `protocol/messages.rs` already imports, and texts. `FlowRefusal` is defined in
  `platform/client_api/` and made by `coordination`. No line is added to `platform-imports.baseline`.

## Arguments the daemon adds for a worker with a flow, on each launch

`--append-system-prompt <worker.md + index + addition>` · `--plugin-dir /opt/micold-flow/seed/cache/micold/micold-flow/<version>` ·
`--plugin-dir <frozen folder>` · `--agents <agents>` · `--mcp-config <frozen folder>/mcp.json`

The last two only when the flow has an agent or a server.

`<version>` is the daemon's own version, never the bundle's `release`. For a bundle of an older format major it is
the folder of that major's program (bundle.md, *Formats*).

Environment: `MICOLD_FLOW_DIR`, `MICOLD_FLOW_CONTEXT`, `MICOLD_FLOW_JOURNAL`, `MICOLD_FLOW_REPOS`,
`MICOLD_FLOW_LAUNCH`, of the process and by `env` of the `--settings` file, and `BASH_MAX_TIMEOUT_MS` by that file alone
([runner.md](runner.md), *Long commands*). A variable of the process loses to `.claude/settings.json` of the branch, which
could name another flow; one of the settings file wins (research.md R13).

With `form: replacement` the prompt is that text, filled, and the hand-off's index comes with the hand-off prompt.
The instructions that the project added to its workers (#2996, at most 64 KiB) follow the prompt in the same argument. Both limits
together are over the 131,071 bytes of one argument, so the daemon measures it at each launch and refuses a longer one with the
size of both.
`check` and `combine` hold both long texts under the limit of one argument (flow-files.md, *Limits*). A launch test
starts a real process with a flow exactly at both limits, full of quotes, line ends and non-ASCII characters, and
finds the texts unchanged in it; one byte more is a mistake of `check`.

## Between the daemon's platform code and the flow

`platform` imports no domain. `platform/task_flows.rs` (new) defines the trait `TaskFlows`: `put(flow, bundle, context)`,
`has(flow)`, `launch(flow, {launch id, workspace, worktrees, project}) -> LaunchParts` (instructions, arguments, environment,
settings `env`) or why not, and `remove(workspace)`; `flow` is the task and the digest. `coordination/task_flows.rs` implements it, and `runtime.rs` hands it to the state when
the daemon starts. `state.rs` and `server.rs` only call the trait. It has three callers and a stand-in in the
tests of the state, so it is no interface for one caller (constitution, IX, rule 5).

## Client API

`Task.flow_refusal?: FlowRefusal` beside `start_refusal`. Generated into `client-api.ts`.
