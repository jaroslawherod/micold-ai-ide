# Tasks: Claude credentials per daemon

**Input**: spec.md, plan.md, research.md, data-model.md, contracts/. Test-first (Principle I): each
test task precedes the code it covers. `[P]` = disjoint files. Paths per plan.md.

## Phase 1: Setup and foundational

- [X] T001 Probe the real `claude auth status` output (signed in, signed out, missing binary) with a throwaway script in the scratchpad, and record the exact shape and the method field in `contracts/claude-state.md`; if it does not reflect provider routes, record that (research D4 risk).
- [X] T002 Write failing core tests for `ClaudeProvider` parse, `provider`/`provider_file` pairing, exclusivity with `api_key_file`/`sign_in_file`/`token_file`/`use_machine_sign_in`, non-`claude_code` entry, unknown/empty provider, missing/unreadable/empty file, and reserved `env` variables, in `crates/micold-core/src/daemon_config/tests.rs`.
- [X] T003 Add `ClaudeProvider` and the `provider`, `provider_file` keys to `AiCli` in `crates/micold-core/src/daemon_config/mod.rs`; refusals and reserved variables in `crates/micold-core/src/daemon_config/validate.rs` (T002 passes).

## Phase 2: US1 — Run Claude Code against Bedrock, Vertex or Foundry (P1) 🎯 MVP

- [X] T004 [US1] Write failing tests for `provider_env()` per provider and for no secret in `Debug`/`Display` of the resolved view in `crates/micold-core/src/daemon_config/ai_cli.rs`.
- [X] T005 [US1] Implement `provider_env()` in `crates/micold-core/src/daemon_config/ai_cli.rs` and `CliCredential::Provider { provider, file }` (path and state only) in `crates/micold-core/src/daemon_config/resolved.rs`.
- [X] T006 [US1] Write a failing daemon test in `crates/micold-daemon/tests/claude_provider_env.rs` (wire it into `tests/main.rs`; `every_test_file_is_wired` checks): fake `claude` dumps its env; per provider the Claude launch sees the variables, another process does not; Foundry key content absent from logs and errors; missing or empty file refused at session start (SC-002).
- [X] T007 [US1] Add the provider env in `with_configured_env` (Foundry reads the file at launch, never stored or logged) in `crates/micold-daemon/src/state.rs`.
- [X] T008a [US1] Write a failing test in `crates/micold-daemon/tests/config_check.rs` (wire into `tests/main.rs` unless it exists) that `config check` shows the provider and path, no content (quickstart §A step 2).
- [X] T008 [US1] Show the provider and path in `config check` / resolved output without content, in the check command and `crates/micold-core/src/daemon_config/resolved.rs` callers (T008a passes).
- [X] T009 [US1] User guide: section `claude-code-routes` in `docs/user-guide/daemon-configuration.md` with provider keys, per-provider example, secret-file rule, Kubernetes Secret mount, Anthropic terms quoted with source URL and fetch date (Consumer Terms, Commercial Terms, Usage Policy, Claude Code legal and compliance page), and the pointer to Anthropic (US3, FR-009).
- [X] T010 [US1] (not built: a test reading docs/ breaks `documentation_is_not_read`, ledger D3) Docs check, written before T009: new test `crates/micold-core/tests/claude_provider_docs.rs` asserting `provider` and `provider_file` and each provider name appear in `docs/user-guide/daemon-configuration.md` (no existing docs-vs-config check was found).

## Phase 3: US2a — Claude state report on the daemon and the wire (P1)

- [x] T011 [US2] Write failing tests for the `claude auth status` parse (signed in, out, garbage, timeout, missing binary, extra account fields dropped) and single-flight, with a fake binary; a session start does not await a check in flight; a check runs after an `authentication_failed` start; the check gets the provider launch env; the `provider route not verifiable` fallback (method from config, state unknown, never signed in); in `crates/micold-daemon/src/claude_state.rs`.
- [x] T012 [US2] Implement `crates/micold-daemon/src/claude_state.rs`: single-flight, 10 s timeout, parse of state and method only, cache with `checked_at`; run at daemon start and after an `authentication_failed` session start (never awaited by a session start). The daemon currently detects `authentication_failed` only in core `crates/micold-core/src/client_api/content.rs`: add the trigger at the daemon's session-start failure path in `crates/micold-daemon/src/state.rs` (find the spot with LSP on the session-start error handling) and call the check from there.
- [x] T013 [P] [US2] Write failing protocol roundtrip tests (names prefixed `claude_state`) for `ClaudeStateReport` (no account fields), `DaemonMsg::ClaudeState`, `ClientMsg::ClaudeStateRefresh` and `DaemonDetail.claude_state` in `crates/micold-core/src/protocol/messages.rs` and `crates/micold-core/src/client_api/messages.rs`.
- [x] T014a [US2] Write a failing test (name prefixed `claude_state`) in `crates/micold-core/src/client_api/classify.rs` tests that no operation carries credential content (FR-010) and `refresh_claude_state` is operator/owner only.
- [x] T014 [US2] Add the types, the `refresh_claude_state` operation (operator, owner) in `crates/micold-core/src/client_api/classify.rs`, regenerate `packages/protocol/src/generated/client-api.ts` (T013, T014a pass).
- [x] T015a [US2] Write a failing test `crates/micold-daemon/tests/orchestrator/claude_state_relay.rs` (wired into `tests/orchestrator/main.rs`, where the harness lives): direct and orchestrated reports are equal; an older daemon yields absent, not signed in.
- [x] T015 [US2] Daemon `crates/micold-daemon/src/server.rs`: send `ClaudeState` on connect (once a check has ended; "not checked" is the orchestrator and client default for a daemon with no report) and after each check, answer `ClaudeStateRefresh`; orchestrator `crates/micold-daemon/src/orchestrator/list.rs` stores the report per daemon for `detail_of` (`directory.rs`) and forwards the refresh (T015a passes).

## Phase 4: US2b — Show it in the web client (P1)

- [ ] T016 [US2] Write failing vitest tests in `apps/client/src/features/settings/`: signed in with method, signed out with docs link, unknown with reason, stale (over 5 min) shows check time and refresh, refresh calls the operation, absent field renders unknown.
- [ ] T017 [US2] State row and refresh in `apps/client/src/features/settings/DaemonSettingsSection.tsx` using `StateIndicator` and `RelativeTime`; docs URL constant shared; strings in `apps/client/src/i18n/{en,pl}.json`.
- [ ] T018a [US2] Write a failing vitest `apps/client/src/features/transcript/signInNeeded.test.tsx`: the `transcript.signInNeeded` notice carries the docs link (FR-008).
- [ ] T018 [US2] Add the docs link to the notice in `apps/client/src/features/transcript/TranscriptView.tsx` (T018a passes).
- [ ] T019 [US2] User guide: add the state row, refresh and the docs link to `docs/user-guide/daemon-configuration.md` (and the settings page of the guide if it lists daemon rows).

## Dependencies

T001 → T011. T002 → T003 → T004 → T005 → T006 → T007; T008a → T008; T010 → T009. T011 → T012 → T015. T013 → T014a → T014 → T015a → T015 → T016 → T017 → T018a → T018 → T019.

## Implementation Strategy

M1 ships the provider route and its docs. M2 ships the daemon check and wire. M3 ships the client.
T001 (probe) runs first within M1 so M2 starts from a recorded output shape; if the output does not
reflect provider routes, `provider route not verifiable` applies (research D4).

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Provider routes and docs 🎯 MVP

- **Tasks**: T001–T010, T008a
- **Deliverable**: A daemon owner sets `provider` and `provider_file` for Bedrock, Vertex or Foundry; Claude Code starts with that provider, the credential never appears in logs or errors, and the guide documents the keys and quotes Anthropic's terms.
- **Satisfies**: US1 acceptance scenarios 1–5; US3 scenarios 1–2; FR-001–FR-004, FR-009; SC-001, SC-002
- **Verify**: `scripts/build-lock.sh cargo test -p micold-core daemon_config` `cargo test -p micold-core claude_provider_docs`, `cargo test -p micold-daemon config_check`, and the daemon env test (T006); quickstart §A.
- **Depends on**: —
- **Tier**: full

### M2 — Claude state report on the daemon and the wire

- **Tasks**: T011–T015, T014a, T015a
- **Deliverable**: Each daemon reports its Claude state (signed in, not signed in, unknown, method, reason, check time) in `DaemonDetail.claude_state`, directly and through the orchestrator, and a `refresh_claude_state` operation reruns the check; the client does not show it yet.
- **Satisfies**: US2 scenarios 1–4 on the wire; FR-005, FR-006, FR-010, FR-011 (operation); SC-003 (data)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon claude_state` (T011, T015a) and `scripts/build-lock.sh cargo test -p micold-core claude_state` (T013, T014a).
- **Depends on**: M1
- **Tier**: full

### M3 — Claude state in the web client

- **Tasks**: T016–T019, T018a
- **Deliverable**: The settings daemon row shows the Claude state, method, stale check time and a refresh button, with a docs link; the sign-in notice carries the docs link.
- **Satisfies**: US2 acceptance scenarios 1–5; FR-007, FR-008, FR-011; SC-003, SC-004
- **Verify**: client vitest for the settings row and the notice; quickstart §B and §C.
- **Depends on**: M2
- **Tier**: full
