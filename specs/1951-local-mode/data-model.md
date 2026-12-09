# Data model: Local mode (#1951)

## Local access link (existing, #1733 `local_links`)

Fields unchanged: `tenant_id`, `token_hash`, `created_at`, `expires_at` (created + 600 s),
`redeemed_at`.

New column (migration `0013_local_binding.sql`): `superseded_at` INTEGER NULL.

New rule: `discard_pending_local_links(at)` sets `superseded_at = at` on every row with
`redeemed_at IS NULL AND superseded_at IS NULL`. Called at local-mode start and before each
link-command issue, so at most one unused link exists and none survives a restart. A redeem
requires `superseded_at IS NULL`. #1733's clean-up on create also deletes superseded rows older
than the TTL.

States: pending → redeemed (one atomic `UPDATE … WHERE redeemed_at IS NULL AND superseded_at IS
NULL AND expires_at > now`) | expired (time) | superseded. A refused redeem reports which
(`Unknown`, `Used`, `Expired`, `Superseded`), for the audit only.

## Owner reset mark (new column on #1733's `users`)

| Column | Type | Rule |
|---|---|---|
| `sessions_valid_after` | INTEGER NULL | set by `local reset`; an access token with `iat` at or before it is refused by `authenticate` |

## Owner session binding (new column on #1733's `refresh_tokens`)

Migration `0013_local_binding.sql` (SQLite and Postgres):

| Column | Type | Rule |
|---|---|---|
| `binding_hash` | TEXT NULL | SHA-256 of the 256-bit binding secret; set for every family created by `/auth/local`; copied to each rotated token of the family |

Validation: a refresh or logout of a token whose `binding_hash` is set requires
`X-Micold-Binding` whose hash equals it; in local mode a token with no `binding_hash` is refused
as well; otherwise refused, nothing rotates. Revocation is
unchanged (`revoke_refresh_for`, `revoke_family`).

## Audit entries (existing table, new actions)

| Action | Detail (never a secret) |
|---|---|
| `local_link_create` | source: `start` or `command` |
| `local_link_redeem` | existing (#1733) |
| `local_link_refused` | reason: `unknown`, `used`, `expired`, `superseded` |
| `local_reset` | sessions revoked count |
| `refresh_refused` | reason: `binding` |
| `api_refused` | reason, minute, count (coalesced) |
