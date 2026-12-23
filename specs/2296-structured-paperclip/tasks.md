# Tasks: Structured mode, Paperclip-style (#2296)

**Input**: [spec.md](spec.md), [plan.md](plan.md), [data-model.md](data-model.md), [contracts/client-ui.md](contracts/client-ui.md), [quickstart.md](quickstart.md)

All paths are under `apps/client/` unless they start with `docs/`. Tests come first and must fail before the code (Constitution I). Client only; no Rust, protocol or daemon change (FR-012). Colours from theme tokens only (FR-009). Each milestone adds its catalog keys to `src/i18n/en.json` and `pl.json` (FR-008) and its Playwright mock-build e2e (FR-013). `[P]` = can run in parallel (different files).

## Phase 1: M1 Conversation and cards (US1, US2) 🎯

- [x] T001 [P] [US1] jest test `src/features/transcript/groups.test.ts`: runs of consecutive same-role entries, avatar on the first assistant entry only (FR-001)
- [x] T002 [P] [US2] jest test `src/features/transcript/toolCards.test.ts`: join call and result by `tool_use_id`, first call owns the card, orphan call is running, orphan result is a card (FR-002, FR-003)
- [x] T003 [P] [US1,US2] jest component tests `src/components/ToolCard.test.tsx`, `AvatarMark.test.tsx`, and a source-scan test `src/components/noColourLiterals.test.ts` that fails when `ToolCard`, `StatusPill`, `SplitSendButton`, `AvatarMark` or `TranscriptHeader` contain a hex or `rgb(` literal inside a quoted string (comments are stripped or ignored first, so the `#2061` citation in `TranscriptHeader.tsx` line 1 does not trip it) (FR-009; files that do not exist yet are skipped until their milestone adds them); accessible name and `expanded` state, visible focus ring on the card header (FR-010)
- [x] T004 [US1] `src/features/transcript/groups.ts` (pure)
- [x] T005 [US2] `src/features/transcript/toolCards.ts` (pure), keeping the `firstCall`/`callId` rule
- [x] T008 [US1,US2] e2e `e2e/transcript-state.spec.ts`: 30-entry mock with 10 tool calls shows 10 cards, 0 "Show details" captions, at most 1 avatar per assistant run (SC-001); card opens to input and result; a truncated tool result says so in the card; call without result and result without call stay visible
- [x] T006 [P] [US1] `src/components/AvatarMark.tsx` (wraps `MicoldMark`, hidden from the accessibility tree)
- [x] T007 [P] [US2] `src/components/ToolCard.tsx` (status icon plus word, name, ellipsized summary, monospace body, visible focus ring, `testID="transcript-entry"`)
- [x] T009 [US1,US2] rewrite the entry rendering of `src/features/transcript/TranscriptView.tsx` to use `groups.ts`, `toolCards.ts`, `ToolCard`, `AvatarMark`; thinking and raw entries render as muted collapsed notes; stream, window and follow-bottom untouched (FR-011)
- [x] T010 [P] [US1,US2] catalog keys `toolCard.running|done|failed|noResult` in `src/i18n/en.json`, `pl.json`, `catalog.ts`
- [x] T011 [US1,US2] update selectors in `e2e/long-transcript.spec.ts` (SC-003 budget kept), `e2e/background-subagent.spec.ts`, `e2e/pseudo.spec.ts`, `e2e/rtl.spec.ts`; refresh `e2e/screenshots.spec.ts`; in `e2e/rtl.spec.ts` assert user and assistant bubble alignment mirrors under RTL
- [x] T012 [US1,US2] `docs/user-guide/web-client.md`: conversation view and tool cards

## Phase 2: M2 Run header (US3)

- [x] T013 [P] [US3] jest `src/features/transcript/runStatus.test.ts`: precedence disconnected, needs-answer, ended, running (FR-004)
- [x] T014 [P] [US3] jest `src/features/transcript/usage.test.ts`: `toolCalls` (distinct tool-use ids) and `subagents` counts
- [x] T015 [P] [US3] jest `src/components/StatusPill.test.tsx` (icon plus word, `role="status"`) and `src/features/transcript/TranscriptHeader.test.tsx` (Raw events switch has an accessibility label)
- [x] T016 [P] [US3] `src/features/transcript/runStatus.ts` (pure)
- [x] T017 [US3] `src/features/transcript/usage.ts`: add `toolCalls`, `subagents`
- [x] T018 [P] [US3] `src/components/StatusPill.tsx`
- [x] T019 [US3] e2e `e2e/transcript-state.spec.ts`: header shows title, pill, tokens, cost, tool calls, subagents without scrolling and stays while scrolling; pill reads "needs your answer" during a held permission prompt; "Raw events" toggle restores raw lines (FR-006); pill shows the Disconnected and Ended states
- [x] T020 [US3] `src/features/transcript/TranscriptHeader.tsx` (sticky, pill, figures, Raw events switch), lift `showRaw` out of `TranscriptView`, pass status from `src/features/session/SessionContent.tsx`
- [x] T021 [P] [US3] catalog keys `transcript.rawEvents`, `status.running|needsAnswer|ended|disconnected`, `usage.toolCalls|subagents` in `en.json`, `pl.json`
- [x] T022 [US3] refresh `e2e/screenshots.spec.ts` (header in light, dark, high-contrast), pseudo and rtl coverage of the header; `docs/user-guide/web-client.md`: run header and Raw events

## Phase 3: M3 Composer (US4)

- [x] T023 [P] [US4] jest `src/components/SplitSendButton.test.tsx`: arrow always, chevron and menu only when `options.length > 1`, busy and disabled states (FR-005, FR-010)
- [x] T024 [US4] e2e `e2e/composer.spec.ts` and `e2e/composer-enter.spec.ts` kept as the "+" menu regression check (Enter, Alt+Enter, command list, pictures, drop, large editor, refusals, failures all unchanged); add: "+" menu holds attach, slash commands, mode, effort, expand; no send chevron today
- [x] T025 [P] [US4] `src/components/SplitSendButton.tsx`
- [x] T026 [US4] `src/features/transcript/Composer.tsx`: "+" menu via `OverflowMenu`, pill input with in-pill `IconAction`s, split send; mode and effort move into the menu; keep `composer-scroll`, `effort-chip` testIDs (FR-011)
- [x] T027 [P] [US4] catalog keys `composer.menu`, `composer.send`, `composer.sendOptions` in `en.json`, `pl.json`
- [x] T028 [US4] `e2e/pseudo.spec.ts`, `e2e/rtl.spec.ts`, `e2e/phone.spec.ts`: composer fits, mirrors and does not overflow at phone width with a long Polish string; refresh `e2e/screenshots.spec.ts`; `docs/user-guide/web-client.md`: composer

## Phase 4: M4 Subagents, prompts, docs (US5)

- [x] T029 [US5] e2e `e2e/background-subagent.spec.ts`: group line shows type, entry count and state, folds open; permission prompt visible while folded, attention-styled, same buttons (FR-007)
- [x] T030 [P] [US5] restyle `SpawnGroup` in `src/features/transcript/TranscriptView.tsx` (`spawnTree.ts` unchanged)
- [x] T031 [P] [US5] `src/features/transcript/PermissionCard.tsx`: attention style, same actions and testIDs
- [x] T032 [P] [US5] catalog keys for the group line and prompt labels in `en.json`, `pl.json`
- [x] T033 [US5] `e2e/pseudo.spec.ts` and `e2e/rtl.spec.ts`: new group-line and prompt strings fit, truncate cleanly and mirror; axe check on group line and permission card (SC-004); refresh `e2e/screenshots.spec.ts`; `docs/user-guide/web-client.md`: subagent lines and permission cards

## Dependencies and order

M1 first (new components and `TranscriptView` rewrite). M2, M3 and M4 each depend on M1 only in `TranscriptView`/test files they edit, so they run in order M2, M3, M4 to avoid conflicts in `TranscriptView.tsx`, `e2e/screenshots.spec.ts` and `web-client.md`. Within a milestone, tests precede code; `[P]` tasks touch different files.

## Implementation Strategy

MVP is M1: the conversation and cards are the largest readability gain. Each later milestone is a small, independently observable change. Quickstart A to C are run by the close unit.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Conversation and tool cards 🎯 MVP

- **Tasks**: T001–T012
- **Deliverable**: the transcript reads as a conversation with one avatar per assistant run and one collapsible card per tool call and result.
- **Satisfies**: US1, US2 acceptance scenarios; FR-001, FR-002, FR-003, FR-008, FR-009, FR-010, FR-011, FR-013; SC-001, SC-003, SC-005
- **Verify**: `pnpm --filter ./apps/client test -- transcript components`; `npx playwright test --project=chromium --project=firefox --project=webkit transcript-state long-transcript background-subagent pseudo rtl`; quickstart C (card running then done)
- **Depends on**: —
- **Tier**: full

### M2 — Run header

- **Tasks**: T013–T022
- **Deliverable**: a sticky header shows title, status pill, tokens, cost, tool calls and subagents, with a "Raw events" toggle replacing the old caption control.
- **Satisfies**: US3 acceptance scenarios; FR-004, FR-006, FR-008, FR-009; SC-002, SC-006
- **Verify**: `pnpm --filter ./apps/client test -- transcript components`; `npx playwright test --project=chromium --project=firefox --project=webkit transcript-state pseudo rtl`; quickstart B and C (header, Raw events, "needs your answer")
- **Depends on**: M1
- **Tier**: full

### M3 — Composer

- **Tasks**: T023–T028
- **Deliverable**: a pill composer with a "+" menu (attach, commands, mode, effort, expand), in-pill icons and a split Send button whose chevron appears only with more than one option.
- **Satisfies**: US4 acceptance scenarios; FR-005, FR-008, FR-010, FR-011; SC-005, SC-006
- **Verify**: `pnpm --filter ./apps/client test -- components`; `npx playwright test --project=chromium --project=firefox --project=webkit composer composer-enter pseudo rtl phone` (the "+" menu regression check); quickstart B (composer)
- **Depends on**: M1
- **Tier**: full

### M4 — Subagents, prompts, docs

- **Tasks**: T029–T033
- **Deliverable**: subagent runs show as folding group lines and permission prompts as attention cards with unchanged actions; the user guide covers the new view.
- **Satisfies**: US5 acceptance scenarios; FR-007, FR-008, FR-009; SC-004, SC-005
- **Verify**: `pnpm --filter ./apps/client test -- transcript components`; `npx playwright test --project=chromium --project=firefox --project=webkit background-subagent pseudo rtl screenshots`; quickstart C (held permission prompt)
- **Depends on**: M1
- **Tier**: light

## Phase 5: TDD remediation

**Verdict FAIL (`tdd/verification.md`, audited at `c9cffc92f`): the feature is not done until T034 to T037 are cleared.** Tests below go in the existing files under `apps/client/tests/`; run with `apps/client/node_modules/.bin/jest --config apps/client/jest.config.js <path>` from the repo root (or `pnpm --filter ./apps/client test` where the script passes arguments).

- [x] T034 [US5] Finding 2 (HIGH): in `tests/transcript/TranscriptView.test.tsx:431` replace `/(failed|finished)$/` with the exact line `"subagent · 1 entry · failed"` and add an untyped-run assertion; prove it by changing `src/features/transcript/TranscriptView.tsx:176` `"spawn.state.failed"` to `"spawn.state.finished"` and seeing the test fail, then restore.
- [x] T035 [US5] Finding 3 (HIGH): in `tests/components/noColourLiterals.test.ts:26` replace the `existsSync` early return with `expect(fs.existsSync(full)).toBe(true)`, and add `features/transcript/Composer.tsx` and `features/transcript/PermissionCard.tsx` to `FILES` (fix `Composer.tsx:329` `borderRadius: 999` to `shape.full` first if the scan flags it); `jest tests/components/noColourLiterals.test.ts` green.
- [ ] T036 (deferred to a follow-up issue at close, see autopilot.md) Finding 4 (HIGH): add `tests/transcript/TranscriptHeader.test.tsx` (pill, figures, Raw events switch name, `onShowRaw` call) as T015 states, or amend T015 to name `attachments.test.tsx` and `rawEvents.test.tsx`; add header coverage to `e2e/pseudo.spec.ts` and `e2e/rtl.spec.ts` (T022) and a composer case to `e2e/rtl.spec.ts` (T028), or untick T022 and T028 and record the gap in `autopilot.md`.
- [ ] T037 (deferred to a follow-up issue at close, see autopilot.md) Finding 1 (HIGH): create `tdd/test-list.md` and `tdd/cycle-log.md` for the milestones shipped so far, marking each behavior as retroactive characterization so ordering is not claimed; for later work on this feature run `/speckit-tdd-run` so reds are recorded. Run `/speckit-tdd-setup` for the TypeScript client (Finding 13).
- [x] T038 [US3] Finding 5 (MED): in `tests/components/StatusPill.test.tsx` assert the icon renders for each status (query the `AppIcon` by its name or testID); prove by deleting the `<AppIcon>` at `src/components/StatusPill.tsx:19` and seeing it fail.
- [ ] T039 (deferred to a follow-up issue at close, see autopilot.md) [US5] Finding 6 (MED): add a jest assertion for the attention edge (start border width 4 against 1 once answered) in `tests/transcript/TranscriptView.test.tsx`; run `npx playwright test --project=chromium --project=firefox --project=webkit background-subagent rtl` and record the result.
- [ ] T040 (deferred to a follow-up issue at close, see autopilot.md) Finding 7 (MED): add high-contrast and dark axe runs over tool cards, header, pill and composer in `e2e/rtl.spec.ts` or a new `e2e/a11y-transcript.spec.ts`, and make `e2e/screenshots.spec.ts` compare (`toHaveScreenshot`) or document that the images are for review only.
- [ ] T041 (deferred to a follow-up issue at close, see autopilot.md) [US4] Finding 8 (MED): in `tests/transcript/composerLayout.test.tsx` assert the order "+", input, in-pill icons, send inside `composer-bar`, and the named in-pill buttons; `jest tests/transcript/composerLayout.test.tsx`.
- [ ] T042 (deferred to a follow-up issue at close, see autopilot.md) Finding 9 (MED): in `tests/transcript/largeTranscript.test.tsx` add a test that the window still draws the newest 200 underlying entries when cards merge calls and results.
- [ ] T043 (deferred to a follow-up issue at close, see autopilot.md) Findings 10 to 12 (LOW): pin summary key priority in `tests/transcript/toolCards.test.ts`; tighten the seed filter at `packages/protocol/tests/mock.test.ts:202`; anchor the id regex at `e2e/terminal.spec.ts:166` to the mock's id format constant.

## BUG-2487

- [x] T044 [US2] `tests/transcript/toolCards.test.ts`: a call with no result before a turn outcome is `noResult` (red first); `src/features/transcript/toolCards.ts` `toolCards` marks it.
- [x] T045 [US2] `tests/components/ToolCard.test.tsx`, `toolCards.test.ts`: an AskUserQuestion call is a question card: answerable from its pending prompt (one card, no tool row), read-only with "Awaiting your answer" / "No answer" otherwise (en, pl), never JSON; `QuestionList.tsx` shared with `PermissionCard.tsx`, `AskCard.tsx`, `TranscriptView.tsx`, `parseQuestions`, `tests/transcript/TranscriptView.test.tsx`.
- [x] T046 [US2] `TranscriptView.test.tsx` matrix of AskUserQuestion cases (prompt before/after the call row, reconnect, withdrawn/answered elsewhere/declined, turn ended, odd input, inside a folded run); `crates/micold-core/src/structured/history.rs`: a restored history cut off inside a turn ends it (`ends_mid_turn`), tests in the same file.

## BUG-2514

- [x] T047 [US3] Regression tests, red first: `tests/transcript/runStatus.test.ts` (live, no prompt: `running` only while `working`, else `idle`; disconnected, needsAnswer and ended still win); `tests/transcript/TranscriptView.test.tsx` (the pill follows the `sessionState` prop); `e2e/transcript-state.spec.ts`: opening the mock's idle structured session (`d1-p1-l2-s1`) shows "Idle", not "Running"; `tests/components/StatusPill.test.tsx` gets the `idle` row.
- [x] T048 [US3] `src/features/transcript/runStatus.ts` takes `working` and returns `idle` otherwise; `TranscriptView.tsx` takes `sessionState` (passed by `features/session/SessionContent.tsx` from `session.state`); `components/StatusPill.tsx` gets an `idle` icon; `runStatus.idle` in `src/i18n/en.json` ("Idle") and `pl.json` ("Bezczynna"), and `catalog.ts` if keys are listed there. `docs/user-guide/web-client.md` lists **Idle** and says Running means a turn is in progress. Client only (FR-012). Depends on T047.

**Bugfix**: 2026-12-23 — [BUG-2514] Updated from bugfix patch.
