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

- [ ] T013 [P] [US3] jest `src/features/transcript/runStatus.test.ts`: precedence disconnected, needs-answer, ended, running (FR-004)
- [ ] T014 [P] [US3] jest `src/features/transcript/usage.test.ts`: `toolCalls` (distinct tool-use ids) and `subagents` counts
- [ ] T015 [P] [US3] jest `src/components/StatusPill.test.tsx` (icon plus word, `role="status"`) and `src/features/transcript/TranscriptHeader.test.tsx` (Raw events switch has an accessibility label)
- [ ] T016 [P] [US3] `src/features/transcript/runStatus.ts` (pure)
- [ ] T017 [US3] `src/features/transcript/usage.ts`: add `toolCalls`, `subagents`
- [ ] T018 [P] [US3] `src/components/StatusPill.tsx`
- [ ] T019 [US3] e2e `e2e/transcript-state.spec.ts`: header shows title, pill, tokens, cost, tool calls, subagents without scrolling and stays while scrolling; pill reads "needs your answer" during a held permission prompt; "Raw events" toggle restores raw lines (FR-006); pill shows the Disconnected and Ended states
- [ ] T020 [US3] `src/features/transcript/TranscriptHeader.tsx` (sticky, pill, figures, Raw events switch), lift `showRaw` out of `TranscriptView`, pass status from `src/features/session/SessionContent.tsx`
- [ ] T021 [P] [US3] catalog keys `transcript.rawEvents`, `status.running|needsAnswer|ended|disconnected`, `usage.toolCalls|subagents` in `en.json`, `pl.json`
- [ ] T022 [US3] refresh `e2e/screenshots.spec.ts` (header in light, dark, high-contrast), pseudo and rtl coverage of the header; `docs/user-guide/web-client.md`: run header and Raw events

## Phase 3: M3 Composer (US4)

- [ ] T023 [P] [US4] jest `src/components/SplitSendButton.test.tsx`: arrow always, chevron and menu only when `options.length > 1`, busy and disabled states (FR-005, FR-010)
- [ ] T024 [US4] e2e `e2e/composer.spec.ts` and `e2e/composer-enter.spec.ts` kept as the "+" menu regression check (Enter, Alt+Enter, command list, pictures, drop, large editor, refusals, failures all unchanged); add: "+" menu holds attach, slash commands, mode, effort, expand; no send chevron today
- [ ] T025 [P] [US4] `src/components/SplitSendButton.tsx`
- [ ] T026 [US4] `src/features/transcript/Composer.tsx`: "+" menu via `OverflowMenu`, pill input with in-pill `IconAction`s, split send; mode and effort move into the menu; keep `composer-scroll`, `effort-chip` testIDs (FR-011)
- [ ] T027 [P] [US4] catalog keys `composer.menu`, `composer.send`, `composer.sendOptions` in `en.json`, `pl.json`
- [ ] T028 [US4] `e2e/pseudo.spec.ts`, `e2e/rtl.spec.ts`, `e2e/phone.spec.ts`: composer fits, mirrors and does not overflow at phone width with a long Polish string; refresh `e2e/screenshots.spec.ts`; `docs/user-guide/web-client.md`: composer

## Phase 4: M4 Subagents, prompts, docs (US5)

- [ ] T029 [US5] e2e `e2e/background-subagent.spec.ts`: group line shows type, entry count and state, folds open; permission prompt visible while folded, attention-styled, same buttons (FR-007)
- [ ] T030 [P] [US5] restyle `SpawnGroup` in `src/features/transcript/TranscriptView.tsx` (`spawnTree.ts` unchanged)
- [ ] T031 [P] [US5] `src/features/transcript/PermissionCard.tsx`: attention style, same actions and testIDs
- [ ] T032 [P] [US5] catalog keys for the group line and prompt labels in `en.json`, `pl.json`
- [ ] T033 [US5] `e2e/pseudo.spec.ts` and `e2e/rtl.spec.ts`: new group-line and prompt strings fit, truncate cleanly and mirror; axe check on group line and permission card (SC-004); refresh `e2e/screenshots.spec.ts`; `docs/user-guide/web-client.md`: subagent lines and permission cards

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
