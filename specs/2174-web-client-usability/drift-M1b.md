# Plan drift, M1b

| Path | Reason |
|---|---|
| `apps/client/app/(app)/index.tsx` | FR-027: in the wide layout an open session is no longer wrapped in the pane's `ScrollView`, so the transcript scrolls in its own view and the composer stays at the pane's bottom. The Overview and Changes still scroll as a whole. |
| `apps/client/src/features/session/TerminalPanes.tsx` | The panes row takes the pane's height (`flex: 1`) now that the session is not in a scroll view, so the framed terminal fills it (T030). |
| `apps/client/src/features/terminal/paste.tsx` | New: Paste moved to the session header (T030) while the clipboard read and the write stay in the terminal view; the view registers its paste per session, and `TerminalPasteAction` in the header calls the open session's. |
| `apps/client/tests/support/terminal.tsx` | Test helper: the xterm fake and the terminal mount, moved out of `tests/session/TerminalView.test.tsx` so `tests/terminal/placeholder.test.tsx` shares them (no copy). The mount renders the header's Paste action beside the view, so the existing paste tests still press "Paste". |
| `apps/client/tests/session/TerminalView.test.tsx` | Uses the support helper above; assertions unchanged. |
| `apps/client/tests/transcript/TranscriptView.test.tsx` | The effort switch and its Polish check go through the chip's menu (T029, FR-028) instead of the removed segmented buttons; same calls and labels asserted. |
| `apps/client/tests/changes/ChangesView.test.tsx`, `ChangesViewRefresh.test.tsx`, `PrSource.test.tsx`, `ReviewDrawer.test.tsx` | FR-030: the view opens on its first file. Tests that pressed the first row right after opening no longer do (it is already open); expectations of "Select a file" on open now expect the first file's diff; diff-call indices shift by the opening read. No assertion was dropped: each now checks the first-file selection instead. |
| `apps/client/e2e/stack/structured.spec.ts` | The real-stack effort test picks the level from the chip's menu (FR-028). Not run here (needs the stack). |

## Narrow layout

FR-027's pinned composer holds from 600 px. Below it the home route is still one scrolling page
(sidebar above the pane), so the composer follows the transcript there, as before. M3b's phone levels
(T074–T096, FR-005) give the session its own level, where the same layout pins it. The user guide says
so.

## Test order

T026 and T032 (e2e) were written before the implementation but not run red: the mock build has to be
exported to run them. Their behaviours' red runs are the jest tests of T024, T025 and T031
(`tdd/cycle-log.md` M1b C1–C4). They ran green in Chromium only (Firefox and WebKit cannot be
downloaded in this container).

## Review A M1b round 1 fixes

| File | Change |
|---|---|
| `apps/client/src/features/changes/ChangesView.tsx`, `apps/client/app/(app)/index.tsx` | F1: the list and diff sit side by side when the Changes **pane** is 600 px or more (`width` prop, the pane's estimated width), not the window: beside the 300 px sidebar a 600–947 px window leaves the diff too narrow. FR-030's "from 600 px up" read as the pane's width (ledger D17). |
| `apps/client/src/features/transcript/followBottom.ts` (new), `TranscriptView.tsx`, `Composer.tsx` | F2: the transcript follows its newest entry until the user scrolls up, and again after a send (`Composer.onSend`). |
| `apps/client/app/(app)/index.tsx`, `TranscriptView.tsx` | F3: an open session gets at least 600 px (`MIN_SESSION_HEIGHT`) before its pane scrolls as a whole, so a terminal's 320 px minimum and the composer are never cut off; the composer sits in its own scroll view that shrinks when pictures, the command list or alerts make it taller than the pane, the transcript keeping 96 px. |
| `apps/client/src/components/ChoiceChip.tsx` | F4: after a pick the focus returns to the chip once it is enabled again, unless the user moved it. |
| `apps/client/src/features/terminal/paste.tsx`, `TerminalPanes.tsx` | F5: Paste shows only while a terminal view registered its paste (none on native); the companion pane in split view has its own Paste. |
| `apps/client/src/features/terminal/TerminalView.web.tsx` | F6: a stream `clear` shows "No output yet" again until new output; a new stream starts at "Connecting…". |
| `apps/client/e2e/composer.spec.ts` | F2/F3 browser checks: the transcript is at its end after a send; at 1280×420 the session pane scrolls and Send can be reached. |

The review-fix tests (`followBottom.test.tsx`, the pane-width and reset cases, the Paste registry cases, the two e2e checks) were written with their fixes, not run red first; the cycle log has no entry for them. F4 (focus back to the chip once enabled) has no automated test: the native test renderer does not model focus.
