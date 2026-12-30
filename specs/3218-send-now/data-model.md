# Data model: "Send now"

All of it is per session. Types are in `crates/micold-core/src/sessions/structured/` unless said otherwise.

## SessionInput (extended)

| Field | Meaning |
|---|---|
| `handed: VecDeque<HandedMessage>` | new: sent now, not received yet; in the order of the presses |
| `queue: VecDeque<QueuedMessage>` | as today; `QueuedMessage` gains `unsure: bool` and `returned: Option<u64>`, its hand-over number |
| `hold` | as today, for `queue` only; never true with an empty `queue` |
| `received: VecDeque<QueueEntryId>` | new: the last 64 entries that left `handed` as received |

`HandedMessage { id, message, queued_by, number: u64, at: Kept | Written(TurnId) }`; `number` rises with each hand-over. It keeps the entry id it had in the queue. An id is in at most one of
`handed` and `queue`. `send_now` looks an id up in `queue`, then `handed`, then `received`.

### Transitions

| From | On | To |
|---|---|---|
| waiting | send now: turn open and not a slash command, or turn idle | `Kept`, at the end of `handed` |
| waiting | send now of a slash command, turn open | stays; refused `needs_turn_end` alone, skipped in a list |
| waiting | interrupt and send, the turn named is open | `Kept`, at the end of `handed` |
| the open turn's own, `Written`, not received | interrupt and send, that turn named | stays; `ok`, no interrupt asked, hold unchanged |
| `Kept` | step, turn idle, first in `handed` | `Written(turn id)`, and that turn opens |
| `Kept` | step, turn open, no interrupt asked, receipts known, not a slash command, all before it `Written` | `Written(turn id)` |
| `Kept` | the process's first receipt line | the step runs, so the row above applies at once |
| `Written` | receipt `started` | leaves, received; `UserSent` in the history |
| `Written`, opened a turn | the first event of the agent's answer (text, thinking, tool call, permission request) or the turn's `result`, no receipt seen yet in this process | leaves, received; `UserSent` in the history, before that event |
| `Written` | receipt `cancelled`, its write failed, or, receipts known, the turn it opened ended without `started` | returns |
| `Kept`, `Written` | process end or process start | returns |
| waiting, `unsure` | a late `started`: from the ended process, or after a `result` of a turn the CLI began itself returned it | leaves, received; `UserSent` in the history |
| waiting, `unsure` | edit | waiting, not `unsure`; `returned` stays |

**Returns** means: waiting, `unsure`, `returned = number`, queue on hold, placed before the first entry whose `returned` is greater or
absent. So entries that come back one by one keep their order and stay ahead of those never sent now.
A hold that only a return made ends when the last returned entry turns out to be received; a stop, a process end, a failed
delivery or an edit of a returned entry keeps the hold.

A slash command is a text whose first character after white space is `/` (R6), with pictures or not.

## TurnState (extended)

`written: VecDeque<(TurnId, Uuid, QueueEntryId, UserSent note)>`: hand-overs assigned to the CLI and not received. Filled in the lock section that decides
the write.

| On | Effect |
|---|---|
| `result`, `written` empty | the turn ends, idle (today) |
| the first event of the open turn's answer, or its `result`, no receipt seen yet | the entry that opened that turn leaves `written`, received; this happens before the `result` rows |
| `result`, `written` not empty | the turn ends; an entry that opened this very turn returns (receipts known, no `started`); the first other one's turn opens, not interrupted |
| receipt `started` | the entry leaves `written`, whichever turn is open; one that a `result` returned before is received too, and opens its turn again when none is open |
| receipt `cancelled`, or the write failed | the entry leaves; when the open turn is its own, the next entry's turn takes its place, else idle |
| process end | cleared |

## Receipt (new)

`Receipt { uuid, state: Queued | Started | Completed | Cancelled | Other }`, from `{"type":"command_lifecycle","command_uuid","state"}`. An
unknown state is `Other` and changes nothing. An unknown `uuid` changes nothing, but the first receipt sets the process's `receipts` flag and is reported.

## SavedQueue

Entries are `handed` (each `unsure`) and then `queue`. Version 1 when no entry is `unsure`, else version 2, which adds the flag.
Both are read; restored messages are on hold as today.

## View types (`platform/client_api/session_input.rs`)

- `SessionInputView.handed: Option<Vec<HandedView>>`: absent when the daemon does not know this feature; the client then offers none of
  the controls.
- `HandedView { id, text, pictures, when: next | next_pause | turn_end }`. `next` when the open turn is the entry's own (it was written to open it, or
  the turn was opened for it after a `result`) and it has not been received, whatever the other two would say.
  Else `turn_end` when it will not be written during this turn: no receipts,
  a slash command, or behind one.
- `SessionInputView.interrupt_and_send: bool` (M3), left out when false: the daemon announced `send-now/2`.
- `QueuedView.unsure: bool`, left out when false. `QueuedView.between_turns: bool`, left out when false: the message is a slash command.

The daemon wire's `HandedSummary { id, text, attachments: Vec<AttachmentMeta>, when: HandOverTime }` has the same content; the daemon
computes `when` (`Next`, `NextPause` or `TurnEnd`) in `SessionInput::snapshot(receipts, open_turn)`, `open_turn` from `TurnState`. `StructuredInput.interrupt_and_send: bool` is defaulted.
