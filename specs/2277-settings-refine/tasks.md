---

description: "Task list for Refine Settings (#2277)"
---

# Tasks: Refine Settings

**Input**: Design documents from `/specs/2277-settings-refine/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/client-api.md, quickstart.md

**Tests**: MANDATORY (Constitution I, Test-First). In every milestone the test tasks come first, must be seen failing for the right reason, then the code that passes them.

**Documentation**: MANDATORY (Constitution VII). Each milestone updates `docs/user-guide/web-client.md` and/or `docs/user-guide/orchestrator-mode.md` for what it ships.

**Cloud**: no `mise`; run `scripts/api-types.sh` and `scripts/build-lock.sh cargo ...` directly. Every new string goes in both `en.json` and `pl.json`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: parallel (different files, no dependency on an incomplete task)
- **[Story]**: US1..US5 (spec.md)

## Phase 1: Setup and Foundational (milestone M1)

- [x] T001 Run `scripts/api-types.sh -- --check` and the existing `crates/micold-daemon/tests/orchestrator/project_registry.rs` on the untouched branch; note the baseline in the ledger.
- [x] T002 [US1] Test (red): `Project` snapshot row carries `identity` (serde default empty from old orchestrators) in `crates/micold-core/src/client_api/messages.rs` tests; and `RequestBody::DeleteProject` round-trips.
- [x] T003 [US1] Add `Project.identity` and `RequestBody::DeleteProject { project, remove_credentials }` to `crates/micold-core/src/client_api/messages.rs`; regenerate with `scripts/api-types.sh` (`packages/protocol/schema`, `src/generated`).

## Phase 2: User Story 1 - Settings lists the projects I actually have (P1) MVP (milestone M1)

**Independent test**: add a project through the API, find it in the registry; forget it, find it gone.

### Tests first (US1)

- [x] T004 [US1] Test (red on current code, SC-003) `crates/micold-daemon/tests/orchestrator/ws_registry_sync.rs` (new): add by path, by URL and by clone appears in the registry with its placement; forget removes the placement and an empty row; a row with stored settings stays placed nowhere; same repo from two daemons is one project with two placements; forget commits before the ack and a reconnect does not resurrect it; a save racing a forget does not re-create the row.
- [x] T005 [US1] Test (red) in the same file: reconcile on connect adds placements the daemon lists and prunes ones it does not (daemon that did not restart); a stateless daemon that restarted with an empty catalog keeps its placements (`relist_placed` then add-only reconcile, one task, no race); `prune_empty_unplaced` removes empty unplaced rows and keeps rows with settings.
- [x] T006 [US1] Test (red) `crates/micold-daemon/tests/orchestrator/ws_project_delete.rs` (new): delete refused with `still_placed`, `unknown_project`, `credentials_changed`; success removes the entry, token mapping, `project_upstreams` mapping and sole-use credentials, keeps a shared credential; non-owner refused (FR-024); audited `project.deleted` with names only.
- [x] T007 [P] [US1] Test (red) store unit tests in `crates/micold-daemon/tests/orchestrator/project_registry.rs`: `ensure`, `drop_placement`, `reconcile` (full and add-only), `delete`, `prune_empty_unplaced`, idempotence, both SQLite and PostgreSQL where the file already runs both.
- [x] T008 [P] [US1] Test (red) jest `apps/client/tests/settings/orchestratorProjects.test.tsx`: refetch on snapshot project-set change, 5 s poll while mounted, load on mount, load failure shows retry and never the empty message, entry marked placed nowhere with delete after confirmation, one entry when `identity` matches (FR-007).
- [x] T009 [P] [US1] Test (red) Playwright `apps/client/e2e/settings-sync.spec.ts` on the mock (Chromium, Firefox, WebKit): add (path, URL and clone) in the sidebar, Settings follows; forget, it goes; placed-nowhere delete flow.
- [x] T010 [P] [US1] Test (red) mock-vs-real contract cases for `deleteProject` in `packages/protocol/tests`.
- [x] T011 [US1] Test (red) kind e2e `crates/micold-e2e/tests/tokens/registry_sync.rs` (add by path, URL and clone, list, forget, list; poll bound of SC-001) and a case in `crates/micold-e2e/tests/restart` (placements survive a daemon restart, a forgotten project stays forgotten).

### Implementation (US1)

- [x] T012 [US1] `SqlProjectStore` in `crates/micold-daemon/src/orchestrator/db/projects.rs`: `ensure`, `drop_placement` (removes an empty row), `reconcile(daemon, listed, mode)`, `delete`, `prune_empty_unplaced`; both dialects.
- [x] T013 [US1] `crates/micold-daemon/src/orchestrator/upstreams.rs`: `sole_use_names(identity)`; `projects.rs`: `delete_project` (refusals, unmap, remove sole-use credentials, audit).
- [x] T014 [US1] `directory.rs`: `add`, `add_url` and the clone path call `ensure` after the daemon accepts; `forget` calls `drop_placement` and commits before it acks; `add_project` fills `Project.identity`.
- [x] T015 [US1] `link.rs`: one spawned task per connect, `relist_placed` then add-only reconcile when `restarted`, else full reconcile; startup sweep `prune_empty_unplaced` (R2).
- [x] T016 [US1] `ws.rs`: route `RequestBody::DeleteProject`, same authorisation as `UpdateProject`.
- [x] T017 [P] [US1] `packages/protocol/src/api.ts`, `mock/index.ts`, `real/RealOrchestratorApi.ts`: `deleteProject`; the mock registry follows mock add and forget with the same refusals.
- [x] T018 [US1] `apps/client/src/features/settings/OrchestratorProjects.tsx`: refetch on snapshot change and every 5 s, load-failure state with retry, placed-nowhere mark, delete with confirmation, match by identity; strings in `en.json` and `pl.json`.
- [x] T019 [US1] User guide: `docs/user-guide/orchestrator-mode.md` (registry follows the sidebar, placed nowhere, delete) and `docs/user-guide/web-client.md` (Settings list refresh and retry).
- [x] T020 [US1] Confirm T004 to T011 pass; `scripts/api-types.sh -- --check` clean; clippy and fmt.

## Phase 3: User Stories 2 and 3 - full-screen cards, one card per project (milestone M2)

**Independent test**: open Settings: no sidebar, titled cards, working Back, section index; open a project card and find each existing setting in its group.

- [x] T021 [P] [US2] Test (red) Playwright `apps/client/e2e/settings-layout.spec.ts` (three browsers): no app sidebar, Back control and browser Back return to the previous view, each section a named region with visible boundary, sticky section index that marks the current section, Git author group reachable in one action (SC-004), no horizontal scroll at 360 and 1920 px (SC-005), Tab order follows the visual order of sections and controls (FR-011).
- [x] T022 [P] [US2] Test (red) jest `apps/client/tests/settings/settingsCard.test.tsx` and `sectionIndex.test.tsx`: props, `accessibilityRole="region"` and label, current-section mark, narrow stacking.
- [x] T023 [P] [US3] Test (red) jest `apps/client/tests/settings/projectCard.test.tsx` and Playwright `apps/client/e2e/settings-project-card.spec.ts`: every existing group present, values unchanged (FR-015), one group failing keeps other groups' edits (FR-014), each group saves alone.
- [x] T024 [P] [US2] Test (red) i18n: `tests/i18n/catalog.test.ts`, `pseudo.test.ts` and a pseudo-locale Playwright case cover the new strings (SC-008); contrast via the theme-token test (FR-011).
- [x] T025 [US2] `apps/client/src/components/SettingsCard.tsx` (Paper `Card`; `title`, `description`, `children`, `testID`, optional `collapsible`) and `SectionIndex.tsx` (sticky, current-section mark).
- [x] T026 [US2] `apps/client/app/(app)/settings.tsx`: full-window route without `AppShell`, back control with `router.back()` and `/` fallback; `SettingsPage.tsx` one scrolling page of cards, index, narrow stacking.
- [x] T027 [US3] `apps/client/src/features/settings/ProjectCard.tsx`: titled groups (repository and branch, token, Git author, Jira, allowlist, placements), each its own `useRequest` and save; wire into `OrchestratorProjects.tsx`.
- [x] T028 [US2] Strings in `en.json` and `pl.json`; user guide `docs/user-guide/web-client.md` (full-screen Settings, cards, index, per-project card).
- [x] T029 [US2] Visual pass of quickstart section B (light and dark, 360 and 1440 px); confirm T021 to T024 pass.

## Phase 4: User Story 4 - default prompt per project (milestone M3)

**Independent test**: set a prompt on a project, start a session there and see it prefilled; another project shows the daemon default.

- [x] T030 [P] [US4] Test (red) core unit in `crates/micold-core/src/prompt_template.rs`: `validate_project_prompt` refuses the same reasons as `PromptTemplate::parse` plus `too_long`, accepts at the limit.
- [x] T031 [US4] Test (red) `crates/micold-daemon/tests/orchestrator/ws_project_prompt.rs` (new): set, refusal stores nothing, clear falls back to the daemon template, prefill order project then daemon (replaces, D2), persists across an orchestrator restart, non-owner refused (FR-024), `defaultPromptMax` returned.
- [x] T032 [P] [US4] Test (red) jest `projectPrompt.test.tsx` and Playwright `apps/client/e2e/settings-prompt.spec.ts` (three browsers): edit, limit shown, refusal text, clear; mock-vs-real contract case for `defaultPrompt`; kind e2e `crates/micold-e2e/tests/tokens/project_prompt.rs` (SC-006).
- [x] T033 [US4] Core: `MAX_PROJECT_PROMPT_CHARS`, `validate_project_prompt`; `RegistryProject.default_prompt`, `default_prompt_max`, `ProjectPatch.default_prompt` in `messages.rs` and `project_registry.rs` `ProjectEntry.default_prompt`; regenerate with `scripts/api-types.sh`.
- [x] T034 [US4] Migration `crates/micold-daemon/migrations/{sqlite,postgres}/0012_project_default_prompt.sql`; store column in `db/projects.rs`; `projects.rs` `update_project` validates and stores.
- [x] T035 [US4] `directory.rs` `prefill`: look the project up in the catalog by identity, read `default_prompt` from the store through `spawn_blocking`, render through `render_text`.
- [x] T036 [US4] `packages/protocol` mock and real `defaultPrompt`; `ProjectPromptGroup.tsx` in the project card; strings in both languages.
- [x] T037 [US4] User guide: `docs/user-guide/orchestrator-mode.md` and `web-client.md` (per-project default prompt, replaces the daemon default).
- [x] T037a [US4] Confirm T030 to T032 pass; `scripts/api-types.sh -- --check` clean; clippy and fmt.

## Phase 5: User Story 5 - MCP servers and tokens per project (milestone M4, last)

**Independent test**: add a server with a token to a project; reload and see "saved" with no value anywhere; a session is served through the relay.

- [x] T038 [US5] Test (red) `ws_project_delete.rs` extension and a relay test: a project's servers map to its credentials, `grants_for` serves them, replace and remove delete the old value file, an invalid address and a name taken orchestrator-wide are refused with nothing stored, non-owner refused.
- [x] T039 [P] [US5] Test (red) kind e2e `crates/micold-e2e/tests/tokens/project_mcp.rs`: planted marker value absent from every list response, orchestrator log, audit and the session environment (SC-007).
- [x] T040 [P] [US5] Test (red) jest `projectMcp.test.tsx` and Playwright `apps/client/e2e/settings-mcp.spec.ts` (three browsers): add with token, pick an existing credential, replace, remove, refusal texts; `SecretInput` cleared after save; scan page text, `localStorage`, `sessionStorage` and cookies for the marker.
- [x] T041 [US5] `ProjectMcpGroup.tsx` over `add/replace/remove_upstream_credential` and `map_project_upstreams` (create and map, pick existing); delete-with-entry confirmation naming the credentials (D1) passing `remove_credentials`; mock parity in `packages/protocol`.
- [x] T042 [US5] Strings in both languages; user guide `docs/user-guide/orchestrator-mode.md` (MCP servers per project, write-only tokens, delete with the entry).
- [x] T043 [US5] Confirm T038 to T040 pass; token-leak scan in all three browsers.

## Dependencies and order

M1 first (list, identity, delete). M2 needs M1's list. M3 needs M2's card. M4 needs M2's card and M1's delete. Within a milestone: tests, then code, then docs.

## Implementation Strategy

MVP is M1: the list is right. M2 to M4 each ship on their own PR; the UI of a story is reachable in the milestone that adds it.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Registry follows the sidebar 🎯 MVP

- **Tasks**: T001–T020
- **Deliverable**: Settings lists the projects the sidebar has, refreshes after add or forget, shows a retry on failure, marks placed-nowhere entries and deletes them after confirmation.
- **Satisfies**: US1 acceptance scenarios 1–5; FR-001–FR-007, FR-024 (delete), FR-025 (US1 part); SC-001–SC-003
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_registry_sync`; jest `orchestratorProjects`; Playwright `settings-sync`; quickstart §A
- **Depends on**: —
- **Tier**: full

### M2 — Full-screen card layout and project card

- **Tasks**: T021–T029
- **Deliverable**: Settings is a full-window page of Material cards with a back control and a sticky section index, with one card per project grouping its existing settings.
- **Satisfies**: US2 and US3 acceptance scenarios; FR-008–FR-015; SC-004, SC-005, SC-008
- **Verify**: Playwright `settings-layout` and `settings-project-card` in three browsers; quickstart §B
- **Depends on**: M1
- **Tier**: full

### M3 — Default prompt per project

- **Tasks**: T030–T037a
- **Deliverable**: A project can store a default prompt that replaces the daemon-wide default when a new session is prefilled.
- **Satisfies**: US4 acceptance scenarios; FR-016–FR-018, FR-024 (prompt); SC-006
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_project_prompt`; Playwright `settings-prompt`; kind e2e `project_prompt`
- **Depends on**: M2
- **Tier**: full

### M4 — MCP servers and tokens per project

- **Tasks**: T038–T043
- **Deliverable**: A project card manages MCP servers with write-only tokens delivered through the credential relay; deleting an entry offers to remove its credentials.
- **Satisfies**: US5 acceptance scenarios 1–5; FR-019–FR-024; SC-007
- **Verify**: kind e2e `project_mcp`; Playwright `settings-mcp` (three browsers); relay tests
- **Depends on**: M1, M2
- **Tier**: full
