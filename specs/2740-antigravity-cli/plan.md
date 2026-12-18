# Implementation Plan: Antigravity CLI sessions

**Spec**: [spec.md](spec.md) · **Research**: [research.md](research.md) · **Model**: [data-model.md](data-model.md) · **Contract**: [contracts/agy-acp.md](contracts/agy-acp.md)

## Summary

Add `AiCli::Antigravity` with a provisioning row, put the structured session behind a neutral backend seam (Claude unchanged), add an ACP client backend that drives `agy acp` (reference: Orca), map ACP permission requests onto the existing prompt path, ship capability flags to the web client, then the `agy login --no-browser` sign-in with the login file persisted in the sign-in Secret, MCP via `mcpServers`, and pod e2e. Rust workspace (micold-core, micold-daemon, micold-e2e), web client with i18n; no new crates expected. No code in this PR.

## Reuse check

`grep -rn -i "acp\|agent client protocol" crates apps`: no ACP client exists, so the JSON-RPC framing, id correlation and session methods are new. Reused: `StructuredEvent`, the event stream and history (`structured.rs`), `PromptRegistry`/`Endings` (`permission.rs`) and core's `PromptCall`/`RequestKind`/answer types, the web permission prompt, the `allowedSecrets`/`AllowedSecret::SignIn` mount (`provisioning/pod.rs`, read-only 0o400 at `/etc/micold/signin`) and the relink pattern of `ai_cli_sign_in.rs`. NEW, not existing: a sign-in link and code UI component (web shows only status and `kubectl exec … claude auth login`, `en.json` ~797), a daemon sign-in endpoint, the orchestrator Secret-write path with RBAC (nothing writes Secrets today; Claude's Secret is pre-created by `claude setup-token`), and the copy of the read-only login file into the writable `GEMINI_HOME`. `mcp/server.rs` is a JSON-RPC server for MCP tool calls, not an ACP client; only its line framing helpers are candidates for sharing.

## Constitution check

| Principle | Result |
|---|---|
| I Test-first | Every task pair is test then code; ACP goldens in core |
| II Multi-session | One process and ACP session id per session, shared home (spec edge cases) |
| III Worktree | `session/new` cwd is the worktree; no config file written |
| IV K8s runtime, user-owned data | Google subscription sign-in through agy's own flow; login file persisted only in the orchestrator-owned sign-in Secret, never read by Micold; pinned install; no token extraction |
| V TS+React client, Rust core | ACP types and decode in core; client reads capability flags |
| VI Linux daemons, web reach | agy on provisioned Linux targets |
| VII Docs | User guide in M2, sign-in docs in M3 |
| VIII Reusable UI | Existing picker, permission prompt and notice components; the sign-in link/code component is new |

No violations.

## Structure

- `crates/micold-core/src/session.rs`: `AiCli::Antigravity`, `ALL`, `KindRefusal::TerminalNotSupported` (`SessionKind::check` accepts Terminal today). `resolve_new_kind` routes `(Some(cli), Some(false))` through `SessionKind::check`, so explicit `structured: false` is `Err(TerminalNotSupported)`; `KindRefusal::NotSupported`'s Display is updated. An omitted flag already resolves to Structured: no default change. Antigravity is filtered out of the picker's provider listing until M3.
- `crates/micold-core/src/provision/ai_cli.rs`: Antigravity row in `AiCliTable::pinned()`; new `Source` variant if agy is not on npm (T001 decides); `packaging/sandbox/Containerfile` bakes it. CLIs install at provision time from this table.
- `crates/micold-core/src/provider.rs`: `AntigravityProvider`; `AiCliProvider` has no default methods (table below).
- `crates/micold-core/src/structured/`: existing `StructuredEvent`, `parse_line`, `encode_user_message` stay for Claude. New `acp/` module: JSON-RPC types, `SessionUpdate` decode, permission/stop-reason mapping, `AgyLoginLink` parser. Pure, golden-tested.
- `crates/micold-daemon/src/structured.rs` (spawn ~576, `write_user_message` ~843, `write_interrupt` ~887, `send_control` ~1173): backend seam extracted here; ACP backend in `structured/acp.rs` (process, request ids, pending map, steer, cancel, `session/load`).
- `crates/micold-daemon/src/permission.rs`: a sibling of `serve_prompt` for ACP requests sharing `PromptRegistry::open`/`decide` and `Endings`; reply maps decisions to option ids.
- `crates/micold-daemon/src/` sign-in (NEW endpoint): runs `agy login --no-browser`, parses the link, forwards the pasted code to stdin, 300 s deadline; on exit 0 asks the orchestrator to write the login file to the Secret (NEW Secret-write path + RBAC in `crates/micold-core/src/orchestrator/provisioning/`). At daemon start the read-only mounted login file is copied into the writable `GEMINI_HOME`.
- `crates/micold-core/src/daemon_instance/spec.rs`: `allowedSecrets` entry `signIn: "agy"` mounted read-only by the existing pod code; `TemplateEnv` holds `GEMINI_HOME` (a fixed path, literal) only. `AllowedSecret` is in `provisioning/settings.rs`.
- `crates/micold-core/src/provider.rs:174` (`ToolServerSupport`): new `AcpMcpServers` variant, value passed in `session/new` (stdio always, http/sse only per `mcpCapabilities`; T001 records it and picks the fallback); `mcp_relay.rs` untouched.
- Web client: provider picker entry (visible from M3), capability flags, steer label, i18n keys, sign-in link and code field for agy. Tests: `crates/micold-daemon/tests/agy_structured.rs`, `agy_controls.rs` (modules of `tests/main.rs`, `autotests = false`: run `--test main agy_structured`; each wired in `main.rs`), fixtures, fake-agy; `crates/micold-e2e` `agy_pod`.

### `AiCliProvider` for Antigravity

| Method group | Implementation |
|---|---|
| `structured_args` (`acp`), `structured_env` (`GEMINI_HOME` at a fixed in-pod path; the signature is `&'static [(&'static str, &'static str)]`), `model_args`/`effort_args` (stubs or setters, per T001), `tool_server_support` | real |
| identity/availability (command `agy`, reason) | real |
| `launch_args`, `config_dir`, `bind`, `new_conversations`, `read_title`, `mark_archived`, `activity_source`, `input_readiness`, `folder_trust`, `store_dirs` and the other terminal methods | stub: unreachable because `SessionKind::check` refuses Terminal; covered by T005 (core refusal) and T011 (daemon create path) |

## Milestones and e2e coverage

| M | Content | e2e (stated directly) |
|---|---|---|
| M1 | Spike with real agy (ACP recording, login flow), provisioning row, sandbox bake, provider variant, Terminal refusal, backend seam (Claude unchanged), ACP client and decode, fake agy | In-process `agy_structured` against a fake agy that speaks ACP, plus the Claude suite; sandbox suite checks `agy --version` on a provisioned target; no kind; not in the picker yet |
| M2 | Cancel, steer, model/mode setters, permission mapping (Default prompts, Bypass), capability flags, web, i18n, guide | In-process `agy_controls` against the ACP fake (cancel, permission each way, withdrawal, steer); web component tests; no kind, no real agy |
| M3 | NEW sign-in component and daemon endpoint, `agy login --no-browser`, NEW orchestrator Secret-write path with RBAC, login copy into `GEMINI_HOME`, picker enabled, `-32000` notice, MCP `mcpServers`, docs | Kind `agy_pod` with the ACP-speaking fake image variant: sign-in, delete the pod, recreated pod starts with no prompt; gated real-agy smoke on a provisioned target (visible skip without the secret) |

M2 and M3 depend on M1; order M1, M2, M3. The spike is first in M1 because everything depends on its unknowns; no milestone is a layer alone.

## Risks

T001 also records `agentCapabilities.loadSession`, whether history replays on load, and `mcpCapabilities`. agy's ACP surface is known only through Orca until T001 (needs jaro to sign in once on a test target). The login file may not be portable between pods (T001 checks; keyring shim is the fallback). Install artifact may not be on npm (new `Source` variant). ACP is young: unknown variants are tolerated, not fatal.
