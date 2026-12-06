# Contract: MCP tools (#2226)

`create_session` arguments added; the same four are accepted inside `create_worktree`'s start
definition (top-level `ai_cli`/`prompt` fields of that tool, per feature 776).

| Argument | Type | Values |
|---|---|---|
| `model` | string | a model name the CLI accepts (non-blank, `ModelName::parse` rules) or `default` |
| `effort` | string | `low`, `medium`, `high`, `xhigh`, `max`, `default` |
| `permission_mode` | string | `auto`, `default`, `accept_edits`, `plan`, `bypass` |
| `confirm_bypass` | bool | must be `true` with `permission_mode: "bypass"`; otherwise ignored |

Errors (`invalid_input`, nothing created): unknown mode/effort (message lists accepted values);
blank/malformed model; `bypass` without `confirm_bypass` (names the flag); any of model/effort/
permission_mode with a CLI that has no structured mode (structured-mode refusal sentence).

Reply: unchanged fields plus `permission_mode`, `model`, `effort` when any of the three was given.
Launch: `--permission-mode plan|acceptEdits|auto|bypassPermissions` (none for default), `--model X`,
`--effort L` exactly once each when given and not `default`.
