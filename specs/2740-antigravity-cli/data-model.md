# Data Model

- `AiCli::Antigravity` (serde name `antigravity`): appended to `AiCli::ALL`; default stays `ClaudeCode`; absent field still means Claude.
- `StructuredCapabilities` (new, per provider, in the provider listing): `live_interrupt`, `live_model_change`, `live_effort_change`, `permission_prompts`, `slash_commands`, `steer_mid_turn`, `permission_modes: Vec<PermissionMode>`. Claude: all true except `steer_mid_turn`, full modes. Antigravity: `live_interrupt` true (cancel), `permission_prompts` true, `steer_mid_turn` true, `slash_commands` false, model/effort flags from what `initialize`/`session/new` advertise (T001), modes Auto/Default/Bypass (plus advertised ones).
- `StructuredSessionState` gains `provider_session_id: Option<String>` (ACP `sessionId`), persisted with the daemon's session record (daemon state may be lost: `session/load` fails with -32002, a new session starts).
- `StructuredBackend` (trait): `start`, `send_user(UserInput, steer: bool)`, `interrupt`, `set_model`, `set_mode`, `answer_permission(PromptId, Decision)`, `capabilities`. Claude implementation = today's code moved; ACP implementation in the daemon, using core's pure ACP types.
- ACP types in `micold-core/src/structured/acp/`: JSON-RPC envelope (request/response/notification, id correlation by the daemon), `SessionUpdate` decode to `StructuredEvent`, `PermissionRequest` to `PromptCall`, option-kind mapping, stop-reason mapping, `AgyLoginLink` parser, error codes (-32002, -32000).
- New `StructuredEvent` variant only if needed: `Notice { kind: Info | AuthRequired | Steered, text }`; otherwise reuse the existing notice event (decide in T008).
- Pod credentials: `DaemonTemplate.allowedSecrets` entry `signIn: "agy"` (`AllowedSecret::SignIn`); the Secret holds agy's login file (opaque to Micold), mounted into the daemon's `GEMINI_HOME`, written back after `agy login` exits 0; never in `TemplateEnv` literals; never logged, redacted from transcripts.
- Sign-in flow state: `AgySignIn { link: Url, started: Instant (300 s deadline) }` surfaced through the existing sign-in surface.
- Provisioning row: `AiCliRow { cli: Antigravity, package, source }` in `AiCliTable::pinned()`; new `Source` variant if not on npm.
- `KindRefusal::TerminalNotSupported(AiCli)` (new). `ToolServerSupport::AcpMcpServers` (new, `mcp/binding.rs`).
