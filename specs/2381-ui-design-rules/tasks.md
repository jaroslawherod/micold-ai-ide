# Tasks: UI design rules

**Input**: `specs/2381-ui-design-rules/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md, audit.md, mockups/)

**Prerequisites**: plan.md, spec.md. M0 (audit) and M1 (mockups, owner picked theme A and L1) are merged (#2603); these tasks cover the epic's M2 to M6.

**Tests**: Test-first (Constitution I). Every lint rule, primitive and shell check has its failing test task before the task that implements it.

**Documentation**: Constitution VII. Each milestone documents itself in the rules doc, `docs/development/client.md` or `client-theme.md`. User-visible restyle PRs (M5.x) update the user guide page for their area or take the `docs-not-needed` label when the guide text is unaffected (`scripts/check-user-guide-updated.sh`).

**Platform**: Constitution VI. Pixel baselines on Chromium, geometry assertions on Chromium, Firefox and WebKit (plan, Complexity Tracking).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency)
- **[Story]**: US1 to US6 from spec.md
- Task size: a task is one coherent change inside its milestone's PR. If a milestone's diff would exceed about 800 changed lines, the unit splits the task along its file groups before implementing (milestones.md rule 3).
- Every user-visible string added (region labels, drawer controls, banners, states) goes through the existing i18n layer and passes its lint or test (Constitution V).
- No functional change (FR-018): no behavior assertion is removed or weakened in any milestone.

Paths: client `apps/client/`, rules doc `docs/development/ui-design-rules.md`, mockup `specs/2381-ui-design-rules/mockups/layout-1.html`.

## Phase 1: Rules, tokens, skills (M2)

- [ ] T001 [US1] Write `scripts/tests/ui-rules-doc.test.sh` first: asserts the rules doc exists, has a section per FR-001 item (spacing, type roles, radii 6/10/16, elevation, color roles, density, iconography, motion, light/dark, empty/loading/error, buttons, inputs, dialogs, lists, cards, menus, chips, banners, toolbars, composer, transcript cards), and is linked from `CLAUDE.md`, `docs/development/client.md` and `docs/development/client-theme.md`; also compares the radii, spacing unit and type sizes stated in the doc with `crates/micold-core/src/tokens/` values (value match, not only headings). Must fail now.
- [ ] T002 [US1] Write `docs/development/ui-design-rules.md` from `mockups/layout-1.html` (theme A, L1): scales, color roles, per-component rules, destructive-button rule, font choice with licence, pointers to primitives. Pick the bundled UI font from the open-licensed options (spec Assumptions) and record it here.
- [ ] T003 [P] [US1] Add rules-doc links to `docs/development/client.md` and `docs/development/client-theme.md`.
- [ ] T004 [US1] Write a failing Rust test for the new scale values (radii 6/10/16, spacing on the 5 px unit) in `crates/micold-core/src/tokens/` (next to the existing token tests); keep `scripts/tests/tokens-ts-drift.test.sh` as the drift check.
- [ ] T005 [US1] Change only the scales that differ in `crates/micold-core/src/tokens/shape.rs` and `tables.rs`; regenerate `apps/client/src/theme/tokens.generated.ts` with the repo's token generation task; run the client Jest suite for snapshot fallout.
- [ ] T006 [US1] Write a failing Jest test in `apps/client/tests/` that the font module exposes the bundled UI font and a system fallback; then add the font dependency in `apps/client/package.json` and implement it in `apps/client/src/platform/fonts.ts` (FR-005).
- [ ] T007 [US2] Write `scripts/tests/ui-skills.test.sh` first (contracts/skills.md): frontmatter (`context: fork`, `model: sonnet`, exact `allowed-tools`, `user-invocable: true`), no Edit/Write tools, wiring greps in the autopilot task files, `visual-change.sh` on sample diffs, `CLAUDE.md` pin list. Must fail now.
- [ ] T008 [US2] Implement `scripts/autopilot/visual-change.sh` (exit 0 when the diff touches `apps/client/src/`, `crates/micold-core/src/tokens/` or the rules doc, else 1).
- [ ] T009 [US2] Implement `scripts/autopilot/ui-capture.sh <out-dir>`: export the mock build and capture the screen list of `specs/2381-ui-design-rules/audit/capture.mjs` at the four variants into `<out-dir>` outside the worktree; no compare, nothing committed.
- [ ] T010 [P] [US2] Create `.claude/skills/ui-design/SKILL.md` (read-only, forked, sonnet; reads rules doc and `layout-1.html` sections; returns anchors, primitives, tokens, states, narrow behavior).
- [ ] T011 [P] [US2] Create `.claude/skills/ui-review/SKILL.md` (read-only, forked, sonnet; adds `ui-capture.sh` and the client lint command; reviewer output contract).
- [ ] T012 [US2] Wire the skills into `.claude/skills/speckit-autopilot/tasks/plan.md` (step 1), `tasks/verify.md` (step 2), `tasks/pr.md` (screenshots in body, `visual-update` label).
- [ ] T013 [US2] Update `CLAUDE.md`: pin list names `ui-design` and `ui-review` (forked, sonnet), a "UI changes" line links the rules doc (FR-003, FR-014).
- [ ] T014a [US1] Write, before T005 and T006, a failing Playwright assertion (`apps/client/e2e/md3.spec.ts`, real web build): computed font-family of body text is the bundled UI font, and one control's radius equals the new medium scale value; make it pass after T005 and T006 (Constitution I milestone e2e). Put before/after screenshots (light/dark, wide/narrow) in the PR body and decide user guide or `docs-not-needed`.
- [ ] T014 [US1] Run `scripts/tests/ui-rules-doc.test.sh`, `ui-skills.test.sh`, `tokens-ts-drift.test.sh`, and `scripts/check-doc-set-complete.sh origin/main HEAD`; fix until green.

## Phase 2: Primitives kit (M3)

- [ ] T015 [US2] Write failing Jest tests `apps/client/tests/components/ui/*.test.tsx` for `AppButton` (4 emphasis, compact, loading, disabled, selected with its a11y state), `AppTextField`, `AppText` (roles, tones) per `contracts/primitives.md`, light and dark.
- [ ] T016 [P] [US2] Write failing Jest tests for `AppCard`, `AppListRow` (level cues, truncation keeps cues in place), `AppBanner` (`role=alert`, polite live region, action) and the moved `AppDialog` (overlay stack, Escape behavior unchanged; reuse the existing `AppDialog` tests).
- [ ] T017 [US2] Implement `AppText` and `AppButton` in `apps/client/src/components/ui/` wrapping Paper, colors from `useTheme()`, sizes from `tokens.generated.ts`.
- [ ] T018 [P] [US2] Implement `AppTextField` and `AppCard` in `apps/client/src/components/ui/`.
- [ ] T019 [P] [US2] Implement `AppListRow` and `AppBanner` in `apps/client/src/components/ui/`.
- [ ] T020 [US2] Move `apps/client/src/components/AppDialog.tsx` to `components/ui/AppDialog.tsx` (keep the layout-only `style` prop), update every import and test path; no screen change otherwise.
- [ ] T021 [US2] Add the barrel `apps/client/src/components/ui/index.ts`.
- [ ] T022 [US2] Document the kit API and usage rules in `docs/development/ui-design-rules.md` (primitives section) and `docs/development/client.md`.
- [ ] T023 [US2] Write a failing Playwright assertion in `apps/client/e2e/dialogs.spec.ts` that an opened dialog, now drawn by `ui/AppDialog`, has the theme A large radius (16 px) in light and dark on the real web build (Constitution I milestone e2e); make it pass. Then run `pnpm --filter @micold/client test`, `lint`, typecheck and the existing e2e dialog specs; green.

## Phase 3: Guards (M4)

- [ ] T024 [US3] Write failing Jest tests `apps/client/tests/lint/designTokens.test.ts` for `no-raw-radius`, `no-raw-spacing`, `no-raw-type`, and that a raw color in a non-theme file fails (FR-008) (cases from `contracts/lint.md`: `borderRadius: 7` fails with file and line, `shape.medium` passes, new violation in a suppressed file fails, unpruned suppression fails, Paper `Button` import fails outside the kit).
- [ ] T025 [US3] Implement `apps/client/eslint-rules/design-tokens.js` (three rules; scale source `tokens.generated.ts`; message links the rules doc).
- [ ] T026 [US3] Register the rules and the Paper `no-restricted-imports` in `apps/client/eslint.config.js` (scope `src/**`, `app/**`; allow `components/ui/**`, `theme/**`).
- [ ] T027 [US3] Generate `apps/client/eslint-suppressions.json` with `eslint . --suppress-all`; add the Jest check that the suppression total never exceeds the M4 total.
- [ ] T028 [P] [US3] Write `scripts/tests/no-new-images.test.sh` first (fails a diff adding an image under `apps/`, `specs/`, `docs/`, `crates/`), then wire it into the test list CI runs.
- [ ] T029 [US3] Write `apps/client/e2e/visual/screens.ts`: port the screen list of `audit/capture.mjs`, trimmed to key screens by the rule in `data-model.md` (keep states that differ in structure, drop near-duplicates); record the kept list in the file header.
- [ ] T030 [US3] Write `apps/client/e2e/geometry.spec.ts` (default config, 3 engines): region existence, sidebar width range, conversation column width and centering, composer one row at 1280, drawer on the right, no horizontal overflow, tree truncation, font-blocked case. Assertions for L1 regions that M5 has not built yet are marked pending and enabled by the owning M5.x PR.
- [ ] T031 [US3] Write `apps/client/e2e/visual/visual.spec.ts` and `apps/client/playwright.visual.config.ts` (Chromium; four variants; reduced motion; fixed clock; snapshots under git-ignored `e2e/visual-baseline/`); add the path to `.gitignore` and the visual spec to `testIgnore` of `playwright.config.ts`; add mise task `client-visual`.
- [ ] T032 [US3] Add the `client-visual` job to `.github/workflows/ci.yml` per `contracts/visual-regression.md` (merge-base baseline in the Actions cache, retry once against a re-captured base, `visual-diff` artifact, `visual-update` label exits 0, main-push cache save) and add it to `ci complete` `needs:`.
- [ ] T033 [US3] Repoint `scripts/autopilot/ui-capture.sh` and the path asserted in `scripts/tests/ui-skills.test.sh` to `apps/client/e2e/visual/screens.ts`.
- [ ] T034 [US3] Document the guards and the baseline update path (label `visual-update`) in `docs/development/ui-design-rules.md`, `docs/development/client.md` and the CI docs.
- [ ] T035 [US3] Seeded trials (SC-003): throwaway commits changing padding, a radius and a color each make `client-visual` fail; an unchanged commit passes 10 of 10 reruns; record the counts in the PR body.

## Phase 4: Main screen and areas (M5.1 to M5.9)

Each area PR: tests first (geometry or e2e and spec 019 assertions for the L1 structure, behavior assertions unchanged), convert the area's files to primitives, restyle to theme A, restructure to L1 where the area owns a region, run `eslint . --prune-suppressions` for its files, update docs, put before/after screenshots (light/dark, wide/narrow) in the PR body, `ui-review` clean, `visual-update` label.

### M5.1 sidebar and session list (US4)

- [ ] T036 [US4] Write failing geometry and e2e assertions: tree levels (daemon, project, worktree, session) differ by badge, weight, indent and guide line; sidebar buttons are compact; long names truncate; about 20 sessions under one worktree stay scannable; the "Default" root location is kept. Files: `apps/client/e2e/geometry.spec.ts`, `apps/client/e2e/navigation.spec.ts`, `apps/client/tests/` sidebar tests.
- [ ] T037 [US4] Restructure `apps/client/src/features/sidebar/` and `components/TreeView.tsx`, `LocationRow.tsx`, `RunRow.tsx` onto `AppListRow`, `AppButton compact`, `AppText`; no behavior change.
- [ ] T038 [US4] Restyle the sidebar to theme A; prune suppressions for the touched files; update spec 019 layout-parity assertions the restructure breaks.
- [ ] T039 [US4] Update `docs/development/client.md` (sidebar) and the user guide page for navigation, or apply `docs-not-needed`.

### M5.2 shell and navigation (US5)

- [x] T040 [US5] Write failing geometry assertions for labelled regions, top bar, narrow collapse of the tree and right-drawer host with no hidden action; new region and control labels use the i18n layer.
- [x] T041 [US5] Restructure `apps/client/src/features/shell/`, `features/navigation/`, `components/TopAppBar.tsx`, `NavigationDrawer.tsx`, `NavigationRail.tsx`, `ModalDrawer.tsx` to L1 regions; add the right-drawer host.
- [x] T042 [US5] Restyle to theme A on primitives; prune suppressions; update e2e (`navigation.spec.ts`, `drawer.spec.ts`, `phone.spec.ts`) and spec 019 assertions.
- [x] T043 [US5] Document the shell regions in `docs/development/client.md`; user guide or `docs-not-needed`.

### M5.3 transcript and tool cards (US4)

- [ ] T044 [US4] Write failing tests: conversation column centered at the readable width on a wide window; tool cards folded by default; a failing tool card open; a banner shows above the conversation for an error or offline state (`apps/client/tests/`, `e2e/long-transcript.spec.ts`, geometry spec).
- [ ] T045 [US4] Restructure `apps/client/src/features/transcript/` and `components/ToolCard.tsx`, `FoldToggle.tsx` to the centered column, folded cards and open error card, using `AppCard`, `AppText`, `AppBanner`.
- [ ] T046 [US4] Restyle to theme A; prune suppressions; update `e2e/long-transcript.spec.ts`, `markdown.spec.ts` and spec 019 assertions.
- [ ] T047 [US4] Document in `docs/development/client.md`; user guide or `docs-not-needed`.

### M5.4 composer (US4)

- [ ] T048 [US4] Write failing tests: Model, Mode, Effort and Attach are the same chip in one row at 1280; no `+` menu repeats them; behavior of each control unchanged (`e2e/composer.spec.ts`, `composer-enter.spec.ts`, geometry spec).
- [ ] T049 [US4] Restructure the composer under `apps/client/src/features/session/` and `components/ChoiceChip.tsx`, `SplitSendButton.tsx`, `SelectField.tsx` to one chip row; the chip is `ChoiceChip` re-expressed on `AppButton` (tonal, compact, selected state) per `contracts/primitives.md`, with `AppTextField` and `AppText`; remove the `+` menu.
- [ ] T050 [US4] Restyle to theme A; prune suppressions; update the e2e and spec 019 assertions the removal of the `+` menu breaks, keeping the tested behavior.
- [ ] T051 [US4] Document in `docs/development/client.md`; user guide composer page or `docs-not-needed`.

### M5.5 review and changes (US4)

- [ ] T052 [US4] Write failing tests: changes open in a right drawer on demand and close without losing the conversation (`e2e/changes.spec.ts`, geometry spec).
- [ ] T053 [US4] Restructure `apps/client/src/features/review/`, `features/changes/`, `components/DiffView.tsx`, `ChangedFileList.tsx`, `LineComments.tsx` onto the drawer host and primitives.
- [ ] T054 [US4] Restyle to theme A; prune suppressions; update e2e and spec 019 assertions.
- [ ] T055 [US4] Document in `docs/development/client.md`; user guide or `docs-not-needed`.

### M5.6 settings (US4)

- [X] T056 [US4] Write failing tests: Settings sections fill the full width as a card grid on a wide window, fewer columns when narrow, no empty area beside a tall column (`e2e/settings-layout.spec.ts`, geometry spec).
- [X] T057 [US4] Restructure `apps/client/src/features/settings/`, `components/SettingsCard.tsx`, `SectionIndex.tsx` to the card grid on `AppCard`, `AppTextField`, `AppButton`.
- [X] T058 [US4] Restyle to theme A; prune suppressions; update the `e2e/settings-*.spec.ts` and spec 019 assertions, keeping behavior tests unchanged.
- [X] T059 [US4] Document in `docs/development/client.md`; user guide settings pages or `docs-not-needed`.

### M5.7 setup and onboarding (US5)

- [x] T060 [US5] Write failing visual and geometry assertions for the setup and onboarding screens (empty, loading, error states per the rules doc).
- [x] T061 [US5] Convert `apps/client/src/features/setup/`, `features/projects/` and `app/sign-in.tsx` to primitives and theme A.
- [x] T062 [US5] Prune suppressions; update the e2e specs these screens own (`projects.spec.ts`, `enrollment.spec.ts`) without weakening them.
- [x] T063 [US5] Document in `docs/development/client.md`; user guide setup pages or `docs-not-needed`.

### M5.8 overview (US5)

- [X] T064 [US5] Write failing assertions for the overview card grid and its empty and no-daemon states (`e2e/overview.spec.ts`). The empty state is asserted in Jest (`restyle.test.tsx`).
- [X] T065 [US5] Convert `apps/client/src/features/overview/`, `components/OverviewCard.tsx`, `StatusPill.tsx`, `StateIndicator.tsx` to primitives and theme A.
- [X] T066 [US5] Prune suppressions; update the e2e and spec 019 assertions; document in `docs/development/client.md`; user guide or `docs-not-needed`.

### M5.9 dialogs and menus (US5)

- [x] T067 [US5] Write failing tests (lint-level and e2e) that no Paper `Dialog` or `Menu` remains outside the kit and that dialog and menu behavior is unchanged (`e2e/dialogs.spec.ts`).
- [x] T068 [US5] Convert the remaining Paper `Dialog` and `Menu` uses (`components/ConfirmDialog.tsx`, `OverflowMenu.tsx`, `useMenuOverlay.ts`, `ShortcutSheet.tsx`, feature dialogs) to `AppDialog` and menus built on kit surfaces (`AppCard` raised, `AppListRow` items, per `contracts/primitives.md`); remove the layout-only `style` prop from `AppDialog` (contracts/primitives.md).
- [x] T069 [US5] Prune the remaining suppressions for the touched files; confirm SC-004 counts (Paper `Button`, `TextInput`, `Dialog` outside the kit are 0) with `grep`; update e2e assertions.
- [x] T070 [US5] Document in `docs/development/client.md` and `ui-design-rules.md` (dialogs and menus); user guide or `docs-not-needed`.

## Phase 5: Cleanup (M6)

- [x] T071 [US6] Write the failing Jest assertion that `apps/client/eslint-suppressions.json` is absent (extend `apps/client/tests/lint/designTokens.test.ts`).
- [x] T072 [US6] Delete the suppression file and fix any remaining violation; lint has zero raw colors, sizes, off-scale spacing or radii (SC-002).
- [x] T073 [US6] Remove dead styles and one-off components that have no remaining references (find with the repo's dead-code or unused-export check; verify with `LSP` `findReferences`); all unit and e2e suites green.
- [x] T074 [US6] Final docs pass: `docs/development/client.md`, `client-theme.md`, `ui-design-rules.md` match the shipped UI; quickstart sections A and B pass.

## Dependencies and order

- M2 first (rules before skills and lint). M3 needs M2. M4 needs M3 (Paper ban needs the kit). M5.1 needs M4; M5.2 needs M5.1; M5.3 needs M5.2; M5.4 needs M5.3; M5.5 to M5.8 need M5.2; M5.9 needs M5.1 to M5.8; M6 needs M5.*.
- Within a milestone, test tasks precede the implementation tasks they cover.
- No half-wired UI: M2 (new scales, bundled font) and M3 (`AppDialog` radius 28 to 16) restyle screens globally by design, with before/after screenshots in their PR bodies and a user-guide or `docs-not-needed` decision; M4 changes no screen; each M5 PR ships one area complete.

## Implementation Strategy

Ship in milestone order, one PR each. M2 to M4 build the target and the guards with no screen change; M5.1 is the first visible change (the worst screen); later M5 PRs repeat the same recipe per area. The area split follows plan.md; the main-screen restructure (FR-015) lands across M5.1, M5.3, M5.4, M5.5 and M5.6.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M2 — Rules doc, tokens, font, skills 🎯 MVP

- **Tasks**: T001–T014, T014a
- **Deliverable**: `docs/development/ui-design-rules.md` exists, is linked from CLAUDE.md and the client docs, token scales are 6/10/16 and the 5 px unit, the client bundles its UI font, and the `ui-design` and `ui-review` skills are wired into speckit-autopilot.
- **Satisfies**: US1 acceptance scenarios 1–3; US2 acceptance scenarios 2–4; FR-001–FR-005, FR-012–FR-014; SC-001, SC-008
- **Verify**: `bash scripts/tests/ui-rules-doc.test.sh && bash scripts/tests/ui-skills.test.sh && bash scripts/tests/tokens-ts-drift.test.sh`, then `mise run client-e2e` (md3 spec)
- **Depends on**: —
- **Tier**: full

### M3 — Primitives kit

- **Tasks**: T015–T023
- **Deliverable**: `apps/client/src/components/ui/` exports `AppButton`, `AppTextField`, `AppDialog`, `AppCard`, `AppListRow`, `AppBanner` and `AppText`, light and dark aware, with Jest tests; `AppDialog` lives there.
- **Satisfies**: US2 acceptance scenario 1; FR-006
- **Verify**: `pnpm --filter @micold/client test -- components/ui`, then `mise run client-e2e` (dialogs spec)
- **Depends on**: M2
- **Tier**: full

### M4 — Guards: lint and visual regression

- **Tasks**: T024–T035
- **Deliverable**: CI fails on raw radius, spacing or type values and on direct Paper `Button`, `TextInput`, `Dialog`, `Text`, `Surface`, `Card` imports outside the kit (existing violations baselined and only shrinking), and the `client-visual` job fails on an unintended change to a key screen in four variants, with baselines generated in CI and none committed.
- **Satisfies**: US3 acceptance scenarios 1–3; FR-007–FR-011; SC-003, SC-005
- **Verify**: `pnpm --filter @micold/client test -- lint/designTokens`, `bash scripts/tests/no-new-images.test.sh`, and `mise run client-visual`; quickstart A.6 seeded trial
- **Depends on**: M3
- **Tier**: full

### M5.1 — Sidebar and session list

- **Tasks**: T036–T039
- **Deliverable**: the sidebar is a slim tree whose daemon, project, worktree and session levels differ by badge, weight, indent and guide line, with compact buttons.
- **Satisfies**: US4 acceptance scenario 1; FR-015, FR-016, FR-017
- **Verify**: `mise run client-e2e` (navigation and geometry specs); quickstart B against `layout-1.html`
- **Depends on**: M4
- **Tier**: full

### M5.2 — Shell and navigation

- **Tasks**: T040–T043
- **Deliverable**: the app shell shows labelled L1 regions with a top bar, a narrow-width collapse that hides no action, and a right-drawer host.
- **Satisfies**: US5 acceptance scenarios 1–2 (shell area); FR-015, FR-016, FR-017
- **Verify**: `mise run client-e2e` (navigation, drawer, phone specs); quickstart B
- **Depends on**: M5.1
- **Tier**: full

### M5.3 — Transcript and tool cards

- **Tasks**: T044–T047
- **Deliverable**: the conversation is centered at a readable width, tool cards are folded and a failing tool card is open.
- **Satisfies**: US4 acceptance scenario 3; FR-015, FR-016, FR-017
- **Verify**: `mise run client-e2e` (long-transcript spec); quickstart B
- **Depends on**: M5.2
- **Tier**: full

### M5.4 — Composer

- **Tasks**: T048–T051
- **Deliverable**: Model, Mode, Effort and Attach are the same chip in one row and no `+` menu repeats them.
- **Satisfies**: US4 acceptance scenario 2; FR-015, FR-016, FR-017; SC-007
- **Verify**: `mise run client-e2e` (composer specs); quickstart B
- **Depends on**: M5.3
- **Tier**: full

### M5.5 — Review and changes

- **Tasks**: T052–T055
- **Deliverable**: changes open in a right drawer on demand and close without losing the conversation; review views use the kit.
- **Satisfies**: US4 acceptance scenario 4; FR-015, FR-016, FR-017
- **Verify**: `mise run client-e2e` (changes spec); quickstart B
- **Depends on**: M5.2
- **Tier**: full

### M5.6 — Settings

- **Tasks**: T056–T059
- **Deliverable**: Settings sections fill the full width as a card grid with fewer columns when narrow.
- **Satisfies**: US4 acceptance scenario 5; FR-015, FR-016, FR-017
- **Verify**: `mise run client-e2e` (settings specs); quickstart B
- **Depends on**: M5.2
- **Tier**: full

### M5.7 — Setup and onboarding

- **Tasks**: T060–T063
- **Deliverable**: sign-in, project setup and enrollment screens use the kit and theme A with defined empty, loading and error states.
- **Satisfies**: US5 acceptance scenario 1 (setup area); FR-016, FR-017
- **Verify**: `mise run client-e2e` (projects, enrollment specs); quickstart B
- **Depends on**: M5.2
- **Tier**: full

### M5.8 — Overview

- **Tasks**: T064–T066
- **Deliverable**: the overview screen and its empty and no-daemon states use the kit and theme A.
- **Satisfies**: US5 acceptance scenario 1 (overview area); FR-016, FR-017
- **Verify**: `mise run client-e2e` (overview spec); quickstart B
- **Depends on**: M5.2
- **Tier**: full

### M5.9 — Dialogs and menus

- **Tasks**: T067–T070
- **Deliverable**: no Paper `Dialog` or `Menu` is used outside the kit; Paper `Button`, `TextInput` and `Dialog` uses outside it are 0.
- **Satisfies**: US5 acceptance scenarios 1–2; FR-007, FR-016, FR-017; SC-004
- **Verify**: `mise run client-e2e` (dialogs spec) and `grep -rn "from \"react-native-paper\"" apps/client/src | grep -v components/ui`
- **Depends on**: M5.1–M5.8
- **Tier**: full

### M6 — Cleanup

- **Tasks**: T071–T074
- **Deliverable**: the suppression file is gone, lint reports zero raw values in `apps/client/src`, dead styles and one-off components are removed and the docs match the UI.
- **Satisfies**: US5 acceptance scenario 2; US6 acceptance scenario 1; SC-002, SC-006
- **Verify**: `pnpm --filter @micold/client lint && pnpm --filter @micold/client test`; quickstart A and B
- **Depends on**: M5.1–M5.9
- **Tier**: full
