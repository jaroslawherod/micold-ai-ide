# Data Model: a worker's closing question

## Live: `ClosingQuestion` (`micold-core`, `platform/protocol/messages.rs`)

| Field | Type | Meaning |
|---|---|---|
| `text` | `String` | the question text, masked, at most 2,000 characters. Never logged |
| `ended_at` | `i64` | when the turn ended, Unix seconds of the daemon |

`LiveSession::closing_question` and `SessionSummary::closing_question`: `Option<ClosingQuestion>`. The catalog stores `None`.

| What happens in the daemon | Value after |
|---|---|
| a `result`, no error, not interrupted, with a closing question; the session awaits input | the question |
| any other `result`, or one after which a queued message went out | `None` |
| the session is no longer awaiting input | `None` |
| a new process after a cut-off turn, or a new live session | `None` |
| input, output, an agent that ends, a respawn between turns | unchanged; so also a turn that the CLI began itself, until it uses a tool or ends (accepted in the spec's edge cases) |

## In memory: the question of a unit (the supervisor's row)

`Option<{ key, seen_at, result }>`; `key` is `<unit>:question:<ended_at>`, `result` is open, told or passed over. Another key replaces it.

| Result | At the next look | `worker_idle`, pull request lookup |
|---|---|---|
| open (a store or the board could not be read) | tried again | none |
| told | nothing | none for this turn end |
| passed over | nothing | as today |

`worker_waiting` and `worker_interrupted` do not depend on it.

## Stored: the event

A runtime event `worker_question` for the unit's coordinator under the request id `key`. The message store keeps one per request id for good, so a restarted orchestrator does not tell it again.
