# Data model

Rust types live in `micold-core` (new modules named in plan.md); tables in
`crates/micold-daemon/migrations/{sqlite,postgres}/0002_github_tokens.sql` and `0003_project_registry.sql`
(both dialects, `owner_user_id` and `tenant_id` on every row like the existing tables).

## GithubToken (FR-001, FR-003)

| Field | Type | Notes |
|---|---|---|
| `id` | `TokenId` (UUID) | stable; mappings refer to it |
| `name` | `TokenName` | unique per tenant, 1 to 64 chars, trimmed, no control chars |
| `owner` | `Option<RepoOwner>` | matched case-insensitively with the repository owner (FR-006) |
| `created_at` | unix seconds | |
| value | `SecretToken` | **not in the table**: file `<data_dir>/github-tokens/<id>`, 0600; validated by `github_tokens::parse_token` rules (blank or whitespace: `invalid_token`) |

Table `github_tokens(tenant_id, id, name, owner, created_at, owner_user_id)`, unique `(tenant_id, name)`.
A row without its file, or a file without its row, is repaired at start: row without file is listed
`missing` (not saved) and never handed over; a file without row is deleted.

## ProjectEntry (FR-005, FR-023)

`projects` (existing table, extended; the daemon column moves to `placements`):

| Field | Type |
|---|---|
| `id` | existing project id |
| `identity` | `ProjectIdentity` (unique per tenant; `override:`, `remote:` or `local:`) |
| `name`, `repository_url`, `default_branch` | text |
| `forge`, `repo_owner`, `repo_name` | derived from the identity |
| `git_author_name`, `git_author_email` | `Option<text>` (git identity) |
| `token_id` | `Option<TokenId>`; `ON DELETE SET NULL` is **not** used: removal of a token clears the mapping in the same transaction and returns the affected project names for the confirm text (US1-3) |
| `jira_settings`, `review_settings` | JSON text, schema = the daemon's per-project settings (M8) |

`project_placements(tenant_id, project_id, daemon_id, path)`: which daemons may run it, and the
daemon-side path for a local-mode-origin project (one daemon, two paths: two rows).

## ProjectTokenChoice (FR-006), pure, not stored

`Mapped(TokenId) | ByOwner(TokenId) | Ambiguous(Vec<TokenId>) | None`. Only the first two produce a
hand-over.

## WorkOrder and TaskId (FR-007, FR-019, FR-023)

`TaskId` is the session id, or a generated id for a non-session task (clone). `WorkOrder` fields:
`task_id`, `kind` (`session`, `clone`, `worktree`), `project_identity`, `repository_url`,
`base_branch`, `branch`, `issue: Option<IssueDetails>`, `git_identity`, `jira`, `review`,
`token: Option<HandedToken>`, where `HandedToken = { name: TokenName, value: SecretToken, lease_secs }`.
Not stored by the orchestrator beyond the task row: a re-send rebuilds it from the registry.

## Task state (D10)

`tasks(tenant_id, task_id, project_id, daemon_id, state, token_id)`; `state` in
`pending | running | interrupted | ended`; `token_id` records which token was handed (audit and
`TokenUpdate` targeting), never a value. `ended` rows are pruned with the session.

## Daemon holding (FR-009, FR-017)

In-memory `HashMap<TaskId, Holding { project_identity, token_name, value, lease_until }>`. Report row
`HeldToken { token_name, project_identity, task_id }` (never the value). Empty map: empty list.

## Migration ledger (FR-024)

`migrations(tenant_id, migration_id, daemon_id, state, token_id?, received_at)`,
`state in (received, imported, confirmed)`; `migrated_projects(tenant_id, migration_id, project_id)`.
A project is imported at most once per `(identity)`; a second daemon with the same identity adds a
placement.

## State transitions

- Token: absent -> saved (add) -> saved (replace) -> absent (remove; mappings cleared; `TokenRevoke` sent).
- Task: pending -> running -> ended; running -> interrupted (link lost with changed `boot_id`) ->
  pending (Restart or automatic setup re-send).
- Migration: received -> imported -> confirmed; any crash resumes from the stored state.

## Sub-epic D

### PairingLink (FR-027, FR-030)

`pairing_links(tenant_id, id, enrollment_token_id, expires_at, created_by, used_at?, used_by_daemon?,
revoked_at?)`. The enrollment token itself lives in #1729's table; the link payload
`{url, ca_sha256, token}` is built on creation, shown once, and never stored as such.
States: open -> used | expired | revoked.

### SessionLimits (FR-032)

`SessionLimits { cpu_millis: Option<u32>, memory_mib: Option<u32>, storage_mib: Option<u32>,
pids: Option<u32> }`; stored as JSON in `projects.default_limits` and `daemons.default_limits`, and
per session in `sessions.limits` (resolved). `ResolvedLimits` has the same fields plus the source of
each (`session | project | daemon`). `LimitKind = cpu | memory | storage | pids`.

### Session usage and hits (FR-035)

`session_usage(tenant_id, session_id, at, cpu_usec, memory_bytes, storage_bytes, pids)`, latest row
only; `limit_hits(tenant_id, session_id, kind, at, detail)`, pruned with the session.
Session state adds `paused_storage` (frozen) -> `running` (resume).
