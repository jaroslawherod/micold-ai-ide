# Tasks: Arrow keys step through the composer's input history

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I): each test task is written and seen failing before the task it covers.

Paths are relative to the repository root. "Composer", "history" and "own send" are as in data-model.md
and plan.md, *Design*.

## Phase 1: Setup

None: no new dependency, project file or CI job.

## Phase 2: Foundational

**Purpose**: the pure rules, the mock controls and the browser test every story uses.

- [x] T001 Write failing tests in `apps/client/tests/transcript/inputHistory.test.ts`, the `inputHistory.test.ts` row of plan.md *Test strategy*: which entries qualify (research.md R1: `role` `user`, `kind` `text`, not `truncated`, no `parent_tool_use_id`, not blank, none of the prefixes in spec.md *Terms*; one case per prefix), `/compact` and `/compact ` kept, equal neighbours merged, own sends (R2: over 64 KiB in UTF-8 (`MAX_ENTRY_TEXT`) or listed prefix never added; settled by the first equal entry with a higher `seq` than `after`, oldest first, one entry settles one; later equal own sends take it as `after`; `after` no longer in the list after a reopen; refused one removed), every row of data-model.md *Browsing*, and the first Up (building the history from 5,000 entries holding 1,000 messages, then the step) under 100 ms (SC-004)
- [x] T002 Implement `apps/client/src/features/transcript/inputHistory.ts` (pure, no React, no DOM; uses the generated `ContentEntry`): sent texts, own sends, stepping, until T001 passes (FR-001 to FR-004, FR-006 to FR-008, FR-012)
- [x] T003 [P] Write failing tests in `apps/client/tests/platform/caretLines.test.ts`: empty text is first and last line; caret at 0 is first, at the end is last; a line break before the caret is not first, one after is not last; with no DOM and with no layout (jsdom) only line breaks count
- [x] T004 [P] Write failing tests in `packages/protocol/tests/mock.test.ts` for three mock controls, `addPrompts(session, texts)`, `clearTranscript(session)` (the mock's sessions start with a sent message, so US1-7 needs an empty one) and `refuseNextPrompt()`, and for `sendPrompt` adding the text without `[picture names]`
- [x] T005 Make T004 pass in `packages/protocol/src/mock/index.ts`; `grep` the tests and e2e specs for the `[name]` suffix and update any that expect it
- [x] T006 Write `apps/client/e2e/composer-history.spec.ts` as plan.md *Test strategy* says: every acceptance scenario of US1 to US3 through real key presses (US1-4 with a real `page.reload()` and the same prompts given to the mock before the session opens; US3-6 with a dispatched `keydown` with `isComposing`) plus the two wrapped-text cases of research.md R3; on a fresh mock export (`web:export:mock`) run it in Chromium and see it fail, before T007 and T011
- [x] T007 Implement `apps/client/src/platform/caretLines.ts` as research.md R3: cheap answers first, else a hidden `div` with the field's font, spacing, padding, direction and wrapping properties (`white-space: pre-wrap`), width without borders and scrollbar, holding the text followed by U+200B; Up is true when the character after the caret is on the first character's line, Down when the character before it (the one after, at offset 0 or after a line break) is on the end's line; the `div` is removed at once

**Checkpoint**: the unit and mock tests pass; `composer-history.spec.ts` fails in Chromium.

## Phase 3: Composer tests, all three stories (written first)

The three stories share one key handler, so all its tests are written and seen failing before any of it
is wired. All are in `apps/client/tests/transcript/composerHistory.test.tsx` (`components` project).

- [x] T008 [US1] Write failing tests for acceptance scenarios US1-3, 5, 6, 7; plus: the own send is recalled before its entry arrives and once after it (FR-003), edits from the large editor and the slash command list keep browsing (FR-008), transcript not loaded, disconnected and ended transcripts (spec.md *Edge Cases*)
- [x] T009 [US2] Add failing tests for US2-3 to 8 (US2-5 with line breaks: a restored draft follows FR-005) and arrows while a send is pending (FR-009, FR-010)
- [x] T010 [US3] Add failing tests for US3-1, 3 to 7: the key left to the browser off the first or last line (no `preventDefault`, FR-005), open slash list, recalled `/compact` with the list closed and reopening on retyping (FR-011), composing, modifier keys, selected text; a recalled multi-line message steps on while `untouched` and not after a caret move (FR-006, R4)

## Phase 4: User Story 1 - Recall a sent message and send it again (P1) MVP

**Goal**: Up and Down show sent messages; an edited one can be sent.

**Independent Test**: send "a" and "b", press the arrows, read the field after each press.

- [x] T011 [US1] Implement `apps/client/src/features/transcript/useInputHistory.ts` over `inputHistory.ts`: browsing state, own sends, an effect on `entries` that settles them (R2), reading the caret through `caretLines.ts` from the event's `target` (the `selection` state without a DOM)
- [x] T012 [US1] Wire it into `apps/client/src/features/transcript/Composer.tsx`: an `entries` prop after `connected`; the key branch of plan.md *Keys* between the slash-list branch and `Enter`; showing a text sets `text` and `selection` to its end and clears `terminalRefused` without calling `edit`; `edit` reports the edit and resets `closedFor`; `onSelectionChange` reports the selection; `send` adds the own send at Send and ends browsing on acceptance. The `entries` prop is optional with a stable empty default. Only what T008 needs: busy, refusal and the draft are T014, the caret-line, modifier, selection and `closedFor` rows T015. Small separate edits, the highlight state and `stream.ts` untouched (R7)
- [x] T013 [US1] Pass `state.entries` to `<Composer>` in `apps/client/src/features/transcript/TranscriptView.tsx`

## Phase 5: User Stories 2 and 3 - Draft kept, arrows keep their other jobs (P1)

**Goal**: Down brings back the draft with its pictures; caret movement, selection, the slash command
list and IME work as before.

**Independent Test**: type a draft, press Up then Down, compare; with a three-line draft, Up from the last
line moves the caret and leaves the text.

- [x] T014 [US2] Finish `useInputHistory.ts` and `Composer.tsx` under `apps/client/src/features/transcript/` until T009 passes (draft kept and restored; pictures never touched; no stepping while a send is pending; accepted send drops the draft, a refused one keeps it and removes the own send)
- [x] T015 [US3] Finish the same two files until T010 passes: the caret-line, modifier, selection and composing rows of plan.md *Keys*, and `closedFor` on a shown text

## Phase 6: Shortcut sheet, browser tests, user guide

- [x] T016 [P] Extend `apps/client/tests/navigation/shortcuts.test.ts` with two `composer` rows, `Up` and `Down`, without `match` (R6), and `apps/client/e2e/shortcuts.spec.ts` with the two new row ids; see the unit test fail
- [x] T017 Add the rows to `apps/client/src/features/navigation/shortcuts.ts` and `shortcuts.olderMessage`, `shortcuts.newerMessage` to `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json` (FR-013)
- [x] T018 On a fresh mock export, run `apps/client/e2e/composer-history.spec.ts` with `composer`, `composer-enter`
  and `shortcuts` in Chromium until green (quickstart.md §A)
- [x] T019 [P] Name Up and Down in the Prompt paragraph and the *Keyboard shortcuts* table of `docs/user-guide/web-client.md` (FR-005, FR-013)

## Phase 7: Polish

- [x] T020 Run the quickstart.md §B visual pass in light and dark against the mock export and record the result (no code; done by the close step, in the same PR)

## Dependencies & Execution Order

T001 → T002; T004 → T005 → T006, so `composer-history.spec.ts` is seen failing before T007 and T011; T003 and
T006 → T007; T002 and T007 → T008 → T009 → T010 → T011 → T012 → T013 → T014 → T015 (same files, so in order).
T016 → T017 is independent of the composer work; T018 needs T013, T015 and T017. T019 any time. T020 last.

**Parallel**: T001, T003, T004; T016 and T019.

## Implementation Strategy

US1 is the MVP, but US2 and US3 are also P1 and without them an arrow press loses a draft or breaks
caret movement, so all three ship together: one milestone, one PR, tests first. The run adds no kind job.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). This run has one PR, which
also carries the design documents and the close work.

### M1 — Input history 🎯 MVP

- **Tasks**: T001–T019
- **Deliverable**: in the web composer, Up and Down step through the session's sent messages, keep the draft, and leave caret movement, the slash list and IME alone.
- **Satisfies**: US1 to US3, all acceptance scenarios; FR-001 to FR-013; SC-001 to SC-004
- **Verify**: `pnpm --filter @micold/client test && pnpm --filter @micold/client typecheck && pnpm --filter @micold/client lint && pnpm --filter @micold/client web:export:mock && pnpm --filter @micold/client e2e composer-history composer composer-enter shortcuts --project=chromium`; Firefox and WebKit run in CI, via the existing `run-e2e` label added once the PR is otherwise ready
- **Depends on**: —
- **Tier**: full
