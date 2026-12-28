# Tasks: Settings with Real Tabs, Loaded When Opened

**Input**: [plan.md](plan.md) (design, the reads table, the changed end-to-end specs), [spec.md](spec.md),
[research.md](research.md). No data model or contracts.

**Tests**: mandatory (Constitution I). In each phase write the test tasks first and see them fail. Paths below
`src/`, `tests/` and `e2e/` are under `apps/client/`.

## Phase 1: US1 and US3, tests (milestone M1)

**Independent test**: each tab shows its section alone; address, reload and one Back follow; unsaved text stays; every section by keyboard alone.

### Tests

- [x] T001 [US1] Replace `tests/features/platform/settings/sectionIndex.test.tsx` with `tests/ui/appTabs.test.tsx`: tablist and tab roles, `aria-selected`, `aria-controls` on the selected tab only, panel labelled by its tab or by `label`, a hidden panel is `display: none`, `useShown` is true in a shown panel, false in a hidden one and true outside any
- [x] T002 [US3] Tests in `tests/ui/appTabs.test.tsx`: one tab stop, Left and Right wrap and mirror in RTL, Home, End, no select on arrows, Enter and Space select once; reveal along the inline axis in `tests/platform/reveal.test.ts` (new)
- [x] T003 [US1] Page tests in `tests/features/platform/settings/SettingsPage.test.tsx`, `tests/features/platform/shell/SettingsRoute.test.tsx`, `tests/features/access/Users.test.tsx` and `tests/features/platform/sidebar/readOnly.test.tsx`: one panel, the address is the selection, text kept in two tabs, Users tab by role without `listUsers`, an operator at Users told "not allowed" without `listUsers`, demotion to operator and to viewer, a save finishing while its tab is hidden shows its result on return; remove the `rowsOf`, `currentSection` and `topsOf` cases (role unknown: M3); `setParams` in `tests/support/mockRouter.ts` (D2)
- [x] T004 [US1] New `e2e/settings-tabs.spec.ts` (mock, three engines): one visible panel, address, reload, one Back, text kept, scroll place (first open at top, restored), keyboard, 360 and 1920 px, axe on every tab light and dark at 360 and 1280 px; see it fail

## Phase 2: US1 and US3, implementation (M1)

- [x] T005 [US1] Point `tests/support/settings.tsx` at `SettingsSection` for the listed ids and adjust its callers under `tests/features/`; what each section offers stays asserted (FR-013)
- [x] T006 [US1] Add `src/ui/AppTabs.tsx` (`AppTabs`, `AppTabPanel` with its own scroll offset, plan Design 1), with the keyboard of story 3, the reveal along the inline axis in `src/platform/reveal.ts`, the focus ring on tab and panel, and `src/platform/shown.ts` (`ShownContext`, `useShown`), export it, add it to the gallery in `tests/ui/kit.test.tsx`
- [x] T007 [US1] Rebuild `src/features/platform/settings/SettingsPage.tsx` on it (`SettingsTabs`, `opened`, `SettingsSection`); delete `SectionIndex.tsx`, the scroll-follow code, `half` and `onLayout` of `src/ui/SettingsCard.tsx` (and `fill` of `src/ui/AppCard.tsx` if unused), with their cases in `tests/ui/settingsCard.test.tsx`; `src/features/access/Users.tsx` checks the role before it asks for the list
- [x] T008 [US1] Update `e2e/settings-layout.spec.ts`, `settings.spec.ts`, `settings-tokens.spec.ts`, `settings-allowlist.spec.ts`, `settings-project-config.spec.ts`, `settings-upstreams.spec.ts`, `smoke.spec.ts` as plan.md Design 4 lists, and `aria-selected` in `scripts/e2e/e2e-desk-browser.mjs`; add `settings-coordinators` to `e2e/visual/screens.ts`; run the other specs that open Settings and fix what tabs change; `tests/theme/contrast.test.ts` and `tests/i18n/catalog.test.ts` pass
- [x] T009 [P] `docs/user-guide/web-client.md` (Settings: tabs; the project list loads when you open Projects, not Settings) and `docs/development/client.md` (Settings)
- [x] T010 [P] `docs/development/ui-design-rules.md`: primitives row `AppTabs`; the grid deviation of plan.md

## Phase 3: US2 Nothing requested before opening, tests (milestone M2)

**Independent test**: no request for a section before its tab opens; a section opened again shows its data at once and asks again only after a failure.

### Tests

- [x] T011 Test `control.requestLog()` (`jest.spyOn` still works) in `packages/protocol/tests/mockRequestLog.test.ts`
- [x] T012 [US2] Add to `e2e/settings-tabs.spec.ts`: no request for a section before its tab opens (`requestLog`), Account and Appearance send none, none again on reopening; see it fail
- [x] T013 [P] Test `useLazyRead` and `useRead` in `tests/platform/api/useRead.test.tsx`: ask once, ensure, reload keeps the value, set drops a read under way, only the latest lands, one lands while hidden, failure kept while asked again, asked again when shown after a failure, a reload that fails with a value on screen is asked again on reopening and the value stays, new `read` starts over
- [x] T014 [P] [US2] Tests in `tests/features/trackers/orchestratorTokens.test.tsx` and `tests/features/fleet/daemonSettingsProvider.test.tsx`: token list asked once by Tokens or Projects, asked again after a failure from either; daemon settings asked only by Integrations, again when shown after a failure
- [x] T015 [US2] Tests in `tests/features/workspaces/orchestratorProjects.test.tsx` (fake timers: no poll while hidden, read on return, one first read, text kept) and `tests/features/access/Users.test.tsx` (asked once, kept on screen while read again, asked again after a failure)
- [x] T016 [US2] Test in `tests/features/fleet/noDaemon.test.tsx`: the offer read is asked only by an open Integrations; hiding stops only its 5 s retry, a read under way still lands, and a return while one runs starts no second
- [x] T017 [US2] Test in `tests/features/platform/settings/SettingsPage.test.tsx`: spied API calls per opened tab; Account and Appearance send none, also with no daemon online (SC-002)

## Phase 4: US2, implementation (M2)

- [x] T018 Implement `requestLog` in `packages/protocol/src/mock/index.ts`
- [x] T019 Add `src/platform/api/useRead.ts`
- [x] T020 [US2] `src/features/trackers/OrchestratorGithubTokens.tsx` (provider on `useLazyRead`, `ensure()` when shown) and `src/features/fleet/DaemonSettingsSection.tsx` (provider inside Integrations, asking again when shown after a failure)
- [x] T021 [US2] `src/features/workspaces/OrchestratorProjects.tsx` (poll while shown) and `src/features/access/{Users,useUsers}` on `useRead` (the role check is there since M1)
- [x] T022 [US2] `src/features/fleet/noDaemon.ts` (asking only while shown, `ask()` starts none while one runs, hiding stops only the retry) and `useNoDaemon` moved into the Integrations body of `SettingsPage.tsx`
- [x] T023 [US2] `scripts/e2e/e2e-desk-browser.mjs`: no section request on the socket until Tokens is opened
- [x] T024 [P] `docs/user-guide/web-client.md` (Settings: a section loads when first opened; the list checks only while shown) and `docs/development/client.md` (Settings: reads)

## Phase 5: US2 An indicator or a reason for every wait, tests (milestone M3)

**Independent test**: a held read shows an indicator in the place of its data; a failed one its reason, and it is asked again on reopening.

### Tests

- [x] T025 Test `control.holdRequests(names)` and `control.releaseRequests()` (held answers arrive on release; `jest.spyOn` still works) in `packages/protocol/tests/mockRequestLog.test.ts`
- [x] T026 [US2] Add to `e2e/settings-tabs.spec.ts`: an indicator while held (`holdRequests`) in every tab that reads data, another tab shows meanwhile; see it fail
- [x] T027 [P] Test `AppLoading` (progressbar, name, polite live region, still mark with reduced motion) and `ReadNote` (loading, reason, nothing) in light and dark in `tests/ui/kit.test.tsx`
- [x] T028 [P] [US2] A helper that walks a read through its wait, failure and return, `tests/support/reads.ts` (new); tests in `tests/features/trackers/orchestratorTokens.test.tsx` and `tests/features/fleet/daemonSettingsProvider.test.tsx`: the token list's wait and failure shown in Tokens and Projects; an indicator per daemon while its settings are read
- [x] T029 [US2] Tests in `tests/features/workspaces/orchestratorProjects.test.tsx` (first read held; a viewer's list held, failed, empty, and a project added while open: list stays, new one appears) and `tests/features/access/upstreamCredentials.test.tsx`, `tests/features/workspaces/projectMcp.test.tsx` (held, failed, reopened)
- [x] T030 [US2] Tests, held, failed, reopened, and a reload that fails with its value on screen asked again on reopening while the value stays, in `tests/features/access/Users.test.tsx`, `tests/features/fleet/interruptedTasks.test.tsx`, `tests/features/trackers/heldTokens.test.tsx` (only `refused` means the daemon keeps its own token), `tests/features/platform/settings/settings.test.tsx` (label mapping, Jira token, GitHub token), `tests/features/workspaces/projectCard.test.tsx` (warnings, none only once read) and `tests/features/workspaces/workerSettings.test.tsx`
- [x] T031 [US2] Tests in `tests/features/platform/settings/defaultModels.test.tsx` (before the first snapshot: indicator, reason, none when offline) and `tests/features/fleet/noDaemon.test.tsx`, `noDaemonPlaces.test.tsx` (offer read pending: indicator; failed: reason, no indicator; answered: notice; connection lost: no indicator)
- [x] T032 [US2] Test in `tests/features/platform/settings/SettingsPage.test.tsx`: role unknown shows the indicator, gone when offline

## Phase 6: US2, implementation (M3)

- [x] T033 Implement `holdRequests` and `releaseRequests` in `packages/protocol/src/mock/index.ts`
- [x] T034 Add `src/ui/AppLoading.tsx`, `src/ui/ReadNote.tsx`, export them in `src/ui/index.ts`, add `settings.loading` and `settings.partFailed` to `src/i18n/en.json` and `src/i18n/pl.json`
- [x] T035 [US2] `ReadNote` for the token list (`src/features/trackers/OrchestratorGithubTokens.tsx`) and the users (`src/features/access/Users.tsx`), an `AppLoading` per daemon card with neither settings nor failure (`src/features/fleet/DaemonSettingsSection.tsx`)
- [x] T036 [US2] `src/features/workspaces/OrchestratorProjects.tsx` (first read; `ViewerProjectRepositories` on `useRead`, `reload()` on a project set change), `src/features/access/OrchestratorUpstreams.tsx`, `src/features/workspaces/ProjectMcpGroup.tsx`
- [x] T037 [US2] `src/features/fleet/InterruptedTasks.tsx`, `src/features/trackers/{HeldTokens,JiraTokens,GithubTokens,LabelMappingEditor}.tsx`, the project warnings in `src/features/workspaces/ProjectRepositories.tsx` and `WorkerSettingsGroup.tsx` on `useRead`, `ReadNote` or `AppLoading`
- [x] T038 [US2] `src/features/platform/sidebar/store.ts` (`failure`), `src/features/fleet/noDaemon.ts` (offer `failure`, `useNoDaemonRead`), `src/features/platform/sidebar/SnapshotNote.tsx` (new: the note before the first snapshot), `src/features/coordination/DefaultModelsSettings.tsx`, the daemon parts of Integrations and Tokens and the role-unknown indicator in `SettingsPage.tsx`
- [x] T039 [P] `docs/user-guide/web-client.md` (Settings: the indicator, the reason, opening again asks again) and `docs/development/client.md` (Settings: `AppLoading`, `ReadNote`)
- [x] T040 [P] `docs/development/ui-design-rules.md`: primitives rows `AppLoading`, `ReadNote`; the retry deviation of plan.md
- [x] T041 [US2] Review round 1: a retry where no tab asks again (`ReadNote` `onRetry`, `src/ui/ReadNote.tsx`; `SnapshotNote.tsx` with `reload()` and `loading` in `store.ts`; the viewer's list in `OrchestratorProjects.tsx` and warnings in `ProjectRepositories.tsx`), `settings.retryPart`, a daemon's note named Integrations, the panel's place safe from a late scroll event (`src/ui/AppTabs.tsx`), `e2e-desk-browser.mjs` counting from before Settings opens; tests in `tests/ui/{appTabs,kit}.test.tsx`, `defaultModels.test.tsx`, `orchestratorProjects.test.tsx`, `daemonSettingsProvider.test.tsx`, `tests/support/reads.ts`, `e2e/settings-tabs.spec.ts`; docs
- [x] T042 [US2] Review round 2 and close: a long action takes its own line under a banner's text (`src/ui/AppBanner.tsx`), no retry in `SnapshotNote.tsx` while offline, tests in `tests/features/platform/settings/defaultModels.test.tsx`; `docs/development/client.md`

## Dependencies and order

M1 before M2 (lazy reads need the panels) before M3 (indicators need the reads). Within a milestone, tests before code, each seen failing. `[P]` tasks
touch different files.

## Implementation Strategy

M1 is the MVP: tabs, with a section built only when its tab is first opened. M2 moves the reads that still sit above
the panels. M3 gives every wait an indicator or a reason. Keep `mise run check` and the touched Jest files green task
by task.

## Milestones

Each milestone is built and reviewed on its own. The design, M1, M2, M3 and the close merge to `main` through one PR.

### M1 — Real tabs 🎯 MVP

- **Tasks**: T001–T010
- **Deliverable**: Settings shows one section per tab, reached by mouse or keyboard, a section being built only when its tab is first opened.
- **Satisfies**: US1, US3; FR-001 to FR-005, FR-010, FR-011, FR-013; SC-001, SC-004, SC-005
- **Verify**: `e2e/settings-tabs.spec.ts` on the mock export in the three engines, and the client's Jest tests
- **Depends on**: —
- **Tier**: full

### M2 — Nothing requested before opening

- **Tasks**: T011–T024
- **Deliverable**: A section's data is requested only when its tab is first opened, and timers run only while it is shown.
- **Satisfies**: US2 scenarios 1, 2, 4, 5; FR-006, FR-007 (reopening), FR-009, FR-014, FR-015; SC-002
- **Verify**: the no-request case of `e2e/settings-tabs.spec.ts`, and `scripts/e2e/e2e-desk-browser.mjs` on the kind stack
- **Depends on**: M1
- **Tier**: full

### M3 — An indicator or a reason for every wait

- **Tasks**: T025–T042
- **Deliverable**: Every part of a section that waits shows a loading indicator, then its data or the reason it could not be read.
- **Satisfies**: US2 scenario 3; FR-007 (failure shown), FR-008, FR-012, FR-014, FR-015; SC-003
- **Verify**: the held cases of `e2e/settings-tabs.spec.ts` in the three engines, and the client's Jest tests
- **Depends on**: M2
- **Tier**: full
