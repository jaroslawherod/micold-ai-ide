# Plan drift, M2 (T021-T029)

`scripts/autopilot/plan-drift.sh` matches only some extensions (no `ts`/`tsx`) and no `(app)` in a
path, so it lists every M2 file as UNPLANNED. Each changed path below, with why it changed. Paths
the tasks name are marked *planned*.

| Path | Reason |
|---|---|
| apps/client/app/(app)/settings.tsx | planned (T026) |
| apps/client/src/components/SettingsCard.tsx | planned (T025) |
| apps/client/src/components/SectionIndex.tsx | planned (T025) |
| apps/client/src/features/settings/SettingsPage.tsx | planned (T026) |
| apps/client/src/features/settings/ProjectCard.tsx | planned (T027) |
| apps/client/src/features/settings/OrchestratorProjects.tsx | planned (T027) |
| apps/client/src/i18n/en.json | planned (T028) |
| apps/client/src/i18n/pl.json | planned (T028) |
| docs/user-guide/web-client.md | planned (T028) |
| apps/client/e2e/settings-layout.spec.ts | planned (T021) |
| apps/client/e2e/settings-project-card.spec.ts | planned (T023) |
| apps/client/e2e/pseudo.spec.ts | planned (T024 pseudo-locale case): adds the projects section |
| apps/client/tests/settings/settingsCard.test.tsx | planned (T022) |
| apps/client/tests/settings/sectionIndex.test.tsx | planned (T022) |
| apps/client/tests/settings/projectCard.test.tsx | planned (T023) |
| apps/client/tests/i18n/catalog.test.ts | planned (T024): new Settings keys in en and pl, dropped keys gone |
| apps/client/tests/i18n/pseudo.test.ts | planned (T024): new Settings strings pseudo-localize with placeholders kept |
| apps/client/tests/theme/contrast.test.ts | T024 "theme-token test": no contrast test existed; new WCAG 4.5:1 check of the token pairs SettingsCard and SectionIndex draw, light and dark |
| apps/client/src/features/settings/DaemonConnections.tsx | T026: section content now sits in a SettingsCard; drops its own section heading |
| apps/client/src/features/settings/DaemonSettingsSection.tsx | T026: daemon sections render as cards (FR-010) |
| apps/client/src/features/settings/OrchestratorUpstreams.tsx | T026: wrapped in a SettingsCard; own heading removed |
| apps/client/src/features/settings/OrchestratorGithubTokens.tsx | T026: wrapped in a SettingsCard; own heading removed |
| apps/client/src/features/settings/EnvAllowlistEditor.tsx | T027: `headed` prop so the ProjectCard group title is not repeated |
| apps/client/src/features/settings/GitAuthorEditor.tsx | T027: reused as the Git author group of ProjectCard; group title moved to the card |
| apps/client/src/features/settings/ProjectSettingsEditor.tsx | T027: Jira and repository groups split out so each saves alone (FR-014) |
| apps/client/e2e/settings-allowlist.spec.ts | T026: selectors follow the card layout (no drawer) |
| apps/client/e2e/settings-sync.spec.ts | T026: selectors follow the card layout (no drawer) |
| apps/client/e2e/settings-shortcuts.spec.ts | T026: opens the full-window route instead of the drawer |
| apps/client/e2e/settings-project-config.spec.ts | T027: groups now in ProjectCard |
| apps/client/e2e/settings.spec.ts | T026: full-window route, Close control |
| apps/client/e2e/topbar.spec.ts | T026: Settings opens a route, not a drawer |
| apps/client/e2e/daemons.spec.ts | T026: test id `settings-body-daemons` after the card change |
| apps/client/e2e/settings-drawer.spec.ts | T026: deleted; the drawer no longer exists, settings-layout.spec.ts covers the route |
| apps/client/tests/shell/SettingsDrawer.test.tsx | T026: deleted with the drawer |
| apps/client/tests/shell/SettingsDrawerNarrow.test.tsx | T026: deleted with the drawer; narrow stacking covered by sectionIndex/settingsCard tests |
| apps/client/tests/shell/SettingsRoute.test.tsx | T026: route without AppShell, back with `/` fallback |
| apps/client/tests/settings/SettingsPage.test.tsx | T026: page of cards and index |
| apps/client/tests/settings/orchestratorProjects.test.tsx | T027: ProjectCard wiring |
| apps/client/tests/settings/projectSettings.test.tsx | T027: per-group saves |
| apps/client/tests/support/mockRouter.ts | T026: test router gains `canGoBack` for the back fallback |
| apps/client/tests/support/settings.tsx | T027: fixture also renders the Projects section |
