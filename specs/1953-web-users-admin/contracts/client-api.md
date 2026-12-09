# Contract: new client-socket messages (#1953)

Frames are the existing `{ "id": n, "type": "<snake>", ... }` requests and `{ "id": n, ... }`
replies on `/api/ws`. Refusals are `refused` with a `reason`; the client maps every reason to a
sentence (spec FR-014). Types are generated from Rust (`mise` schema task); this table is the
source for the Rust definitions and the mock.

| Request `type` | Fields | Role | Reply | Refusals |
|---|---|---|---|---|
| `list_users` | none | owner | `users { rows: UserRow[] }` | `forbidden` |
| `list_identities` | none | any signed-in user (own) | `identities { rows: IdentityRow[] }` (with `subject`) | none |
| `list_invites` | none | owner | `invites { rows: InviteRow[] }` | `forbidden` |
| `list_audit` | `before?: i64`, `limit?: u32` | owner | `audit { rows: AuditRow[], next_before?: i64 }` | `forbidden` |
| `list_browsers` | `user?: string` (default: caller) | caller for self; owner for others | `browsers { rows: BrowserRow[] }` | `forbidden`, `unknown_user` |
| `sign_out_browser` | `user?: string`, `browser: string` | caller for self; owner for others | `ok` | `forbidden`, `unknown_user`, `unknown_browser` |
| `refresh_claude_auth` | `daemon: string` | owner | `ok` (re-read `list_daemon_details`) | `forbidden`, `daemon_offline` (new reason), `timeout` |
| `identity_unlink` (changed) | `provider`, `subject` | any signed-in user, own identity | `ok` | `last_identity`, `unknown_identity` |
| `list_daemon_details` (changed) | none | unchanged | rows gain `claude?: ClaudeAuth` | unchanged |

Rules
- `list_audit`: newest first, page = min(`limit`, 50) default 50, rows with `seq < before`;
  `next_before` = last row's `seq` when the page is full, absent otherwise. Never an email, token
  or typed text in `detail`.
- `list_users`: removed users absent; `subject` only on the caller's own `IdentityRow`s.
- `list_invites`: no token, no hash. `expired` and `redeemed` derived at read time.
- `list_browsers`: one row per live chain; `current` true for the caller's own chain when the
  access token has `sid`.
- `sign_out_browser`: audits `browser_signout`; revokes the family; publishes
  `AuthEvent::SignedOut`; the current browser may be signed out (client returns to sign-in).
- Refusal `forbidden` happens before any store read: at the class gate for owner-only reads, at the handler's first line for own-scope operations aimed at another user.
- Older orchestrator: the real client maps an `unknown request type` error to
  "not available on this orchestrator" (spec edge case).

## Daemon link (`micold-core/protocol/messages.rs`)

| Message | Direction | Fields |
|---|---|---|
| `DaemonMsg::ClaudeAuth` | daemon -> orchestrator | `state: ClaudeAuth`; sent after `Welcome` and as the answer below; only by a daemon announcing `claude-auth/1` |
| `ClientMsg::ClaudeAuthRefresh` | orchestrator -> daemon | none; sent only to a daemon announcing `claude-auth/1` |

`PROTOCOL_VERSION` 109 -> 110; `MIN_COMPATIBLE_PROTOCOL_VERSION` unchanged (97). A new protocol
vector (`packages/protocol/tests/vectors`) covers the new messages.

## Audit (appended to `users` target)

| Action | Detail |
|---|---|
| `browser_signout` | `user=<id> browser=<first 8 of family>` |
| `identity_unlink` | unchanged (`provider=<p>`), now also by non-owners |
