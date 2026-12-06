# Data model: #2226

No stored field is added. New in-memory type (micold-core, `mcp::tools`):

| Name | Fields | Rules |
|---|---|---|
| `SessionParameters` | `model: Option<ModelChoice>`, `effort: Option<EffortChoice>`, `permission_mode: Option<PermissionMode>`, `confirm_bypass: bool` | `forces_structured()` = any of model/effort/permission_mode is `Some`. Bypass requires `confirm_bypass`. `default` -> `Default` choice. Built only by the parser. |

Carried by `Operation::CreateSession`, `StartSession` (create_worktree's `start`) and
`ops::NewSession` / `StartDefinition`. Result lives in the session's existing `kind`,
`permission_mode`, `model`, `effort`.
