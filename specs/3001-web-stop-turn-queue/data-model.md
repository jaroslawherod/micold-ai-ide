# Data model: stop a turn and edit the queue

## On the client's socket (`client_api/session_input.rs`, generated into `packages/protocol`)

**SessionInputView**

| Field | Type | Rule |
|---|---|---|
| `turn` | `TurnView` | from `TurnPhase` |
| `hold` | bool | the daemon's hold |
| `queue` | `QueuedView[]` | delivery order |

**TurnView**, tagged by `phase`: `not_running` · `idle` · `busy { turn: u64, stop: StopView }`

**StopView**: `none` · `asked` · `overdue`

**QueuedView**: `id: u64`, `text` (whole), `pictures: { name, size }[]`. Never picture bytes.

`ContentEntry.interrupted: bool` (absent when false): a turn outcome that a stop made. Only with `turn_end`.

An `opened` without `input` means `{ turn: not_running, hold: false, queue: [] }`.

## In the daemon

| Type | Change |
|---|---|
| `SessionInput` | `starting_at(first)`, `restored(messages, first)`: ids of turns and entries count from `first` |
| `SessionInput::edit(id, text, keep, expected: Option<u32>)` | checks in order: `Gone`, `PicturesChanged`, `Blank` |
| `QueueRefusal` | `+ PicturesChanged`; `name()`: `gone`, `pictures_changed`, `blank`, or the message refusal's own name |
| `ClientMsg::QueueEdit` | `+ pictures: Option<u32>`, `#[serde(default)]` |

The command check (`refuse_app_handled`) runs after `Gone` and before the others. States and transitions of the turn, the queue
and the hold are those of specs/941-structured-prompt-input/data-model.md.

## In the client

**Input** (`stream.ts`): `input: SessionInputView | null`. `null` is *unknown*: before the first `opened` of a mount and after a
`reset`. An `opened` without `input` stores the empty view above. A reconnect keeps the last one, with the controls disabled.
Nothing is concluded from an input unless it is not `null` and the transcript is `live`: no `gone`, no settlement, no hold wording.
While it is `null`, an open edit still shows its form, with **Save** disabled.

**Shown hold** (`queue.ts`): the queue is on hold when `hold` or the phase is `not_running`. **Send queued** is offered only when it is
on hold, not empty, and the phase is not `not_running`.

**Edit** (draft `queue-edit:<session>`): `{ entry, text, pictures: name[], kept: bool[], notice }`

| State | Entered by | Save | Leaves by |
|---|---|---|---|
| editing | **Edit**; text and pictures as listed then, all kept | sends `keep` = kept indexes and `pictures` = their number; disabled when nothing would be left or for a terminal-only command (with the reason) | saved, or **Cancel** |
| saving | **Save** | disabled | answered: closed; refused or failed: below |
| gone | `queue_gone`, or a known input of a live transcript does not list the entry | disabled; the notice says it was already sent or removed | **Discard**; the text stays selectable |
| rebased | `queue_pictures_changed` | as editing, now against the entry's listed pictures, all kept; the notice says why, the text is kept | saved, or **Cancel** |
| failed | any other refusal or failure | as editing; the reason is shown | saved, or **Cancel** |

A change made in another window while editing changes the list, never the form.

**Take back** (draft `queue-take:<session>`): `none` → `asking { entry, text, pictures: name[], equal: number }` (`equal`: how many listed entries had this text and these picture names at the press, the taken one included) → answered: into the composer, `none`;
refused `queue_gone`: notice, `none`; no answer: `lost { reason, opened }` (`opened`: the newest open then), the view opens the transcript again when it is still live → first input of a later open: still queued: `none`; else: text
into the composer, notice naming `pictures`, `none`.

*Still queued*: an entry has the id `entry`, or at least `equal` entries have the same text and the same picture names in order.
The second form finds the message after a daemon restart, which gives restored messages new ids (R5, R6).

Into the composer: text appended to the draft (after a blank line when there is one), pictures appended. The limits are checked by
**Send**, as today. Available only when both drafts are empty and no take-back is in progress. While one is, **Send** and the large editor are disabled. An answer whose record is gone (the user signed out) is dropped.

**Full input** (component state of the card's dialog): `loading` → `shown { text }`; `closed` (`prompt_closed`); `failed` → **Try again**.
