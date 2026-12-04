# Tasks: Multiple GitHub tokens owned by the orchestrator (#2126)

**Input**: `specs/2126-orchestrator-github-tokens/` (spec.md, plan.md, research.md D1-D14, data-model.md, contracts/, quickstart.md)
**Tests**: mandatory (Constitution I). Inside each milestone the test tasks come first and must fail before the code that makes them pass; each milestone carries its own e2e or integration coverage.
**Docs**: the user-guide task of a story sits in that story's milestone (Constitution VII).
**Sub-epics** (GitHub issues, each Refs #2126): A [#2128](https://github.com/jaroslawherod/micold-ai-ide/issues/2128) (M1-M3), B [#2129](https://github.com/jaroslawherod/micold-ai-ide/issues/2129) (M4-M7), C [#2130](https://github.com/jaroslawherod/micold-ai-ide/issues/2130) (M8-M10).

Format: `[ID] [P?] [Story] Description` (`[P]` = different files, no dependency). Paths are in `crates/micold-core/src` (core), `crates/micold-daemon/src` (daemon), `packages/protocol`, `apps/client/src`.

## Sub-epic A: tokens and reads

### M1 token store, API and web section (US1, US3 mapping, FR-004)

- [ ] T001 [US1] Red: core tests for `TokenName`/value validation, blank or whitespace value `invalid_token`, duplicate name (core/github_token_store.rs tests)
- [ ] T002 [P] [US1] Red: daemon integration `tests/orchestrator/github_tokens.rs`: add/list/replace/remove two tokens with no orchestrator daemon connected; `no_value_in_any_reply`; log scan finds no value; owner shown, no owner never matches
- [ ] T003 [P] [US1] Red: `viewer_is_forbidden` (writes refused `forbidden`, reader sees names) in `tests/orchestrator/github_tokens_authz.rs`; classify marks every new request a write
- [ ] T004 [US1] Red: `packages/protocol` jest for the new requests on `RealOrchestratorApi` and the mock; `apps/client` jest for the section (add, duplicate refusal, remove-confirm naming affected projects)
- [ ] T005 [US1] Implement `github_token_store.rs` (owner-only value files 0600 in a 0700 dir, reuse `SecretToken`) and export from core lib.rs
- [ ] T006 [US1] Add `ListGithubTokens/AddGithubToken/ReplaceGithubToken/RemoveGithubToken/MapProjectToken` and replies to `client_api/{messages,classify}.rs`; regenerate TypeScript with `scripts/api-types.sh`
- [ ] T007 [US1] Implement `orchestrator/tokens.rs` service, `db/tokens.rs` plus migration 0002 (token rows, mapping keyed by project identity), audit rows `token.*` (FR-016), `may_write_settings` in `authz.rs`, routing in `ws.rs`/`hub.rs`
- [ ] T008 [US3] Red then green: `choose_project_token` and `ProjectTokenChoice` (Mapped, ByOwner, Ambiguous, None; case-insensitive owner) in core/project_registry.rs, unit tests first
- [ ] T009 [US1] Web section next to the existing per-daemon block in `apps/client/src` (shared list, field, confirm dialog; new shared secret input, cleared after save, no autofill), en and pl strings, security note (FR-003, FR-014); core test that every new i18n key exists in en and pl
- [ ] T010 [US1] Playwright: password field, clear after save, three browsers; geometry gates for the section
- [ ] T011 [US1] User guide `docs/user-guide/orchestrator-mode.md` (tokens, mapping, security note)

### M2 GitHub reads in the orchestrator (US6 reads, FR-018)

- [ ] T012 [US6] Red: integration with loopback fake GitHub and no `gh` on PATH: issue list, review status, pull request changes, head, file diff each return data using the project's mapped token; 401/403/404/429 map to `GithubRefusal` naming the token (not its value)
- [ ] T013 [US6] Implement `orchestrator/github_api.rs` (ureq REST, `MICOLD_GITHUB_API_URL` override, `Authorization: Bearer`)
- [ ] T014 [US6] Route the five reads in orchestrator mode through `github_api.rs`; `github_reads.rs` keeps `gh` for local mode only; test that local mode still uses `gh`
- [ ] T015 [US6] Token chosen per project with `choose_project_token`; ambiguity and no-token are shown to the client with a clear text; en and pl strings; jest
- [ ] T016 [US6] User guide update (reads need no `gh` on the orchestrator) in `docs/user-guide/orchestrator-mode.md`

### M3 e2e of A and the image smoke test (US7, FR-020, FR-022)

- [ ] T017 [US7] Red: `scripts/image-smoke.sh` test that fails naming `gh` when it is removed from the daemon image; unit test in `micold-daemon` that greps `Command::new("<lit>")` and fails on a literal absent from `scripts/image-binaries.list`
- [ ] T018 [US7] Add `scripts/image-binaries.list` (binary, image) and install `gh` in the daemon stage of `Dockerfile.orchestrator`; documented exceptions (`ssh`, `perl`, `powershell.exe`)
- [ ] T019 `micold-fake-github` binary in `crates/micold-e2e` (REST issues, pulls, checks, diffs; git smart-HTTP over bare repos; logs each `Authorization` header), `fake-github` Dockerfile target
- [ ] T020 Chart wiring: `orchestrator.env` value in `deploy/helm/micold/{values.yaml,templates/deployment.yaml}`, `ci/fake-github.yaml`, `ci/local-fakes.yaml` (`MICOLD_GITHUB_API_URL`, `insteadOf` to the fake), loading in `local-stack-kind.sh` under `MICOLD_LOCAL_FAKES=1`
- [ ] T021 Kind e2e A in `crates/micold-e2e`: add tokens, map projects, issue list and reads through the client API against the fake, no secret in any log (SC-003 log scan), SC-008 reads
- [ ] T022 Record why existing tests missed the missing `gh` (FR-022) in `docs/development/kube-e2e.md`; user guide `kubernetes-daemons.md` note on the smoke test

## Sub-epic B: registry and work orders

### M4 orchestrator project registry (FR-023 part)

- [ ] T023 [US3] Red: core tests for `ProjectEntry`, `GitIdentity`, `Placement`, identity key, `pick_daemon` (explicit wins, fewest sessions, ties by id, none online `no_daemon_online`)
- [ ] T024 [US3] Red: integration `mapping_survives_restart` and the M1 mapping moving into the registry without loss
- [ ] T025 [US3] Implement core/project_registry.rs (entry, placement, `pick_daemon`) and `orchestrator/projects.rs`, `db/projects.rs`, migration 0003; move the M1 mapping in
- [ ] T026 [US3] Client: mapping and placement shown per project in the registry view; jest and Playwright; en and pl
- [ ] T027 [US3] User guide: projects and mapping in `orchestrator-mode.md`
- [ ] T028 [US3] e2e (integration, restart of the orchestrator process): registry, mapping and placements intact

### M5 work orders and per-task hand-over (US2, FR-007 to FR-011, FR-019, FR-025 part)

- [ ] T029 [US2] Red core: `WorkOrder`, `TaskId`, capability constants; `LinkVerdict::Accepted { capabilities }` serde default, both frames decode; order builder accepts only `Mapped`/`ByOwner`
- [ ] T030 [US2] Red daemon unit `task_tokens.rs`: lease 60 s, sweep on start, per-task socket, isolation (P2's helper never answers P1's token), no value on disk (SC-004)
- [ ] T031 [US2] Red integration: two projects on one daemon (SC-002); token never sent to a daemon without work (FR-008); revoke and update take effect on the next git command (FR-010); worktree created from a work order's issue and branch (FR-019)
- [ ] T032 [US2] Red: announcement of `PROTOCOL_VERSION - 1` accepted by `registry.rs` claim and gets no work orders; old daemon starts a session the old way (D13, FR-025)
- [ ] T033 [US2] Implement `work_order.rs`, `protocol/{messages,version}.rs` (bump, `MIN_COMPATIBLE_PROTOCOL_VERSION`), `announce.rs` (`boot_id`, capabilities), `registry.rs` and `link.rs` range check
- [ ] T034 [US2] Implement `task_tokens.rs`, `git_credential.rs`, `gh_shim.rs` (`GH_TOKEN` on the one child, D14), `credential_config.rs`, session git environment; never a global token
- [ ] T035 [US2] Implement work-order execution in `project_clone.rs`/`repo_clone.rs`/worktree path, and the orchestrator builder in `orchestrator/projects.rs`; audit of hand-overs
- [ ] T036 [US2] Extend the SC-003 scan to `/proc/*/environ` of daemon, session and shell
- [ ] T037 [US2] User guide `daemon-configuration.md` and `remote-daemons.md`: per-task tokens, old daemon behaviour
- [ ] T038 [US2] e2e (integration over a real link): session start on a daemon for two projects with two tokens, then release and sweep

### M6 migration and retirement of the per-daemon token (US4, US5, FR-012, FR-013, FR-017, FR-024)

- [ ] T039 [US4] Red core `migration.rs`: merge and dedupe by identity, token name collision, two paths one repository, idempotent property test
- [ ] T040 [US4] Red integration with link cut at each step: retry yields no duplicate (SC-005, SC-010); sessions in flight survive; two daemons on one repository
- [ ] T041 [US5] Red: `ListHeldTokens` matches the daemon's holdings (SC-007); block and per-daemon requests answer `unsupported` only for a work-order-capable daemon, an older daemon keeps them
- [ ] T042 [US4] Implement `migration.rs`, `orchestrator/migrate_daemon.rs`, `migrations` table, daemon `migration.pending` marker, Upload/Ack/Complete/Confirmed messages (contracts/migration.md)
- [ ] T043 [US5] Implement `ClientMsg::ListHeldTokens`/`DaemonMsg::HeldTokens` and the client view; retire the per-daemon block and requests behind capability
- [ ] T044 [US4] Client migration notice and `unsupported` message, en and pl; jest
- [ ] T045 [US4] User guide migration note and `daemon-configuration.md` update
- [ ] T046 [US4] e2e (integration): upgraded pair migrates projects plus token, files removed only after confirmation

### M7 e2e of B on kind (FR-015, FR-025, SC-012)

- [ ] T047 Red then green: kind e2e B: token per project, worktree from an issue, clone and fetch each carry that project's own token in the fake's log, a daemon never receives another project's token
- [ ] T048 Kind e2e: migration including two daemons on one repository, interruption and retry, sessions in flight
- [ ] T049 Version-pair e2e both ways (old daemon + new orchestrator, new daemon + old orchestrator within the range) with the capability set varied
- [ ] T050 Document the B e2e in `docs/development/kube-e2e.md`; quickstart §B steps verified

## Sub-epic C: stateless daemon

### M8 Jira and review settings in the registry (US8, FR-023, FR-026)

- [ ] T051 [US8] Red: integration that an edit of a Jira or review setting reaches the next work order; `apps/client` jest and Playwright for view and edit per project
- [ ] T052 [US8] Move Jira and review settings into the registry and the work order (core/project_registry.rs, `projects.rs`, `db/projects.rs` migration 0004); extend the migration to carry them (SC-010)
- [ ] T053 [US8] Client project page in `apps/client/src` (shared primitives), en and pl, writes need settings-write (FR-004)
- [ ] T054 [US8] User guide: project page in `orchestrator-mode.md`
- [ ] T055 [US8] e2e (integration): settings edit, order, daemon applies it

### M9 daemon stateless outside local mode (US8-4, FR-023, SC-011)

- [ ] T056 [US8] Red: no `projects.json` or per-project settings after migration (SC-011); local mode regression test keeps the daemon's own files, token file and `gh` (Constitution IV)
- [ ] T057 [US8] Red: restart mid-task: setup phase re-sent automatically with a fresh token, running session becomes `interrupted` with a Restart action (D10)
- [ ] T058 [US8] Implement the stateless daemon (`catalog.rs`, `settings.rs`, `orchestrator_link/`) and the order state machine with `boot_id` in `orchestrator/projects.rs`
- [ ] T059 [US8] Client Restart action for interrupted sessions, en and pl; jest
- [ ] T060 [US8] User guide: stateless daemon and restart behaviour
- [ ] T061 [US8] e2e (integration): kill the daemon mid-task, both paths

### M10 final e2e and release-image smoke test

- [ ] T062 Full FR-021 kind e2e through the client API with the fake GitHub
- [ ] T063 `local-stack-kind-live.sh` issue-list probe
- [ ] T064 Smoke test of every listed binary on the release images (SC-009)
- [ ] T065 Quickstart §B passes end to end; docs reference check

## Dependencies

M1 to M10 in order; within a milestone red tests, then code, then docs and e2e. Sub-epic order A, B, C.

## Implementation Strategy

MVP is M1 (a usable token store and mapping with the old per-daemon path untouched). Each milestone merges alone and leaves `main` green; no milestone retires a path before its replacement exists (M6 retires, after M5 and migration).

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Token store, API and web section 🎯 MVP

- **Tasks**: T001–T011
- **Deliverable**: a user adds, replaces, removes and maps several named GitHub tokens in the web client, with no value ever shown again.
- **Satisfies**: US1 scenarios 1–7; US3 mapping; FR-001–FR-006, FR-014, FR-016
- **Verify**: `tests/orchestrator/github_tokens.rs`, client jest and Playwright; quickstart §B token steps
- **Depends on**: —
- **Tier**: full

### M2 — GitHub reads in the orchestrator

- **Tasks**: T012–T016
- **Deliverable**: issue list, review status and pull request reads work on an orchestrator with no `gh`, with the project's token.
- **Satisfies**: US6 reads; FR-018, SC-008
- **Verify**: the T012 integration test with no `gh` on PATH
- **Depends on**: M1
- **Tier**: full

### M3 — E2E of A and image smoke test

- **Tasks**: T017–T022
- **Deliverable**: a kind e2e of tokens, mapping and reads against a fake GitHub, and a smoke test that fails when `gh` is missing from the image.
- **Satisfies**: US7; FR-020, FR-022, SC-009
- **Verify**: `mise run client-e2e` kind A suite, `scripts/image-smoke.sh`
- **Depends on**: M2
- **Tier**: full

### M4 — Orchestrator project registry

- **Tasks**: T023–T028
- **Deliverable**: the orchestrator holds the project registry (identity, URL, branch, git identity, mapping, placement) and the mapping survives restart.
- **Satisfies**: US3; FR-023 (part), FR-005
- **Verify**: `mapping_survives_restart`
- **Depends on**: M1
- **Tier**: full

### M5 — Work orders and per-task hand-over

- **Tasks**: T029–T038
- **Deliverable**: a session on a daemon runs with its project's token, delivered per task and swept after, and a daemon one version behind still works.
- **Satisfies**: US2; FR-007–FR-011, FR-019, FR-025 (part), SC-002–SC-004
- **Verify**: the T031 two-project integration test; the T032 version test
- **Depends on**: M4
- **Tier**: full

### M6 — Migration and retirement of the per-daemon token

- **Tasks**: T039–T046
- **Deliverable**: existing daemon projects and tokens migrate without loss or duplicates, the per-daemon token is retired for capable daemons, and the client lists a daemon's held tokens.
- **Satisfies**: US4, US5; FR-012, FR-013, FR-017, FR-024, FR-025, SC-005, SC-007, SC-010
- **Verify**: the T040 interrupted-link test
- **Depends on**: M5
- **Tier**: full

### M7 — E2E of B on kind

- **Tasks**: T047–T050
- **Deliverable**: kind e2e proving per-project tokens on clone and fetch, migration, and old/new version pairs both ways.
- **Satisfies**: FR-015, FR-021 (B), FR-025, SC-012
- **Verify**: the kind B suite; quickstart §B
- **Depends on**: M6
- **Tier**: full

### M8 — Jira and review settings in the registry

- **Tasks**: T051–T055
- **Deliverable**: a user views and edits every project setting in the client and the next work order carries the edit.
- **Satisfies**: US8; FR-023, FR-026, SC-010
- **Verify**: the T051 integration test and Playwright
- **Depends on**: M7
- **Tier**: full

### M9 — Stateless daemon outside local mode

- **Tasks**: T056–T061
- **Deliverable**: a daemon outside local mode keeps no project or settings files, and a restart mid-task recovers; local mode is unchanged.
- **Satisfies**: US8 scenario 4; FR-023, SC-011
- **Verify**: T056 no-`projects.json` test and local-mode regression test
- **Depends on**: M8
- **Tier**: full

### M10 — Final e2e and release-image smoke

- **Tasks**: T062–T065
- **Deliverable**: the full FR-021 e2e and the release-image smoke test pass, so the feature is done.
- **Satisfies**: FR-020, FR-021, SC-008, SC-009
- **Verify**: kind full suite; `local-stack-kind-live.sh` probe; quickstart §B
- **Depends on**: M9
- **Tier**: full
