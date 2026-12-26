# Contract: client API and daemon wire

## Requests on `/api/ws`

`daemon` and `session` are in every request.

| `type` | Fields | Answer | Access | Daemon message |
|---|---|---|---|---|
| `stop_turn` | `turn` | `ok` | write | `TurnInterrupt`, then `Ping` |
| `stop_session` | | `ok`; `refused` / `coordinator_session` for a coordinator's own session | write | `SessionStop`, then `Ping` |
| `edit_queued` | `entry`, `text`, `keep: u32[]`, `pictures: u32` | `ok` | write | `QueueEdit` |
| `remove_queued` | `entry` | `ok` | write | `QueueRemove` |
| `take_queued` | `entry` | `queued_taken { text, images: PromptImage[] }` | write | `QueueTake` |
| `release_queue` | | `ok`, also when nothing was held | write | `QueueRelease` |
| `read_permission_input` | `prompt` | `permission_input { text }` | follow | `PermissionInput` |

## Refusals

A reader's write is `forbidden`. An unknown session is `not_found`, a terminal one `refused` / `not_structured`.
Otherwise `refused` with `reason`:

| `reason` | When | The client says |
|---|---|---|
| `queue_gone` | the entry was sent or removed | That message was already sent or removed. |
| `queue_pictures_changed` | the entry has another number of pictures than `pictures` | The pictures of that message changed meanwhile. Check them and save again. |
| `queue_edit_outdated` | an entry with pictures, on a daemon before protocol 134 | This daemon is too old to edit a message with pictures. Update it, or take the message back. |
| `blank_prompt`, `app_handled`, `needs_terminal` | as for `send_prompt` | the existing texts |
| `coordinator_session` | `stop_session` of a coordinator's own session | A coordinator's session is not stopped on its own: another one would take its place. Stop the turn again. |
| `prompt_closed` | the request was answered or withdrawn | That request is no longer waiting for an answer. |
| `on_hold`, `waits_for_room` | `release_queue` or `edit_queued` on a worker whose task is on hold or waits for room (#2956) | as for `send_prompt` |

`daemon_unreachable` also says that the link ended after a queue change was sent: what became of it is not known.

`stop_turn` for a turn that is not open is `ok` and interrupts nothing.

## Pushes and answers

- `transcript_opened` gains `stream: u64` and `input: SessionInputView` (absent when the daemon holds none).
- `session_input { session, stream, input }`: the whole new state, after every change. A client drops one whose `stream` is not that of
  its open, and holds one that came before the answer until it knows the number.
- An entry of `transcript_entries`, `transcript_opened` or `session_content` may carry `interrupted: true`; its `text` is then empty.
  The CLI's own `[Request interrupted by user]` line is not an entry any more.

All fields are additions; a client that does not know them ignores them.

## Daemon wire, protocol 132 → 133

- `ClientMsg::QueueEdit.pictures: Option<u32>`: defaulted, absent is not checked.
- `OperationError.detail` of a refused queue change: `gone`, `pictures_changed`, `blank`, `app_handled`, `needs_terminal`.
- `QUEUE_EDIT_CHECK_PROTOCOL_VERSION = 134`; `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97. No detail, from an older daemon, is the plain
  `refused`.
