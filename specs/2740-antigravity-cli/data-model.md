# Data Model

- `AiCli::Antigravity` (serde name `antigravity`): appended to `AiCli::ALL`; default stays `ClaudeCode`; absent field still means Claude.
- `StructuredCapabilities` (new, per provider, sent in the session/provider listing): `live_interrupt: bool`, `live_model_change: bool`, `live_effort_change: bool`, `permission_prompts: bool`, `slash_commands: bool`, `permission_modes: Vec<PermissionMode>`. Claude: all true, full modes. Antigravity: `live_interrupt` = true (signal), the live-change flags = false (restart applies at boundary), `permission_prompts` = false, `slash_commands` = false, modes Auto/Default/Bypass (Accept edits/Plan only if the spike proves them; open question 6).
- `StructuredSessionState` gains `provider_conversation_id: Option<String>` (agy `conversation_id`), persisted with the daemon's session record (daemon state may be lost; on loss a new conversation starts).
- `StreamAdapter` (trait; decode/encode methods in `micold-core/src/structured/`, `spawn_args`/`interrupt`/`capabilities` in the daemon): `spawn_args(&SessionConfig, resume: Option<&str>) -> Vec<String>`, `encode_user(&UserInput) -> Vec<u8>`, `decode_line(&str) -> Vec<StructuredEvent>`, `decode_stderr(&str) -> Option<StructuredEvent>`, `interrupt(&mut Child)`, `capabilities()`.
- New `StructuredEvent` variant only if needed: `Notice { kind: PermissionDenied | AuthRequired | Info, text }`; otherwise reuse the existing notice event (decide in T008).
- Pod credentials: `DaemonTemplate.allowedSecrets` entry `signIn: "agy"` (`AllowedSecret::SignIn`); the Secret holds agy's own cached Google subscription sign-in (opaque to Micold) and is mounted back at agy's store path; written back after a sign-in; never into `TemplateEnv` literals; never logged, redacted in transcripts.
- Provisioning row: `AiCliRow { cli: Antigravity, package, source }` in `AiCliTable::pinned()`; new `Source` variant if not on npm.
- `KindRefusal::TerminalNotSupported(AiCli)` (new).
- `ToolServerSupport::WorktreeConfigFile` (new, `mcp/binding.rs`).
