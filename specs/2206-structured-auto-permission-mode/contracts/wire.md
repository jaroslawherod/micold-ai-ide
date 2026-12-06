# Contract: daemon wire (#2206)

- `PermissionMode` gains `Auto` as the **fifth** variant (index 4); indices 0..=3 unchanged.
- `ClientMsg::SessionCreate.permission_mode`: absent stays `Default` (`#[serde(default)]`).
- `ClientMsg::SetPermissionMode.mode`: may be `Auto`.
- `SessionSummary.auto_unavailable: bool` (`#[serde(default)]`; no `skip_serializing_if`, postcard is not self-describing).
- `PROTOCOL_VERSION` 107 → 108; `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97; `SCHEMA_HASH` moves with
  `messages.rs`.
- Capability `permission-auto/1`, announced in the daemon's link capabilities; the orchestrator never
  sends `Auto` without it.
- Launch: `--allow-dangerously-skip-permissions`, then `--permission-mode <cli_name>` for every mode
  but Default (so `auto` is `--permission-mode auto`), then `--permission-prompt-tool
  mcp__micold__permission_prompt` when bound.
- Control: `{"type":"control_request","request":{"subtype":"set_permission_mode","mode":"auto"}}`.
- Report: `permissionMode: "auto"` in `system/init` and `status` maps to `Auto`.
