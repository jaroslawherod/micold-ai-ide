---
description: "Task list for #2081 Add a project by GitHub URL"
---

# Tasks: Add a project by GitHub URL

**Input**: `specs/2081-add-project-by-url/` (spec, plan, research, data-model, contracts/add-project-url-ws.md)
**Tests**: mandatory (Constitution I): each test task precedes the code it covers and must fail first.

Format: `- [ ] T### [P?] [US?] description with path`. Rust runs through `scripts/build-lock.sh cargo ...`
or `mise run check`; the full gate is `mise run gate`.

## Phase 1: Setup

- [ ] T001 Add a local bare-repo fixture helper for clone tests (a `file://` base-URL seam) in `crates/micold-daemon/tests/support/` (reuse any existing git fixture there first)

## Phase 2: Foundational

- [ ] T002 [P] Test then implement `RepoIdentity` and `parse_github_url` (https and `git@` forms, case, `.git`, trailing slash, whitespace; refuse other host, extra path, credentials, port, query as `InvalidUrl`) and `RepoIdentity::from_project_identity` (`Some` only for `remote:github.com/o/r`) in `crates/micold-core/src/github_url.rs`, exported from `crates/micold-core/src/lib.rs` (FR-002, FR-009)
- [ ] T003 [P] Test then add `ClientMsg::ProjectAddUrl {req, url}`, `CloneStateWire` (`cloning` | `failed{reason}`, serde tag `state`), `CloneReasonWire` (`not_found_or_no_access`, `unreachable`, `disk_full`, `interrupted`, `other`; no free text), `ProjectSnapshot.clone: Option<{repo: "owner/repo", state}>` in `crates/micold-core/src/protocol/messages.rs`, and `PROTOCOL_VERSION` 89 in `crates/micold-core/src/protocol/version.rs`, with round-trip tests (FR-005, FR-014)
- [ ] T004 [P] Test then add `add_project` `url` (exactly one of `path`/`url`, else `bad_request`), `ServerBody::ProjectAdded`, `Project.clone` (carries `repo` `owner/repo` beside the state), refusal reasons `invalid_url`, `no_clone_root`, `not_ready` in `crates/micold-core/src/client_api/messages.rs`, with the contract's JSON examples as round-trip tests
- [ ] T005a Test first: cancel unit test in `crates/micold-daemon/src/repo_clone.rs` `#[cfg(test)]` (a cancelled `run_git` kills the child and leaves no `.partial-*`)
- [ ] T005 Refactor `crates/micold-daemon/src/repo_clone.rs`: make `git` a shared cancellable `run_git` (`CancelToken`); existing tests stay green (research R4)

## Phase 3: User Story 1 - Add a project by pasting a GitHub URL (P1) 🎯 MVP

**Goal**: a URL is accepted, acknowledged at once, cloned in the background, and becomes a normal project.
**Independent test**: orchestrator ws test submits a URL against a local bare repo; project appears and accepts a worktree.

- [ ] T006 [US1] Tests first: `crates/micold-daemon/tests/orchestrator/ws_projects.rs` add-by-url (`project_added` returned before clone ends, https and `git@` give one project, `invalid_url`, `no_clone_root`, worktree create works after clone) (SC-002, FR-003)
- [ ] T007a [US1] Test first in `crates/micold-daemon/src/repo_clone.rs` `#[cfg(test)]`: assert the built command (helper args, canonical `https://github.com/o/r.git`, anonymous without `gh`), not by running `gh`
- [ ] T007 [US1] Implement `ensure_clone_github` (canonical `https://github.com/o/r.git` into `<clone_root>/<owner>/<repo>`, per-command `gh auth git-credential` helper from `locate_gh_on_host`, anonymous when absent) in `crates/micold-daemon/src/repo_clone.rs` (FR-004, FR-012)
- [ ] T008 [US1] Implement the clone job in `crates/micold-daemon/src/project_clone.rs` (new): register project `cloning`, spawn clone, drop state on success; wire `ClientMsg::ProjectAddUrl` in `crates/micold-daemon/src/{server,state,catalog}.rs` (FR-003, FR-005)
- [ ] T009 [US1] Orchestrator `add_project` `url` handling and `project_added` reply in `crates/micold-daemon/src/orchestrator/ws.rs`; early `invalid_url` via `parse_github_url`
- [ ] T010 [US1] Regenerate API types with `scripts/api-types.sh` into `packages/protocol/src/generated/client-api.ts`; add `RealOrchestratorApi.addProjectByUrl` in `packages/protocol/src/real/RealOrchestratorApi.ts` with a request-shape test in `packages/protocol/tests/real/projects.test.ts`
- [ ] T011 [US1] Note the clone root and required `gh auth login` in `docs/user-guide/daemon-configuration.md` (Constitution VII)

## Phase 4: User Story 2 - Clone state and failure (P1)

**Goal**: clone state visible to every client; failures classified; Retry and Remove work; actions refused while not ready.
**Independent test**: add a nonexistent repo, see `failed(not_found_or_no_access)`, Retry restarts, Remove leaves no directory.

- [ ] T012 [US2] Tests first: reason classifier (stderr to `CloneReason`, no text on the wire, token scrubbed) in `crates/micold-daemon/src/project_clone.rs` `#[cfg(test)]` (FR-007, FR-014, SC-005)
- [ ] T013 [US2] Tests first in `crates/micold-daemon/tests/orchestrator/ws_projects.rs`: `not_ready_while_cloning` for `create_worktree` and session create; `forget_project` cancels the clone and deletes its directory (FR-006, FR-008, FR-013; `kill_mid_clone_leaves_no_partial` is T017's)
- [ ] T014 [US2] Implement classifier, `failed` transition, scrubbed daemon log in `crates/micold-daemon/src/project_clone.rs`; `clone` on project rows in `crates/micold-daemon/src/orchestrator/directory.rs`
- [ ] T015 [US2] Refuse `not_ready` in `DaemonDirectory::worktree`/session start (`crates/micold-daemon/src/orchestrator/directory.rs`) and re-check in the daemon's `WorktreeCreate`/session start (`crates/micold-daemon/src/server.rs`) (FR-006)
- [ ] T016 [US2] `ProjectRemove`/`forget_project`: cancel job, delete `<root>/<owner>/<repo>` and `.partial-*`, drop ledger entry; path-added projects keep files, in `crates/micold-daemon/src/{server,project_clone}.rs` (FR-008)

## Phase 5: User Story 3 - Survive restarts and repeats (P2)

**Goal**: no duplicates; interrupted clones recover.
**Independent test**: add a URL twice; restart mid-clone.

- [ ] T017 [US3] Tests first: dedupe against every catalog identity (cloned, path-added, concurrent adds, failed re-add restarts, cloning returned unchanged) and restart recovery order (sweep `.partial-*`, `cloning` to `failed(interrupted)`, drop orphan entries) in `crates/micold-daemon/tests/orchestrator/ws_projects.rs` (dedupe) and a new `crates/micold-daemon/tests/clone_restart.rs` (restart recovery, `kill_mid_clone_leaves_no_partial`), adding `mod clone_restart;` to `crates/micold-daemon/tests/main.rs` or `every_test_file_is_wired` fails; plus a `clones.json` ledger round-trip and atomic-write test (FR-009, FR-010, FR-013)
- [ ] T018 [US3] Implement the `clones.json` ledger (`{version, entries}` atomic write like `projects.json`), per-identity job registry and `project_clone::recover` (run after catalog load, before the socket accepts) in `crates/micold-daemon/src/project_clone.rs`, `state.rs`, `catalog.rs`
- [ ] T019 [US3] Run `mise run gate` for M1 and fix findings

## Phase 6: Web client (US1, US2 surfaces)

- [ ] T020 [P] [US1] Tests first: `AddProjectDialog` component test (URL field default, path form kept, validation, `no_clone_root` and `invalid_url` messages) in `apps/client/src/features/projects/`
- [ ] T021 [P] [US2] Tests first: sidebar cloning/failed row test (Retry, Remove, actions disabled) in `apps/client/src/features/sidebar/`
- [ ] T022 [US1] Implement the URL field in `apps/client/src/features/projects/AddProjectDialog.tsx`, reusing existing input and dialog primitives (FR-001, Principle VIII)
- [ ] T023 [US2] Implement cloning and failed rows with Retry (re-add `https://github.com/<repo>` from the row's `clone.repo`) and Remove in `apps/client/src/features/sidebar/Sidebar.tsx` (FR-005, FR-008)
- [ ] T024 [US2] Add all keys, one message per reason, to `apps/client/src/i18n/en.json` and `pl.json`; parity test stays green (FR-011)
- [ ] T025 Add the "Add a project by GitHub URL" section to `docs/user-guide/web-client.md` (Constitution VII)
- [ ] T026 Run `mise run gate` and quickstart A and B visual pass in the three browsers (`mise run client-e2e`)

## Dependencies and parallelism

Phase 2 before all stories; T002, T003, T004 parallel; T005 independent of them. US1 then US2 then US3 in the daemon
(shared `project_clone.rs`). Phase 6 depends on T010; T020 and T021 parallel.

## Implementation Strategy

MVP is M1 (daemon, wire, API): drivable by tests and the protocol test client. M2 adds the web surface.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Daemon, wire and API clone by URL 🎯 MVP

- **Tasks**: T001–T019
- **Deliverable**: a daemon and orchestrator that accept `add_project` with a URL, clone it with state, refuse work until ready, retry, remove and recover after restart, observable through the ws API and tests.
- **Satisfies**: US1 scenarios 1–3 (API level); US2 scenarios 1–3 (API level); US3 scenarios 1–2; FR-002–FR-010, FR-012–FR-014
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon ws_projects`; `mise run gate`
- **Depends on**: —
- **Tier**: full

### M2 — Web client and user guide

- **Tasks**: T020–T026
- **Deliverable**: the Add project dialog takes a GitHub URL, the sidebar shows cloning and failed rows with Retry and Remove, in English and Polish, documented in the user guide.
- **Satisfies**: US1 scenario 1 (UI); US2 scenarios 1–3 (UI); FR-001, FR-005, FR-008, FR-011
- **Verify**: quickstart sections A–C; `mise run client-e2e`
- **Depends on**: M1
- **Tier**: full
