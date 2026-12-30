# Contracts: 2904

## Client API (`crates/micold-core/src/platform/client_api/messages.rs`)

- `TaskRow.slot_released: bool` (new, absent when false): the item gave its slot up because its worker is dead. `holds_slot` is false
  then. An item that waits for its slot after that has `waits_since` and `waiting: { cause: "phase" }`, as after a hold.
- Restart: the existing `start_worker_session { unit }`. Refusals it has: `on_hold`, `waits_for_room`, not found, not kept, and those of the
  daemon. No new request.
- Generated TypeScript types and the test vectors (`tests/client_api_vectors.rs`) change with the field.

## Coordinator tools (`list_queue`)

- A task: `slot_released: true` for a released item.
- `phases.<phase>.released`: how many, beside `paused` and `on_hold`. `n` leaves them out.

## Messages

| Event | Change |
|---|---|
| `capacity_free` and the news that a phase is open | also for a slot that was taken back (FR-004) |
| `item_unblocked` | gains `still_blocked`: the causes that are left (FR-010); one per worker that runs again |
| `worker_unreachable`, `worker_back` | unchanged; no message for the mark of a shared daemon (FR-018) |

## The card (`apps/client/src/features/coordination`)

Rules of `docs/development/ui-design-rules.md`: R-CARD-1, R-MENU-1, R-BTN-2, R-STATE-2, R-STATE-3, R-COLOR-2, R-COLOR-4, R-TYPE-2, R-ICON-1,
R-ICON-2, R-SPACE-1, R-SPACE-3. No deviation.

- **Released**: a muted `Mark` after the marks of `blocks`: "Holds no place".
- **Restart worker**: in the `OverflowMenu`, after *Open worker*, outside the condition for the coordinator's own tasks. Shown when the user may
  change the board, the item is open and not on hold, and `blocks` has `worker_failed` or `worker_stopped`. No icon, no dialog.
- **On its way**: `AppLoading` with "Restarting the worker…" on the card, the entry disabled. A `useRequest` of its own.
- **Failed**: `AppText role="caption" tone="danger" accessibilityRole="alert"` with the reason, until the next try or until the mark is gone.
- **Column header**: "{n} without a place" (`labelMedium`), only above 0. `boardOf` counts `released` apart from `paused`, and the empty check of
  `BoardColumn` includes it.
- Every text is in `en.json` and `pl.json`; the Polish count has `one`, `few`, `many` and `other`.
- The state of a restart is kept above `BoardItem`, by task, because a change of the phase on a phone unmounts the card.
