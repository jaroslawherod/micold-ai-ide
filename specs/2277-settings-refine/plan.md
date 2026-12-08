# Implementation Plan: Refine Settings

**Branch**: `claude/project-thread-dshhmq` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/2277-settings-refine/spec.md`

## Summary

Make Settings list the projects the sidebar has, lay it out as full-screen Material cards, give each
project one card with all its settings, and add a per-project default prompt and per-project MCP
servers with write-only tokens.

Root cause of the "out of sync" report: the page reads `project_registry`, which `AddProject`,
`AddProjectUrl` and `ForgetProject` (`crates/micold-daemon/src/orchestrator/ws.rs`, executed by
`directory.rs` `add`, `add_url`, `forget`) never write. The fix keeps the registry the store of
per-project settings (spec Assumptions) and makes it follow the daemons' catalogs: write on add and
forget, reconcile on a daemon's connect, delete an entry explicitly.

Approach, by layer:

- **Registry sync (M1)**: `SqlProjectStore` gains `ensure`, `drop_placement`, `reconcile` and
  `delete`; `directory.rs` calls them after a daemon operation succeeds; `link.rs` reconciles on
  connect. The sidebar `Project` row gains `identity` so the client matches the two lists (FR-007).
- **Layout (M2)**: Settings leaves `AppShell`, becomes a full-window route with a back control, a
  sticky section index and a shared `SettingsCard` built on `react-native-paper` `Card`.
- **Default prompt (M3)**: one nullable column on `project_registry`, validated by
  `micold_core::prompt_template::PromptTemplate::parse`, read by `directory.rs` `prefill` before the
  daemon-wide template.
- **MCP servers (M4)**: no new store. An MCP server of a project is an #2175 upstream credential
  (`upstream_credentials`, value in an owner-only file) mapped to the project (`project_upstreams`),
  delivered by the existing relay (`grants_for`). M4 is a project-card UI over the existing
  `add/replace/remove_upstream_credential` and `map_project_upstreams` requests, plus the
  delete-with-entry rule of D1.

## Technical Context

**Language/Version**: Rust (workspace `rust-toolchain.toml`) for core and orchestrator; TypeScript with React Native Web (Expo, `react-native-paper` ^5.15.5) for the client.

**Primary Dependencies**: none new. Material cards are `react-native-paper` `Card` (already a dependency; used by `OverviewCard.tsx`). Before any dependency is added the implementer checks the latest version on crates.io or npm and records it in research.md; the plan expects none.

**Storage**: orchestrator SQL store (SQLite and PostgreSQL, `crates/micold-daemon/migrations/{sqlite,postgres}/`). One new migration `0012_project_default_prompt.sql` in both dialects (`ALTER TABLE project_registry ADD COLUMN default_prompt TEXT`). Upstream values stay in owner-only files (#2175); nothing secret enters SQL.

**Testing**: `cargo test` (core units; `crates/micold-daemon/tests/orchestrator/` integration over a real in-process orchestrator); kind e2e `crates/micold-e2e/tests/tokens/` (`mise run e2e-kind`); jest `apps/client/tests/` with the mock API; Playwright `apps/client/e2e/` in Chromium, Firefox and WebKit.

**Target Platform**: Linux orchestrator and daemons; web client in current Chromium, Firefox and Safari.

**Project Type**: web application (Rust orchestrator + daemons, one TypeScript client).

**Performance Goals**: Settings reflects an add or forget within 5 s (SC-001); the registry list is one query, polled at most every 5 s while the page is open.

**Constraints**: local mode works offline (no new service); no secret in any read, log, audit entry, error, page text or browser storage (SC-007); every string in `en.json` and `pl.json` (FR-012, SC-008).

**Scale/Scope**: tens of projects, a handful of MCP servers per project.

## What #2126 and #2175 already store (assumption check)

Checked against the code before planning; each row changes the plan.

| Fact (file) | Consequence |
|---|---|
| `project_registry` + `project_placements` keyed by identity; `ProjectIdentity::derive` (`core/project_identity.rs`) gives `remote:`/`override:`/`local:<daemon>:<path>`. `ProjectSnapshot` already carries `identity` and `path`; the client-facing `Project` row (`directory.rs` `add_project`, ~l.4357) does not. | Add `identity` to the client `Project` row (FR-007); the registry key is the daemon's identity, never recomputed by the orchestrator. |
| A stateless daemon keeps no catalog; after a restart it lists nothing and the orchestrator re-adds the registry's placements (`link.rs` `relist_placed`, #2126 M9, FR-023). **The registry's placements are the source of truth for that daemon.** | A naive "prune placements the daemon does not list" on connect would erase every placement of a restarted stateless daemon. Reconcile is add-only for a daemon that restarted (`restarted` from `observe_restart`, alone), run after `relist_placed` in the same task; otherwise full. `relist_placed` resurrects a project with a stale placement: for a stateless daemon the registry is the source of truth and forgetting the project again is the remedy (delete refuses a placed project); forget commits `drop_placement` before it acks. Decision R2 (deviation recorded). |
| `forget` removes the daemon project and its stored setup command (`keep_setup`), nothing in the registry. A forgotten project's registry row keeps token mapping, Git author, Jira, allowlist, `project_upstreams`. | Forget drops only the placement; the row stays when it holds settings (FR-003). Nothing is deleted implicitly. |
| `update_project` (`projects.rs`) already adds a row for an unseen identity; `migrate_daemon.rs` is its only automatic caller. | `ensure` reuses `update_project` semantics for add; no second write path. |
| #2175 stores MCP servers: `upstream_credentials(name, url, auth)` (tenant-unique `name`, `[A-Za-z0-9._-]{1,64}`), value in a file, `project_upstreams` mapping, `UpstreamService::grants_for` hands the project's credentials to the daemon, `UpstreamUrl::parse` already refuses non-HTTP(S) (FR-023). | FR-019 to FR-023 need no new store or relay code; M4 is UI plus delete-with-entry. A server name is unique orchestrator-wide, which is stricter than the spec's "unique in the project": the refusal says the name is taken orchestrator-wide. Decision R5. |
| `RegistryProject`/`RegistryProjectEntry` and `ProjectPatch` carry repo, branch, git identity, token, allowlist, jira, placements. | FR-015 holds by keeping these fields as they are; only `defaultPrompt` is added. |
| `directory.rs` `prefill` renders the daemon's `default_prompt_template` from its `Welcome` settings. | Project prompt is looked up first by the catalog project's identity (FR-017). |

## Constitution Check

*GATE: passes before Phase 0; re-checked after Phase 1 design (unchanged).*

- [x] **I. Test-First**: every task in tasks.md is a failing test first (the sync test is written against current code and must fail, SC-003). The Settings route and card components are tested by jest and Playwright; no GUI-glue exception is used (client is not iced).
- [x] **II. Multi-Session**: no session state touched; the prompt and MCP servers are per project and read at session start, so a running session keeps what it started with (FR-022).
- [x] **III. Worktree Integration**: no file or VCS operation; only the project registry changes.
- [x] **IV. Local-First**: works in local mode with the SQLite store and the owner-only value files; no new service or network path. Reconcile and relay run inside the orchestrator.
- [x] **V. TypeScript + RN client, Rust core**: client talks only through `@micold/protocol` types generated from Rust (`scripts/api-types.sh`; a change to `core/client_api` regenerates schema and types, checked by `-- --check`). New states are typed (`ProjectPatch.default_prompt: Option<Option<String>>`).
- [x] **VI. Linux daemons, web reach**: Playwright runs the new specs in Chromium, Firefox and WebKit; sticky index and Back behaviour are tested in all three; the token-leak scan runs in all three.
- [x] **VII. Documentation**: `docs/user-guide/web-client.md` (Settings page) and `docs/user-guide/orchestrator-mode.md` (registry follows the sidebar, delete, default prompt, MCP servers) change in the milestone that ships each behaviour.
- [x] **VIII. Reusable UI**: `SettingsCard` (typed props: `title`, `description`, `children`, `testID`, optional `collapsible`) and `SectionIndex` go to `apps/client/src/components/`; project groups use them, and `SecretInput` is reused for tokens.

No violations; Complexity Tracking is empty.

## Project Structure

### Documentation (this feature)

```text
specs/2277-settings-refine/
├── spec.md
├── plan.md              # this file
├── research.md          # decisions R1..R8 with rejected alternatives
├── data-model.md        # registry changes, reconcile rules, delete rules
├── quickstart.md        # manual verification and the test commands
├── contracts/
│   └── client-api.md    # additions to the client API (ws + generated types)
└── tasks.md             # /speckit-tasks, not this unit
```

### Source Code (existing modules marked; new marked `new`)

```text
crates/micold-core/src/
├── client_api/messages.rs        # Project.identity, RegistryProject.default_prompt, ProjectPatch.default_prompt,
│                                 #   RequestBody::DeleteProject, ServerBody::ProjectRegistry (unchanged shape)
├── prompt_template.rs            # MAX_PROJECT_PROMPT_CHARS, validate_project_prompt (reuses PromptTemplate::parse)
└── project_registry.rs           # ProjectEntry.default_prompt

crates/micold-daemon/
├── migrations/{sqlite,postgres}/0012_project_default_prompt.sql   # new
├── src/orchestrator/db/projects.rs   # SqlProjectStore: ensure, drop_placement, reconcile, delete; default_prompt column
├── src/orchestrator/projects.rs      # update_project: default_prompt; delete_project (unmaps, removes sole-use credentials)
├── src/orchestrator/upstreams.rs     # sole_use_names(identity): credentials mapped to no other project
├── src/orchestrator/directory.rs     # add, add_url, forget call the store; prefill reads default_prompt; Project.identity
├── src/orchestrator/link.rs          # reconcile on connect (add-only after a stateless restart)
├── src/orchestrator/ws.rs            # RequestBody::DeleteProject
└── tests/orchestrator/               # ws_registry_sync.rs (new), ws_project_prompt.rs (new), ws_project_delete.rs (new), project_registry.rs (extend)

crates/micold-e2e/tests/tokens/       # registry_sync.rs, project_prompt.rs, project_mcp.rs (new, kind)

packages/protocol/src/                # generated types (scripts/api-types.sh), api.ts (deleteProject), mock/index.ts, real/RealOrchestratorApi.ts

apps/client/
├── app/(app)/settings.tsx            # full-window route: no AppShell, back control, history
├── src/components/SettingsCard.tsx   # new (Paper Card, region landmark)
├── src/components/SectionIndex.tsx   # new (sticky, current-section mark)
├── src/features/settings/SettingsPage.tsx             # one scrolling page of cards; index; narrow stacking
├── src/features/settings/OrchestratorProjects.tsx     # list refresh, retry, placed-nowhere, delete
├── src/features/settings/ProjectCard.tsx              # new: groups, per-group save
├── src/features/settings/ProjectPromptGroup.tsx       # new (M3)
├── src/features/settings/ProjectMcpGroup.tsx          # new (M4), uses SecretInput
├── src/i18n/{en,pl}.json             # every new string
├── tests/settings/                   # jest
└── e2e/                              # Playwright (mock): settings-sync, settings-layout, settings-project-card, settings-prompt, settings-mcp
apps/client/e2e/stack/                # real-stack specs where the stack config applies
docs/user-guide/{web-client,orchestrator-mode}.md
```

**Structure Decision**: the existing split (core types, `micold-daemon` orchestrator module, `@micold/protocol`, `apps/client`). No new crate or package.

## Milestones (4, MCP last)

| M | Delivers | Spec | Depends |
|---|---|---|---|
| M1 | Registry follows the sidebar; delete entry; Settings project list refreshes, retries, marks placed-nowhere; `Project.identity` | US1, FR-001..FR-007, SC-001..003 | none |
| M2 | Full-screen Settings route, `SettingsCard`, `SectionIndex`, one project card with the existing groups, per-group save | US2, US3, FR-008..FR-015, FR-012, SC-004, SC-005 | M1 (list) |
| M3 | Default prompt per project: store, validation, prefill, group | US4, FR-016..FR-018, SC-006 | M2 (card) |
| M4 | MCP servers and tokens per project: group, create+map, replace, remove, pick existing, delete-with-entry | US5, FR-019..FR-024, SC-007 | M2, M1 (delete) |

Each milestone ships its strings (`en.json` and `pl.json`), docs, jest, Playwright (three browsers)
and, where the orchestrator stores something, a kind e2e. M1 and M3 and M4 change `core/client_api`,
so each regenerates `packages/protocol` with `scripts/api-types.sh` (cloud: no `mise`; run the
script directly) and bumps nothing in `PROTOCOL_VERSION` unless the daemon wire changes (it does
not: the new field is on the client API).

## Requirement map

| FR | Where |
|---|---|
| FR-001 | `directory.rs` `add`, `add_url` call `SqlProjectStore::ensure(identity, placement)` after the daemon accepts; identity from the daemon's `ProjectAdded` reply / catalog |
| FR-002 | `directory.rs` `forget` calls `drop_placement` and commits before it acks the reply; the store removes the row when it has no placement and no stored settings (data-model.md, "empty"). `prune_empty_unplaced`, a startup sweep, removes empty rows that already have no placement (US1 sc.5) |
| FR-003 | `delete` (new `DeleteProject`), refused while placed; `OrchestratorProjects` marks `placements.length === 0` and offers delete with confirmation |
| FR-004 | `link.rs`: one spawned task per connect, `relist_placed` then add-only reconcile when `restarted`, else full reconcile (no race); startup runs it for every online daemon as each connects (the link layer is the only place a catalog is known); R2 |
| FR-005 | client: refetch on snapshot project-set change and every 5 s while mounted; refetch on mount |
| FR-006 | `OrchestratorProjects` load-failure state with retry; the empty message only after a successful load |
| FR-007 | `Project.identity` in the client snapshot; client matches placements by `(daemon, path)` and identity |
| FR-008 | `settings.tsx` renders `SettingsPage` without `AppShell`; back control `router.back()` with `/` fallback |
| FR-009, FR-010, FR-011 | `SettingsCard`, `SectionIndex`, `accessibilityRole="region"` + `accessibilityLabel`, theme tokens (`theme/tokens.generated`) for contrast |
| FR-012 | `en.json`, `pl.json`, catalog test + pseudo-locale check |
| FR-013, FR-014, FR-015 | `ProjectCard` groups, each its own `useRequest`; values read from the existing `RegistryProjectEntry` fields |
| FR-016, FR-018 | `validate_project_prompt` in core, called by `update_project`; limit constant sent in the entry (`defaultPromptMax`) so the UI shows it |
| FR-017 | `prefill` (`directory.rs`): identity from `ProjectSnapshot.identity` found in the catalog; `default_prompt` read from `SqlProjectStore` by identity through `spawn_blocking`; the project prompt, when set, replaces the daemon template and goes through `render_text` |
| FR-019..FR-023 | `ProjectMcpGroup` over existing upstream requests; `UpstreamUrl::parse` and `UpstreamName::parse` do the refusals |
| FR-020, FR-021 | unchanged #2175 path: `UpstreamService` file store, audit by name, `grants_for`; `SecretInput` cleared after save |
| FR-022 | `UpstreamService::replace/remove` (existing) remove the old value file; sessions read at start |
| FR-024 | same `token_store` gate as `UpdateProject`/`MapProjectUpstreams`; test with a non-owner |
| FR-025 | Test strategy below |

## Test strategy

| Requirement | Layer |
|---|---|
| FR-001, FR-002, FR-004, FR-007 | daemon integration `ws_registry_sync.rs` (real in-process orchestrator + fake daemon): add by path and URL, forget, two daemons, reconcile on connect, stateless restart with empty catalog keeps placements (relist then add-only, no race); forget commits before the daemon reply is acked and a reconnect does not resurrect it; `prune_empty_unplaced` removes empty unplaced rows and keeps rows with settings. **Red first on current code** (SC-003). |
| FR-001..FR-005 end to end | kind e2e `registry_sync.rs`: add a project through the API, list the registry, forget, list again; the poll interval bound is asserted (SC-001) |
| FR-004 restart | kind e2e case in `crates/micold-e2e/tests/restart` restarting the daemon: placements survive, a forgotten project stays forgotten |
| FR-003 | `ws_project_delete.rs`: refused while placed; deletes mapping, token mapping, sole-use credentials; keeps a shared credential |
| FR-005, FR-006 | jest (`orchestratorProjects.test.tsx`): refetch on snapshot change, retry after failure, no empty message on failure; Playwright `settings-sync.spec.ts` on the mock (add in sidebar, Settings follows) in three browsers |
| FR-008..FR-011, SC-004, SC-005 | Playwright `settings-layout.spec.ts` (three browsers): no sidebar, Back, regions with names, sticky index, no horizontal scroll at 360 and 1920 px; contrast via the existing theme-token test |
| FR-012, SC-008 | `tests/i18n/catalog.test.ts` and `pseudo.test.ts`, Playwright pseudo-locale spec |
| FR-013..FR-015 | jest `projectCard.test.tsx` (each group, per-group failure keeps other edits), Playwright `settings-project-card.spec.ts` |
| FR-016..FR-018, SC-006 | core unit (`validate_project_prompt`), `ws_project_prompt.rs` (prefill order, clear falls back, refusal stores nothing, restart persists), kind e2e `project_prompt.rs` |
| FR-019..FR-024, SC-007 | `ws_project_delete.rs` + `relay` tests for grants; kind e2e `project_mcp.rs` with a planted marker value: absent from every list response, orchestrator log, audit, the session environment; Playwright `settings-mcp.spec.ts` also covers the refusal text for a name already taken orchestrator-wide, and scans page text, `localStorage`, `sessionStorage`, cookies in all three browsers |
| Mock parity | `packages/protocol/tests` mock-vs-real contract cases for `deleteProject`, `defaultPrompt`; jest mock cases for the new states |
| Visual pass | quickstart §B: light and dark, 360/1440 px (Chromium screenshot spec) |

## Complexity Tracking

None.
