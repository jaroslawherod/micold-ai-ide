# Data Model

- `AiCli::Antigravity` (serde name `antigravity`): appended to `AiCli::ALL`; default stays `ClaudeCode`; absent field still means Claude.
- `StructuredCapabilities` (new, per provider, sent in the session/provider listing): `live_interrupt: bool`, `live_model_change: bool`, `live_effort_change: bool`, `permission_prompts: bool`, `slash_commands: bool`, `permission_modes: Vec<PermissionMode>`. Claude: all true, full modes. Antigravity: `live_interrupt` = true (signal), the live-change flags = false (restart applies at boundary), `permission_prompts` = false, `slash_commands` = false, modes Auto/AcceptEdits/Plan/Bypass.
- `StructuredSessionState` gains `provider_conversation_id: Option<String>` (agy `conversation_id`), persisted with the daemon's session record (daemon state may be lost; on loss a new conversation starts).
- `StreamAdapter` (trait, daemon): `spawn_args(&SessionConfig, resume: Option<&str>) -> Vec<String>`, `encode_user(&UserInput) -> Vec<u8>`, `decode_line(&str) -> Vec<StructuredEvent>`, `decode_stderr(&str) -> Option<StructuredEvent>`, `interrupt(&mut Child)`, `capabilities()`.
- New `StructuredEvent` variant only if needed: `Notice { kind: PermissionDenied | AuthRequired | Info, text }`; otherwise reuse the existing notice event (decide in T004).
- Pod credentials: Secret key `GEMINI_API_KEY` (or ADC JSON) referenced from `DaemonTemplate` env; never logged, redacted in transcripts.
