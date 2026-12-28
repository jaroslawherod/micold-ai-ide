# Contract: what agents see

No tool or argument changes. One event is added to the coordinator's inbox; it wakes the coordinator as `worker_idle` does.

`worker_question`, subject "a worker ended its turn with a question", with the worker's unit, body:

```json
{ "task": "<id> or null", "ref": "<project> / <worktree>",
  "cause": "the worker asked in its text and not with ask_coordinator, and does nothing until it is answered; question is what it wrote",
  "question": "Should I also migrate the old records?",
  "next": "answer it with send_session_input: there is no open question for answer_question; when the decision is the user's, ask the user first" }
```

`question` holds at most 2,000 characters; `[…]` stands where it was cut.

| The worker's turn ended | Event |
|---|---|
| with a question in its text, none open | `worker_question` within 10 seconds, in any phase and without a task; no `worker_idle` |
| with a question open, or without a question | as before: `worker_idle` after 30 seconds in PLAN and IMPLEMENT when none is open |
| at a prompt, or it was cut off | as before |

The user guide (`docs/user-guide/agent-tools.md`) gets:

- a row: `worker_question`: the worker ended its turn with a question in its text and has none open; `question` is what it wrote. Answer it with `send_session_input`, and ask the user when the decision is the user's. It comes at once and in place of `worker_idle`.
- the sentence below the table names the three events that wait 30 seconds, and says that this one does not.
- *Pull requests the runtime watches*: at a turn end with `worker_question` nothing is looked up, as with an open question.

The coordinator's prompt gets under *Your inbox*:

- `worker_question`: the worker ended its turn with a question in its text; `question` is what it wrote. Answer it with `send_session_input`, not with `answer_question`. When the decision is the user's, ask the user first.
