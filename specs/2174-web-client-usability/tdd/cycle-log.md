# TDD cycle log — 2174 web-client-usability

No `tdd/test-list.md` exists for this feature and `.specify/memory/tdd-profile.md` covers only the Rust
stack, so the `speckit.tdd.run` hook could not run as written. The milestone units follow tasks.md's
own test-first order instead (each test task before its implementation task) and record the red here.
Red and green commands run from `apps/client`.

## M1a

### C1 — overlay stack and AppDialog (T001–T004)
- Tests: `tests/platform/dialogStack.test.ts` (7), `tests/components/AppDialog.test.tsx` (4)
- Red: `pnpm test --testPathPatterns "dialogStack|AppDialog"` against stubs (no-op `push`, `AppDialog` rendering null):
  `Expected number of calls: 1 / Received number of calls: 0` … `Tests: 8 failed, 3 passed, 11 total`
- Green: `src/platform/dialogStack.ts`, `src/components/AppDialog.tsx`; `Tests: 11 passed, 11 total`
- Notes: the native test renderer has no `window` events, so component tests press Escape through
  `handleKeyDown` (`tests/support/escape.ts`); a sync `act` there stalled later rerenders, so it is async.

### C2 — one needs-you rule and the triage board (T005, T006, T010, T011)
- Tests: `tests/attention/needsYou.test.ts` (9), `tests/overview/triage.test.ts` (9)
- Red: `pnpm test --testPathPatterns "needsYou|triage"` against stubs (`needsYou` false, empty board):
  `Expected: true / Received: false` … `Tests: 15 failed, 3 passed, 18 total`
- Green: `needsYou` in `src/features/attention/attention.ts` (`attentionSessions` on it),
  `src/features/overview/triage.ts`; `Tests: 18 passed, 18 total`
- Notes: FR-002 widens the attention list to waiting sessions, so two existing tests in
  `tests/attention/attention.test.tsx` changed their fixture (a working session in the pure test;
  waiting sessions idled in the sidebar mock) to keep testing the daemon-flag path. No assertion loosened.

### C3 — pressable triage Overview and the Need-you jump (T007–T009, T012–T014)
- Tests: `tests/overview/Overview.test.tsx` (8), `tests/navigation/statusBar.test.tsx` (5), `e2e/overview.spec.ts` (3)
- Red: `pnpm test --testPathPatterns "overview/Overview.test|statusBar"` on the old Overview and StatusBar:
  `Unable to find an element with testID: triage-counts` / `need-you-jump` … `Tests: 12 failed, 12 total`
- Green: `OverviewCard` (card button behind the content, pressable fixed-height lines), `Overview`
  (counts, groups and cards as keyed siblings of one grid), `StatusBar` `need-you-jump`, wiring in
  `app/(app)/index.tsx`, strings en + pl; `Tests: 13 passed, 13 total`; whole client suite green.
- Notes: two expectations of the new Overview test were wrong about the fixture (every mock card
  holds a waiting, error or working session, so no idle group); corrected before green, and a separate
  case now builds an idle card. `tests/sidebar/latency.test.tsx` scoped to the tree rows, since the
  attention list above them now lists waiting sessions (FR-002). The e2e spec was written after the
  components (test-after) and ran green in Chromium (Chrome for Testing 158); Firefox and WebKit
  browsers cannot be downloaded in this container.

### C4 — Escape on every dialog (T015, T018, T019)
- Tests: `tests/session/dialogsEscape.test.tsx` (17: Escape closes each of 10 dialogs and the Side by
  side dialog; 6 busy dialogs stay open)
- Red: `pnpm test --testPathPatterns "dialogsEscape"` before the migration:
  `Expected: true / Received: false` (Escape not taken) … `Tests: 11 failed, 6 passed, 17 total`
  (the 6 busy cases passed on red, as Escape did nothing at all; they guard the busy path after it.)
- Green: the 11 dialogs render through `AppDialog` with `busy`; the field-level Escape handlers in
  `QuickSwitcher.tsx` and `LargeEditor.tsx` removed; `Tests: 929 passed, 929 total` (whole client).
- Notes: three existing tests asserted the replaced behaviour and changed with it: the switcher and
  large-editor tests press Escape through the overlay stack instead of the field, and `home.test.tsx`
  reads "Need you" from `need-you-jump`, counting waiting sessions too (FR-002; it asserted the old
  attention-only count, the bug the issue reports).
