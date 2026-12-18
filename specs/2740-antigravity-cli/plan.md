# Implementation Plan: Antigravity CLI sessions

**Spec**: [spec.md](spec.md) · **Research**: [research.md](research.md) · **Model**: [data-model.md](data-model.md) · **Contract**: [contracts/agy-stream-json.md](contracts/agy-stream-json.md)

## Summary

Add `AiCli::Antigravity` with a provisioning row, split the structured stream layer into a decode/encode half in `micold-core` and a process/control half in the daemon, add an agy adapter and restart-based controls, ship capability flags to the web client, then credentials, MCP binding and pod e2e. Rust workspace (micold-core, micold-daemon, micold-e2e), web client with i18n; no new crates expected. No code in this PR.

## Constitution check

| Principle | Result |
|---|---|
| I Test-first | Every task pair is test then code; goldens in core |
| II Multi-session | Concurrency edge cases in spec (shared `~/.gemini`) |
| III Worktree | MCP config written in the worktree, excluded from git |
| IV K8s runtime, user-owned data | Google subscription sign-in via agy's own flow; agy's credential cache persisted only in the orchestrator-owned `allowedSecrets` sign-in Secret, never read by Micold; install through the pinned provisioning table, no image-baked secret; no OAuth token extraction |
| V TS+React client, Rust core | Adapter halves in core; client reads capability flags |
| VI Linux daemons, web reach | agy on provisioned Linux targets; browser differences noted in spec |
| VII Docs | User guide in M2, credentials docs in M3 |
| VIII Reusable UI | Reuse existing picker/notice components |

No violations.

## Structure

- `crates/micold-core/src/session.rs`: `AiCli::Antigravity`, `KindRefusal::TerminalNotSupported`, and `resolve_new_kind` defaulting an omitted `structured` flag to Structured for Antigravity (T005/T006).

- `crates/micold-core/src/provision/ai_cli.rs`: Antigravity row in `AiCliTable::pinned()`; new `Source` variant if agy is not on npm (T001 decides); `packaging/sandbox/Containerfile` bakes it next to the others. There is no separate image-build step (the basic Containerfile ships no AI CLI; CLIs install at provision time from this table).
- `crates/micold-core/src/session.rs`: `AiCli::Antigravity`, `ALL`, `KindRefusal::TerminalNotSupported` (`SessionKind::check` today accepts Terminal for every CLI).
- `crates/micold-core/src/provider.rs`: `AntigravityProvider`. `AiCliProvider` has no default methods, so each is implemented or stubbed (table below).
- `crates/micold-core/src/structured/`: `StructuredEvent` (event.rs), `parse_line` (parse.rs), `encode_user_message` (user_message.rs), `InterruptAsk`, control types live here. Add the adapter decode/encode half and `agy.rs` here; goldens in core.
- `crates/micold-daemon/src/structured.rs` (calls those at ~29, 852; controls via `send_control` ~1173 and `ControlWaiters` ~263): process spawn, interrupt, relaunch, conversation id; agy half in a `structured/agy.rs` module.
- `crates/micold-core/src/mcp/binding.rs` (`ToolServerSupport`, provider.rs:174; binding.rs:147-155, 284): new `WorktreeConfigFile` variant. `mcp_relay.rs` is the upstream credential relay (#2175) and is untouched.
- `crates/micold-core/src/daemon_instance/spec.rs`: `allowedSecrets` entry `signIn: "agy"` (`AllowedSecret::SignIn`, line ~189); holds agy's credential cache, mounted back at agy's store path; `TemplateEnv` holds literals only, so nothing secret goes there. The sign-in flow reuses the daemon's existing sign-in surface (Claude's `sign_in_needed` path) with agy's URL + code.
- Web client: provider picker, capability flags, i18n keys. Tests: `crates/micold-daemon/tests/agy_structured.rs`, `agy_controls.rs`, fixtures; `crates/micold-e2e` `agy_pod`.

### `AiCliProvider` for Antigravity

| Method group | Implementation |
|---|---|
| `structured_args`, `structured_env`, `model_args`, `effort_args` | real (agy flags, contract) |
| `tool_server_support` | `Unsupported` in M1, `WorktreeConfigFile` in M3 |
| identity/availability (command `agy`, reason) | real |
| `launch_args`, `config_dir`, `bind`, `new_conversations`, `read_title`, `mark_archived`, `activity_source`, `input_readiness`, `folder_trust`, `store_dirs` and the other terminal methods | stub: unreachable because `SessionKind::check` refuses Terminal; return neutral values, covered by T005 (core refusal) and T011 (daemon create path refuses Terminal), so the stubs are never reached |

## Milestones and e2e coverage

| M | Content | e2e |
|---|---|---|
| M1 | Spike with real agy, provisioning row and sandbox bake, provider variant, Terminal refusal, adapter split (Claude unchanged), agy decode/spawn, fake agy | in-process `agy_structured` + Claude suite; real agy on a provisioned target checked by the sandbox suite (`agy --version`); no kind |
| M2 | Interrupt, relaunch for model/effort, modes, notices, capability flags, web, i18n, guide | in-process `agy_controls`; web component tests; no kind, no real agy |
| M3 | Secret wiring, MCP binding, kind e2e, gated real smoke, docs | kind `agy_pod` (fake) + gated real smoke on a provisioned target |

M2 and M3 depend on M1; order M1, M2, M3. The spike is first in M1 because M2 depends on its unknowns (SIGINT, auto semantics, modes); no milestone is a layer alone.

## Risks

Docs-only knowledge of agy until T001 (needs jaro to sign in once with the Google subscription on a test target). Sign-in uses the subscription (decided). Install artifact may not be on npm (new `Source` variant).
