# Contract: the view

Rules: [docs/development/ui-design-rules.md](../../../docs/development/ui-design-rules.md). Picture:
[../mockups/turn-and-queue.html](../mockups/turn-and-queue.html). No deviation from the rules is needed (research R8).

## Layout

**Changed by #3030** (its ledger D17; one message box): **Stop** and "Stopping…" are in the message box's row beside **Send**, not on a
line of their own; the queue card, the overdue notice and a failed stop stay above the box, as wide as it. The rows, texts, access and
the order of what gives way below hold; the numbers are those of `theme/layout.ts` and `specs/3030-desk-bottom/research.md` R3.

One column of `COLUMN_WIDTH` under the transcript: queue card, turn strip, composer (`#principles` R-PRIN-2), `spacing.md` apart
(`#spacing-scale` R-SPACE-1 to 3). **Send** stays the one primary (R-PRIN-3).

| Part | Primitives | Tokens and rules |
|---|---|---|
| Turn strip | a row: caption, `AppButton` tonal `stop-circle-outline` | gap `sm`; `#buttons` R-BTN-1; flat, R-ELEV-1 |
| Overdue notice | `AppCard status="warning"`, `AppIcon alert-outline`, `AppText`, two `AppButton`s | not `AppBanner`: R-BANNER-1 allows one action. "Stop the session" text, then "Stop again" tonal (R-BTN-2) |
| Queue card | `AppCard`, `AppText role="heading"`, `AppPill tone="warning"` with `pause`, `AppButton` tonal, `FoldToggle` | `#cards` R-CARD-1; `#colour-roles` R-COLOR-2, R-COLOR-4: a word with the colour |
| Row | `AppListRow` title, `subtitle` = picture names, `trailing` = `IconAction` × 3: `pencil-outline`, `undo-variant`, `trash-can-outline` | `#lists` R-LIST-1; `#density` R-DENS-1; `#iconography` R-ICON-2 |
| Edit | in the row's place: `AppTextField multiline autoFocus`, `PictureChips`, Cancel text, Save tonal | `#inputs` R-INPUT-1; `#chips` R-CHIP-1; no card in a card |
| Interrupted | the existing `Marker` with `stop-circle-outline`, 16 px | neutral: it is not an error |
| Cut input | `AppText` caption muted, `AppButton` text | below the preview |
| Full input | `AppDialog`, `AppTextField multiline mono readOnly`, Close text | `#dialogs` R-DIALOG-1 |
| Failures | `AppBanner tone="error"` above the block; notices `info` or `warning` | `#empty-loading-and-error-states` R-STATE-3 |

`PictureChips` is the composer's chip row, moved out of `Composer.tsx` and used by both (Principle VIII), with `shape.small`.

**Height**: `QUEUE_MAX_HEIGHT` = 200 px in `theme/layout.ts`; the list scrolls inside the card. While a message is edited the limit is
`QUEUE_EDIT_MAX_HEIGHT` = 320 px and the form is scrolled to the top of the list, so that Save and Cancel are in view. The card gives way before the composer
does. When the view is `tight` (the desk on a phone) the card starts folded to its header; `FoldToggle` opens it, at most 96 px of list.
The transcript keeps its floor in every state: `TRANSCRIPT_MIN_HEIGHT_TIGHT` (40) and `TRANSCRIPT_MIN_HEIGHT` (96) in
`TranscriptView.tsx` do not change; only while a message is edited does it give way to the form (#3030). What changes is that the queue list's wrapper takes `flexShrink: 1, minHeight: 0` and scrolls
in what is left. On the desk under a waiting item, the chat
keeps its `DESK_CHAT_HEIGHT` (304) while nothing runs or waits; a turn, its overdue notice, the folded card and an opened list each
add their own height (`theme/layout.ts`), which the item above gives, down to `DESK_ITEM_MIN_HEIGHT`. There the count is the fold
toggle, so the folded header is one row, with the reason under it when the agent does not run (`QUEUE_HOLD_REASON_HEIGHT`), and the overdue notice stands in the place of the folded card until the turn ends. When
even so the view is under 300 px (667 px height under a waiting item) it leaves out its own header and the notice's second sentence, sets its parts `spacing.xs` apart and shows one line of the prompt field, so that Send stays in view,
and the opened list has no height left: it shows once the item is answered. The transcript's line and the prompt never give way.

`geometry.spec.ts` and, for the desk, `desk.spec.ts` pin: transcript and composer whole in view with 20 waiting messages at 1280 and 390 px; on the desk at 390 px,
also at 667 px height, the composer and at least 40 px of transcript in view with the strip and the folded card, with the card
opened, and with the overdue notice. Should 667 px not hold one of these, the same pull request narrows the *Very long messages and
long queues* edge case of spec.md and the desk claim of plan.md to what holds, and the pull request body says so.

**Narrow** (below `BREAKPOINT`): rows keep one line of text and all three actions; header and notice buttons wrap.

## States and texts (English; `pl.json` gets the same keys)

| Key | Text | Shown |
|---|---|---|
| `turn.stop` | Stop | a turn is in progress |
| `turn.stopping` | Stopping… | from the press, and in every window while the stop is asked for |
| `turn.stopOverdue` | The turn has not stopped yet. | overdue |
| `turn.stopAgain` / `turn.stopSession` | Stop again / Stop the session | overdue; the second and the hint not in a coordinator's own session |
| `turn.stopSessionHint` | The conversation and the waiting messages are kept; your next message starts the agent again. | overdue |
| `turn.stopFailed` | The turn was not stopped. | with the error's text |
| `transcript.interrupted` | The turn was stopped before it finished. | an `interrupted` entry, in place of its text and of "The agent stopped…" |
| `queue.title` | {count, plural, one {# message waits} other {# messages wait}} | queue not empty |
| `queue.onHold` | On hold | on hold |
| `queue.holdHint` | None of these is sent until you press Send queued. | on hold, agent running |
| `queue.holdStopped` | The agent is not running, so these cannot be sent yet. Send a message to start it again. | on hold, agent not running |
| `queue.send` | Send queued | on hold, agent running |
| `queue.edit` / `queue.takeBack` / `queue.remove` | Edit message / Take back into the prompt / Remove message | each row; the label names the start of the text |
| `queue.takeBackBlocked` | To take a message back, empty the prompt first. | the composer holds a draft; also as `disabledReason` |
| `queue.removeConfirm` | Remove this message? It will not be sent. | dialog |
| `queue.gone` | That message was already sent or removed. | a refused action |
| `queue.editGone` | This message was already sent or removed, so it can no longer be edited. Your text is still here. | edit, gone |
| `queue.taken` | No answer came, so the message was put back here. It may have been sent already. {pictures} | take-back settled; names the lost pictures |
| `permission.cut` / `permission.showAll` | The input is cut. / Show all of it | `input_truncated`, not a question, `resolution === null` |
| `permission.closed` / `permission.loadFailed` | the texts of `prompt_closed` / The whole input could not be loaded. The preview is cut. | dialog |

A resolved card keeps its preview, ending "…", and the line that says how it ended: no caption and no **Show all of it**, as the
service holds the input only while the request waits. A dialog open when it resolves keeps the text it has loaded.

An interrupted entry that also has `cli_exited` shows the interrupted text only.

A reader sees the card with title, hold and rows, no controls and no sentence that names one (`queue.holdHint` is left out;
`queue.holdStopped` becomes "The agent is not running."), the marks, and the cut request with **Show all of it**. While disconnected
every control is disabled; the banner above the transcript says why.

## Access (FR-021)

- All controls are buttons in tab order: queue, then strip, then composer. No new shortcut.
- "Stopping…", the overdue notice, the hold and the notices are polite live regions; failures are alerts.
- Focus: a stop and **Send queued** go away, so they give it to the composer; **Edit** puts it in the field; Save and Cancel give it back to the row's **Edit**; after a removal it goes to the next row's
  **Edit**, else to the composer; a closed dialog gives it back to what opened it (`useReturnFocus`).
- Row labels name their message, so a screen reader can tell equal buttons apart. Message text is shown with its own direction.
