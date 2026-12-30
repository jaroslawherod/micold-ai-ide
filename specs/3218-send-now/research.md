# Research: "Send now" for messages waiting for a busy worker

Probes ran on Claude Code 2.1.358 with the daemon's argv (`structured_args`) plus `--permission-prompt-tool stdio`,
against a local stub of the model API (`ANTHROPIC_BASE_URL`, dummy key, throwaway `HOME`). The stub shows what the CLI
sends the model and when; it does not show how a real model answers. No other CLI version was probed.

## Probes

| # | Input | Observed |
|---|---|---|
| S-1 | Text, text and picture messages, each with a `uuid`, during a shell command | `{"type":"command_lifecycle","command_uuid":…,"state":"queued"}` at once. After the command's `tool_result`, `started` for each, in order, before the next model request; that request holds each as its own text block, the picture included. `completed` before the turn's `result`. One `result` |
| S-2 | The same without a `uuid` | Reaches the model at the same point; no `command_lifecycle` line, so nothing tells the daemon |
| S-3 | Two commands started together | `started` only after the last of them returned |
| S-4 | During a foreground subagent that runs two commands | `started` only after the subagent returned; the subagent never got the message |
| S-5 | Two messages while the model writes its last text (no command follows) | `result`, then `started` for both, then **one** new turn that holds both, with one `result` |
| S-6 | `/compact`, `/mycmd`, `/nosuch` and a plain message during a command | The plain one was `started` after the command; the three waited for the turn's end, then ran in order, each in its own turn |
| S-7 | ` /mycmd` (leading space), `/home/x/file is broken`, `! echo`, `# memo`, `/mycmd` with a picture, a second line that starts with `/` | The first two waited for the turn's end. The others were received during the turn as plain text, `/mycmd` with a picture too |
| S-8 | Two messages handed over, then `interrupt` during a command | `control_response` with `still_queued: [both uuids]`, the interrupted turn's `result`, `cancelled` for its message, then `started` for both and one new turn with both |
| S-9 | `interrupt` and then a message, written together | `still_queued: []`; the message started the next turn |
| S-10 | `interrupt` with no turn open, then a message | Success, no effect; the message ran normally |
| S-11 | A message while a permission request waits, then `interrupt` | The request is withdrawn (`control_cancel_request`), then as S-8 |
| S-12 | `interrupt` while the model streams, and with a command that ignores INT and TERM | As S-8, at once in both cases |
| S-13 | The same `uuid` written again, during the turn and after it | Dropped silently: the model got it once |
| S-14 | The process killed with a message handed over | Only `queued` was seen for it; the model never got it |
| S-15 | A message that opens a turn, twice in one process (with `--include-partial-messages`) | `queued`, then `started`, then the turn's `init` and the answer, then `result`, then `completed`: the receipt is there before any event of the answer, and the first `queued` line only after the first write |

S-13's silent drop means a message sent again after FR-017 needs a **new** `uuid`.

## R1. How the daemon learns that a message was received

- **Decision**: every user message line carries a `uuid`, and `command_lifecycle` `started` for it is the receipt. The
  stdout reader emits the `UserSent` note at that point, so the transcript holds the message where the worker got it.
- **Rejected**: `--replay-user-messages`: it repeats every picture's base64 on stdout (941 R3).
- **Rejected**: taking the next `tool_result` as the receipt. S-3, S-4 and S-6 each show a `tool_result` after which the
  message was not received.
- **Rejected**: reading the CLI's own transcript file (`queue-operation`, `absorbed_mid_turn`): a second, undocumented
  source for what stdout already says.

## R2. An agent that gives no receipt

- **Decision**: a message is written during a turn only when this process has already sent a `command_lifecycle` line
  (the turn's own message gives `queued` and `started`). Otherwise the daemon keeps the handed-over message and delivers
  it when the turn ends, before any waiting one. The same holds for a backend without the ability, ACP (Antigravity)
  included: its behaviour for a message during a turn was not probed.
- **Rejected**: writing it anyway and assuming receipt: FR-017 could then not tell received from lost.
- **Decision**: a handed-over message that opens a turn, while no receipt has been seen, counts as received when the
  agent begins to answer (or at the turn's `result`).
- **Decision** (user): until a turn-opening hand-over is received, the view gives it `when: next`, it offers no
  **Interrupt and send now**, and an `interrupt_and_send` that names it with that turn answers `ok` and interrupts
  nothing (FR-011). Else it would read "after its current turn" during its own turn, and the interrupt would end the
  turn that delivers it while the message counts as received.
- **Rejected**: counting it received once it is written: a process's first turn is written before any receipt line can
  arrive, so a CLI that dies then (S-14) would lose it.

## R3. Two kinds of handed-over message

- **Decision**: `SessionInput` gets a second list, `handed`, before the queue. Each entry is `Kept` (the daemon has it)
  or `Written` (the CLI has it). One step function runs at the end of every lock section, beside `pump`:
  - turn idle, first entry `Kept`: deliver it as the next turn, whether or not the queue is on hold;
  - turn open, no interrupt pending, receipts supported, not a slash command, and every entry before it `Written`:
    write it;
  - otherwise it stays `Kept`. A waiting message is delivered only when `handed` is empty.
- An entry leaves `handed` on its receipt or, from an agent that has given none, on the answer to the turn it opened (R2). On process end and process start, all of `handed`
  goes back to the queue's head in order, on hold, each marked as possibly not received.
- **Rejected**: writing everything to the CLI and using its queue alone: S-6 lets a plain message overtake a slash
  command, against FR-006's order.

## R4. Interrupt and send now

- **Decision**: put the message in `handed` as `Kept`, then ask for the interrupt exactly as **Stop** does, which holds
  the queue (user decision, FR-015). The step function delivers the message once the interrupted turn ends. A message
  that is already `Written` needs only the interrupt (S-8).
- **Rejected**: writing the message before the interrupt: a pause between the two lets the interrupted turn absorb it,
  and the worker then stops without answering it.
- **Rejected**: writing it right after the interrupt. S-9 shows that it works, but a slash command and the order behind
  earlier handed-over messages still need `Kept`, so it would be a second path for the same result.
- The request names the turn and the entry. Another turn: refused, nothing interrupted, hold unchanged (FR-014). Entry
  already received: refused as gone, nothing interrupted.
- **Remaining race**: with a `Written` message the CLI starts its next turn by itself (S-5). An interrupt written after
  the CLI ended the turn, but before the daemon read that `result`, reaches the new turn. The daemon cannot see this
  beforehand; the window is the time a line spends in the pipe. The same now applies to **Stop**.

## R5. Turns the CLI starts by itself

- **Decision**: each entry gets a `TurnId` when it is written, and `TurnState` knows the `Written` ones. On a `result`
  with some left, the reader opens the first one's turn in the same section that closed the old one, so the state is
  never idle in between and `pump` cannot send a waiting message beside it. Later entries `started` in that turn only
  leave the list (S-5: one turn, one `result`).
- A `Written` entry that is `cancelled` without `started` goes back to the queue as in FR-017, and a turn opened for it
  alone is closed, or the session would stay busy for ever. This case was not observed; the full list of states is not
  known (observed: `queued`, `started`, `completed`, `cancelled`).
- **Write order**: lines are written off the state lock, so two writers can swap. A hand-over waits, as `write_interrupt`
  does today, until the message before it (the open turn's own, or the previous hand-over) was written or failed.
  `write_interrupt`'s check `written == Some(turn)` must accept a later written turn.

## R6. Messages the agent takes only between turns (FR-008)

- **Decision**: a message whose text, without leading white space, starts with `/`. It is refused for **Send now**
  during a turn whether or not it has pictures, because the CLI takes `/mycmd` with a picture as plain text (S-7).
  This also refuses `/home/x/file is broken`, which the CLI itself holds until the turn's end.
- **Rejected**: matching the reported command list: S-6 holds `/nosuch` back too.

## R7. Saving

- **Decision**: `.queue` keeps the handed-over messages before the waiting ones, each marked as possibly not received.
  Version 1 is still read, and still written when no entry is marked; version 2 adds the mark.
- **Rejected**: always writing version 2: an older daemon treats an unknown version as damaged and drops the queue.

## R8. The wire

- **Decision**: a new capability `send-now/1`, and `handed` as a defaulted field of `StructuredInput` that is absent from an older daemon. The
  client reads its absence as "not offered", so one field carries the state and the support. `interrupt_and_send` ships later, so it has its own capability
  `send-now/2` and its own flag in the state.
- **Rejected**: a handed-over flag on the queue's entries: a client or an edit path that does not know it would treat the message as
  editable.
- **Rejected**: one request per message for **Send all now**: a turn that ends between two of them would let a waiting message in between.

## R9. A second press

- **Decision**: the last 64 entries that were received after a send now are remembered, and a repeated `send_now` for one is `ok`. Without it,
  the slower of two windows sees "already sent" for a message that both sent now (User Story 4, scenario 3).
- **Rejected**: `ok` for every unknown entry: a message removed in another window must be reported (scenario 4).

## R10. Where the interrupt stands in the view

- **Decision**: a worded item in the row's menu (FR-011 asks for words and distance from **Send now**).
- **Rejected**: a fifth icon on the row: its meaning is not readable, it sits beside **Send now**, and it does not fit at 390 px.

What the model does with a message received during a turn is the model's; the CLI wraps it with a note that the user sent it while the
agent was working.
