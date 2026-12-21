# Implementation Plan: Claude credentials per daemon

**Branch**: `feat/1952_triage-claude-credentials` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md)

## Summary

Two additions to the built Claude routes (#1532). (1) Three provider routes on the `claude_code`
`[[ai.cli]]` entry: new keys `provider` and `provider_file`; the daemon turns them into the
provider's own environment variables for the Claude Code process only (research D1, D2).
Non-secret settings (region, project, resource) reuse the existing `env` map. (2) A per-daemon
Claude state report from `claude auth status`, single-flight and cached, relayed to the
orchestrator and shown in the web client with a refresh action and a docs link (D4, D5). Docs and
the quoted Anthropic terms ship with it (D7).

## Technical Context

**Language/Version**: Rust (workspace toolchain), TypeScript + React Native web client.
**Primary Dependencies**: existing only: serde, schemars codegen to `packages/protocol/src/generated/client-api.ts`, tokio process.
**Storage**: none new. The state report is in memory on the daemon and the orchestrator.
**Testing**: `mise run test-core` for config and report logic; daemon tests for launch env and the check; client tests (vitest) for the display; docs checks in CI.
**Target Platform**: Linux daemons, web client on Chromium, Firefox, Safari.
**Project Type**: Rust core + daemon + web client.
**Performance Goals**: no session start waits on the check (FR-005); check timeout 10 s.
**Constraints**: credential content never in logs, errors, API (FR-003); local mode needs no remote service.
**Scale/Scope**: 3 providers, 1 new wire field, 1 new client operation, 1 docs section.

## Constitution Check

- [x] **I. Test-First**: each task writes the failing test first (tdd/test-list in the tasks unit). Secret-leak search test (SC-002) is written before the launch code.
- [x] **II. Multi-Session**: provider env is built per launch in `with_configured_env`; no state shared between sessions. The state report is per daemon, not per session.
- [x] **III. Worktree**: no file or VCS operation added.
- [x] **IV. Local-First**: all of it works on one machine with no service; the check runs the local `claude` binary; nothing leaves the device beyond what Claude Code itself sends to its provider.
- [x] **V. TS/RN client, Rust core**: client reads generated types only; provider enum is a Rust enum, so an unknown provider is unrepresentable after parsing.
- [x] **VI. Linux daemons, web reach**: the client change is plain text and a button, no browser-specific code.
- [x] **VII. Documentation**: `docs/user-guide/daemon-configuration.md` section in the same change (FR-009).
- [x] **VIII. Reusable UI**: reuses the settings daemon-list row and shared `Text`/button primitives; the row uses the shared `StateIndicator` and `RelativeTime` (`apps/client/src/components/`); any new piece goes there with typed props.

No violations; Complexity Tracking is empty.

## Project Structure

```text
specs/1952-claude-credentials-per-daemon/
├── plan.md  research.md  data-model.md  quickstart.md
└── contracts/{claude-provider.md, claude-state.md}

crates/micold-core/src/daemon_config/mod.rs      # AiCli: provider, provider_file; ClaudeProvider enum (new)
crates/micold-core/src/daemon_config/validate.rs # V7/V9 style refusals; reserve provider variables (V16)
crates/micold-core/src/daemon_config/ai_cli.rs   # provider_env(): pure mapping provider -> variables
crates/micold-core/src/daemon_config/resolved.rs # CliCredential::Provider(..) view (path only)
crates/micold-core/src/client_api/messages.rs    # ClaudeStateReport; DaemonDetail.claude_state; refresh op
crates/micold-core/src/client_api/classify.rs    # refresh_claude_state classification
crates/micold-daemon/src/state.rs                # with_configured_env: add provider env; foundry read
crates/micold-daemon/src/claude_state.rs         # NEW: single-flight, timeout, parse, cache
crates/micold-core/src/protocol/messages.rs      # DaemonMsg::ClaudeState { report }; ClientMsg::ClaudeStateRefresh (new, beside EnvNotice / EnvNoticeAck)
crates/micold-daemon/src/orchestrator/list.rs    # handle DaemonMsg::ClaudeState next to EnvNotice; keep per daemon for detail_of (directory.rs)
crates/micold-daemon/src/server.rs               # answer ClaudeStateRefresh, send ClaudeState on connect (once a check has ended) and after a check
apps/client/src/features/settings/DaemonSettingsSection.tsx  # state row + refresh
apps/client/src/features/transcript/TranscriptView.tsx       # docs link on sign-in notice
apps/client/src/i18n/{en,pl}.json                # strings
docs/user-guide/daemon-configuration.md          # provider keys, terms quote, pointer
```

**Structure Decision**: extend the existing `[[ai.cli]]` entry and `DaemonDetail`; one new daemon module.

## Requirement map

| FR | Where |
|---|---|
| FR-001 | `provider`, `provider_file` keys; data-model; contracts/claude-provider.md |
| FR-002 | `with_configured_env` adds provider env to the Claude launch only (D2) |
| FR-003 | path-only everywhere; `SecretPath` Debug/Display redaction; foundry content read at launch, never stored (D2); SC-002 test |
| FR-004 | `validate.rs` refusals, messages name key and path/allowed values |
| FR-005, FR-006 | `claude_state.rs`; ClaudeStateReport has no account fields (D4) |
| FR-007, FR-011 | `DaemonMsg::ClaudeState`, `DaemonDetail.claude_state`, settings daemon row, refresh op, 5 min staleness rule (D5) |
| FR-008 | `transcript.signInNeeded` string and link (D6) |
| FR-009, FR-010 | docs section (D7); no login flow added, nothing collected |

## Test strategy

| Requirement | Layer |
|---|---|
| Provider parse, exclusivity, empty/missing file, unknown provider (FR-001, FR-004) | core unit, `daemon_config/tests.rs` |
| `env` setting a reserved provider or overriding variable is refused (FR-004) | core unit, `validate.rs` |
| Env mapping per provider, no secret in `Debug`/`Display` of resolved view (FR-002, FR-003) | core unit (`ai_cli.rs`) |
| Launch env reaches only the Claude process; credential absent from logs and errors (SC-002) | daemon test with a fake `claude` that dumps env, then search of log output |
| `claude auth status` parse: signed in, out, garbage, timeout, missing binary; single-flight (FR-005, FR-006) | daemon unit with a fake binary |
| Report relay and direct equality, no account fields on the wire (FR-006) | core protocol roundtrip + daemon/orchestrator test |
| Client shows state, method, unknown reason, stale check time, refresh, docs link (FR-007, FR-008, FR-011) | client vitest |
| Docs keys match the code (FR-009) | existing docs-vs-config check if present, else a doc test listing keys |
| No login flow, no operation accepting credential content (FR-010) | protocol check: the operation list in `classify.rs` has no credential-bearing message; client test |
| Configure each provider from the docs alone (SC-001) | quickstart §A, repeated per provider |
| Quickstart §B visual pass of the settings row | quickstart.md |
