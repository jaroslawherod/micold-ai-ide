# Tasks: Antigravity CLI sessions

Format: `[ID] [P?] [USn] description (file) FR-xxx`. Tests precede the code they cover. `[US0]` = setup/foundation shared by all stories.

## Phase 1: Spike, provisioning and foundation (M1)

- [ ] T001 [US0] Spike (needs jaro's one-time Google subscription sign-in on a test target): run real `agy acp` and `agy login --no-browser` locally and in a sandbox container; record ACP traffic (initialize, session/new, a text turn, a tool turn, a permission request, cancel, session/load, -32002, -32000) into fixtures; record `agy --version`, advertised capabilities (setters, modes, `session/load`, mcpServers), the model-catalog call, the login link format and the login file name/location, whether a copied login file works on a second container, the install artifact (npm or download URL + checksum) and the latest version; write findings to research.md and correct contracts/agy-acp.md (specs/2740-antigravity-cli/, crates/micold-daemon/tests/fixtures/agy/) FR-003, FR-004, FR-008
- [ ] T002 [P] [US0] Add `tests/fixtures/fake-agy`: a script (or small Rust test binary) that speaks ACP over stdio, replaying a recorded exchange and logging the requests it receives; also fakes `login --no-browser` (prints a link, reads a code, writes a login file, exits 0) (crates/micold-daemon/tests/fixtures/) FR-010
- [ ] T003 [US3] Test: pinned table has an Antigravity row; provisioned target's `offered.json` lists it with the pin (>= 1.5.25, latest at T004); sandbox suite asserts `agy --version` equals the pin (crates/micold-core/src/provision/ai_cli.rs, packaging/sandbox tests) FR-008
- [ ] T004 [US3] Add the Antigravity row to `AiCliTable::pinned()` (new `Source` variant, e.g. `Download { url, sha256 }`, if not on npm; extend install code and tests) and bake it into `packaging/sandbox/Containerfile` (crates/micold-core/src/provision/ai_cli.rs, packaging/sandbox/Containerfile) FR-008
- [ ] T005 [US0] Test: AiCli serde round trip keeps old sessions Claude; `ALL` contains Antigravity; `SessionKind::check(Terminal, Antigravity)` returns `KindRefusal::TerminalNotSupported`; structured start accepted; `resolve_new_kind(Some(Antigravity), None)` resolves to Structured (crates/micold-core/src/session.rs) FR-001, FR-011
- [ ] T006 [US0] Add `AiCli::Antigravity`, `KindRefusal::TerminalNotSupported`, `AntigravityProvider`; `resolve_new_kind` default; `structured_args` (`acp`), `structured_env` (`GEMINI_HOME`), `tool_server_support` (initially `Unsupported`), every other method an explicit terminal stub (crates/micold-core/src/session.rs, provider.rs) FR-001, FR-011
- [ ] T007 [US0] Test: Claude golden tests over existing stream fixtures through `parse_line`/`encode_user_message`, written before the seam moves anything (crates/micold-core/src/structured/) FR-002
- [ ] T008 [US0] Extract the `StructuredBackend` seam in `micold-daemon/src/structured.rs` (Claude backend = today's code, unchanged); decide the Notice variant (data-model.md) here (crates/micold-daemon/src/structured.rs) FR-002
- [ ] T009 [US1] Test: ACP decode goldens from the T001 recordings (message chunks, tool calls and updates, usage, stop reasons, unknown variants, malformed line, JSON-RPC errors -32002/-32000, login link parser) (crates/micold-core/src/structured/acp/) FR-004
- [ ] T010 [US1] Implement ACP types and decode in core, and the daemon's ACP backend: spawn `agy acp` with `GEMINI_HOME`, `initialize`, model catalog, `session/new`/`session/load`, request id correlation, `sessionId` persistence, version probe, escape of a leading `/` (crates/micold-core/src/structured/acp/, crates/micold-daemon/src/structured/acp.rs) FR-003, FR-004
- [ ] T011 [US1] In-process e2e `agy_structured` against the ACP fake: two turns on one process and session, unavailable provider, crash with stderr, restart with `session/load` and the -32002 fallback, Terminal refused through the daemon's create path, two sessions at once with separate ids and transcripts; wire in every_test_file_is_wired (crates/micold-daemon/tests/agy_structured.rs) FR-010

## Phase 2: US2 controls and permissions (M2)

- [ ] T012 [US2] Test: `StructuredCapabilities` per provider serialise; Claude values unchanged (crates/micold-core) FR-006
- [ ] T013 [US2] Add capability flags to the provider listing/session snapshot (crates/micold-core, crates/micold-daemon) FR-006
- [ ] T014 [US2] Test: `session/cancel` ends the turn as interrupted and keeps the process; steer on a concurrent prompt; model/mode setters only when advertised; cancel racing a permission prompt (crates/micold-daemon/tests/agy_controls.rs) FR-005
- [ ] T015 [US2] Implement cancel, steer and setters in the ACP backend (crates/micold-daemon/src/structured/acp.rs) FR-005
- [ ] T016 [US2] Test: `request_permission` opens a prompt in the registry, Allow/Always/Deny reply with the right option id, a turn end withdraws and replies cancelled, Bypass auto-allows without a prompt, Auto is the default (crates/micold-daemon/tests/agy_controls.rs, crates/micold-core) FR-007
- [ ] T017 [US2] Implement the ACP permission sibling of `serve_prompt` sharing `PromptRegistry::open`/`decide` and `Endings`, option-kind mapping, the mode set Auto/Default/Bypass (plus advertised modes) (crates/micold-daemon/src/permission.rs, structured/acp.rs, crates/micold-core/src/structured/acp/) FR-007
- [ ] T018 [US2] Test: web component tests for picker entry, control hiding from capability flags, steer label, permission prompt for an agy tool call (web app) FR-006
- [ ] T019 [US2] Web client: picker entry, hide controls from capability flags, steer label, i18n keys (web app) FR-006
- [ ] T020 [US2] In-process e2e `agy_controls` covering US2 scenarios 1-6 including the Claude regression (crates/micold-daemon/tests/agy_controls.rs) FR-005, FR-007
- [ ] T021 [US2] User guide: Antigravity page, capability differences; docs/SUMMARY.md entry (docs/) FR-012

## Phase 3: US3 sign-in, MCP and pod e2e (M3)

- [ ] T022 [US3] Test: `DaemonTemplate` with `allowedSecrets: [{signIn: "agy"}]` mounts the login file into `GEMINI_HOME`; the sign-in flow parses the link, forwards the pasted code, enforces the 300 s deadline and kills agy on cancel, writes the login file back only after exit 0; tokens never appear in transcripts or logs (crates/micold-core/src/daemon_instance/spec.rs, crates/micold-daemon) FR-008
- [ ] T023 [US3] Implement the sign-in: run `agy login --no-browser`, show link and code field on the existing sign-in surface, persist the login file to the `AllowedSecret::SignIn { cli: "agy" }` Secret (orchestrator-owned), `-32000` mapped to "sign-in needed", redaction; docs (crates/micold-core/src/daemon_instance/spec.rs, crates/micold-daemon, orchestrator/provisioning, docs/) FR-008
- [ ] T024 [US3] Test: `ToolServerSupport::AcpMcpServers` puts Micold's tool server in `session/new` `mcpServers`; the relay is used only for upstream-credential tools (crates/micold-core/src/mcp/binding.rs) FR-009
- [ ] T025 [US3] Implement `AcpMcpServers` and switch `AntigravityProvider::tool_server_support` to it; fallback worktree config file only if T001 shows `mcpServers` is ignored (crates/micold-core/src/mcp/binding.rs, provider.rs) FR-009
- [ ] T026 [US3] Kind e2e `agy_pod` with the ACP-speaking fake agy image variant, provisioned via the pinned table: first session shows the link and code field, the code is sent, the login file lands in the sign-in Secret; the pod is deleted and the recreated pod starts a session with no prompt (crates/micold-e2e) FR-010
- [ ] T027 [US3] Real-agy smoke test gated on a secret holding a subscription login file; visible skip without it (crates/micold-e2e, CI workflow) FR-010

## Dependencies

T001 and T002 first in M1; T003/T004 and T009 depend on T001 results. M1 -> M2 and M1 -> M3. Order M1, M2, M3.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Spike, provisioning and ACP session core 🎯 MVP

- **Tasks**: T001–T011
- **Deliverable**: `agy` is installed from the pinned table on a provisioned target and a structured session drives `agy acp` (fake in CI) for multiple turns on one process, streaming text, tools and results; Terminal is refused; Claude sessions unchanged. Antigravity is offered in the picker from M1 because the install row and a working session land together.
- **Satisfies**: US1 scenarios 1–5; US3 scenario 1; FR-001–FR-004, FR-008 (install), FR-010, FR-011
- **e2e**: in-process `agy_structured` against a fake agy that speaks ACP, plus the existing Claude suite; real `agy` on a provisioned target by the sandbox suite (`agy --version`) and the T001 recordings; no kind test
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test agy_structured`, `mise run test-core`, `mise run test-sandbox`
- **Depends on**: —
- **Tier**: full

### M2 — Controls, permissions and web client

- **Tasks**: T012–T021
- **Deliverable**: Stop (`session/cancel`), steer, setters when advertised, permission prompts in Default and Auto, Bypass auto-allow work for agy; the web client hides unsupported controls; user guide updated.
- **Satisfies**: US2 scenarios 1–6; FR-005–FR-007, FR-012; SC-004
- **e2e**: in-process `agy_controls` against the ACP fake and web component tests; no kind, no real agy
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test agy_controls`; web component tests; quickstart §A
- **Depends on**: M1
- **Tier**: full

### M3 — Sign-in, MCP wiring and pod e2e

- **Tasks**: T022–T027
- **Deliverable**: a provisioned daemon pod signs in to Antigravity with the Google subscription (`agy login --no-browser`, link and code on the sign-in surface), keeps the login file in the sign-in Secret across pod loss, and gets Micold MCP tools via `mcpServers`; real-agy smoke runs when its secret is set.
- **Satisfies**: US3 scenarios 2–5; FR-008, FR-009, FR-010; SC-001, SC-003
- **e2e**: kind `agy_pod` with the ACP-speaking fake (sign-in, pod deleted, recreated pod with no prompt) and the gated real-agy smoke on a provisioned target (visible skip without the secret)
- **Verify**: quickstart §C; `mise run test-sandbox`
- **Depends on**: M1
- **Tier**: full
