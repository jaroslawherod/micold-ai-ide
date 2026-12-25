# Cycle Log: Arrow keys step through the composer's input history

Append only. Newest last. Jest is `pnpm --filter @micold/client test`; single files ran through the same config.

## Baseline

- Jest 2361 of 2361 at 2aa011fb7.

## Cycle 1: U1 to U4 (T001, T002)

- Red: first the missing module; then, over stubs that return their input, 34 of 37 failed on their assertions (`expected ["a"],
  received []`). The 3 that passed ask for nothing to change.
- Green: `inputHistory.ts`, 38 of 38. On the way a test was added first for a refused send whose `after` had moved: sends got an `id`.

## Cycle 2: U6 (T004, T005)

- Red: `control.addPrompts is not a function`, `control.refuseNextPrompt is not a function`, `Received: "look [a.png]"`. No other test or
  spec expected the `[name]` suffix.
- Green: mock.test.ts 35 of 35. `clearTranscript` came later, with its own red (`is not a function`) and green (36 of 36): the mock's
  sessions start with a sent message, so US1-7 had no session to run in.

## Cycle 3: A1 to A3 in the browser, red (T006)

- Red, on a mock export with no composer change: 21 of 21 failed, 20 at the first recalled text (`Expected: "b"`, `Received: ""`).
  The other, US3-4, failed on a wrong assertion of the test itself (`aria-selected` is not rendered on web); rewritten to read the
  highlight through Enter. It guards behaviour that existed before.

## Cycle 4: U5 (T003, T007)

- Red: the missing module `caretLines`.
- Green: 26 of 26. The wrapped lines, which jsdom cannot lay out, are held by `e2e`: see cycle 6.

## Cycle 5: A1 to A3 in the composer (T008 to T015)

- Red: 23 of 27 failed. The 4 that passed are guards of what the arrows did before: no message sent, open command list, IME, Down
  while not browsing.
- Green: 27 of 27. T011 to T015 were written in one step after all of T008 to T010 was red, not in the two steps the tasks name.

## Cycle 6: U7, and the browser green (T016 to T018)

- Red: `Expected value: "olderMessage"`, 2 of 10 failed. Green: 10 of 10, i18n suite green.
- Chromium: `composer-history`, `composer`, `composer-enter`, `shortcuts` 43 of 43. Two faults of the new spec were fixed on the way
  (the mock's greeting counts as a sent message; the second agent session listed is session 11), none of the code.
- Mutation: `caretLines.ts` counting line breaks only fails the 3 wrapped-text tests and no other.
- Jest 2457 of 2457. One earlier run had 1 failure, `settings/daemons.test.tsx` (reconnect), which this change does not touch; it
  passed alone twice and in the next full run.

## Cycle 7: review round 1 of M1 (A-F1, A-F2)

- Red: 5 of 71 failed: a prompt the transcript never shows stayed the newest after a later one's entry (`history`, `composer`), it was
  kept after a reopen, and CR LF was left in a recalled text (`history`, `composer`). The sixth new test, a late entry settling its own
  send, passed before and guards it.
- Green: 71 of 71 (`history`, `composer`); Jest 2463 of 2463; typecheck and lint clean; Chromium 43 of 43 on a fresh mock export.

## Cycle 8: review round 2 of M1 (F1)

- Red: 1 of 43 failed in `history`: a lost prompt sent again kept the later send listed as the newest after its entry came (`Expected: []`,
  received the send with `after` moved).
- Green: `history` 43 of 43; Jest 2470 of 2470 (with `main` merged); typecheck and lint clean; Chromium 43 of 43 on a fresh mock export.

## Cycle 9: red CI in Firefox (FR-005, SC-003)

- Red: CI's Firefox job failed 4 of the spec's 21 tests (US3-1, US3-2, the wrapped draft, US3-7); the same 4 failed in the image of the
  project's Playwright version. A trace of the field showed the arrow moving the caret (13 to 7) and the composer's `selection` prop
  putting it back (`setSelectionRange(13, 13)`); a plain textarea kept the move. New unit test: the reported selection came back as prop.
- Green: `composerHistory` 30 of 30, transcript and platform suites 384 of 384, typecheck and lint clean. `composer-history`, `composer`,
  `composer-enter`, `shortcuts` 43 of 43 in each of Firefox, WebKit and Chromium. No browser test was changed.
