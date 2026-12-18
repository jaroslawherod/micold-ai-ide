# Tasks: Antigravity CLI sessions

Format: `[ID] [P?] [USn] description (file) FR-xxx`. Tests precede the code they cover. `[US0]` = setup/foundation shared by all stories.

## Phase 1: Spike, provisioning and foundation (M1)

- [ ] T001 [US0] Spike (needs jaro's one-time Google subscription sign-in on a test target): run real `agy` locally and in a sandbox container; record stream-json and stderr samples (text turn, tool turn, soft-denied tool, auth failure, sign-in URL/code prompt) into fixtures; record where agy stores credentials without a keyring and whether a copied cache works on a second container; record SIGINT behaviour, `auto`/`default`/bypass semantics, `--conversation` replay, which modes exist beyond Default/Auto/Bypass, the install artifact (npm or download URL + checksum) and the `.agents/mcp_config.json` source; write findings to research.md and correct contracts/agy-stream-json.md (specs/2740-antigravity-cli/, crates/micold-daemon/tests/fixtures/agy/) FR-003, FR-004
- [ ] T002 [P] [US0] Add `tests/fixtures/fake-agy` script (replays an NDJSON fixture, logs argv and signals) (crates/micold-daemon/tests/fixtures/) FR-010
- [ ] T003 [US3] Test: pinned table has an Antigravity row; provisioned target's `offered.json` lists it with the pin; sandbox suite asserts `agy --version` equals the pin (crates/micold-core/src/provision/ai_cli.rs, packaging/sandbox tests) FR-008
- [ ] T004 [US3] Add the Antigravity row to `AiCliTable::pinned()` (a new `Source` variant, e.g. `Download { url, sha256 }`, if the artifact is not on npm; extend install code and its tests) and bake it into `packaging/sandbox/Containerfile` next to the npm CLIs (crates/micold-core/src/provision/ai_cli.rs, packaging/sandbox/Containerfile) FR-008
- [ ] T005 [US0] Test: AiCli serde round trip keeps old sessions Claude; `ALL` contains Antigravity; `SessionKind::check(Terminal, Antigravity)` returns the new `KindRefusal::TerminalNotSupported`; structured start accepted; `resolve_new_kind(Some(Antigravity), None)` resolves to Structured, not a refusal (crates/micold-core/src/session.rs) FR-001, FR-011
- [ ] T006 [US0] Add `AiCli::Antigravity`, `KindRefusal::TerminalNotSupported`, `AntigravityProvider`; make `resolve_new_kind` default an omitted `structured` flag to Structured for Antigravity; implement `structured_args`/`structured_env`/`model_args`/`effort_args`/`tool_server_support` (initially `Unsupported`), and every other `AiCliProvider` method as an explicit terminal stub (documented in plan.md, table) (crates/micold-core/src/session.rs, provider.rs) FR-001, FR-011
- [ ] T007 [US0] Test: Claude golden tests over existing stream fixtures through `parse_line`/`encode_user_message` (crates/micold-core/src/structured/) FR-002
- [ ] T008 [US0] Extract a `StreamAdapter` decode/encode half in `micold-core/src/structured/` next to `parse.rs` (Claude implementation = today's functions, unchanged) and the process/control half in `micold-daemon/src/structured.rs`; decide Notice variant (data-model.md) here (crates/micold-core/src/structured/, crates/micold-daemon/src/structured.rs) FR-002
- [ ] T009 [US1] Test: agy decode goldens (text, tool, result statuses, unknown values, cumulative usage, stderr notices, malformed line) (crates/micold-core/src/structured/agy.rs) FR-004
- [ ] T010 [US1] Implement agy decode/encode in core and the daemon spawn half: conversation id capture, `init` timeout probe, relaunch rule (queued input waits for the relaunch) (crates/micold-core/src/structured/agy.rs, crates/micold-daemon/src/structured/agy.rs) FR-003, FR-004
- [ ] T011 [US1] In-process e2e `agy_structured`: two turns on one process, unavailable provider, crash with stderr, Terminal refused through the daemon's create path (`structured:false` answers the refusal), two Antigravity sessions started at once keep separate `--conversation` ids and transcripts; wire in every_test_file_is_wired (crates/micold-daemon/tests/agy_structured.rs) FR-010

## Phase 2: US2 controls (M2)

- [ ] T012 [US2] Test: `StructuredCapabilities` per provider serialise; Claude all true (crates/micold-core) FR-006
- [ ] T013 [US2] Add capability flags to the provider listing/session snapshot (crates/micold-core, crates/micold-daemon) FR-006
- [ ] T014 [US2] Test: interrupt (SIGINT, timeout then relaunch with `--conversation`), model/effort relaunch at boundary, relaunch racing an incoming message (crates/micold-daemon/tests/agy_controls.rs) FR-005
- [ ] T015 [US2] Implement interrupt and relaunch controls; persist conversation id (crates/micold-daemon/src/structured/agy.rs) FR-005
- [ ] T016 [US2] Test: mode mapping (Auto default, Bypass, Default soft-denies), soft-deny correlation by tool name + most recent open tool step, standalone-notice fallback (crates/micold-core/src/structured/agy.rs) FR-007
- [ ] T017 [US2] Implement mode mapping (`init.permission_mode` request-review/always-proceed to agy `--mode`) and stderr soft-deny/auth notices (same) FR-007
- [ ] T018 [US2] Test: web component tests for provider picker entry, control hiding from capability flags, notice rendering (web app) FR-006
- [ ] T019 [US2] Web client: provider picker entry, hide controls from capability flags, notice rendering, i18n keys (web app) FR-006
- [ ] T020 [US2] In-process e2e `agy_controls` covering US2 scenarios 1-5 and the Claude regression (crates/micold-daemon/tests/agy_controls.rs) FR-005, FR-007
- [ ] T021 [US2] User guide: Antigravity page, capability differences; docs/SUMMARY.md entry (docs/) FR-012

## Phase 3: US3 credentials and MCP (M3)

- [ ] T022 [US3] Test: `DaemonTemplate` with `allowedSecrets: [{signIn: "agy"}]` mounts agy's cached sign-in at agy's store path; with no cache the session surfaces agy's sign-in URL and code field and, after a code is sent, writes the new cache back to the Secret; tokens never appear in transcripts or logs (crates/micold-core/src/daemon_instance/spec.rs, crates/micold-daemon) FR-008
- [ ] T023 [US3] Implement the `agy` subscription sign-in: sign-in flow on the existing sign-in surface, cache persisted to the `AllowedSecret::SignIn { cli: "agy" }` Secret, redaction; docs (crates/micold-core/src/daemon_instance/spec.rs, orchestrator/provisioning, docs/) FR-008
- [ ] T024 [US3] Test: new `ToolServerSupport::WorktreeConfigFile` writes the agy MCP config and the exclude entry; relay used only for upstream-credential tools (crates/micold-core/src/mcp/binding.rs) FR-009
- [ ] T025 [US3] Implement `WorktreeConfigFile` in `mcp/binding.rs` (file path from the spike) and switch `AntigravityProvider::tool_server_support` to it; `mcp_relay.rs` untouched (crates/micold-core/src/mcp/binding.rs, provider.rs) FR-009
- [ ] T026 [US3] Kind e2e `agy_pod` with fake agy image variant, provisioned via the pinned table: first session shows the fake's sign-in URL and code field, the code is sent, the cache lands in the sign-in Secret; the pod is deleted and the recreated pod starts a session with no prompt (crates/micold-e2e) FR-010
- [ ] T027 [US3] Real-agy smoke test gated on a secret holding jaro's cached subscription sign-in; visible skip without it (crates/micold-e2e, CI workflow) FR-010

## Dependencies

T001 and T002 first in M1; T003/T004 and T009 depend on T001 results. M1 -> M2 and M1 -> M3. Order M1, M2, M3.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Spike, provisioning and structured session core 🎯 MVP

- **Tasks**: T001–T011
- **Deliverable**: `agy` is installed from the pinned table on a provisioned target (`offered.json` and `agy --version` show the pin) and a structured session runs it (fake in CI) for multiple turns on one process, streaming text, tools and results; Terminal is refused; Claude sessions unchanged. Antigravity is offered in the picker from M1 because the install row and a working session land together.
- **Satisfies**: US1 scenarios 1–5; US3 scenario 1; FR-001–FR-004, FR-008 (install), FR-010, FR-011
- **e2e**: in-process `agy_structured` plus the existing Claude suite; the real `agy` on a provisioned target is covered by the sandbox suite (`agy --version`) and the T001 spike recordings; no kind test here
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test agy_structured`, `mise run test-core`, `mise run test-sandbox`
- **Depends on**: —
- **Tier**: full

### M2 — Controls, modes and web client

- **Tasks**: T012–T021
- **Deliverable**: Stop, model and effort changes, modes (Auto, Bypass, Default) and soft-denied notices work for agy; the web client hides unsupported controls; user guide updated.
- **Satisfies**: US2 scenarios 1–5; FR-005–FR-007, FR-012; SC-004
- **e2e**: in-process `agy_controls` and web component tests; no kind, no real agy (its behaviour was fixed by the M1 spike)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test agy_controls`; web component tests; quickstart §A
- **Depends on**: M1
- **Tier**: full

### M3 — Credentials, MCP wiring and pod e2e

- **Tasks**: T022–T027
- **Deliverable**: a provisioned daemon pod signs in to Antigravity with the Google subscription (cache kept across pod loss) and Micold MCP tools; real-agy smoke runs when its secret is set.
- **Satisfies**: US3 scenarios 2–4; FR-008, FR-009, FR-010; SC-001, SC-003
- **e2e**: kind `agy_pod` with fake agy (provisioned through the pinned table) and the gated real-agy smoke on a provisioned target (visible skip without the secret)
- **Verify**: quickstart §C; `mise run test-sandbox`
- **Depends on**: M1
- **Tier**: full
