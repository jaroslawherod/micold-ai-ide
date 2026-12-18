# Tasks: Antigravity CLI sessions

Format: `[ID] [P?] description (file)`. Tests precede the code they cover.

## Phase 1: Setup and foundation (M1)

- [ ] T001 Add `tests/fixtures/fake-agy` script (replays an NDJSON fixture, logs argv and received signals) (crates/micold-daemon/tests/fixtures/)
- [ ] T002 Record real `agy` stream-json and stderr samples (text turn, tool turn, soft-denied tool, auth failure) into fixtures; correct contracts/agy-stream-json.md where reality differs (specs/2740-antigravity-cli/contracts, crates/micold-daemon/tests/fixtures/agy/)
- [ ] T003 Test: AiCli serde round trip keeps old sessions Claude; `ALL` contains Antigravity (crates/micold-core/src/session.rs)
- [ ] T004 Add `AiCli::Antigravity` and `AntigravityProvider`, availability reason (crates/micold-core/src/session.rs, provider.rs)
- [ ] T005 Test: Claude adapter golden tests over existing stream fixtures (crates/micold-daemon/src/structured/)
- [ ] T006 Extract `StreamAdapter` trait; move Claude code into `claude.rs` without behaviour change (crates/micold-daemon/src/structured/)

## Phase 2: US1 agy session (M1)

- [ ] T007 Test: agy adapter decode (text, tool, result statuses, unknown values, cumulative usage) (crates/micold-daemon/src/structured/agy.rs)
- [ ] T008 Implement agy adapter spawn/encode/decode, conversation id capture, `init` timeout probe (same file)
- [ ] T009 In-process e2e `agy_structured`: two turns on one process, unavailable provider, crash with stderr (crates/micold-daemon/tests/agy_structured.rs; wire in every_test_file_is_wired)

## Phase 3: US2 controls (M2)

- [ ] T010 Test: `StructuredCapabilities` per provider serialise; Claude all true (crates/micold-core)
- [ ] T011 Add capability flags to the provider listing/session snapshot (crates/micold-core, micold-daemon)
- [ ] T012 Test: interrupt (SIGINT, timeout then relaunch with `--conversation`) and model/effort relaunch at boundary (crates/micold-daemon/tests/agy_controls.rs)
- [ ] T013 Implement interrupt and relaunch controls; persist conversation id (crates/micold-daemon/src/structured/agy.rs)
- [ ] T014 Implement mode mapping (Auto default, accept-edits, plan, bypass) and stderr soft-deny/auth notices (same)
- [ ] T015 Web client: provider picker entry, hide controls from capability flags, notice rendering, i18n keys (web app) with component tests
- [ ] T016 In-process e2e `agy_controls` covering US2 scenarios 1-4 and the Claude regression (crates/micold-daemon/tests/agy_controls.rs)
- [ ] T017 User guide: Antigravity page, capability differences; docs/SUMMARY.md entry (docs/)

## Phase 4: US3 pod (M3)

- [ ] T020 Spike: run real `agy` in a pod with API-key auth; record SIGINT behaviour, `auto` semantics, `--conversation` replay; write findings to research.md; fall back to ADC if needed
- [ ] T021 Test: image sandbox check `agy --version` equals the pin (mise run test-sandbox)
- [ ] T022 Install pinned `agy` in the daemon image (latest version looked up then; checksum verified) (ci/ image build)
- [ ] T023 Secret wiring: `DaemonTemplate` env from Secret, settings `modelProvider`, redaction of the key; docs (ci/overlays, docs/)
- [ ] T024 Test: MCP config writer produces `.agents/mcp_config.json` and the exclude entry (crates/micold-daemon)
- [ ] T025 Implement MCP config writer for agy sessions (crates/micold-daemon/src/mcp_relay.rs)
- [ ] T026 Kind e2e `agy_pod` with fake agy image variant (crates/micold-e2e)
- [ ] T027 Real-agy smoke test gated on a secret; visible skip without it (crates/micold-e2e, CI workflow)

## Dependencies

M1 (T001-T009) -> M2 (T010-T017) and M3 (T020-T027). T020 first in M3; T022-T023 depend on its result.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Antigravity structured session core 🎯 MVP

- **Tasks**: T001–T009
- **Deliverable**: a structured session can run `agy` (fake in CI) for multiple turns on one process, streaming text, tools and results; Claude sessions are unchanged.
- **Satisfies**: US1 acceptance scenarios 1–5; FR-001–FR-004, FR-010
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test agy_structured` and `mise run test-core`
- **Depends on**: —
- **Tier**: full

### M2 — Controls, modes and web client

- **Tasks**: T010–T017
- **Deliverable**: Stop, model and effort changes, modes and soft-denied notices work for agy; the web client offers Antigravity and hides unsupported controls; user guide updated.
- **Satisfies**: US2 acceptance scenarios 1–5; FR-005–FR-007, FR-012; SC-004
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test agy_controls`; web component tests; quickstart §A
- **Depends on**: M1
- **Tier**: full

### M3 — Pod image, credentials and MCP wiring

- **Tasks**: T020–T027
- **Deliverable**: a provisioned daemon pod starts an Antigravity session with Secret credentials and Micold MCP tools; real-agy smoke runs when its secret is set.
- **Satisfies**: US3 acceptance scenarios 1–4; FR-008, FR-009, FR-010; SC-003
- **Verify**: quickstart §C; `mise run test-sandbox`
- **Depends on**: M1
- **Tier**: full
