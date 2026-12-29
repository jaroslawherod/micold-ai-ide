# Contract: the queue card

Extends `specs/3001-web-stop-turn-queue/contracts/ui.md`. Rule ids are those of `docs/development/ui-design-rules.md`.

## Layout

One card with one heading (R-CARD-1), above the composer, order: heading row, hold hint, list. The list holds the handed-over group, a
divider (R-LIST-1), then the waiting messages. The list scrolls inside the card's existing maximum height.

- Heading row: title, hold pill, **Send all now** and **Send queued**; the buttons wrap. **Send all now** is `AppButton compact`, tonal
  when alone, text when **Send queued** is beside it. The composer's Send stays the only primary (R-PRIN-3).
- With only handed-over messages the title is `queue.handedTitle`, and there is no hold pill.
- In the folded card of a short window, **Send all now** is shown once the card is opened.

## Rows

| Row | Wide card (from 600 px of its own width) | Narrow card |
|---|---|---|
| waiting | **Send now** (`IconAction`, `send-outline`), edit, take back, remove, `⋮` | **Send now**, `⋮` with edit, take back, remove |
| handed over | `⋮` | `⋮` |

`⋮` (`OverflowMenu`) holds **Interrupt and send now**, last, after a divider, destructive, in words (R-MENU-1, R-BTN-1). Without a turn in
progress, and on a handed-over message with `when: next`, that item is absent, and so is an empty menu. Every control names its message. Touch targets are at least 40 px (R-DENS-1).

This replaces 3001's rule that a phone keeps the three icons on the row: five targets do not fit beside the text at 390 px.

## States and texts (English; `pl.json` gets the same keys)

| State | Shown |
|---|---|
| handed over, `next_pause`, a command runs | "The worker receives this when its current command finishes." |
| handed over, `next_pause`, none runs | "The worker receives this at its next pause." |
| handed over, `next` (the open turn is its own, not yet received) | "The worker receives this next."; no **Interrupt and send now** item |
| handed over, a stop was asked, or no turn is open | "The worker receives this next." |
| handed over, `turn_end` | "The worker receives this after its current turn." |
| waiting, slash command, turn open | no **Send now**; "This command can only be sent between turns." |
| waiting, `unsure` | `alert-outline` in `warning` and "The worker may not have received this message." (R-COLOR-4) |
| request on its way | the row's controls disabled; **Send all now** disabled for its own request; no spinner (R-STATE-2) |
| refused | the card's existing notice, with the text of [client-api.md](client-api.md) (R-STATE-3); the message stays |
| disconnected, or the transcript not live | every control disabled |
| older daemon (`handed` absent), reader | none of the three controls; a reader sees both groups and all sentences |
| daemon of M1 or M2 (`handed` present, `interrupt_and_send` absent) | no **Interrupt and send now** item |
| the message is edited in this window | the edit form in its place, without these controls; **Send all now** disabled with `queue.editBusy` |
| edited in another window | the save says `queue.gone`; the typed text stays |
| on hold | the hint reads "The waiting messages are not sent until you press Send queued." |
| nothing waiting or handed over | no card |

The sentence stands once above consecutive handed-over messages that share it. "A command runs" is: a tool card of the main agent has no
result yet and no permission request waits. **Send now** is offered with a turn open, or with the queue on hold; **Send all now** with a turn
open and two or more waiting messages.

## Dialog

`ConfirmDialog`, destructive, mounted outside the card (R-DIALOG-1, R-BTN-2). Cancel is the default.

- Title: "Interrupt and send now"
- Body: "The command or subagent that runs now is cancelled, and its unfinished work may be lost." With a permission request or question
  waiting: "The request that waits for your answer is withdrawn."
- Confirm: "Interrupt and send". It sends the turn that was open when the dialog opened.
- `turn_ended`: the dialog closes and the card's notice says so, also when the card is otherwise empty.

## Access (FR-025)

- The group's sentence is a polite live region, so a screen reader hears the hand-over.
- After **Send now** or a confirmed interrupt, focus goes to the next waiting row's first control, else to the composer; after **Send all
  now**, to the composer; after cancel, back to the menu button.
- Colour is never the only sign: the groups differ by sentence, the mark by icon and words.
