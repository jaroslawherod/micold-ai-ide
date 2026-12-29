# Contract: agent tools

In `crates/micold-core/src/mcp/tools.rs`; each new refusal code has a row in `mcp/errors.rs`. No result names a daemon and
no tool takes a phase to move to (FR-007).

| Tool | Callers | Change | Refusals | M |
|---|---|---|---|---|
| `enqueue_task` | coordinator | `issue?: { repository?, number }` | adds `unknown_repository`, `invalid_argument` | M1 |
| `list_queue` | coordinator | each task: `phase`, `phase_since`, `holds_slot`, `blocks`, `waiting`, `issue`, `fast_path`, `bounces` in place of `state` and `cause`; and `boards`: per project `n`, `limit` and paused count of each phase, the rules, the global cap, and from M3 whether a merge needs approval | | M1 |
| `list_queue` (BUG-2995) | coordinator | each open task with a worker: `worker: { state, parked, interrupted, interrupted_at }`, `state` one of `working`, `waiting`, `idle`, `starting`, `unreachable`, `stopped`, `lost`; else `worker: null` | | bugfix |
| `start_task` | coordinator | `no_capacity` carries `full: { phase, count, limit }` or `full: { global_cap: true, count, limit }`; the machine's own refusal has no `full` | as built | M1 |
| `record_plan { plan }` | worker | stores the plan; answers the phase the item is in now | `empty_plan`, `too_large`, `wrong_phase` | M1 |
| `report_pr`, `report_done` | worker | move the item toward CI, or end it (a succeeded `done` without PRs) | `wrong_phase` in PLAN with a PR; `checks_still_failed` naming the checks, judged on a read of GitHub made for this report (M2) | M1, M2 |
| `report_pr` (BUG-2936) | worker | beside the monitor record it answers `phase`, `blocks`, `waiting` (as `list_queue`) and `next` | | bugfix |
| `report_pr` (BUG-3155) | worker | `more_follows?`: more pull requests of the task follow this one (FR-039); left out, a first report says nothing follows and a repeated one says nothing | | bugfix |
| `watch_pr` | coordinator | `task?`: the item the PR belongs to | adds `unknown_task`, `wrong_phase`, and `not_in_unit` for a PR of another project or of a repository the item's unit does not hold | M1 |
| `close_unit` | coordinator | the item ends DONE after a succeeded `done` with no unmerged PR, else failed. M2: `session` also takes the `unit` of `list_queue`, which is all that is listed of a stopped worker | as built | M1, M2 |
| `report_plan_invalid { reason, task? }` | worker (its own item), coordinator (`task` required) | IMPLEMENT to PLAN | `wrong_phase`, `invalid_argument` | M2 |
| `set_task_after` | coordinator | also on a started item | `task_finished`, as built | M2 |
| `get_session` (BUG-2899) | coordinator | adds `answers: [{request_id, delivery}]`, `delivery` one of `read`, `typed`, `queued`, `parked`, `undelivered` | | bugfix |
| `answer_question` | coordinator | refused for the bounce question | adds `user_only`, which names where the user answers (BUG-2936) | M2 |
| `read_inbox`, `escalate_question` (BUG-2936) | coordinator | the row of the bounce question has `user_only: true`; escalating it answers where the user answers | | bugfix |

`wrong_phase` names the phase and what to do first: "the item is in PLAN: call record_plan first".

## Events

| Event | To | Body | M |
|---|---|---|---|
| `capacity_free` | coordinator | each startable task now has `target`, the phase it would enter | M1 |
| `no_checks` | coordinator | task, PRs | M1 |
| `phase_open` | worker | "your plan is recorded and IMPLEMENT has room: go on" | M1 |
| `returned` | worker | cause (`part_merged`: `prs` names the merged ones, BUG-3155); per failing PR its number, head and failing checks with links; or the note or review link; or the conflict; or the plan's reason | M2 |
| `item_blocked` | coordinator | task and cause; replaces `task_blocked`, for every phase | M2 |
| `bounce_question_closed` | coordinator | task and `request_id` of the bounce question, closed without an answer: green checks, or the item is over (BUG-2936) | bugfix |
| `worker_interrupted` | coordinator | task, `ref`, cause and `next`: the worker is back, but a restart cut off its turn; send it on (BUG-2995) | bugfix |
| `worker_idle` | coordinator | task, `ref`, cause and `next`: the worker ended its turn, its item is unfinished and it has no question open; read its last output, then answer or send it on (BUG-2995) | bugfix |
| `worker_waiting` | coordinator | task (or `null`), `ref`, cause and `next`: the worker stands at a permission prompt or a question for the user; read what it asks and tell the user (BUG-2995) | bugfix |
| `worker_unreachable`, `worker_back` | coordinator | as in #2915, now also for a worker on a daemon that holds several (BUG-2995) | bugfix |
| `escalated` | coordinator | only for a worker without an open item; one with an item is told by `item_blocked`, cause `worker_failed` (BUG-2995) | bugfix |
| `review_waiting` | coordinator | task and time in REVIEW/SHIP, once per stay | M3 |
| `item_decided` | coordinator | decision (`auto` when the project needs no approval), note, outcome of the merge | M3 |
| `merged_without_approval` | coordinator | task and PR | M3 |

The `ci_failed` and `review_changes` copies to the worker of an item stop in M2: `returned` replaces them. The
coordinator's copies stay. Every event to a coordinator wakes it, also after a restart of its own, but `compacted`, which is only stored (BUG-2995). Units without a task keep every event of #2778.
