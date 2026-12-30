# Contract: agent tools

No new tool, no new argument, no new refusal.

## `record_plan`

`{ task, phase, waiting, blocks, on_hold, next }`; `task`, `phase` as today, the others as `list_queue` gives them.

| State after the call | `phase` | `waiting` | `next` says |
|---|---|---|---|
| moved at once | `implement` | null | go on: implement the plan (as today) |
| waits for IMPLEMENT | `plan` | `{"cause":"phase","phase":"implement","position":2}` | still in PLAN; waits for a place in IMPLEMENT at position 2; end your turn; a `phase_open` event tells you when to go on |
| blocked | `plan` | null | each cause, in the words `report_pr` uses; an open question among them |
| on hold | `plan` | as the board | the task is on hold; end your turn; you are told when it goes on |
| another wait | `plan` | `{"cause":"dependency"}` and so on | what it waits for; end your turn; you are told when to go on |

A position is named only in the second row.

## `whoami`

Today's fields, and:

| Caller | `task` |
|---|---|
| worker of an open task | `{ id, phase, waiting }`, `waiting` as `list_queue` gives it, null when nothing holds the task |
| known to be no such worker, or a daemon without an orchestrator | absent |
| the orchestrator does not answer within 3 s, or refuses | `{ "state": "unknown", "note": "the state of your task could not be read; ask again" }` |

## `list_queue`, `report_pr`

`waiting` of a task that waits for IMPLEMENT has `position`.

## Internal: `task_state`

`CoordinatorCall` from a daemon, tool `task_state`, args `{}`. Answer `{"task": {id, phase, waiting}}` or `{"task": null}`; an error
when the store cannot be read. Not in the MCP catalogue.

## `phase_open`

Key, text and body as today. At most one event for a move. For a move after a wait: a line is typed until one arrives, and one
more when the worker then rests for 30 seconds with the event unread.
