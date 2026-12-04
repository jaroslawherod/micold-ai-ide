# Contract: client API additions

Added to `RequestBody`/`ServerBody` in `crates/micold-core/src/client_api/messages.rs`; TypeScript is
generated (`scripts/api-types.sh`); `classify.rs` lists each request's access class and the scope key
(`daemon` for per-daemon requests, none for the orchestrator-level ones below).

| Request | Access | Reply | Notes |
|---|---|---|---|
| `list_github_tokens` | read | `github_token_list {tokens: [{id, name, owner?, saved, mapped_projects: [..]}]}` | never a value; `github_tokens` is the per-daemon reply's name |
| `add_github_token {name, value, owner?}` | write | `github_token_list` | duplicate name: `duplicate_name`; blank or whitespace value: `invalid_token`; bad name or owner: `invalid_name`, `invalid_owner` |
| `replace_github_token {token, value, owner?}` | write | `github_token_list` | `token` is the token's id (`id` is the request's); triggers `TokenUpdate` (plan D6, M5b) |
| `remove_github_token {token, confirm: bool}` | write | `github_token_list`, or `confirm_required {projects: [..]}` when mapped and not confirmed | triggers `TokenRevoke` (M5b) |
| `map_project_token {project, token}` | write | `github_token_list` | M1 server side: `project` is a project identity, `token` an id or `null`; superseded in the client by `update_project` (M4) |
| `list_projects` / `get_project {id}` | read | `projects {..}` / `project {..}` (FR-026) | adds `token_choice` (`mapped`, `by_owner`, `ambiguous`, `none`) |
| `update_project {id, patch}` | write | `project` | patch: url, default branch, git identity, `token_id`, placements, Jira, review (M8); `token_id` alone is M1 |
| `get_held_tokens {daemon}` | read | `held_tokens {tokens: [{name, project, task}]}` | `unsupported` for a daemon without `work-order/1` |
| existing `get_github_tokens`, `set_github_tokens`, `set_github_token` | unchanged scope | `unsupported {message_key: "github_tokens.moved"}` for a capable daemon (M6); old behaviour otherwise | FR-013 |

**Error codes** (added to `ErrorCode`): `forbidden` (D11: Owner only for the writes above),
`duplicate_name`, `invalid_token`, `token_in_use_confirm`, `no_token` (private repository, names the
project), `token_rejected {token_name}` (GitHub 401), `no_daemon_online`, `unsupported`.
Every user text has `en` and `pl` keys in the client's catalogs; a test fails on a missing one (SC-006).

**Audit** (FR-016): `token.added`, `token.replaced`, `token.removed`, `token.handed {token, project,
task, daemon}`, `token.revoked`, in `db/audit.rs`; fields are names and ids, never values.
