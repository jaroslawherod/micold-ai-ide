# Research: web client owner screens for users, invites, audit and signed-in browsers (#1953)

Each decision lists what was rejected. Paths are verified against the tree at plan time.

## R1. Transport: new socket messages, not HTTP routes

- **Decision**: New `RequestBody` variants and `ServerBody` replies in
  `crates/micold-core/src/client_api/messages.rs`, handled in
  `crates/micold-daemon/src/orchestrator/ws.rs` beside `InviteCreate`, classified in
  `client_api/classify.rs`. Types reach TS through the existing generator (`mise` task that
  regenerates `packages/protocol/schema/client-api.schema.json` and `src/generated/client-api.ts`;
  `-- --check` fails when stale).
- **Why**: spec Assumptions; the four write operations already travel this way; one authenticated
  socket, one classify table, one generated type set (Principle V).
- **Rejected**: HTTP JSON routes (a second authn path, hand-written types); GraphQL (not in repo).

## R2. Which sign-in is "current": a `sid` claim in the access token

- **Problem**: the socket `Principal` (`orchestrator/authn.rs`) holds user, name, role, `token_exp`;
  the access token claims are `{iss, sub, iat, exp, jti}` (`micold-core/orchestrator/token.rs`). The
  refresh token's `family` is the sign-in chain, but nothing ties a socket to it. FR-004/FR-009/
  US5 need "current marked" and "sign out the current one returns to sign-in".
- **Decision**: add `sid: Option<String>` (serde default, skipped when none) to `Claims`, set to the
  refresh family at sign-in and on every rotation (`signin.rs` issues the access token with the
  family it already has: `Signin` new family at line ~124, rotate reuses `stored.family`).
  `Principal` gains `family: Option<String>`. The browser list marks `current` where
  `entry.family == principal.family`. Tokens issued before the change have no `sid`: nothing is
  marked current until the next rotation (at most one access-token lifetime); sign-out still works.
- **Family id exposure**: the list returns an opaque per-chain `id`, the family UUID. It is a
  revocation handle, not a credential: revoking needs an authenticated, authorised socket and
  the family must belong to the named user. It never appears in audit detail beyond a short
  prefix (R6).
- **In-band renewal** (`ws.rs` ~l.406): renewal copies `family` as well as `token_exp` into the
  principal, and the connection keeps the family beside `user` for the `current` flag and
  `SignedOut` matching; test: renewing with a `sid` token makes the socket current and closable.
- **Rejected**: the client sending its own marker (cookie is HttpOnly, client cannot read it);
  marking "most recently rotated" (wrong with two browsers rotating); a `GET /auth/session` route
  (second path for one fact); new store table of sessions (the refresh rows already are the model).

## R3. Listing browsers: group refresh rows by family

- **Decision**: new `AuthStore::refresh_chains(user: &UserId, now: u64) -> Result<Vec<RefreshChain>, StoreError>`
  returning per live family `{family, user, issued_at (min over the chain), last_rotated_at (max
  issued_at), expires_at (of the newest unrevoked token)}`; a chain with no unrevoked, unexpired
  token is not live. Implemented in `MemoryAuthStore` (`micold-core/orchestrator/auth.rs`) and
  `SqlAuthStore` (`micold-daemon/orchestrator/db/auth.rs`, both sqlite and postgres dialect, over
  the existing `refresh_tokens` table: columns `family`, `issued_at`, `expires_at`, `revoked_at`;
  no migration needed). Index `refresh_tokens_user (tenant_id, user_id)` already serves it.
  Rotated-out rows are retained (they are revoked, which is how replay is detected), so `issued_at`
  of the chain is the minimum over all rows of the family; verify rows are not pruned
  (`grep prune`) in tasks; if they are, chain start degrades to the oldest retained row and the
  contract says "since" not "first".
- **Sign-out**: `AuthStore::revoke_family` exists. New guarded call
  `revoke_chain_of(user, family, at) -> Result<u64, StoreError>` is NOT added: the operation first
  reads `refresh_chains(target)`, refuses `unknown_browser` when the id is not among that user's
  live chains, then calls `revoke_family`. The check-then-revoke race is harmless (revoking an
  already-revoked chain is a no-op) and the family id is a UUID unique across users.
- **Rejected**: new `sessions` table (migration, a second source of truth beside the refresh rows);
  device label / user agent (spec FR-017, no fingerprinting).

## R4. Closing the revoked browser's sockets

- **Decision**: reuse `AuthEvent`. `AuthEvent::Removed(UserId)` closes every socket of a user, too
  broad for one browser. Add `AuthEvent::SignedOut { user: UserId, family: String }`; the socket
  loop in `ws.rs` closes when its `principal.family` matches (a socket with no `sid` is not
  closed by it: it dies with its token, at most one access-token lifetime, but the refresh is
  already revoked, satisfying SC-003's refresh refusal; sockets from pre-`sid` tokens are the
  documented gap, closed within one token lifetime). `TokenAuthenticator::publish` takes the new
  variant (cache eviction unaffected).
- **Rejected**: closing all of the user's sockets then relying on reconnect (signs out the current
  browser too, wrong for US5.3).

## R5. Reads: users, invites, audit

- **Users**: `AuthStore::users()` returns active users; identities per user need a new
  `AuthStore::identities_of(user)` / bulk `identities()` (`identity` table: provider, subject,
  user_id, email, email_verified). New `RequestBody::ListUsers` -> `ServerBody::Users { rows }`;
  subjects are returned only for the asking owner's own identities (FR-001); other users' rows
  carry provider, email, verified only.
- **Invites**: new `AuthStore::invites()` (all, newest first; the token hash is never selected).
  `RequestBody::ListInvites` -> `ServerBody::Invites`. The reply carries `redeemed`, `expired`
  (derived at read time against `now`), creator id, `email` (address) as stored.
- **Audit**: `AuditStore::recent(limit, before)` exists. New `RequestBody::ListAudit { before,
  limit }` -> `ServerBody::Audit { rows, next_before }`; page size is the server's constant 50
  (client `limit` is clamped to 1..=50), cursor is `seq`; `next_before` is the last row's `seq`
  when a full page returned, else absent. Strictly-less-than cursor gives no repeats or gaps
  (SC-006).
- **Emails in audit**: spec says the trail shows "addressed" only; `invite_create` detail is
  `role=.. addressed=..` already. No email reaches the audit.
- **Rejected**: one combined "admin snapshot" read (large replies, couples refresh of independent
  screens); pushing changes over the feed (spec: stale until refresh is acceptable).

## R6. Authorisation and audit of the new operations

- Owner-only: `ListUsers`, `ListInvites`, `ListAudit`, `ListBrowsers { user }` for another user,
  `SignOutBrowser { user, browser }` for another user. Own scope: any signed-in user may
  `ListBrowsers`/`SignOutBrowser` for themselves, and `IdentityUnlink` and `ListIdentities` for
  themselves (FR-007a).
- `classify.rs` today marks `InviteCreate`..`IdentityUnlink` as `Access::SettingsWrite`
  (owner-gated by role in `ws.rs`'s `user_ops`, `authz::may_manage_users`). The new owner reads
  are `Access::SettingsWrite` too (precedent: `ListEnrollmentTokens` is owner-only and sits in
  that arm, "the list included"). Own-scope operations: `Access::SettingsWrite` refuses every
  non-owner in `ws.rs` (~l.621) before any handler runs, so **decision**: move `IdentityUnlink`
  and `SignOutBrowser` to `Access::Write` and `ListBrowsers`/`ListIdentities` to `Access::Read`
  (a viewer passes `Write` when the request names no daemon, `refuse_drive`); the handler refuses
  `forbidden` when the target user is not the caller and the caller is not an owner. No new class.
  A ws_admin test proves a viewer reaches the handler for own scope and gets `forbidden` for
  another user's.
- **Rejected (R6)**: a new `Access::Own` class (touches every classify match and the schema); handler-only owner checks on `SettingsWrite` (non-owners are refused before the handler).
- `IdentityUnlink` widening (FR-007a): the class change above, and `ws.rs` replaces `user_ops(id)?` (owner gate) with the
  caller's own identity check; `UserOps::unlink` already unlinks "the actor's identity"
  (the subject must be in the actor's own set, else `unknown_identity`).
- Audit actions, fixed names and ids only (allow-list as `users.rs`): `browser_signout`
  (detail `user=<id> browser=<first 8 chars of family>`). Reads are not audited (precedent: list
  operations are not).

## R7. Linking a second identity

- **Decision**: reuse HTTP `/auth/link/start` (`orchestrator/auth_http.rs`); the client navigates
  to it (`window.location`), the provider returns to the app with the result as a query flag
  the app already handles for sign-in return, and the screen re-reads `ListUsers`/own identities.
  New client-side only: the "Link GitHub / Link Google" buttons, return handling, reasons
  (`owned_by_another`, cancelled, cookie lost) mapped to sentences. Task: confirm the return
  contract (`grep link_result auth_http.rs`) and whether it needs a reason code; if the return
  carries none, add a `?link=<reason>` query to the redirect (additive).
- **Rejected**: popup flow (blocked on Safari/Firefox privacy modes, parity cost).

## R8. Daemon Claude Code sign-in state

- **Source of truth**: the daemon runs `claude auth status` (the CLI's own command; kube-e2e doc
  already uses it). Exit status/JSON `loggedIn` decides `signed_in` vs `not_signed_in`; a timeout
  (10 s), a missing binary or an unparsable answer gives `unknown`. The daemon checks its own
  configuration first (`daemon_config/ai_cli.rs`: `api_key_file` var `CLAUDE_API_KEY_FILE_VAR`,
  cloud-provider env such as Bedrock/Vertex, `ANTHROPIC_API_KEY` presence in the explicit session
  env): when a credential is configured the state is `configured_credential` without running the
  CLI (spec: a state of its own, never its value). Result is a 4-valued enum
  `ClaudeAuth { signed_in | not_signed_in | configured_credential | unknown }`, no account name,
  email or token (FR-043 / spec FR-018).
- **Wire**: a new `DaemonMsg::ClaudeAuth { state }` sent on connect (after `Welcome`, as
  `DaemonMsg::EnvNotice`) and as the answer to new `ClientMsg::ClaudeAuthRefresh`. Protocol
  version 109 -> 110 with the entry in `protocol/version.rs`, gated by capability
  `claude-auth/1` announced by the daemon (as `session-env/1`), `MIN_COMPATIBLE_PROTOCOL_VERSION`
  stays 97. An older daemon has no capability: the list shows `unknown`.
- **Orchestrator**: keeps the last state per live link in memory (volatile: offline means
  unknown, spec US6.3; nothing persisted, so no migration and nothing stale after a restart).
  `DaemonDetail` gains `claude: Option<ClaudeAuth>` (absent = unknown). New
  `RequestBody::RefreshClaudeAuth { daemon }` (owner) asks the daemon, waits up to 15 s for the
  `DaemonMsg::ClaudeAuth`, then answers `ok`; the client re-reads `list_daemon_details`. Offline
  daemon: refused `daemon_offline` (existing reason; verify the name in `directory.rs`).
- **Rejected**: inferring from session failures (spec FR-018: no); persisting the state (stale
  claims about an offline daemon); a daemon HTTP status route (orchestrator would need to dial
  out; links are daemon-initiated); reading `~/.claude/.credentials.json` (reads credential
  material, FR-043).

## R9. Web client structure

- Screens go in `apps/client/src/features/settings/` in the established style
  (`EnrollmentTokens.tsx` + `useRequest`), one component per screen: `Users.tsx`,
  `Invites.tsx`, `AuditLog.tsx`, `SignedInBrowsers.tsx`, `LinkedIdentities.tsx`; the daemons list
  gets a Claude row in `DaemonConnections.tsx`. New section ids in `SETTINGS_SECTIONS`
  (`SettingsPage.tsx`): `users` (users + invites, owner), `audit` (owner), and the browsers and
  identities live under `account` (any user). Owner-only sections are filtered by the session
  role (the way `EnrollmentTokens` already gates by a `forbidden` read; confirm the role source in
  `auth/SessionProvider.tsx` in tasks; if the session lacks the role, `auth_ok` already returns
  it: `Principal.role`).
- Reuse shared components (Principle VIII): `RelativeTime`, `IconAction`, the dialog/drawer used by
  `EnrollmentTokens`. Any new shared piece (a confirm dialog, a copy-once field) is added under
  `apps/client/src/components/` with a typed props interface, not feature-private. The task list
  checks `EnrollmentTokens.tsx` for an existing copy-once secret field before creating one.
- i18n: every string in `i18n/en.json` and `pl.json` (catalog test enforces parity and pseudo
  locale); refusal reasons map through `errorKeyOf` (`features/session/errors`) with new keys.
- `ApiProvider`/`OrchestratorApi` (`packages/protocol/src/api.ts`) gain `listUsers`,
  `listInvites`, `listAudit`, `listBrowsers`, `signOutBrowser`, `refreshClaudeAuth`; implemented
  in `real/RealOrchestratorApi.ts` and `mock/index.ts` (+ `mock/fixture.ts`); the mock-contract
  test (`tests/mockContract.test.ts`) keeps both in step.

## R10. Local mode

- Local mode (single machine) has no orchestrator users beyond the local owner link
  (`redeem_local_link`). The new screens call the same socket API when the client talks to an
  orchestrator; nothing here calls a remote service. Principle IV unaffected.

## R11. Documentation

- `docs/user-guide/web-client.md` gains sections for each screen, and
  `docs/user-guide/orchestrator-mode.md` a note on Claude sign-in state per daemon. Same PR as the
  code (Principle VII; `scripts/check-user-guide-updated.sh`).
