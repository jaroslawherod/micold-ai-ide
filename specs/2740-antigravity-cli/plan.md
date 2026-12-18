# Implementation Plan: Antigravity CLI sessions

**Spec**: [spec.md](spec.md) · **Research**: [research.md](research.md) · **Model**: [data-model.md](data-model.md) · **Contract**: [contracts/agy-stream-json.md](contracts/agy-stream-json.md)

## Summary

Add `AiCli::Antigravity`, introduce a `StreamAdapter` trait in `crates/micold-daemon/src/structured.rs` (Claude adapter = today's code, moved), add an agy adapter and restart-based controls, ship capability flags to the web client, then the pod image, credentials and MCP wiring. Technical context: Rust workspace (micold-core, micold-daemon, micold-e2e), web client with i18n; no new crates expected. No code in this PR.

## Constitution check

Tests travel with code (each milestone has tests); user guide in the milestone that ships UI (M2) and the pod docs (M3); no new dependency expected (if one is needed, check latest version first). Passes.

## Structure

- `crates/micold-core/src/session.rs`: `AiCli::Antigravity`, `ALL`.
- `crates/micold-core/src/provider.rs`: `AntigravityProvider` (command `agy`, `structured_args`, `structured_env`, `model_args`, `effort_args`, `tool_server_support`, `sandbox_auth_file` = none because auth is env based).
- `crates/micold-daemon/src/structured/` : split `structured.rs` into `mod.rs`, `adapter.rs` (trait), `claude.rs` (moved), `agy.rs`.
- `crates/micold-daemon/src/mcp_relay.rs` and role wiring: write `.agents/mcp_config.json`.
- Web client: provider picker, capability flags, i18n keys.
- `ci/` image build, `DaemonTemplate` env for the Secret, docs.
- Tests: `crates/micold-daemon/tests/agy_structured.rs`, `agy_controls.rs`, fixtures under `tests/fixtures/`; `crates/micold-e2e` kind test `agy_pod`.

## Milestones and e2e coverage

| M | Content | e2e |
|---|---|---|
| M1 | Provider variant, adapter trait refactor (Claude unchanged), agy adapter, fake agy, text/tool/result streaming, availability | in-process e2e `agy_structured` plus the full existing Claude suite as regression |
| M2 | Interrupt, relaunch for model/effort, modes, soft-denied notices, capability flags, web provider picker and control hiding, i18n, user guide | in-process e2e `agy_controls`; web component tests; no kind |
| M3 | Spike for pod auth, image install pin, Secret wiring, `.agents/mcp_config.json`, kind e2e with fake agy, gated real-agy smoke, docs | kind e2e `agy_pod` plus gated smoke |

M2 depends on M1; M3 on M1. Order M1, M2, M3. The adapter refactor is in M1 because the MVP cannot exist without it; no milestone is a layer alone (M1 delivers a working session).

## Risks

Docs-only knowledge of agy: M1 starts with recording real output (T002) to correct the contract before code depends on it. Real-smoke needs a secret that jaro must provide (open question 1). Billing and terms: open questions 1 and 2.

## Complexity tracking

None.
