# Research: stop a turn and edit the queue from the web client

All paths are in this repository as of `849cc14`.

## R1. Where the state comes from

- **Decision**: relay `DaemonMsg::StructuredInput` on the transcript's own conversation: the last one seen before the history goes into
  `transcript_opened`, later ones are pushed.
- **Rationale**: `DaemonState::register` replays each session's input to a new connection before the `Welcome`, under the lock that
  adds the client, and every change is broadcast under the lock that made it. So a conversation sees all of them in order. A queue saved
  before a daemon restart is loaded when the session's events are first read, and broadcast then: before or after the history, both
  are handled.
- **Rejected**: fields on the session row of the snapshot. Queue text would go to every client and every list, and the row is
  polled. **Rejected**: a separate `open_queue` stream: a second conversation per session, with an order against the transcript to solve.

## R2. A late push of an earlier open

- **Decision**: a number per open (`stream`) in `transcript_opened` and in `session_input`.
- **Rationale**: the answer to `open_transcript` and the pushes reach the socket through different queues, so a push of the replaced
  relay can follow the new `opened`. Entries survive that by their `seq` and `raw`; a whole state does not. Opening again with the same
  `raw` is ordinary here (R6).
- **Rejected**: reuse of `raw`: it is equal in that case. **Rejected**: a sequence number from the daemon: a wire change for a problem
  the orchestrator makes and can solve.

## R3. What makes a turn "interrupted"

- **Decision**: a stop was noted (`InterruptAsked`) or the CLI said so (`[Request interrupted by user…]`), and the turn then ended with an
  error result or without a result.
- **Rationale**: the recorded stop (`tests/fixtures/stream-json/interrupt-turn.jsonl`) ends with `subtype: error_during_execution`,
  `is_error: true`. When the turn finishes by itself as the stop arrives, its result is a success: it was answered, and FR-004 asks to
  tell it apart. The note is in the saved history (`saved.rs`), so the mark survives a restart.
- **Rejected**: the note alone, as #941 decided for the desktop view: it would call a finished answer interrupted. **Rejected**: a new
  daemon event: the facts are there. **Rejected**: the mark computed in the client from entries: the note is not an entry, and both
  readers of the history (`read_session`, the transcript) would need the rule.

## R4. An edit made against pictures that changed

- **Decision**: `QueueEdit.pictures: Option<u32>`, compared with the entry's count.
- **Rationale**: no message adds a picture to a waiting entry or reorders them; `SessionInput::edit` only filters. For one entry id,
  equal counts mean equal pictures.
- **Rejected**: the names: two pictures may share one. **Rejected**: a revision per entry: it would also refuse a text edit after
  a text edit, where the last save must win.
- **Older daemons**: the field would be ignored, and a picture the user did not keep could be sent. The orchestrator knows the
  daemon's protocol version (`predates`), so it refuses only the edits at risk.

## R5. Ids after a daemon restart

- **Finding**: `SessionInput` numbers turns and entries from 1 in each daemon run, and restored messages get 1, 2, … again. An edit kept
  open over a restart could name another message.
- **Decision**: the first id of a run is its start time in milliseconds times 1000. That is about 1.8 × 10¹⁵, below 2⁵³, so JSON numbers
  carry it exactly, and a session would need a million entries a second to reach the next run's.
- **Consequence**: the user of such an edit is told the message was sent or removed, keeps the text, and sees the message in the list.
- **Rejected**: comparing the message's old text: two messages can be equal, and it breaks "the last save wins". **Rejected**: saving the
  counters: a file format change, and nothing is saved when **Save terminal history** is off.

## R6. A take-back that gets no answer

- **Decision**: keep the message's text and picture names, open the transcript again, and settle on the first input it brings.
- **Rationale**: the daemon removes the entry before it answers. The take and the later open travel the same link in that order, and the
  daemon handles a take as it reads it, while an open first needs a handshake and the history. So the first input of the later open
  shows the outcome of the take. Decision D4 of the ledger excludes a new service rule.
- **What is no answer**: every failure but `refused` with a `reason`. A link that ends after the take was sent is reported
  `daemon_unreachable`, never a bare `refused`. A time-out is no exception: the queue on screen may be older than the removal, so
  the view opens the transcript again itself, as no reconnect will. An open counts only when it was answered after the loss.
- **Time**: the answer carries the pictures, so a take has 30 s on the orchestrator (`CREATE_DEADLINE`) and 35 s in the client.
- **Meanwhile** the prompt is not sent and its large editor does not open: both work on a copy of the text the message is put after.
- **Across a daemon restart**: restored messages have new ids (R5), so the id alone would read "gone" and the next **Send** would
  repeat the message. The client remembers how many listed messages had the same text and picture names at the press, the taken one
  included. It counts as still queued when its id is listed, or when at least that many equal messages are listed. So an equal
  message that was already waiting does not stand in for the taken one.
- **Residual of the count**: when another window queued an equal message meanwhile, the count is reached, the composer is left
  unchanged and that message is in the list.
- **Residual**: the two are served by different tasks of the daemon, so the order is not a guarantee. An entry delivered in just that
  moment is put in the composer too; the notice says that it may have been sent.
- **Rejected**: comparing with the state on screen at the failure: the removal may not have been pushed yet. **Rejected**: a two-phase take:
  a new service rule for a rare case.

## R7. Showing a very large input

- **Decision**: `AppTextField` with `multiline`, `mono` and a new `readOnly`, in `AppDialog` with a height limit.
- **Rationale**: React Native Web renders it as a `textarea`: one node, native scrolling, selection and keyboard, and the text exactly
  as it is. Permission inputs are one-line JSON, so a list virtualised by line has nothing to virtualise.
- **Rejected**: `AppText`: one layout of megabytes of text inside the page. **Rejected**: chunks with "Show more": the end takes many presses.
  **Rejected**: pretty-printed JSON: the spec asks for the input unchanged.

The card's preview holds up to 64 KiB (`PREVIEW_BYTES`), so only a larger input is cut; the tests raise one of 1 MB.

## R8. Confirmation

- **Decision**: **Remove** asks in `ConfirmDialog`. **Stop** and **Stop the session** do not.
- **Rationale**: R-BTN-2 asks for confirmation of what cannot be undone. A removed message is gone. A stop deletes nothing: the
  conversation and the queue stay and the next message goes on in the same session; the spec's clarification says the same for
  stopping the session. So the plan needs no exception from the design rules.
- **Rejected**: removal with an undo: the daemon cannot put a message back in its place, and that would be a new service rule.

## R9. Turns the agent starts itself

A turn the CLI begins on its own, as when a background command ends (#2995), is `Idle` for the daemon. By the spec's definition a turn
answers a message, so no **Stop** is shown for it. Out of scope here; nothing changes for it.

## R10. Which requests a held task refuses (#2956)

- **Decision**: `release_queue` and `edit_queued` are refused `on_hold` / `waits_for_room`; the other five requests are not.
- **Rationale**: the rule of #2956 is that such a worker is given no input. These two put messages or new text into the session.
  Stopping, removing, taking back and reading give the agent nothing to do.
- **Rejected**: refusing all seven: the user could not stop a turn or clear the queue of a held worker. **Rejected**: refusing only
  `release_queue`: an edit changes what the worker will be told while it is held.

## R11. The audit action of **Stop the session**

- **Decision**: a new action `session.halt`.
- **Rationale**: `end_session` records `session.stop` today. The log must tell a session that was kept from one that was removed.
- **Rejected**: reuse of `session.stop`: the two read the same. **Rejected**: renaming what `end_session` records: it changes the
  meaning of entries already written.

## R12. Room on the desk

- **Decision**: `DESK_CHAT_HEIGHT` stays 304; a turn, its overdue notice, the folded card and an opened list each add their own
  height, which the waiting item above gives, down to its least height. Then the queue list gives way. The transcript's 40 px floor
  stays (contracts/ui.md *Height*).
- **Rationale**: spec.md says a long queue never pushes the composer or the transcript off the screen, and a chat with nothing
  running or waiting keeps the room it had.
- **Rejected**: one raised `DESK_CHAT_HEIGHT` (416): it takes the item's room also while nothing runs. **Rejected**: the transcript
  shrinking to nothing: it breaks that sentence. **Rejected**: the queue in a dialog on the desk: a second presentation of the same
  list, against spec FR-007 (by the composer).

## R13. Unknown input and empty input

- **Decision**: the client holds `SessionInputView | null`; `null` until the first `opened` of a mount and after a `reset`.
- **Rationale**: an empty queue that only means "not heard yet" would mark an open edit `gone` and settle a take-back wrongly.
- **Rejected**: starting from the empty view: exactly that error. **Rejected**: a separate `loaded` flag: it can disagree with the
  value it describes.
