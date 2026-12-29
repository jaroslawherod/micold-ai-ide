# Contract: client API and daemon wire

## Requests on `/api/ws`

`daemon` and `session` are in both. Both are `Access::Write` and answer `ok`.

| `type` | Fields | Daemon message | Milestone |
|---|---|---|---|
| `send_now` | `entries: u64[]`, not empty | `SendNow` | M1 |
| `interrupt_and_send` | `turn: u64`, `entry: u64` | `InterruptAndSend` | M3 |

`send_now` acts on the entries in the queue's order, whatever order the list has, in one step. With one entry, a refusal is its own. With several, entries
that are gone or can only go between turns are skipped; it is `queue_gone` when every one of them is gone. An entry that is already
handed over, or was received after a send now, counts as done. With no turn open, the first starts a turn and the others follow as
handed-over messages.

`interrupt_and_send` checks in this order: the service's hold, the turn, the entry. The entry may wait or be handed over. A refusal changes
neither the turn, nor the queue, nor the hold. When the named turn is the entry's own and the entry has not been
received (`when: next`), the answer is `ok` and nothing changes: no interrupt, no move, no hold.

## Refusals

A reader is `forbidden`; an unknown session `not_found`; a terminal one `refused` / `not_structured`. Otherwise `refused` with `reason`:

| `reason` | Daemon `detail` | When | The client says |
|---|---|---|---|
| `queue_gone` | `gone` | sent in its turn, removed or taken back; for `interrupt_and_send` also received | That message was already sent or removed. (existing) |
| `needs_turn_end` | `needs_turn_end` | `send_now` of one slash command during a turn | The worker can take this command only between turns. |
| `turn_ended` | `turn_ended` | the named turn is not open | The turn had already ended. Nothing was interrupted. |
| `session_held` | `held` | a start-up script runs or the service holds the sessions back | The session is kept from working right now. The message keeps waiting. |
| `session_not_running` | `not_running` | the agent does not run | existing text (existing) |
| `send_now_outdated` | none | the daemon did not announce `send-now/1` (`send_now`) or `send-now/2` (`interrupt_and_send`) | This daemon is too old for this. Update it. |
| `on_hold`, `waits_for_room` | none | the worker's task is on hold or waits for room (#2956) | as for `send_prompt` |

`daemon_unreachable` after the request was sent: the outcome is not known; the next `session_input` shows it.

## Pushes

`session_input` and `transcript_opened.input` carry the extended `SessionInputView` ([../data-model.md](../data-model.md)). All fields are
additions. A handed-over message is not in `queue`.

## Daemon wire, protocol 140 → 141

- `ClientMsg::SendNow { req, session, entries: Vec<QueueEntryId> }` and `ClientMsg::InterruptAndSend { req, session, turn, entry }`, answered
  `OperationOk(Ack)` or `OperationError` with the `detail` above. `InterruptAndSend` comes with M3: protocol 142,
  capability `send-now/2`, and `StructuredInput.interrupt_and_send: bool`, which the view passes on; the client offers it only then.
- `DaemonMsg::StructuredInput.handed: Option<Vec<HandedSummary>>`, defaulted: an older daemon's is `None`.
  `HandedSummary.when` is `next`, `next_pause` or `turn_end` ([../data-model.md](../data-model.md), *View types*).
- `QueuedSummary.unsure: bool`, defaulted.
- Capability `send-now/1`: the orchestrator sends `SendNow` only to a daemon that announced it. `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97.

## Claude Code's stdin and stdout

- A user message line gains `"uuid"`, after the existing keys. `structured_golden.rs` pins the new bytes.
- `{"type":"command_lifecycle","command_uuid":…,"state":…}` is read as a receipt and is not an event.
