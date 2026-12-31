# Tools for the AI in your sessions

Micold gives each session tools to see the project and work with other sessions. You set nothing up. The
assistant asks before it changes anything, as its permission mode says.

| Tool | What it does |
|---|---|
| `whoami`, `list_worktrees`, `list_branches`, `list_sessions` | See the project and its sessions |
| `read_session_output` | Read another session's terminal |
| `neighbourhood` | The session's worktree, its parent, siblings and children |
| `create_worktree`, `create_session`, `start_session` | Start more work |
| `send_session_input`, `send_parent_input` | Type into another session |

## Parents and the default worktree

A worktree made by an assistant records its parent. The link is recorded before the session starts. A missing
link counts as the implicit `default` for a worktree with no recorded parent: the project folder.
The name `default` is reserved, so no worktree can be called that.

### Messaging the parent

`send_parent_input` types a text into a running session of the parent worktree.

A coordinator has its own tools for tasks, questions, issues and pull requests; see
[coordinators](coordinators.md).

## When a coordinator is woken

A coordinator is woken only when it can act: at once when somebody waits for it, within about a minute when it has
something to decide, and otherwise at its next turn (after 30 minutes at the latest).

A `stuck` or `capacity_free` that is out of date before the coordinator acknowledges it is withdrawn:
`read_inbox` no longer returns it, so an inbox can be empty after a line was typed. One silence gives one
`stuck`, and a `capacity_free` that offers nothing new is not sent again.

<!-- coordinator-events:start -->

| Message | Wakes the coordinator | When it comes |
|---|---|---|
| A question of a worker, or of the runtime for the user | at once | a worker calls `ask_coordinator`, or the runtime asks the user about a task |
| A worker's done | at once | a worker calls `report_done` |
| A notice | at once | an answer came after its worker had reported done |
| `worker_question` | at once | a worker ended its turn with a question in its text |
| `worker_waiting` | at once | a worker stands at a prompt |
| `worker_idle` | at once | a worker ended its turn with its task unfinished |
| `worker_interrupted` | at once | a worker's turn was cut off |
| `not_ready` | at once | a worker found that its task lacks something |
| `answer_undelivered` | at once | what was sent to a worker did not reach it |
| `escalated` | at once | a worker without a task failed for good |
| `worker_lost` | at once | a worker's workspace is gone |
| `main_ci_failed` | at once | a workflow fails on the default branch |
| `main_ci_recovered` | at once | the failing jobs of a workflow passed again |
| `rules_changed` | at once | the user changed the implementation rules |
| `state_changed` | at once | the user changed a file of the state area |
| `capacity_free` | within about a minute | there is room for a task that waits |
| `stuck` | within about a minute | a worker is silent in its turn |
| `context_full` | within about a minute | a worker's context is nearly full |
| `item_blocked` | within about a minute | a task cannot go on |
| `ci_failed` | within about a minute | the checks of a pull request failed |
| `review_changes` | within about a minute | a reviewer asks for changes |
| `pr_merged` | within about a minute | a pull request was merged |
| `pr_closed` | within about a minute | a pull request was closed without a merge |
| `pr_unreadable` | within about a minute | GitHub cannot be read |
| `no_checks` | within about a minute | a pull request has no checks |
| `review_waiting` | within about a minute | a task waits long for its review |
| `item_decided` | within about a minute | the user decided about a task |
| `merged_without_approval` | within about a minute | a pull request was merged past the approval |
| `bounce_question_closed` | within about a minute | the user need not answer about failed checks any more |
| `still_on_hold` | within about a minute | tasks are still on hold for a first task that is over |
| `issue_left_open` | within about a minute | the issue of a finished task is still open |
| `work_left` | within about a minute | a finished task closed its issue and reported work that is left |
| `hand_off_given_up` | within about a minute | a worker did not finish the hand-off of its finished task |
| `auto_start_failed` | within about a minute | a task could not be started by itself |
| `worker_start_failed` | within about a minute | a worker could not be made |
| `worker_failed` | within about a minute | a worker stopped with an error |
| `worker_script_failed` | within about a minute | the start-up script of a worker failed |
| `worker_kept` | within about a minute | a worker that is over still has unsaved work |
| `worker_unreachable` | within about a minute | a worker does not answer |
| `worker_waiting_for_room` | within about a minute | a worker waits for room to start again |
| `worker_proposal_answered` | within about a minute | a proposal for a worker setting was answered |
| `worker_back`, its session did not resume | within about a minute | a worker answers again and has to be sent on |
| `worker_back`, it goes on | not by itself | a worker answers again and goes on by itself |
| `worker_no_room` without a task | within about a minute | there was no room for a worker that you made yourself |
| `worker_no_room` with a task | not by itself | there was no room, and the task is in TODO again; `capacity_free` follows |
| `worker_started` | not by itself | a worker runs and has its brief |
| `worker_put_away` | not by itself | a worker that is not needed now was put away |
| `compacted` | not by itself | a worker shortened its context |
| `auto_started` | not by itself | a task was started by itself |
| `item_unblocked` | not by itself | a task that was blocked goes on |
| `task_on_hold` | not by itself | a user put a task on hold |
| `task_resumed` | not by itself | a user resumed a task |
| `task_first` | not by itself | a user marked a task to run before all others |
| `task_first_removed` | not by itself | a user took that mark away |
| `go_ahead_ended` | not by itself | a task waits for the user's go-ahead no more |

<!-- coordinator-events:end -->

Only a user can let a worker that waits for room go on at its last pod size, in the app; no tool does that. Its
`starting` state then has `last_size: true`, `worker_back` says the size and that a user chose it, and
`get_worker_diagnostics` shows the memory it runs with as `value` and the larger one for its next pod as `waiting_value`.
