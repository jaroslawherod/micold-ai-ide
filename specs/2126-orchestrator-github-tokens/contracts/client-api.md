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
| `list_project_registry` | read | `project_registry {projects: [{identity, name, repository_url?, default_branch?, git_identity?, token?, token_choice, jira?, placements: [{daemon, path}]}]}` | M4; `token_choice` is `mapped`, `by_owner`, `ambiguous` or `none` (FR-006); M8 adds `jira` (`{connection?: {site, project_key, email}, base_url?}`, absent until migration step 2 or an edit stored it); no separate `get_project`: the list carries every field FR-026 shows (drift-M8.md) |
| `update_project {project, patch}` | write | `project_registry` | M4: `project` is the identity (`id` is the request's); adds the project when new; patch: `token` (id or `null`), `repository_url`, `default_branch`, `git_identity` (`{name, email}` or `null`), `placements` (replaces all); absent fields kept; unknown token (checked inside the write transaction) or identity `not_found`; `refused` for a bad git identity, a `repository_url` that is not `https://`, `ssh://`, `git://` or `git@host:path` or holds credentials, control characters, whitespace or a leading `-`, a `default_branch` with a leading `-`, whitespace or control characters, more than 64 placements, a daemon id over 128 or a path over 1024 characters; an empty `path` means the daemon's own checkout location; M8: `jira` (`{connection?, base_url?}`, replaces both parts, `{}` unsets them, and every placement daemon then removes its own on its next order; the client sends `jira` only when the user changed a Jira field, review A F1), stored as the daemon stores it (the site's origin, trimmed) and `refused` when the daemon's own rules refuse a part (`JiraConnection::parse`, `JiraBaseUrl::parse`) |
| `get_held_tokens {daemon}` | read | `held_tokens {tokens: [{name, project, task}]}` | `unsupported` for a daemon without `held-tokens/1` (M6: `ClientMsg::HeldTokensList`, `OperationResult::HeldTokens`, protocol 106) |
| `list_interrupted_tasks` | read | `interrupted_tasks {tasks: [{daemon, task, project, dir}]}` | tasks a restart of their daemon interrupted (M9, FR-023); in memory in the orchestrator, never a token |
| `restart_task {daemon, task}` | write (`may_drive`) | `ok` | sends the location order again with a fresh token; `not_found` for a task that is not interrupted (a second click) |
| existing `get_github_tokens`, `set_github_tokens`, `set_github_token` | unchanged scope | refused `github_tokens_moved` for a daemon with `work-order/1` (M6, see drift-M6.md); old behaviour otherwise | FR-013 |

**Error codes** (added to `ErrorCode`): `forbidden` (D11: Owner only for the writes above),
`duplicate_name`, `invalid_token`, `token_in_use_confirm`, `no_token` (private repository, names the
project), `token_rejected {token_name}` (GitHub 401), `no_daemon_online`, `unsupported`.
Every user text has `en` and `pl` keys in the client's catalogs; a test fails on a missing one (SC-006).

**Audit** (FR-016): `token.added`, `token.replaced`, `token.removed`, `token.handed {token, project,
task, daemon}`, `token.revoked`, `token.mapped` (only when the mapping changes), `project.updated {project, fields}` (field names, never values; M4), in `db/audit.rs`; fields are names and ids, never values.

## Sub-epic D additions

| Request | Access | Reply | Notes |
|---|---|---|---|
| #1729's create enrollment token | write (Owner) | its reply adds `link`, `command`, `ca_sha256` | the only reply carrying them; expiry default 30 min, max 24 h |
| #1729's list enrollment tokens | read | rows add `used_by_daemon?` | never the token; revoke is #1729's |
| `create_session {.., daemon?, limits?}` / `create_worktree {.., daemon?}` | write | unchanged | `daemon` explicit choice (FR-031); `limits` a `SessionLimits` |
| `update_project {id, patch}` | write | `project` | patch adds `default_limits` |
| `update_daemon_defaults {daemon, default_limits}` | write (Owner) | `daemon` | |
| `get_session_usage {session}` | read | `session_usage {usage, limits, hits: [..]}` | also pushed as an event |
| `resume_session {session}` | write | `session` | unfreezes a `paused_storage` session after a re-check |

**Error codes** (pairing reuses #1729's used, expired and revoked refusals): `daemon_offline {daemon}`,
`not_a_placement {daemon}`, `limit_unsupported {limit, daemon}`, `limit_exceeds_daemon {limit,
value, daemon_value}`, `storage_still_over`. Each has `en` and `pl` texts (FR-036).
Audit: #1729's enrollment events, plus `session.limit_hit`.


## Sub-epic E additions

| Request | Access | Reply | Notes |
|---|---|---|---|
| `list_upstream_credentials` | read | rows `{name, url, auth, mapped_projects}` | never the value |
| `add_upstream_credential {name, url, auth, value}` / `replace_upstream_credential {name, value?, url?, auth?}` | write | the row | value write-only; client clears the field after saving |
| `remove_upstream_credential {name}` | write | ok | clears mappings; revoke to running work |
| `map_project_upstreams {project, names}` | write | `project` | explicit; zero or more |
| `update_project {id, patch}` | write | `project` | patch adds `env_allowlist` |
| `get_daemon_env_allowlist {daemon}` | read | `daemon_env_allowlist {editable, names}` | the daemon's `session.env_allowlist`; `editable` false without a configuration file and for a container or pod daemon |
| `set_daemon_env_allowlist {daemon, names}` | write (Owner) | `daemon_env_allowlist {editable, names}` | daemon-wide default, written by the daemon into its own configuration file; refusals `env_reserved`, `env_name_invalid`, `not_editable`, `unsupported` (a daemon without `session-env/1`) |
| `dismiss_env_notice {daemon}` | write | ok | the owner has seen the daemon's one-time upgrade notice (`DaemonDetail.env_notice`); the orchestrator forgets it |

`list_session_env` is not a request: the names a session received are `SessionSummary.env_received`
(`serde(default)`, names only, FR-047), read with the session.

**Error codes**: `env_reserved {name}` (message "This variable is set by the daemon or carries a
credential; use the token store or an upstream credential instead"), `env_name_invalid {name}`,
`upstream_unsupported {daemon}` (the capability gap only, an older daemon without `mcp-relay/1`:
"per-project upstream credentials need a newer daemon"; a relay that cannot bind is not this code, it is a
skipped entry with a visible `SkipReason::RelayUnavailable` notice on the session),
`upstream_name_taken`. Each has `en` and `pl` texts (FR-048). Audit: `upstream.handed`, `upstream.used`,
`upstream.revoked`, `upstream.added`, `upstream.removed`, none with a value (FR-016). Writes use
`may_write_settings` (D11).
