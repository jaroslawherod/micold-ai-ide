# Tasks: Mapped MCP upstreams in every session of a project

**Input**: `specs/2630-mapped-upstreams-all-sessions/` (spec.md, plan.md, research.md, data-model.md,
contracts/client-api.md, quickstart.md)

**Tests**: mandatory (Constitution I, plan *Test strategy*): each change starts from a failing test.

Format: `- [ ] T### [P?] [US?] description with file path`. Orchestrator integration tests live in
`crates/micold-daemon/tests/orchestrator/`.

## Phase 1: Setup

- [X] T001 [US1] Pin research R1 first: add an orchestrator integration test in `crates/micold-daemon/tests/orchestrator/ws_session_token.rs` that maps an upstream, creates a session from the client, and asserts `<data_dir>/mcp/<id>.json` holds `micold-<name>` with the relay URL and no secret (US1 AS1, FR-001, FR-002, SC-001, SC-003). In the same test, call `micold-<name>` through the relay and assert the upstream receives the credential's own header (US1 AS2), and that the audit log holds `upstream.handed` (actor `orchestrator`, naming credential and project, no value; FR-004). If it fails for a reason R1 does not explain, stop and revisit R1 and ledger D5 before T002 onward (escalate).

## Phase 2: Foundational

None. The shared pieces (`TaskBook::work_order_at`, `UpstreamService::map` change report) are small and sit in the story that needs them.

## Phase 3: User Story 1 - A mapped upstream reaches a session started from the app (P1) 🎯 MVP

**Goal**: sessions started from the app, and sessions of a running location when the mapping changes, hold the project's upstreams (Design 1).

**Independent test**: map an upstream, start a session, then change the mapping; the location task's holdings follow.

- [X] T002 [US1] Failing tests in `crates/micold-daemon/tests/orchestrator/ws_upstreams.rs`: map after create re-orders the location task so it holds the new upstream (FR-006); unmap makes the old relay token refused (FR-009); a project with nothing mapped gets no upstream entries (US1 AS3); a work-order session keeps one `micold-<name>` per name (FR-005, US1 AS4).
- [X] T003 [US1] Make `UpstreamService::map` in `crates/micold-daemon/src/orchestrator/upstreams.rs` report whether the mapped set changed; in `crates/micold-daemon/src/orchestrator/ws.rs` `RequestBody::MapProjectUpstreams` call `self.directory.project_upstreams_changed(&project)` (the `rehold_project` path, `Hold::Change`, ledger D9) when it did (FR-006, FR-009, research R2).
- [X] T004 [US1] Add lease-lapse and recovery test on a location task (relay call fails with a named reason once the lease lapses, works again after the link returns) in `crates/micold-daemon/tests/orchestrator/ws_session_token.rs` (FR-014, SC-006); make it pass without code change if research R6 holds, else fix in `crates/micold-daemon/src/orchestrator/directory.rs`.

**Checkpoint**: US1 observable via `ws_session_token` and `ws_upstreams` tests.

## Phase 4: User Story 2 - Restart a session with a configuration refresh (P2)

**Goal**: a `restart_session` request and menu item re-order the location and restart the CLI with a fresh binding on the same conversation (Design 2).

**Independent test**: session in P, map an upstream, restart with refresh; the binding file lists `micold-<name>` and the history is kept.

- [X] T005 [P] [US2] Failing core tests in `crates/micold-core/src/client_api/messages.rs` and `classify.rs`: `restart_session {daemon, session}` parses, is answered `ok`, and classifies with `end_session` (same role) (contracts/client-api.md).
- [X] T006 [P] [US2] Failing integration tests in `crates/micold-daemon/tests/orchestrator/ws_session_token.rs`: `restart_session` on a location with no task begins one and the binding file lists `micold-<name>` (FR-001, FR-007, FR-008); restart of a live session resumes (`--resume`) with the new entry; unmap then restart removes the entry and the old token is refused (FR-009); work-order location keeps one entry per name (FR-005); a run-group session in an untasked location has `micold` only and `restart_session` gives it the upstream (D6); unknown daemon or session is `not_found`; a daemon without `mcp-relay/1` and a mapped project is `upstream_unsupported`; no credential value in files or logs (SC-003); a session started with the tool server off, then enabled, is bound by `restart_session` (`micold` and `micold-<name>`, US2 AS3, FR-008); a crash respawn after a new mapping keeps the start-time binding file unchanged (US2 AS4); a refused or failed location hold fails `restart_session` with that error and the session is neither stopped nor restarted (FR-007); a daemon-side start makes no orchestrator request (FR-013).
- [X] T007 [US2] Add `RequestBody::RestartSession { daemon: String, session: String }` and its classification in `crates/micold-core/src/client_api/messages.rs` and `classify.rs`; regenerate the client API types with `mise run api-types`.
- [X] T008 [US2] Failing unit test first, then add `TaskBook::work_order_at(daemon, identity, dir)` in `crates/micold-daemon/src/orchestrator/task_book.rs` (matches `TaskRow.dir` against the session's worktree directory name, returns a non-location task) with a unit test.
- [X] T009 [US2] Implement `Directory::restart_session` and `InProcess::restart_session` in `crates/micold-daemon/src/orchestrator/directory.rs`: `hold_location` (`Hold::Change` if `shared.tasks()` books the location task, else `Hold::Begin`; skipped when `work_order_at` finds a work-order task), then `SessionStop` when live, `SessionRestart { allow_additional_session: true }`, Ping/Pong; a refused or failed hold fails the request and no restart follows. Handle `RequestBody::RestartSession` in `orchestrator/ws.rs`.
- [X] T010 [P] [US2] Failing client test in `apps/client/tests/session/SessionContent.test.tsx`: the session menu item *Restart and refresh configuration* sends `restart_session`; en and pl strings exist.
- [X] T011 [US2] Add `orchestrator.restartSession` to the client's orchestrator API module (find it with `grep -rn orchestrator apps/client/src/api`, or beside the module that sends `map_project_upstreams`) and the menu item (`OverflowMenu`) in `apps/client/src/features/session/SessionContent.tsx`, strings in `apps/client/src/i18n/en.json` and `pl.json` (Principles V, VIII).
- [X] T012 [US2] Failing E2E, written before T007: `crates/micold-e2e/tests/tokens/restart_refresh.rs` and `apps/client/e2e/session-restart-refresh.spec.ts` (Chromium, Firefox, WebKit): map an upstream while a session runs, click *Restart and refresh configuration*; the history keeps the earlier message and the MCP config names `micold-<name>`; menu item fully visible (quickstart §B steps 1 to 4).
- [X] T013 [US2] Update `docs/user-guide/orchestrator-mode.md` § *Credentials for MCP tools*: mapped upstreams reach every session of the project, *Restart and refresh configuration*, the per-location token wording fixed (FR-015, Principle VII).

**Checkpoint**: quickstart §B steps 1 to 4 pass.

## Phase 5: User Story 3 - A skipped binding says why in the app (P2)

**Goal**: a live `binding_notice` from daemon to the session view (Design 3).

**Independent test**: provoke each skip reason; the session shows a notice naming upstreams and files only.

- [X] T014 [P] [US3] Failing core unit tests in `crates/micold-core/src/mcp/binding.rs`: `BindingNotice::from(&SkipReason)` for every variant (`disabled`, `unsupported{reason}`, `name_taken{file}`, `server_unavailable`, `write_failed{error}`, `unbound_at_start`, `relay_unavailable{upstreams: Vec<String>}`), never a token or value; serde round trip with `#[serde(tag = "kind", rename_all = "snake_case")]`.
- [X] T015 [P] [US3] Failing daemon tests in `crates/micold-daemon/tests/mcp_binding_spawn.rs` (the skip paths need its spawn sandbox, so not `state.rs` lib tests): notice set per skip reason; `None` after a fully bound start (FR-010, D4); kept as `unbound_at_start` on respawn; removed on delete; `with_relay_servers` without a relay yields `relay_unavailable` with names.
- [X] T016 [US3] Add `BindingNotice` and `impl From<&SkipReason>` in `crates/micold-core/src/mcp/binding.rs` (`schemars::JsonSchema`).
- [X] T017 [US3] Add `#[serde(default)] pub binding_notice: Option<BindingNotice>` to `SessionSummary` in `crates/micold-core/src/protocol/messages.rs` and to the client API session in `client_api/messages.rs`; bump `PROTOCOL_VERSION` 113 to 114 with a note in `protocol/version.rs`; update the schema hash and regenerate TS types with `mise run api-types`.
- [X] T018 [US3] In `crates/micold-daemon/src/state.rs` keep `Inner.binding_notices: HashMap<SessionId, BindingNotice>`: set in `tool_server_launch_for` for every outcome and by `with_relay_servers` (now returning the reason instead of only logging; the log line stays), filled into the summary where `env_received` is. Copy the field in `orchestrator/directory.rs` beside `env_received`.
- [X] T019 [P] [US3] Failing client test in `apps/client/tests/session/SessionContent.test.tsx`: the notice line renders each kind through i18n `session.bindingNotice.*`.
- [X] T020 [US3] Render the notice as a `Text` line under the session header (as `session-env-received`) in `apps/client/src/features/session/SessionContent.tsx`, keys in `en.json` and `pl.json`.
- [X] T021 [US3] Failing e2e, written before T016: extend `apps/client/e2e/session-restart-refresh.spec.ts` with the relay-unavailable notice (names only) on three engines, no overlap or clipping (quickstart §B step 5).
- [X] T023 [US3] Document the notice kinds in `docs/user-guide/orchestrator-mode.md` § *Credentials for MCP tools* (FR-015).

## Phase 6: User Story 4 - Deleting a session leaves nothing behind (P3)

**Goal**: delete releases the binding file, notice and holdings (Design 4, existing path R5).

- [X] T022 [US4] Tests in `crates/micold-daemon/tests/orchestrator/ws_session_token.rs`: two sessions in one location, delete one, its file is gone and the other's token still works; delete the last, the token is refused and the file gone (FR-012, SC-005, US4 AS1 and 2); the last session of a work-order location deleted ends that task and removes the file (US4 AS3); a deleted session's notice entry is dropped (also covered in T015). Fix `state.rs` if a test shows a leak.

## Dependencies and order

T001 first (pins R1). Within M1: T002 to T004 (US1), then the failing tests T005, T006, T008 test, T010 and T012 (parallel), then T007 to T009, T011, T013. M2 follows M1: failing tests T014, T015, T019, T021 in parallel, then T016 to T018, T020, T022, T023.

## Implementation Strategy

MVP is M1: it fixes the reported gaps G1 to G3. M2 adds the visible reason (G4) and delete assurance. Out of scope (follow-up issue): automatic upstreams at start for sessions without a location order (D6).

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Mapping reaches running locations; restart with refresh 🎯 MVP

- **Tasks**: T001–T013
- **Deliverable**: a mapping change re-orders a project's running locations, and the web client's *Restart and refresh configuration* gives a session the project's current upstreams on the same conversation.
- **Satisfies**: US1 acceptance scenarios 1–4; US2 acceptance scenarios 1–4; FR-001 to FR-009, FR-013, FR-014, FR-015 (restart part); SC-001, SC-002, SC-003, SC-006
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_session_token`, `... ws_upstreams`; `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon --lib task_book`; `mise run client-test`; `mise run client-e2e`; quickstart §A and §B steps 1 to 4
- **Depends on**: —
- **Tier**: full

### M2 — Binding notice and delete clean-up

- **Tasks**: T014–T023
- **Deliverable**: a session whose MCP servers were skipped shows why in the app, and deleting a session leaves no file, notice or token behind.
- **Satisfies**: US3 acceptance scenarios 1–4; US4 acceptance scenarios 1–3; FR-010, FR-011, FR-012, FR-015 (notice part); SC-003, SC-004, SC-005
- **Verify**: `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_binding_spawn`; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_session_token`; `mise run client-test`; `mise run client-e2e`; quickstart §B steps 5 and 6
- **Depends on**: M1
- **Tier**: full
