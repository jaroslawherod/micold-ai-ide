# Contract: client API

Types in `crates/micold-core/src/platform/client_api/messages.rs`; regenerate with `mise run api-types`. Roles in `classify.rs`: owner and operator; a viewer is refused `forbidden`.

## Requests (new)

| Request | Fields | Answer | Refusals |
|---|---|---|---|
| `set_coordinator_auto_fix` | `coordinator`, `on: bool` | `coordinator` | `not_found`, `reserved_name` (as `set_coordinator_choices`) |
| `set_task_auto_fix` | `task`, `value: "default" \| "on" \| "off"` | `task` | `not_found`, `task_finished` |

Both hold at once: the board runs after the change, the feed wakes, running sessions are not touched. The same value succeeds and is not audited.

## `answer_question` (changed)

For a question with `go_ahead`: only `option`, exactly `Go on` or `Leave it`. Anything else is `invalid_answer` and the question stays open. `already_answered` names who answered and what; `question_closed` says that its trouble changed, is over, or the setting returned the task.

`decide_task`: an approval of a held task is refused `waits_for_go_ahead`; asking for changes and both rejections are taken.

## Rows

- `CoordinatorRow`, `CoordinatorView`: `auto_fix: bool`, absent reads as `true`.
- `TaskRow`: `auto_fix: { value: "default" | "on" | "off", in_force: bool }`; `go_ahead?: { since, left_by?: string }` while the mark is there. `blocks` holds `go_ahead`.
- `QuestionRow`: `go_ahead?: { task, title, prs: [{ pr, url?, head, checks: [{ name, url? }], failed, conflict, base? }] }` while it is open (`failed`: a check failed, named or not), with `user_only: true`, `escalated: true`, `options: ["Go on", "Leave it"]`. The client builds the text from these fields and offers no field for own words. `subject` and `body` say the same in English for other readers.

## Screens

- Coordinator header: switch "Fix failed checks and conflicts automatically".
- Board card of an unfinished task: "Fix automatically": "Default (on)" / "Default (off)", "On", "Off".
- Blocked line: "Blocked: waits for your go-ahead"; after **Leave it**, with the name of who did: "Blocked: waits for your go-ahead. {name} left it; set Fix automatically to On to let the worker fix it".
