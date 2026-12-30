# Tasks: Antigravity CLI sessions

Format: `[ID] [P?] [USn] description (file) FR-xxx`. Tests precede the code they cover. `[US0]` = setup/foundation shared by all stories.

## Phase 1: Spike, provisioning and foundation (M1)

- [ ] T001 [US0] Spike (needs jaro's one-time Google subscription sign-in on a test target): run real `agy acp` and `agy login --no-browser` locally and in a sandbox container; record ACP traffic (initialize, session/new, a text turn, a tool turn, a permission request, cancel, session/load including whether the agent replays history before the load response, -32002, -32000) into fixtures; record `agy --version`, advertised capabilities (`agentCapabilities.loadSession`, `mcpCapabilities.http`/`sse`, `session/set_mode`/`set_config_option` setters, modes; `session/set_model` is unstable and only a fallback), the model-catalog call, the login link format and the login file name/location, whether a copied login file works on a second container, the install artifact (npm or download URL + checksum) and the latest version; write findings to research.md and correct contracts/agy-acp.md (specs/2740-antigravity-cli/, crates/micold-daemon/tests/fixtures/agy/) FR-003, FR-004, FR-008 (the MCP fallback and the load-or-new choice follow from what it records)
- [x] T002 [P] [US0] Add `tests/fixtures/fake-agy`: a script (or small Rust test binary) that speaks ACP over stdio, replaying a recorded exchange and logging the requests it receives; also fakes `login --no-browser` (prints a link, reads a code, writes a login file, exits 0) (crates/micold-daemon/tests/fixtures/) FR-010
- [ ] T003 [US3] Test: pinned table has an Antigravity row; provisioned target's `offered.json` lists it with the pin (>= 1.5.25, latest at T004); sandbox suite asserts `agy --version` equals the pin (the pinned-CLI table (`provision/ai_cli.rs` is gone on main; find its new home when T001 unparks), packaging/sandbox tests) FR-008
- [ ] T004 [US3] Add the Antigravity row to `AiCliTable::pinned()` (new `Source` variant, e.g. `Download { url, sha256 }`, if not on npm; extend install code and tests) and bake it into `packaging/sandbox/Containerfile` (the pinned-CLI table (`provision/ai_cli.rs` is gone on main; find its new home when T001 unparks), packaging/sandbox/Containerfile) FR-008
- [x] T005 [US0] Test: AiCli serde round trip keeps old sessions Claude; `ALL` contains Antigravity; `SessionKind::check(Terminal, Antigravity)` returns `KindRefusal::TerminalNotSupported`; structured start accepted; `resolve_new_kind(Some(Antigravity), None)` resolves to Structured (already so once `structured_args` is `Some`: no default change) and `resolve_new_kind(Some(Antigravity), Some(false))` is `Err(TerminalNotSupported)`; the provider listing the picker reads omits Antigravity until sign-in works (crates/micold-core/src/sessions/session.rs) FR-001, FR-011
- [x] T006 [US0] Add `AiCli::Antigravity`, `KindRefusal::TerminalNotSupported`, `AntigravityProvider`; `resolve_new_kind` routes `(Some(cli), Some(false))` through `SessionKind::check` and `KindRefusal::NotSupported`'s Display is updated (it says only Claude Code can be structured); Antigravity filtered out of the picker's listing (`available_here`) until T027; `structured_args` (`acp`), `structured_env` (`GEMINI_HOME` at a fixed in-pod path; `&'static` signature unchanged), `tool_server_support` (initially `Unsupported`), every other method an explicit terminal stub (crates/micold-core/src/sessions/session.rs, provider.rs) FR-001, FR-011
- [x] T007 [US0] Test: Claude golden tests over existing stream fixtures through `parse_line`/`encode_user_message`, written before the seam moves anything (crates/micold-core/src/sessions/structured/) FR-002
- [x] T008 [US0] Extract the `StructuredBackend` seam in `micold-daemon/src/sessions/structured.rs` (Claude backend = today's code, unchanged); decide the Notice variant (data-model.md) here (crates/micold-daemon/src/sessions/structured.rs) FR-002
- [x] T009 [US1] Test: ACP decode goldens from the T001 recordings (message chunks, tool calls and updates, usage, stop reasons, unknown variants, malformed line, JSON-RPC errors -32002/-32000, `loadSession` and `mcpCapabilities` in the `initialize` result, login link parser) (crates/micold-core/src/sessions/structured/acp/) FR-004
- [x] T010 [US1] In-process e2e `agy_structured` (red first, against the ACP fake; a module of `tests/main.rs`, run as `--test main agy_structured`, wired in `main.rs`): two turns on one process and session, unavailable provider, crash with stderr, restart with `session/load` only when `loadSession` is advertised (else new session and notice), replayed history suppressed so the transcript is not doubled, the -32002 fallback, `structured: false` for Antigravity refused through the daemon's create path, two sessions at once with separate ids and transcripts (crates/micold-daemon/tests/agy_structured.rs, tests/main.rs) FR-010
- [x] T011 [US1] Implement ACP types and decode in core, and the daemon's ACP backend until T010 is green: spawn `agy acp` with `GEMINI_HOME`, `initialize` (record `loadSession`, `mcpCapabilities`), model catalog, `session/new`/`session/load` (gated on `loadSession`, replay suppressed until the load response), request id correlation, `sessionId` persisted on `StructuredSession`, version probe, escape of a leading `/` (crates/micold-core/src/sessions/structured/acp/, crates/micold-daemon/src/sessions/structured/backend/acp.rs) FR-003, FR-004

## Phase 2: US2 controls and permissions (M2)

- [x] T012 [US2] Test: `StructuredCapabilities` per provider serialise; Claude values unchanged (crates/micold-core) FR-006
- [x] T013 [US2] Add capability flags to the provider listing/session snapshot (crates/micold-core, crates/micold-daemon) FR-006
- [x] T014 [US2] Test: `session/cancel` ends the turn as interrupted and keeps the process; steer on a concurrent prompt; model/mode setters (`session/set_mode`, `session/set_config_option`; `session/set_model` only as a fallback) only when advertised; cancel racing a permission prompt (`stop_during_a_prompt`; round-1 review M1); steer is NOT delivered mid-turn through the daemon yet: `StructuredCapabilities::ACP.steer` is false and the backend's concurrent `session/prompt` stays unreachable until T001 shows how agy treats it and a receipt-less hand-over exists (review M3) (crates/micold-daemon/tests/agy_controls.rs, a module of `tests/main.rs`: `--test main agy_controls`) FR-005
- [x] T015 [US2] Implement cancel, steer and setters in the ACP backend (crates/micold-daemon/src/sessions/structured/backend/acp.rs) FR-005
- [x] T016 [US2] Test: `request_permission` opens a prompt in the registry, Allow/Always/Deny reply with the right option id, a turn end withdraws and replies cancelled, Bypass auto-allows without a prompt, Auto is the default (crates/micold-daemon/tests/agy_controls.rs, crates/micold-core) FR-007
- [x] T017 [US2] Implement the ACP permission sibling of `serve_prompt` sharing `PromptRegistry::open`/`decide` and `Endings`, option-kind mapping, the mode set Auto/Default/Bypass (plus advertised modes) (crates/micold-daemon/src/sessions/permission.rs, sessions/structured/backend/acp.rs, crates/micold-core/src/sessions/structured/acp/) FR-007
- [ ] T018 [US2] Test: web component tests for control hiding from capability flags, steer label, permission prompt for an agy tool call (web app) FR-006
- [ ] T019 [US2] Web client: hide controls from capability flags, steer label, i18n keys (web app) FR-006
- [x] T020 [US2] Claude regression only (US2 scenario 6): the existing Claude controls suite, interrupt, model, mode and permission prompt, still passes unchanged after the capability flags land; the agy scenarios are covered by T014 and T016, not repeated (crates/micold-daemon/tests/) FR-005, FR-007
- [ ] T021 [US2] User guide: Antigravity page, capability differences; docs/SUMMARY.md entry (docs/) FR-012

## Phase 3: US3 sign-in, MCP and pod e2e (M3)

Nothing in the repo today lets a user sign a CLI in from the web or writes a Secret: Claude's `micold-signin-claude` is pre-created by `claude setup-token` and mounted read-only (0o400, `/etc/micold/signin`), and the web shows status plus `kubectl exec … claude auth login`. The sign-in component, the daemon endpoint and the orchestrator Secret-write path are therefore NEW work, test first.

- [ ] T022 [US3] Test: the orchestrator writes the login file into `micold-signin-agy` (create, then update) and the generated RBAC allows exactly that verb on that Secret name; nothing else writes Secrets; the content never appears in logs (crates/micold-orchestrator/src/fleet/provisioning/) FR-008
- [ ] T023 [US3] NEW orchestrator Secret-write path with RBAC for `micold-signin-agy`, reached through a daemon-to-orchestrator call (crates/micold-orchestrator/src/fleet/provisioning/, crates/micold-daemon/src/fleet/orchestrator_link/) FR-008
- [ ] T024 [US3] Test: `DaemonTemplate` with `allowedSecrets: [{signIn: "agy"}]` mounts the Secret read-only at `/etc/micold/signin`; at daemon start the login file is copied into the writable `GEMINI_HOME` (relink pattern of `ai_cli_sign_in.rs`, read-only mount is never written); the NEW daemon sign-in endpoint runs `agy login --no-browser`, parses the link, forwards the pasted code, enforces the 300 s deadline, kills agy on cancel, calls the Secret write only after exit 0; tokens never appear in transcripts or logs (crates/micold-core/src/fleet/daemon_instance/spec.rs, crates/micold-daemon) FR-008
- [ ] T025 [US3] Implement the copy into `GEMINI_HOME` and the daemon sign-in endpoint (crates/micold-core/src/sessions/ai_cli_sign_in.rs, crates/micold-daemon) FR-008
- [ ] T026 [US3] Test: NEW web sign-in component (shows the link and a code field, sends the code, retry after the 300 s failure, cancel), the `-32000` "sign-in needed" notice with a Sign in action, and the picker lists Antigravity once sign-in works (web app, crates/micold-daemon tests) FR-008
- [ ] T027 [US3] Implement the sign-in component, map `-32000` to "sign-in needed", remove the picker filter set in T006, i18n keys, sign-in docs and `docs/SUMMARY.md` entry (web app, crates/micold-core, docs/) FR-008, FR-012
- [ ] T028 [US3] Test: `ToolServerSupport::AcpMcpServers` (in `crates/micold-core/src/sessions/provider.rs`) puts Micold's tool server in `session/new` `mcpServers` as stdio, and as http/sse only if `mcpCapabilities` advertises it; the relay is used only for upstream-credential tools (crates/micold-core/src/sessions/provider.rs) FR-009
- [ ] T029 [US3] Implement `AcpMcpServers` and switch `AntigravityProvider::tool_server_support` to it; fallback worktree config file only if T001 shows `mcpServers` is ignored or the needed transport is unadvertised (crates/micold-core/src/sessions/provider.rs, sessions/structured/backend/acp.rs) FR-009
- [ ] T030 [US3] Kind e2e `agy_pod` with the ACP-speaking fake agy image variant, provisioned via the pinned table: first session shows the link and code field, the code is sent, the login file lands in the sign-in Secret; the pod is deleted and the recreated pod starts a session with no prompt (crates/micold-e2e) FR-010
- [ ] T031 [US3] Real-agy smoke test gated on a secret holding a subscription login file; visible skip without it (crates/micold-e2e, CI workflow) FR-010

## Dependencies

T001 and T002 first in M1; T003/T004 and T009 depend on T001 results; T010 (red) precedes T011. In M3 each implementation task follows its test: T022 before T023, T024 before T025, T026 before T027, T028 before T029. M1 -> M2 and M1 -> M3. Order M1, M2, M3.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Spike, provisioning and ACP session core 🎯 MVP

- **Tasks**: T001–T011
- **Deliverable**: `agy` is installed from the pinned table on a provisioned target and a structured session drives `agy acp` (fake in CI) for multiple turns on one process, streaming text, tools and results; Terminal is refused; Claude sessions unchanged. Antigravity is NOT in the picker in M1 (the provider listing omits it until M3's sign-in works), so no user can pick an agy they cannot sign in to; it is reachable through the in-process tests only.
- **Satisfies**: US1 scenarios 1–5; US3 scenario 1; FR-001–FR-004, FR-008 (install), FR-010, FR-011
- **e2e**: in-process `agy_structured` (`--test main agy_structured`) against a fake agy that speaks ACP, plus the existing Claude suite; real `agy` on a provisioned target by the sandbox suite (`agy --version`) and the T001 recordings; no kind test
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test main agy_structured`, `mise run test-core`, `mise run test-sandbox`
- **Depends on**: —
- **Tier**: full

### M2 — Controls, permissions and web client

- **Tasks**: T012–T021
- **Deliverable**: Stop (`session/cancel`), steer, setters when advertised, permission prompts in Default and Auto, Bypass auto-allow work for agy; the web client hides unsupported controls; user guide updated.
- **Satisfies**: US2 scenarios 1–6; FR-005–FR-007, FR-012; SC-004
- **e2e**: in-process `agy_controls` against the ACP fake and web component tests (control hiding, steer label); the Claude regression suite (T020); no kind, no real agy
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test main agy_controls`; web component tests; quickstart §A
- **Depends on**: M1
- **Tier**: full

### M3 — Sign-in, MCP wiring and pod e2e

- **Tasks**: T022–T031
- **Deliverable**: a provisioned daemon pod signs in to Antigravity with the Google subscription (`agy login --no-browser`, link and code on a NEW sign-in component and daemon endpoint), keeps the login file in the sign-in Secret across pod loss (NEW orchestrator Secret-write path with RBAC; read-only mount copied into the writable `GEMINI_HOME`), Antigravity appears in the picker, an expired login shows "sign-in needed", and gets Micold MCP tools via `mcpServers`; real-agy smoke runs when its secret is set.
- **Satisfies**: US3 scenarios 2–5; FR-008, FR-009, FR-010; SC-001, SC-003
- **e2e**: kind `agy_pod` with the ACP-speaking fake (sign-in, pod deleted, recreated pod with no prompt) and the gated real-agy smoke on a provisioned target (visible skip without the secret)
- **Verify**: quickstart §C; `mise run test-sandbox`
- **Depends on**: M1
- **Tier**: full
