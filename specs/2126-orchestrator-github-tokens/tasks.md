# Tasks: Multiple GitHub tokens owned by the orchestrator (#2126)

**Input**: `specs/2126-orchestrator-github-tokens/` (spec.md, plan.md, research.md D1-D14, data-model.md, contracts/, quickstart.md)
**Tests**: mandatory (Constitution I). Inside each milestone every red test task comes before the code that makes it pass, and must fail first; each milestone carries its own e2e or integration coverage.
**Docs**: the user-guide task of a story sits in that story's milestone (Constitution VII).
**Sub-epics** (GitHub issues, each Refs #2126): A [#2128](https://github.com/jaroslawherod/micold-ai-ide/issues/2128) (M1-M3), B [#2129](https://github.com/jaroslawherod/micold-ai-ide/issues/2129) (M4-M7, with M5 cut into M5a and M5b), C [#2130](https://github.com/jaroslawherod/micold-ai-ide/issues/2130) (M8-M10).

Format: `[ID] [P?] [Story] Description` (`[P]` = different files, no dependency). Paths are in `crates/micold-core/src` (core), `crates/micold-daemon/src` (daemon), `packages/protocol`, `apps/client/src`. Daemon integration tests live in `crates/micold-daemon/tests/orchestrator/`; kind e2e tests in a new group `crates/micold-e2e/tests/tokens/`.

## Sub-epic A: tokens and reads

### M1 token store, API and web section (US1, FR-004, FR-016, compatible-version range)

- [x] T001 [US1] Red: core tests for `TokenName`/value validation, blank or whitespace value `invalid_token`, duplicate name (core/github_token_store.rs tests)
- [x] T002 [P] [US1] Red: daemon integration `tests/orchestrator/github_tokens.rs`: add/list/replace/remove two tokens with no orchestrator daemon connected; `no_value_in_any_reply`; log scan finds no value; owner shown, no owner never matches; each add, replace, remove and map writes one `token.*` audit row naming the token, never the value (FR-016)
- [x] T003 [P] [US1] Red: `viewer_is_forbidden` (writes refused `forbidden`, reader sees names) in `tests/orchestrator/github_tokens_authz.rs`; classify marks every new request a write
- [x] T004 [US1] Red: `packages/protocol` jest for the new requests on `RealOrchestratorApi` and the mock; `apps/client` jest for the section (add, duplicate refusal, remove-confirm naming affected projects)
- [x] T005 [P] [US1] Red: jest test that every new i18n key of the section exists in en and pl (`apps/client/tests/i18n/catalog.test.ts`; the catalogs are the web client's, not core's)
- [x] T006 [P] [US1] Red: `choose_project_token` and `ProjectTokenChoice` (Mapped, ByOwner, Ambiguous, None; case-insensitive owner) unit tests in core/project_registry.rs
- [x] T007 [P] [US1] Red (D13): `registry.rs` claim takes its bounds as parameters (production wrapper passes `MIN_COMPATIBLE_PROTOCOL_VERSION`, `PROTOCOL_VERSION`): with bounds `(PROTOCOL_VERSION - 1, PROTOCOL_VERSION)` an announcement of `PROTOCOL_VERSION - 1` is accepted and `PROTOCOL_VERSION - 2` and `PROTOCOL_VERSION + 1` get `NeedsUpdate`; with the production bounds (MIN = PV, no bump) `PROTOCOL_VERSION` is accepted and `PROTOCOL_VERSION - 1` gets `NeedsUpdate`, as unit tests on `Registry::claim_within` in `crates/micold-core/src/orchestrator/registry.rs`; the link-level refusal is the existing `tests/orchestrator/version_mismatch.rs` (production range is PV only, so link behaviour is unchanged and `link.rs` is not edited)
- [x] T008 [US1] Implement `github_token_store.rs` (owner-only value files 0600 in a 0700 dir, reuse `SecretToken`) and export from core lib.rs
- [x] T009 [US1] Add `ListGithubTokens/AddGithubToken/ReplaceGithubToken/RemoveGithubToken/MapProjectToken` and replies to `client_api/{messages,classify}.rs`; regenerate TypeScript with `scripts/api-types.sh`
- [x] T010 [US1] Implement `orchestrator/tokens.rs` service, `db/tokens.rs` plus migration 0002 (token rows, mapping keyed by project identity), audit rows `token.*`, `may_write_settings` in `authz.rs`, routing in `ws.rs`/`hub.rs`
- [x] T011 [US1] Implement `choose_project_token` and `ProjectTokenChoice` in core/project_registry.rs (green for T006)
- [x] T012 [US1] Add `MIN_COMPATIBLE_PROTOCOL_VERSION` (equal to `PROTOCOL_VERSION`, no bump) in `protocol/version.rs`; range check with injectable bounds in `registry.rs` claim and `link.rs` (green for T007; D13)
- [x] T013 [US1] Web section next to the existing per-daemon block in `apps/client/src/features/` (shared list, field, confirm dialog; new shared secret input, cleared after save, no autofill), en and pl strings, security note (FR-003, FR-014); green for T004 and T005. The mapping control is not here: it is M4 (FR-005)
- [x] T014 [US1] Playwright (`apps/client/e2e/`): password field, clear after save, three browsers; geometry gates for the section
- [x] T015 [US1] User guide `docs/user-guide/orchestrator-mode.md` (tokens, security note; mapping is documented in M4)

### M2 GitHub reads in the orchestrator (US6 reads, FR-018)

- [x] T016 [US6] Red: integration with loopback fake GitHub and no `gh` on PATH: issue list, review status, pull request changes, head, file diff each return data using the project's mapped token; 401/403/404/429 map to `GithubRefusal` naming the token (not its value)
- [x] T017 [P] [US6] Characterization test (green before and after): local mode still uses `gh` through `github_reads.rs` (`crates/micold-daemon/tests/`)
- [x] T018 [P] [US6] Red jest in `apps/client`: ambiguity and no-token shown with a clear text, en and pl keys exist
- [x] T019 [US6] Implement `orchestrator/github_api.rs` (ureq REST, `MICOLD_GITHUB_API_URL` override, `Authorization: Bearer`)
- [x] T020 [US6] Route the five reads in orchestrator mode through `github_api.rs`, token chosen per project with `choose_project_token`; `github_reads.rs` keeps `gh` for local mode only; client texts for ambiguity and no-token, en and pl (green for T016-T018)
- [x] T021 [US6] User guide update (reads need no `gh` on the orchestrator) in `docs/user-guide/orchestrator-mode.md`

### M3 e2e of A and the image smoke test (US7, FR-020, FR-022)

- [x] T022 [US7] Red: `scripts/image-smoke.sh` test that fails naming `gh` when it is removed from the daemon image; unit test in `crates/micold-daemon/tests/image_binaries.rs` that greps `Command::new("<lit>")` and fails on a literal absent from `scripts/image-binaries.list`
- [x] T023 [US7] Add `scripts/image-binaries.list` (binary, image) and install `gh` in the daemon stage of `Dockerfile.orchestrator`; documented exceptions (`ssh`, `perl`, `powershell.exe`)
- [x] T024 [US7] `micold-fake-github` binary in `crates/micold-e2e/src/bin/micold-fake-github.rs` (REST issues, pulls, checks, diffs; git smart-HTTP over bare repos; logs each `Authorization` header), `fake-github` target in `Dockerfile.orchestrator`
- [x] T025 [US7] Chart wiring: `orchestrator.env` value in `deploy/helm/micold/{values.yaml,templates/deployment.yaml}`, `deploy/e2e/fake-github.yaml`, `ci/local-fakes.yaml` (`MICOLD_GITHUB_API_URL`, `insteadOf` to the fake), loading in `scripts/local-stack-kind.sh` under `MICOLD_LOCAL_FAKES=1`
- [x] T026 [US7] Kind e2e A in `crates/micold-e2e/tests/tokens/`: add tokens, map projects (through the client API), issue list and reads against the fake, no secret in any log (SC-003 log scan), SC-008 reads
- [x] T027 [US7] Record why existing tests missed the missing `gh` (FR-022) in `docs/development/kube-e2e.md`; user guide `docs/user-guide/kubernetes-daemons.md` note on the smoke test

## Sub-epic B: registry and work orders

### M4 orchestrator project registry and mapping control (US3, FR-005, FR-023 part, SC-001)

- [x] T028 [US3] Red: core tests for `ProjectEntry`, `GitIdentity`, `Placement`, identity key, `pick_daemon` (explicit wins, fewest sessions, ties by id, none online `no_daemon_online`)
- [x] T029 [US3] Red: integration `mapping_survives_restart` and the M1 mapping moving into the registry without loss
- [x] T030 [US3] Red: `apps/client` jest and Playwright for the mapping control and placement per project, en and pl; Playwright maps a project to a token with no daemon connected (SC-001)
- [x] T031 [US3] Implement core/project_registry.rs (entry, placement, `pick_daemon`) and `orchestrator/projects.rs`, `db/projects.rs`, migration 0004; move the M1 mapping in
- [x] T032 [US3] Client: mapping control and placement per project in the registry view (`apps/client/src/features/`), en and pl (green for T030)
- [x] T033 [US3] User guide: projects and mapping in `orchestrator-mode.md`
- [x] T034 [US3] e2e (integration, restart of the orchestrator process): registry, mapping and placements intact

### M5a work orders and session from a work order (US2, FR-007, FR-019, FR-025 part)

- [x] T035 [US2] Red core: `WorkOrder`, `TaskId`, capability constants; `LinkVerdict::Accepted { capabilities }` serde default, both frames decode; order builder accepts only `Mapped`/`ByOwner`
- [x] T036 [US2] Red: with `MIN_COMPATIBLE_PROTOCOL_VERSION` kept at the pre-bump value (M1 range check), an announcement of `PROTOCOL_VERSION - 1` is accepted and gets no work orders; old daemon starts a session the old way (D13, FR-025)
- [x] T037 [US2] Red integration: worktree created from a work order's branch, issue carried but not acted on (FR-019, drift-M5a.md); order carries the project, never a token (M5b)
- [x] T038 [US2] Implement `work_order.rs`, `protocol/{messages,version}.rs` (bump `PROTOCOL_VERSION`; `MIN_COMPATIBLE_PROTOCOL_VERSION` stays at the old value, so M1-M4 daemons still link), `announce.rs` (`boot_id`, capabilities)
- [x] T039 [US2] Implement work-order execution in `project_clone.rs`/`repo_clone.rs`/worktree path, and the orchestrator builder in `orchestrator/projects.rs`
- [x] T040 [US2] User guide `docs/user-guide/remote-daemons.md`: work orders, old daemon behaviour
- [x] T041 [US2] e2e (integration over a real link): session start on a daemon from a work order for two projects

### M5b per-task token hand-over (US2, FR-008 to FR-011, FR-016, SC-002 to SC-004)

- [x] T042 [US2] (Before it: the daemon must compare `order.project_identity` with its project's identity and refuse `project_mismatch`, drift-M5a.md.) Red daemon unit `task_tokens.rs`: lease 60 s, sweep on start, per-task socket, isolation (P2's helper never answers P1's token), no value on disk (SC-004)
- [x] T043 [US2] Red integration: two projects on one daemon (SC-002); token never sent to a daemon without work (FR-008); revoke and update take effect on the next git command (FR-010); each hand-over writes an audit row without the value (FR-016)
- [x] T044 [US2] Red: extend the SC-003 scan to `/proc/*/environ` of daemon, session and shell (`tests/orchestrator/`)
- [x] T045 [US2] Implement `task_tokens.rs`, `git_credential.rs`, `gh_shim.rs` (`GH_TOKEN` on the one child, D14), `credential_config.rs`, session git environment; never a global token
- [x] T046 [US2] Orchestrator side in `orchestrator/projects.rs`: token chosen per order, delivered only with work, revoke and update messages, hand-over audit rows
- [x] T047 [US2] User guide `docs/user-guide/daemon-configuration.md`: per-task tokens, sweep, what a daemon holds
- [x] T048 [US2] e2e at the daemon's wire: sessions on a daemon for two projects with two tokens, then `EndTask` and release (`one_session_per_worktree.rs`); over the `/api/ws` link: a worktree order with a token, `EndTask`, no socket directory left, and a changed token told only to the daemon with its work (`ws_worktree_token.rs`, `ws_clone_token.rs`). The two-project session over the link needs session orders from the orchestrator (M6)
- [x] T048a [US2] Red (add-by-URL, jaro's failure `clone by URL failed ... the remote needs a credential`): `micold-fake-github` serves a library entry point and a `--private-git` mode (git smart-HTTP needs a `fake-good*` token); daemon/orchestrator integration over `/api/ws` `add_project` with `url`: with the org token stored in the orchestrator the project clones, the fake's log shows that token on the git requests; without a token the clone fails cleanly (`failed`, class `needs_credential`, no value anywhere) and a daemon without `work-order/1` keeps the old `ProjectAddUrl` (`crates/micold-daemon/tests/orchestrator/ws_clone_token.rs`)
- [x] T048b [US2] Core: `WorkOrderKind::Clone`, `WorkOrder.token: Option<HandedToken>` (`SecretToken`, redacting), `build_clone_order`, `ClientMsg::{TokenUpdate, TokenRevoke, EndTask}`, `PROTOCOL_VERSION` bump (contracts/work-order.md)
- [x] T048c [US2] Daemon: a `clone` order holds its token for the clone's task, runs `project_clone` with the per-task helper on that one git child (no file, no global config), ends the holding when the clone ends; the helper command is `credential_config::task_clone_config`, the one named place of the task git environment
- [x] T048d [US2] Orchestrator: `add_project_url` builds a `clone` order (token by the URL's owner/repo identity, M1/M4 mapping) for a daemon with `work-order/1`, audits the hand-over; ambiguous mapping refused `github_token_ambiguous`; no token: the order carries none
- [x] T048e [US2] Kind e2e for clone-with-token: not writable in the cloud (kind runs in CI); recorded for M7 T058 (drift-M5b.md, *Left for M7*)
- [x] T048f [US2] Red (jaro's failure, a worktree create on a kube daemon: `git submodule update --init --recursive failed: Cloning into ...`, a private submodule): integration over `/api/ws` `create_worktree` against `micold-fake-github --private-git`, the home repo's submodule named by an SSH URL; with the org token the create succeeds and the fake's log shows only that token on the submodule fetch; without a token it fails and leaves nothing; an older daemon gets no token (`crates/micold-daemon/tests/orchestrator/ws_worktree_token.rs`)
- [x] T048g [US2] Core: `GitCli::with_extras(config, env)` runs the worktree add and the submodule update with leading `-c` pairs and extra environment, per command, never a config file; core stays token-agnostic; unit test that both reach the submodule command (`git.rs`, `extras_tests`)
- [x] T048h [US2] Daemon: a worktree or session order holds its token (a worktree order only when it has one), `ops::create_worktree` runs git through `DaemonState::git_for_create` (the task's credential env, plus `credential_config::ssh_rewrites`: `url.<base>/.insteadOf=git@github.com:` and `ssh://git@github.com/` only with a token), the holding ends with a worktree-only or failed create
- [x] T048i [US2] Orchestrator: `Directory::work_order` hands the project's token to a daemon with `task-token/1` (`TokenService::work_order_handed`, audit `token.handed`, `handovers` note, forgotten when the create ends); an older daemon keeps the order without a token

### M6 migration and retirement of the per-daemon token (US4, US5, FR-012, FR-013, FR-017, FR-024)

Migration is two steps, so no milestone deletes what a later one still needs: step 1 (here, `migration/1`) uploads projects and the token and deletes only the token file; step 2 (M8, `migration/2`) uploads Jira and review settings; `projects.json` and per-project settings are deleted only in M9, when the daemon runs stateless (contracts/migration.md).

- [x] T049 [US4] Red core `migration.rs`: merge and dedupe by identity, token name collision, two paths one repository, idempotent property test (a seeded 500-case generator in a plain `#[test]`, `a_retried_upload_changes_nothing`: `proptest` is no dev-dependency of micold-core; drift-M6.md)
- [x] T050 [US4] Red integration with link cut at each step: retry yields no duplicate (SC-005, SC-010); sessions in flight survive; two daemons on one repository; after `MigrationConfirmed` the token file is gone and `projects.json` and settings are intact
- [x] T051 [US5] Red: `ListHeldTokens` matches the daemon's holdings (SC-007); block and per-daemon requests are refused `github_tokens_moved` only for a daemon announcing work-order and task-token capability, with the token store; an older daemon keeps them (drift-M6.md)
- [x] T052 [US5] Red jest in `apps/client`: held-tokens view per daemon shows name, project and task, never a value, and an empty state (FR-017); en and pl keys exist
- [x] T053 [US4] Implement `migration.rs`, `orchestrator/migrate_daemon.rs`, `migrations` table, daemon `migration.pending` marker, Upload/Ack/Complete/Confirmed messages (contracts/migration.md, format 1)
- [x] T054 [US5] Implement `ClientMsg::ListHeldTokens`/`DaemonMsg::HeldTokens` and the held-tokens client view with en and pl strings; retire the per-daemon block and requests behind capability
- [x] T055 [US4] Client migration notice and `unsupported` message, en and pl; jest
- [x] T056 [US4] User guide migration note and `daemon-configuration.md` update
- [x] T057 [US4] e2e (integration): upgraded pair migrates projects plus token, token file removed only after confirmation, projects file kept
- [x] T057a [US2] Session orders from the orchestrator (M5b follow-up): a session created in an existing location is preceded by a `location` work order (`WorkOrderKind::Location`, task id `location:<location id>`, one task per location, a second session re-holds it keeping its socket); the orchestrator sends `EndTask` when the last session of the location ends or a lone create fails (`ws_session_token.rs`: two projects with two tokens over `/api/ws`, an older daemon gets none)
- [x] T057b [US2] Session shells get the task's git environment and, with a token and `[git] ssh_to_https`, the SSH-to-HTTPS rewrite (drift-M5b.md gap; `state.rs` `shell_env_for` unit test)
- [x] T057c [US2] Worktree orders keep working with a private GitHub submodule fetched by `git submodule update --init --recursive` with the handed-over token (`ws_worktree_token.rs`, kept green)

### M7 e2e of B on kind (US7, FR-015, FR-025, SC-012)

- [x] T058 [US7] Red then green: kind e2e B in `crates/micold-e2e/tests/tokens/`: token per project, worktree from an issue, clone and fetch each carry that project's own token in the fake's log, a daemon never receives another project's token
- [x] T059 [US7] Kind e2e (`crates/micold-e2e/tests/tokens/`): migration including two daemons on one repository, interruption and retry, sessions in flight
- [x] T060 [US7] Version-pair e2e both ways (old daemon + new orchestrator, new daemon + old orchestrator within the range) with the capability set varied (reverse pair in process, see drift-M7)
- [x] T061 [US7] Document the B e2e in `docs/development/kube-e2e.md`; quickstart §B steps verified

## Sub-epic C: stateless daemon

### M8 Jira and review settings in the registry (US8, FR-023, FR-026)

- [x] T062 [US8] Red: integration that an edit of a Jira or review setting reaches the next work order; migration step 2 (`migration/2`) uploads the settings, retry yields no duplicate (SC-010) and the daemon still keeps its files; `apps/client` jest and Playwright for view and edit per project
- [x] T063 [US8] Move Jira and review settings into the registry and the work order (`crates/micold-core/src/project_registry.rs`, `orchestrator/projects.rs`, `db/projects.rs` migration 0011; Jira only, the daemon keeps no per-project review settings, see drift-M8); add migration step 2 (`migration/2` capability, format 2 upload of the settings)
- [x] T064 [US8] Client project page in `apps/client/src/features/` (shared primitives), en and pl, writes need settings-write (FR-004)
- [x] T065 [US8] User guide: project page in `orchestrator-mode.md`
- [x] T066 [US8] e2e (integration): settings edit, order, daemon applies it

### M9 daemon stateless outside local mode (US8, FR-023, SC-011)

- [x] T067 [US8] Red: a stateless daemon with step 2 recorded confirmed deletes `projects.json` and per-project settings, none remain (SC-011); a daemon that confirmed step 2 under M8 (persisted, still holding the files) and is then upgraded to M9 deletes them at startup; a daemon that is not yet stateless keeps them after confirmation; local mode regression test keeps the daemon's own files, token file and `gh` (Constitution IV)
- [x] T068 [US8] Red: restart mid-task: setup phase re-sent automatically with a fresh token, running session becomes `interrupted` with a Restart action (D10)
- [x] T069 [US8] Red jest in `apps/client`: Restart action on an interrupted session, en and pl keys exist
- [x] T070 [US8] Implement the stateless daemon (`catalog.rs`, `settings.rs`, `orchestrator_link/`, deletion of `projects.json` and settings when step 2 is recorded confirmed and the daemon is stateless, checked at startup and on confirmation) and the order state machine with `boot_id` in `orchestrator/projects.rs`
- [x] T071 [US8] Client Restart action for interrupted sessions, en and pl
- [x] T072 [US8] User guide: stateless daemon and restart behaviour (`daemon-configuration.md`)
- [x] T073 [US8] e2e (integration): kill the daemon mid-task, both paths

### M10 final e2e and release-image smoke test

- [ ] T074 [US7] Full FR-021 kind e2e through the client API with the fake GitHub (`crates/micold-e2e/tests/tokens/`)
- [ ] T075 [US7] `scripts/local-stack-kind-live.sh` issue-list probe
- [ ] T076 [US7] Smoke test of every listed binary on the release images (SC-009, `scripts/image-smoke.sh`)
- [ ] T077 [US7] Quickstart §B passes end to end; docs reference check

## Sub-epic D: remote daemons with resource limits

Starts after #1729 (CA, enrollment tokens) and #1730 (TLS WebSocket link) merge, and after M5a.

### M11 pairing link and installer (US9, FR-027 to FR-030, SC-013)

- [ ] T078 [US9] Red tests: link payload round trip from a #1729 enrollment token, reuse refused, `used_by_daemon` set, no token in the list reply or audit (`crates/micold-daemon/tests/orchestrator/pairing.rs`)
- [ ] T079 [US9] Extend #1729's enrollment-token create reply with `link`, `command`, `ca_sha256` and its table with `used_by_daemon`; generated TS (`scripts/api-types.sh`)
- [ ] T080 [US9] `micold-daemon pair <link>` subcommand: parse, pin CA SHA-256, enrol via #1729, write cert and key; `MICOLD_PAIRING_LINK` at first start of the image
- [ ] T081 [US9] `scripts/install-daemon.sh` (arch detect, release asset by compatible version, SHA-256 check, `pair`, system unit as root or `systemd --user` unit with linger otherwise, `Delegate=cpu memory pids`), served at `/install.sh` with `/releases/manifest.json`; `scripts/tests/install-daemon.test.sh` (fake download, bad checksum fails, no service left, root and non-root cases)
- [ ] T082 [US9] #1729's enrollment-token dialog and list: render link and copyable command, show `used_by_daemon`; `en`/`pl` keys (`apps/client/src/features/settings/`, `apps/client/src/i18n/`)
- [ ] T083 [US9] Docs: `docs/user-guide/remote-daemons.md` (new): pairing, firewall needs, unpairing

### M12 daemon choice and per-session limits model (US10, US11-1, -5, -6, FR-031, FR-032, FR-034, FR-036)

- [ ] T084 [US10] Red tests: explicit daemon offline refused `daemon_offline`, not a placement `not_a_placement`, never replaced (`pick_daemon` from M4)
- [ ] T085 [US10] Refusals `daemon_offline`/`not_a_placement` on the M4/M5a request path; daemon picker in the new-session form and placement editor in the project page; `en`/`pl`
- [ ] T086 [US11] Red tests: `SessionLimits::resolve` (session over project over daemon), validation against `DaemonResources` and the announced list (`crates/micold-core/src/session_limits.rs`)
- [ ] T087 [US11] `session_limits.rs`, registry columns `projects.default_limits`, `daemons.default_limits`, `sessions.limits`; `update_project` patch, `update_daemon_defaults`
- [ ] T088 [US11] Capability `session-limits/1` with the limit list; `WorkOrder.limits`; refusals `limit_unsupported`, `limit_exceeds_daemon` before dispatch
- [ ] T089 [US11] Limits fields in the new-session form, project and daemon defaults forms; `en`/`pl` for fields and errors

### M13 per-session enforcement and reporting (US11-2 to -4, FR-033, FR-035, SC-014 to SC-016)

- [ ] T090 [US11] Red tests on a fake cgroupfs: daemon moves itself to `<own>/daemon`, session group gets `cpu.max`, `memory.max`, `memory.swap.max`, `pids.max`; probe announces none on read-only cgroupfs, omits `cpu` when not in `subtree_control`, requires `memory.swap.max` and `cgroup.freeze`, announces `storage` only with a walkable worktree root and `cgroup.freeze` (`crates/micold-daemon/src/session_cgroup.rs` tests)
- [ ] T091 [US11] `session_cgroup.rs`; agent, terminal and tool spawns go into the session group (`CLONE_INTO_CGROUP`, fallback `cgroup.procs`); group removed at session end
- [ ] T092 [US11] Real-kernel test, off by default like `sandbox_real_limits.rs`: memory and pids hits in a delegated group (`crates/micold-daemon/tests/session_limits_real.rs`)
- [ ] T093 [US11] Storage ticker, freeze on exceed, `ResumeTask` re-check; `memory.events`/`pids.events` watch; `SessionUsage`, `LimitHit`
- [ ] T094 [US11] Orchestrator: `session_usage`, `limit_hits`, `get_session_usage`, `resume_session`, attention item, audit `session.limit_hit`
- [ ] T095 [US11] Session view: usage against limits, hit banner, Resume for `paused_storage`; `en`/`pl`
- [ ] T096a [US11] Chart value `daemon.sessionLimits.enabled` (off by default; securityContext allowing a read-write cgroupfs) and its schema in `deploy/helm/micold/`; chart render test
- [ ] T096 [US11] Docs: per-session limits in `docs/user-guide/sandboxed-daemon.md` and `remote-daemons.md`; chart and container docs on cgroup v2 delegation

### M14 e2e on kind plus a remote daemon (SC-013, SC-017)

- [ ] T097 [US9] `remote-daemon` container (Debian with systemd; `--cgroupns=private`, read-write `/sys/fs/cgroup`, tmpfs `/run`) in `scripts/e2e-kind.sh` suite `remote`, reaching only the orchestrator's public URL; a second container `remote-daemon-ro` started the same way but without the read-write cgroup mount
- [ ] T098 [US9] e2e: pair via link, reuse refused; disk and process-environment scan of `remote-daemon` for token values and the orchestrator password with SC-003's scan helper: 0 hits (`crates/micold-e2e/tests/remote/`)
- [ ] T099 [US11] e2e: session on the chosen remote daemon with P1's token clone from the fake GitHub; memory and pids hits shown; neighbour unaffected; memory limit refused on `remote-daemon-ro` (read-only cgroupfs); same disk and env scan after the session
- [ ] T100 [US11] Quickstart §D end to end; docs reference check

## Sub-epic E: credential relay for MCP tools and environment allowlist

Issue #2175; plan D19 to D24. Starts after M5a and M5b (work order, `task_tokens.rs`); independent of D. The clarify answers are confirmed (jaro, 2026-12-05) and each is a seam, so a different answer changes one place: the auth kind is a `non_exhaustive` enum (static header or API key first, OAuth refresh later; FR-038), the relay is one module (HTTP and streamable-HTTP upstreams only; FR-040), the allowlist scope is a work-order field (per-project allowlist plus daemon-wide default; FR-045).

### M15 explicit session environment and allowlist (US13, FR-044 to FR-048, SC-020; after M4 and M5a)

- [x] T101 [US13] Red tests: `session_env::build` (basics, daemon-set, allowlist union, absent name left unset, `is_reserved_env_name` parity with `daemon_config::validate::is_reserved` plus `GIT_ASKPASS`, `GIT_TERMINAL_PROMPT`, name validation) (`crates/micold-core/src/session_env.rs` tests)
- [x] T102 [US13] `session_env.rs`: pure builder, platform basics, `is_reserved_env_name`; `is_reserved` made `pub(crate)` and re-exported from `daemon_config`, not copied
- [x] T103 [US13] Red tests per spawn site (terminal, structured, setup script `setup_env_for`/`run_blocking`, local mode): a `SECRET_PROBE` in the daemon environment is absent, present when allowlisted (`crates/micold-daemon/tests/`)
- [x] T104 [US13] `env_clear()` then the builder at every spawn in `supervisor.rs`, `structured.rs`, `setup.rs`; `apply_env_hygiene` kept as a safety net; `session.env_allowlist` daemon-wide default in the daemon configuration; capability `session-env/1`
- [x] T104a [US13] Red tests: `update_project` with a reserved name gets `env_reserved {name}`; a work order with a reserved name gets `WorkOrderAck {code: env_reserved}`; `SessionSummary.env_received` lists names only and leaves out absent names; the `env_allowlist` migration round-trips; `session.env_allowlist` in the daemon configuration with a reserved name is refused (`crates/micold-daemon/tests/orchestrator/`, `crates/micold-daemon/tests/`, `crates/micold-core/src/daemon_config/` tests)
- [x] T105 [US13] Registry: migration for `projects.env_allowlist`, `update_project` patch, `env_reserved {name}` refusal on save, `WorkOrder.env_allowlist` (names only, `serde(default)`), daemon refusal `WorkOrderAck {code: env_reserved}`, `SessionSummary.env_received`; generated TS (`scripts/api-types.sh`)
- [x] T106 [US13] Red tests for the upgrade notice: marker `env-notice` written after the notice, once, `env-notice.pending` resent on connect until `EnvNoticeAck`, a crash repeats it, names only, orchestrator dedupes per daemon (`crates/micold-daemon/`)
- [x] T107 [US13] `DaemonMsg::EnvNotice`, `ClientMsg::EnvNoticeAck`, attention item in `attention.rs`, orchestrator once-per-daemon item
- [x] T107a [US13] Red client tests (FR-048): allowlist editor, daemon default, received-names view and notice item in `apps/client/tests/settings/orchestratorProjects.test.tsx`; en/pl keys and no hard-coded strings in `apps/client/tests/i18n/catalog.test.ts`; Playwright flow in `apps/client/e2e/settings-allowlist.spec.ts` (chromium, firefox, webkit, geometry gates)
- [x] T108 [US13] Client (names validated with the generated validator from the shared types, plan D23, Principle V; no client copy of the rule): allowlist control on the project page and the daemon default, received-names view, notice item (shared name-list editor if none exists); `en`/`pl`; makes T107a pass (`apps/client/src/features/settings/`, `apps/client/src/i18n/`, `apps/client/e2e/`)
- [x] T109 [US13] Docs: `docs/user-guide/orchestrator-mode.md` and `daemon-configuration.md` (allowlist, basics, reserved names, notice); migration note in `contracts/migration.md`

### M16 credential relay for MCP tools (US12, FR-037 to FR-043, SC-019; after M5a and M5b)

- [x] T110 [US12] Red tests: `UpstreamName` validation, https-only URL rule (loopback and test fake excepted), value never in `Debug`, serialisation, error or log (`crates/micold-core/src/upstream_credentials.rs` tests)
- [x] T111 [US12] `upstream_credentials.rs` (`UpstreamAuth` `non_exhaustive`), owner-only value files, SQL metadata and project mapping (next migration), orchestrator requests (list, add, replace, remove, map) with `may_write_settings`, audit `upstream.*` without values; generated TS
- [x] T112 [US12] Red tests: value in no reply, viewer forbidden, the next work order carries only that project's upstreams, none for an unmapped project (`crates/micold-daemon/tests/orchestrator/`)
- [x] T112a [US12] Red tests: capability `mcp-relay/1` version pair both directions (new orchestrator with old daemon gets `upstream_unsupported`; old orchestrator with new daemon sends no `upstreams`); `UpstreamUpdate`/`UpstreamRevoke` over the link; audit rows `upstream.handed`/`upstream.used`/`upstream.revoked` carry no value (FR-043) (`crates/micold-daemon/tests/orchestrator/`, `crates/micold-daemon/tests/`) (M16: `upstream.used` audit, `HeldTokens.kind` and the `RelayUnavailable` session notice deferred, see `drift-M16.md`.)
- [x] T113 [US12] (`crates/micold-core/src/work_order.rs`, `crates/micold-daemon/src/orchestrator/`, `crates/micold-daemon/src/task_tokens.rs`) `WorkOrder.upstreams`, capability `mcp-relay/1`, `upstream_unsupported` for an older daemon, `UpstreamUpdate`/`UpstreamRevoke` on the `TokenUpdate`/`TokenRevoke` path, `HeldTokens.kind` serde default github (M16: `upstream.used` audit, `HeldTokens.kind` and the `RelayUnavailable` session notice deferred, see `drift-M16.md`.)
- [x] T118 [US12] `crates/micold-daemon/tests/orchestrator/` (beside `github_tokens.rs`; implementer locates the existing SC-003 scan helper, T044): extend SC-003's scan helper to upstream values (log, argv, environ, transcript) and use it in the relay tests (SC-018)
- [x] T114 [US12] Red tests for `mcp_relay` with a loopback fake upstream, plan tests (a) to (h): `Mcp-Session-Id` both ways, header allowlist, long event stream and idle timeout, chunked reply framing, `413`/`411`, ninth stream `429`, client close ends the reader, bounded channel; plus `403` cases, upstream `401` naming the credential (`X-Micold-Credential`), `502` naming the credential, other host and redirect refused, replace in flight, revoke (`crates/micold-daemon/tests/`)
- [x] T115 [US12] `crates/micold-daemon/src/mcp_relay.rs`: loopback listener, `parse_relay_head`, `read_body` with `RELAY_MAX_BODY`, streaming writer, blocking-reader-to-async bridge, 60 s idle via channel-receive timeout, `ureq` with `max_redirects(0)` and `http_status_as_error(false)`, per-task stream semaphore
- [x] T115a [US12] Red tests: `plan_relay` entries (FR-040: the binding holds only the relay address and the token), `SkipReason::RelayUnavailable` with its session notice on bind failure, lease and sweep of upstream holdings on start and on `EndTask` (FR-039) (`crates/micold-daemon/tests/`) (M16: `upstream.used` audit, `HeldTokens.kind` and the `RelayUnavailable` session notice deferred, see `drift-M16.md`.)
- [x] T116 [US12] `plan_relay` (`crates/micold-daemon/src/mcp_relay.rs`, `crates/micold-core/src/mcp/binding.rs`), `SkipReason::RelayUnavailable`, per-(task, upstream) relay token, entries in the per-session binding file; holdings, lease and sweep in `task_tokens.rs`
- [x] T116a [US12] Red client tests (FR-048): upstream credentials section, mapping control, `upstream_unsupported` notice in `apps/client/tests/settings/upstreamCredentials.test.tsx` and `apps/client/tests/settings/orchestratorProjects.test.tsx`; en/pl keys in `apps/client/tests/i18n/catalog.test.ts`; Playwright flow `apps/client/e2e/settings-upstreams.spec.ts` (chromium, firefox, webkit, geometry gates)
- [x] T117 [US12] Client: upstream credentials section (reuse `OrchestratorGithubTokens.tsx` primitives and `SecretInput.tsx`), mapping control in `OrchestratorProjects`, `upstream_unsupported` notice; `en`/`pl` (makes T116a pass)
- [x] T119 [US12] Docs: upstream credentials in `docs/user-guide/orchestrator-mode.md` (add, map, what the agent holds)

### M17 e2e on kind with a fake upstream and a probe variable (SC-018 to SC-020; after M15 and M16)

- [x] T120 [US12][US13] Fake upstream MCP server (needs a header, stateful session id) in `crates/micold-e2e` with its chart wiring; probe variable in the daemon's environment in the kind values
- [x] T121 [US12][US13] e2e: a session reaches the upstream through the relay with 100% of allowed calls, S1's token for S2's upstream gets `403`, a call after session end is refused, the probe variable appears in 0 sessions and 0 setup scripts, upstream value scan finds 0 hits (`crates/micold-e2e/tests/`)
- [x] T122 [US12] Quickstart §E end to end; docs reference check

## Dependencies

M1 to M10 in order (M5a before M5b); within a milestone red tests, then code, then docs and e2e. Sub-epic order A, B, C. Sub-epic D: M11 to M14 in order, after #1729, #1730 and M5a; it does not wait for C. Sub-epic E: M15 after M4 and M5a; M16 after M5a and M5b (needs `task_tokens.rs`); M17 after M15 and M16; it does not wait for C or D.

## Implementation Strategy

MVP is M1 (a usable token store with the old per-daemon path untouched, and the compatible version range that later milestones need; the mapping control arrives in M4). Each milestone merges alone and leaves `main` green; no milestone retires or deletes a path before its replacement exists: M6 retires the per-daemon token only (after M5a, M5b and migration step 1), and `projects.json` and settings go only in M9, after M8 carries them.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Token store, API and web section 🎯 MVP

- **Tasks**: T001–T015
- **Deliverable**: a user adds, replaces and removes several named GitHub tokens in the web client, with no value ever shown again; the orchestrator accepts daemons of a compatible protocol range.
- **Satisfies**: US1 scenarios 1–7; FR-001–FR-004, FR-006, FR-014, FR-016; D13 range (no bump)
- **Verify**: `tests/orchestrator/github_tokens.rs`, client jest and Playwright; quickstart §B token steps
- **Depends on**: —
- **Tier**: full

### M2 — GitHub reads in the orchestrator

- **Tasks**: T016–T021
- **Deliverable**: issue list, review status and pull request reads work on an orchestrator with no `gh`, with the project's token.
- **Satisfies**: US6 reads; FR-018, SC-008
- **Verify**: the T016 integration test with no `gh` on PATH
- **Depends on**: M1
- **Tier**: full

### M3 — E2E of A and image smoke test

- **Tasks**: T022–T027
- **Deliverable**: a kind e2e of tokens, mapping (through the API) and reads against a fake GitHub, and a smoke test that fails when `gh` is missing from the image.
- **Satisfies**: US7; FR-020, FR-022, SC-009
- **Verify**: `mise run client-e2e` kind A suite, `scripts/image-smoke.sh`
- **Depends on**: M2
- **Tier**: full

### M4 — Orchestrator project registry and mapping control

- **Tasks**: T028–T034
- **Deliverable**: the orchestrator holds the project registry (identity, URL, branch, git identity, mapping, placement), the client maps a project to a token with no daemon connected, and the mapping survives restart.
- **Satisfies**: US3; FR-023 (part), FR-005, SC-001
- **Verify**: `mapping_survives_restart`; Playwright mapping with no daemon
- **Depends on**: M1
- **Tier**: full

### M5a — Work orders and session from a work order

- **Tasks**: T035–T041
- **Deliverable**: a session on a daemon starts from a work order (project, issue, branch), a daemon one version behind still works the old way; no token travels yet.
- **Satisfies**: US2 (part); FR-007, FR-019, FR-025 (part)
- **Verify**: the T037 worktree-from-order test; the T036 version test
- **Depends on**: M4
- **Tier**: full

### M5b — Per-task token hand-over

- **Tasks**: T042–T048 (with T048a–T048i)
- **Deliverable**: a session runs with its project's token, delivered per task over a socket and swept after, no value on disk or in `environ`.
- **Satisfies**: US2; FR-008–FR-011, FR-016, SC-002–SC-004
- **Verify**: the T043 two-project integration test; T044 environ scan
- **Depends on**: M5a
- **Tier**: full

### M6 — Migration and retirement of the per-daemon token

- **Tasks**: T049–T057
- **Deliverable**: existing daemon projects and tokens migrate without loss or duplicates (step 1, token file only deleted), the per-daemon token is retired for capable daemons, and the client lists a daemon's held tokens.
- **Satisfies**: US4, US5; FR-012, FR-013, FR-017, FR-024, FR-025, SC-005, SC-007, SC-010
- **Verify**: the T050 interrupted-link test
- **Depends on**: M5b
- **Tier**: full

### M7 — E2E of B on kind

- **Tasks**: T058–T061
- **Deliverable**: kind e2e proving per-project tokens on clone and fetch, migration, and old/new version pairs both ways.
- **Satisfies**: US7; FR-015, FR-021 (B), FR-025, SC-012
- **Verify**: the kind B suite; quickstart §B
- **Depends on**: M6
- **Tier**: full

### M8 — Jira and review settings in the registry

- **Tasks**: T062–T066
- **Deliverable**: a user views and edits every project setting in the client, the next work order carries the edit, and migration step 2 carries existing settings to the registry.
- **Satisfies**: US8; FR-023, FR-026, SC-010
- **Verify**: the T062 integration test and Playwright
- **Depends on**: M7
- **Tier**: full

### M9 — Stateless daemon outside local mode

- **Tasks**: T067–T073
- **Deliverable**: a daemon outside local mode keeps no project or settings files, and a restart mid-task recovers; local mode is unchanged.
- **Satisfies**: US8 scenario 4; FR-023, SC-011
- **Verify**: T067 no-`projects.json` test and local-mode regression test
- **Depends on**: M8
- **Tier**: full

### M10 — Final e2e and release-image smoke

- **Tasks**: T074–T077
- **Deliverable**: the full FR-021 e2e and the release-image smoke test pass, so the feature is done.
- **Satisfies**: US7; FR-020, FR-021, SC-008, SC-009
- **Verify**: kind full suite; `local-stack-kind-live.sh` probe; quickstart §B
- **Depends on**: M9
- **Tier**: full

### M11 — Pairing link and installer

- **Tasks**: T078–T083
- **Deliverable**: an Owner creates a pairing link in the Daemons section; its one-line command pairs a Linux host, VM or container daemon, which appears online; a reused link is refused.
- **Satisfies**: US9 acceptance scenarios 1–4; FR-027 to FR-030; SC-013 (manual)
- **Verify**: `cargo test -p micold-daemon --test orchestrator pairing`; `scripts/tests/install-daemon.test.sh`
- **Depends on**: #1729, #1730, M5a
- **Tier**: full

### M12 — Daemon choice and per-session limits model

- **Tasks**: T084–T089
- **Deliverable**: the new-session form offers a daemon and limits; limits resolve from project and daemon defaults, travel in the work order, and unenforceable or too-high limits are refused before dispatch.
- **Satisfies**: US10 acceptance scenarios 1–4; US11 acceptance scenarios 1, 5, 6; FR-031, FR-032, FR-034, FR-036
- **Verify**: `mise run test-core` (`session_limits`); orchestrator `pick_daemon` and refusal tests; client form tests
- **Depends on**: M11; M4 (`pick_daemon`), M5a (session from a work order)
- **Tier**: full

### M13 — Per-session enforcement and reporting

- **Tasks**: T090–T096 (with T096a)
- **Deliverable**: a session's processes run in their own cgroup v2 group with its limits; usage and hits show on the session, storage over limit pauses it.
- **Satisfies**: US11 acceptance scenarios 2–4; FR-033, FR-035; SC-014 to SC-016
- **Verify**: `session_cgroup` tests; `session_limits_real` on a cgroup v2 host
- **Depends on**: M12
- **Tier**: full

### M14 — E2E on kind plus a remote daemon

- **Tasks**: T097–T100
- **Deliverable**: the `remote` kind suite pairs a separate daemon and proves per-session limits and refusals end to end.
- **Satisfies**: SC-013, SC-017
- **Verify**: `scripts/e2e-kind.sh remote`; quickstart §D
- **Depends on**: M13
- **Tier**: full

### M15 — Explicit session environment and allowlist

- **Tasks**: T101–T109 (T104a, T107a)
- **Deliverable**: a session and a worktree setup script start with basics, daemon-set variables and the allowlist only; the allowlist is edited in the client, and an upgraded daemon shows a one-time notice of the dropped names.
- **Satisfies**: US13 acceptance scenarios 1–5; FR-044 to FR-048; SC-020 (unit level)
- **Verify**: `cargo test -p micold-core session_env`; `cargo test -p micold-daemon` spawn-site tests; client jest allowlist tests
- **Depends on**: M4, M5a
- **Tier**: full

### M16 — Credential relay for MCP tools

- **Tasks**: T110–T119 (T112a, T115a, T116a)
- **Deliverable**: an Owner stores an upstream credential and maps it to a project; a session of that project calls the upstream through a loopback relay with a per-session token and never holds the credential.
- **Satisfies**: US12 acceptance scenarios 1–6; FR-037 to FR-043; SC-018 (integration), SC-019
- **Verify**: `cargo test -p micold-daemon mcp_relay`; `cargo test -p micold-core upstream_credentials`; client jest `upstreamCredentials`
- **Depends on**: M5a, M5b
- **Tier**: full

### M17 — E2E on kind with a fake upstream and a probe variable

- **Tasks**: T120–T122
- **Deliverable**: the kind suite proves the relay and the allowlist end to end.
- **Satisfies**: SC-018, SC-019, SC-020
- **Verify**: `scripts/e2e-kind.sh`; quickstart §E
- **Depends on**: M15, M16
- **Tier**: full
