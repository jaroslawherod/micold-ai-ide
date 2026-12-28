# Tasks: Settings with Real Tabs, Loaded When Opened

**Input**: [plan.md](plan.md) (design, the reads table, the changed end-to-end specs), [spec.md](spec.md),
[research.md](research.md). No data model or contracts.

**Tests**: mandatory (Constitution I). In each phase write the test tasks first and see them fail. Paths below
`src/`, `tests/` and `e2e/` are under `apps/client/`.

## Phase 1: US1 and US3, tests (milestone M1)

**Independent test**: each tab shows its section alone; address, reload and one Back follow; unsaved text stays; every section by keyboard alone.

### Tests

- [ ] T001 [US1] Replace `tests/features/platform/settings/sectionIndex.test.tsx` with `tests/ui/appTabs.test.tsx`: tablist and tab roles, `aria-selected`, `aria-controls` on the selected tab only, panel labelled by its tab or by `label`, a hidden panel is `display: none`
- [ ] T002 [US3] Tests in `tests/ui/appTabs.test.tsx`: one tab stop, Left and Right wrap and mirror in RTL, Home, End, no select on arrows, Enter and Space select once; reveal along the inline axis in `tests/platform/`
- [ ] T003 [US1] Page tests in `tests/features/platform/settings/SettingsPage.test.tsx`, `tests/features/platform/shell/SettingsRoute.test.tsx`, `tests/features/access/Users.test.tsx` and `tests/features/platform/sidebar/readOnly.test.tsx`: one panel, the address is the selection, text kept in two tabs, Users tab by role without `listUsers`, operator at Users, demotion to operator and to viewer, a save finishing while its tab is hidden shows its result on return; remove the `rowsOf`, `currentSection` and `topsOf` cases (role unknown: M2)
- [ ] T004 [US1] New `e2e/settings-tabs.spec.ts` (mock, three engines): one visible panel, address, reload, one Back, text kept, scroll place (first open at top, restored), keyboard, 360 and 1920 px, axe on every tab light and dark at 360 and 1280 px; see it fail

## Phase 2: US1 and US3, implementation (M1)

- [ ] T005 [US1] Point `tests/support/settings.tsx` at `SettingsSection` for the listed ids and adjust its callers under `tests/features/`; what each section offers stays asserted (FR-013)
- [ ] T006 [US1] Add `src/ui/AppTabs.tsx` (`AppTabs`, `AppTabPanel` with its own scroll offset, plan Design 1), with the keyboard of story 3, the reveal along the inline axis in `src/platform/reveal.ts`, the focus ring on tab and panel, and `src/platform/shown.ts` (`ShownContext`, `useShown`), export it, add it to the gallery in `tests/ui/kit.test.tsx`
- [ ] T007 [US1] Rebuild `src/features/platform/settings/SettingsPage.tsx` on it (`SettingsTabs`, `opened`, `SettingsSection`); delete `SectionIndex.tsx`, the scroll-follow code, `half` and `onLayout` of `src/ui/SettingsCard.tsx` (and `fill` of `src/ui/AppCard.tsx` if unused), with their cases in `tests/ui/settingsCard.test.tsx`
- [ ] T008 [US1] Update `e2e/settings-layout.spec.ts`, `settings.spec.ts`, `settings-tokens.spec.ts`, `settings-allowlist.spec.ts`, `settings-project-config.spec.ts`, `settings-upstreams.spec.ts`, `smoke.spec.ts` as plan.md Design 4 lists, and `aria-selected` in `scripts/e2e/e2e-desk-browser.mjs`; add `settings-coordinators` to `e2e/visual/screens.ts`; run the other specs that open Settings and fix what tabs change; `tests/theme/contrast.test.ts` and `tests/i18n/catalog.test.ts` pass
- [ ] T009 [P] `docs/user-guide/web-client.md` (Settings: tabs) and `docs/development/client.md` (Settings)
- [ ] T010 [P] `docs/development/ui-design-rules.md`: primitives row `AppTabs`; the grid deviation of plan.md

## Phase 3: US2 Load a section when first opened, tests (M2)

**Independent test**: no request for a section before its tab opens; a held read shows an indicator; a failed one its reason and is asked again on reopening.

### Tests

- [ ] T011 Test `control.requestLog()`, `control.holdRequests(names)` and `control.releaseRequests()` (held answers arrive on release; `jest.spyOn` still works) in `packages/protocol/tests/mockRequestLog.test.ts`
- [ ] T012 [US2] Add to `e2e/settings-tabs.spec.ts`: no request for a section before its tab opens (`requestLog`), indicator while held (`holdRequests`), Account and Appearance send none; see it fail
- [ ] T013 [P] Test `useLazyRead` and `useRead` (ask once, ensure, reload keeps the value, set drops a read under way, only the latest lands, failure kept while asked again, asked again when shown, new `read` starts over) in `tests/platform/api/useRead.test.tsx`
- [ ] T014 [P] Test `AppLoading` (progressbar, name, polite live region, still mark with reduced motion) and `ReadNote` (loading, reason, nothing) in light and dark in `tests/ui/kit.test.tsx`
- [ ] T015 [P] [US2] Tests in `tests/features/trackers/orchestratorTokens.test.tsx` and `tests/features/fleet/daemonSettingsProvider.test.tsx`: token list asked once by Tokens or Projects, its failure shown in both; daemon settings asked only by Integrations, again when shown after a failure, an indicator per daemon while its settings are read
- [ ] T016 [US2] Tests in `tests/features/workspaces/orchestratorProjects.test.tsx` (fake timers: no poll while hidden, read on return, one first read, text kept; a viewer's list held, failed, empty, and a project added while open: list stays, new one appears) and `tests/features/access/upstreamCredentials.test.tsx`, `tests/features/workspaces/projectMcp.test.tsx` (held, failed, reopened)
- [ ] T017 [US2] Tests, held, failed and reopened, in `tests/features/access/Users.test.tsx`, `tests/features/fleet/interruptedTasks.test.tsx`, `tests/features/trackers/heldTokens.test.tsx` (only `refused` means the daemon keeps its own token), `tests/features/platform/settings/settings.test.tsx` (label mapping, Jira token, GitHub token), `tests/features/workspaces/projectCard.test.tsx` (warnings, none only once read) and `tests/features/workspaces/workerSettings.test.tsx`
- [ ] T018 [US2] Tests in `tests/features/platform/settings/defaultModels.test.tsx` (before the first snapshot: indicator, reason, none when offline) and `tests/features/fleet/noDaemon.test.tsx`, `noDaemonPlaces.test.tsx` (offer read pending: indicator; failed: reason, no indicator; answered: notice; connection lost: no indicator)
- [ ] T019 [US2] Test in `tests/features/platform/settings/SettingsPage.test.tsx`: spied API calls per opened tab; Account and Appearance send none, also with no daemon online (SC-002); role unknown shows the indicator, gone when offline

## Phase 4: US2, implementation (M2)

- [ ] T020 Implement the mock hooks (`requestLog`, `holdRequests`, `releaseRequests`) in `packages/protocol/src/mock/index.ts`
- [ ] T021 Add `src/platform/api/useRead.ts`
- [ ] T022 Add `src/ui/AppLoading.tsx`, `src/ui/ReadNote.tsx`, export them in `src/ui/index.ts`, add `settings.loading` and `settings.partFailed` to `src/i18n/en.json` and `src/i18n/pl.json`
- [ ] T023 [US2] `src/features/trackers/OrchestratorGithubTokens.tsx` (provider on `useLazyRead`, `ensure()` when shown) and `src/features/fleet/DaemonSettingsSection.tsx` (provider inside Integrations, an `AppLoading` per daemon card while it has neither settings nor failure)
- [ ] T024 [US2] `src/features/workspaces/OrchestratorProjects.tsx` (poll while shown; `ViewerProjectRepositories` on `useRead`, `reload()` on a project set change), `src/features/access/OrchestratorUpstreams.tsx`, `src/features/workspaces/ProjectMcpGroup.tsx`
- [ ] T025 [US2] `src/features/access/{Users,useUsers}`, `src/features/fleet/InterruptedTasks.tsx`, `src/features/trackers/{HeldTokens,JiraTokens,GithubTokens,LabelMappingEditor}.tsx`, the project warnings in `src/features/workspaces/ProjectRepositories.tsx` and `WorkerSettingsGroup.tsx` on `useRead`, `ReadNote` or `AppLoading`
- [ ] T026 [US2] `src/features/platform/sidebar/store.ts` (`failure`), `src/features/fleet/noDaemon.ts` (offer `failure`, `useNoDaemonRead`, asking only while shown), `src/features/coordination/DefaultModelsSettings.tsx` and the daemon parts of Integrations and Tokens in `SettingsPage.tsx` (`useNoDaemon` moves into the Integrations body; the role-unknown indicator)
- [ ] T027 [US2] `scripts/e2e/e2e-desk-browser.mjs`: no section request on the socket until Tokens is opened
- [ ] T028 [P] `docs/user-guide/web-client.md` (Settings: loading; "The project list follows…") and `docs/development/client.md` (Settings: reads)
- [ ] T029 [P] `docs/development/ui-design-rules.md`: primitives rows `AppLoading`, `ReadNote`; the retry deviation of plan.md

## Dependencies and order

M1 before M2 (lazy reads need the panels). Within a milestone, tests before code, each seen failing. `[P]` tasks
touch different files.

## Implementation Strategy

M1 is the MVP: tabs, with a section built only when its tab is first opened. M2 moves the reads that still sit above
the panels and gives every wait an indicator or a reason. Keep `mise run check` and the touched Jest files green task
by task.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Real tabs 🎯 MVP

- **Tasks**: T001–T010
- **Deliverable**: Settings shows one section per tab, reached by mouse or keyboard, a section being built only when its tab is first opened.
- **Satisfies**: US1, US3; FR-001 to FR-005, FR-010, FR-011, FR-013; SC-001, SC-004, SC-005
- **Verify**: `e2e/settings-tabs.spec.ts` on the mock export in the three engines, and the client's Jest tests
- **Depends on**: —
- **Tier**: full

### M2 — Loaded when opened

- **Tasks**: T011–T029
- **Deliverable**: A section's data is requested only when its tab is first opened, with a loading indicator or the reason in its place.
- **Satisfies**: US2; FR-006 to FR-009, FR-012, FR-014, FR-015; SC-002, SC-003
- **Verify**: the lazy-load cases of `e2e/settings-tabs.spec.ts`, and `scripts/e2e/e2e-desk-browser.mjs` on the kind stack
- **Depends on**: M1
- **Tier**: full
