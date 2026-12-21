# Data model: #1953

No new table and no migration. Everything is read from rows that exist (`users`, `identities`,
`invites`, `refresh_tokens`, the audit table) or held in memory (Claude state).

## New store reads (`micold-core/orchestrator/auth.rs`, `AuthStore`)

| Method | Returns | Notes |
|---|---|---|
| `identities() -> Vec<Identity>` | every identity of an active user | email, verified; subject stays internal and is dropped by the handler for other users (FR-001) |
| `invites() -> Vec<Invite>` | all invites, newest first | `token_hash` never leaves the store layer's caller: the handler maps to `InviteRow` without it |
| `refresh_chains(user, now) -> Vec<RefreshChain>` | live chains of one user | see below |

`RefreshChain { family: String, user: UserId, issued_at: u64, last_rotated_at: u64, expires_at: u64 }`
- `issued_at` = min `issued_at` over the family's rows; `last_rotated_at` = max; `expires_at` of
  the newest unrevoked row. Live = at least one row with `revoked_at IS NULL AND expires_at > now`.
- Implemented in `MemoryAuthStore` and `SqlAuthStore` (sqlite and postgres) with one grouped query.

## Access token claim

`Claims.sid: Option<String>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`): the
refresh family of the sign-in that issued the token. `Principal.family: Option<String>`.

## Wire types (`client_api/messages.rs`, all `Serialize + Deserialize + JsonSchema`)

| Type | Fields |
|---|---|
| `UserRow` | `id`, `name`, `role: UserRole`, `created_at`, `identities: Vec<IdentityRow>` |
| `list_identities` reply | `rows: IdentityRow[]` of the caller only, each with `subject` |
| `IdentityRow` | `provider`, `email: Option`, `verified: bool`, `subject: Option` (set only on the asker's own rows) |
| `InviteRow` | `id`, `role`, `email: Option`, `created_by`, `created_at`, `expires_at`, `redeemed: bool`, `expired: bool` |
| `AuditRow` | `seq: i64`, `at`, `actor`, `action`, `target`, `detail` |
| `BrowserRow` | `id` (family), `user`, `issued_at`, `last_rotated_at`, `expires_at`, `current: bool` |
| `ClaudeAuth` | enum `signed_in`, `not_signed_in`, `configured_credential`, `unknown` |
| `DaemonDetail.claude` | `Option<ClaudeAuth>`, absent reads as unknown |

`UserRow.identities` for the asking owner's own entry carries `subject`; every other row has none.

## Daemon-side

`ClaudeAuth` also rides `DaemonMsg::ClaudeAuth { state }` (daemon -> orchestrator) and is requested
by `ClientMsg::ClaudeAuthRefresh`. The orchestrator keeps `Mutex<HashMap<DaemonId, ClaudeAuth>>`
in the link registry, dropped when the link closes.

## State rules

- A user is removed -> `list_users` omits them; their chains are already revoked by
  `remove_user_keeping_owner`.
- A browser is signed out -> `revoke_family`; refresh with that family's token fails and the
  family's sockets receive `AuthEvent::SignedOut`.
- Claude state: `unknown` -> any of the three on a `DaemonMsg::ClaudeAuth`; every state -> `unknown`
  when the link closes.

## Validation

Existing: invite email contains `@`, at most 254 bytes; TTL 60..=2592000 s. New: audit page
`limit` clamped to 1..=50; `before` is any `i64`; browser `id` must be one of the target user's
live chains else `unknown_browser`.
