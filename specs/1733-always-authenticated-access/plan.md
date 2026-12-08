# Implementation Plan: Always-authenticated access

**Branch**: `1733-always-authenticated-access` | **Date**: 2026-12-07 | **Spec**: [spec.md](spec.md)

**Input**: `specs/1733-always-authenticated-access/spec.md` (reviewed, clarified). Issue #1733, child of epic #1722.

## Summary

Close the gap where `/api/ws` gives every socket `Role::Owner` (`ws.rs` `ApiOptions.role`). The orchestrator
becomes the only issuer of EdDSA access tokens and of rotating refresh cookies; every socket
authenticates with a first frame and is re-authorized per message. People get tokens three ways, all
through one `TokenIssuer`: provider sign-in (GitHub OAuth, Google OIDC, brokered by the orchestrator, code
+ PKCE), the first-owner bootstrap code, and the one-time local access link (credential only; #1951 prints
and exchanges it). The client replaces `createLocalAuth` with a real `AuthService` over `/auth/*`.

Approach: pure logic in `micold-core` behind `AuthStore` (testable with `MemoryAuthStore`, no I/O), thin
HTTP and socket adapters in `micold-daemon`, no new crate (research R1, R2). Four milestones, each a
vertical slice with an e2e that fails on the code before it (SC-009).

## Technical Context

**Language/Version**: Rust 1.97 (workspace `rust-version`), TypeScript (Expo / React Native web client).

**Primary Dependencies**: existing workspace deps only: `ring` 0.17.14 (Ed25519 sign/verify, RSA verify, HMAC; latest on crates.io 2026-12-07, already a workspace dep), `sha2`, `base64`, `getrandom`, `ureq` 3.4 (provider calls, run in `spawn_blocking`), `tokio`, `tokio-tungstenite`, `sqlx`. `ring = { workspace = true }` is added to `micold-daemon` (`idp.rs`) and `micold-e2e` (`fake_idp.rs`), which do not depend on it today (only `micold-core` does); no new crate version enters the workspace and nothing is bumped; JWT crates (`jsonwebtoken` 12.0.0, `jwt-simple` 0.15.1) and OAuth crates (`oauth2` 5.0.0, `openidconnect` 4.1.0) were checked and rejected (research R1, R2). Client: no new npm package; PKCE uses the browser's `crypto.subtle` (R4).

**Storage**: `AuthStore` (memory and SQL). New tables/columns: `local_links`, `signin_flows` (in memory only, R5), `refresh_tokens.family` exists. One SQL migration (`NNNN_local_links.sql`, both SQLite and Postgres dialects as the existing `db/migrate.rs` does). Local mode stays SQLite on one machine; no remote service is assumed.

**Testing**: `cargo test -p micold-core` (core unit), `cargo test -p micold-daemon` (adapters, in-process sockets), `micold-e2e` suite `auth` on kind (`scripts/e2e-kind.sh`), Playwright `apps/client/e2e/stack/signin.spec.ts` against the process-mode stack with the fake IdP, jest in `apps/client` and `packages/protocol` (the only suite CI diff coverage counts).

**Target Platform**: Linux orchestrator (kind / Helm), web client in Chromium, Firefox, WebKit.

**Project Type**: Rust orchestrator + TypeScript web client.

**Performance Goals**: auth check per message is one in-memory lookup of the user snapshot, re-read from the store at most once per second per user (R6); removal closes sockets within 2 s (SC-005).

**Constraints**: no secret in logs, `Debug`, audit or DB (FR-020); `/auth/*` is hand-written HTTP/1.1 like `enroll_http.rs`, no new web framework.

**Scale/Scope**: tens of users; 256 sockets (`MAX_SOCKETS`).

## Constitution Check

| Principle | Status | How |
|---|---|---|
| I. Test-First | PASS | Each milestone starts with its e2e and unit tests written red (tasks order them first). Test layers below; `speckit-tdd-plan` derives the list. |
| II. Multi-Session | PASS | Refresh families are per sign-in; two browsers get independent families (FR-014, edge cases); sockets of one user are all revalidated; no cross-session state. |
| III. Worktree Integration | PASS (n/a) | No file or VCS operation is touched. |
| IV. Local-First (NON-NEGOTIABLE) | PASS | Loopback needs no provider and no network: the local link signs the owner in (US6). Providers, Postgres, TLS are opt-in network features; `config check` forbids a non-loopback bind without one. The fake IdP is test-only. |
| V. TS+RN client, Rust core | PASS | Logic in `micold-core`, adapters in `micold-daemon`; client talks to `/auth/*` and `/api/ws` through `packages/protocol`; wire types stay generated (`scripts/api-types.sh`) for the new WS messages. `Role`, `Provider` are enums; a socket cannot exist without `Principal` (type). |
| VI. Linux daemons, web reach | PASS | Playwright stack spec runs on all three browsers; cookie is same-site so third-party-cookie rules do not apply; sign-in is a full-page redirect (no popup). |
| VII. Docs | PASS | M4 task: `docs/user-guide/` sign-in, invites, bootstrap, `config check`; `docs/development/auth.md` for operators; `scripts/check-user-guide-updated.sh` satisfied. |
| VIII. Reusable UI | PASS | Reuse the existing sign-in card, `Button`, `Card`, `Text`; no new feature-local component; the provider buttons stay a mapped list. |

No violations; Complexity Tracking empty.

## Project Structure

### Documentation

```text
specs/1733-always-authenticated-access/
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/auth-http.md   # /auth/* endpoints, cookie, errors, rate limits
├── contracts/ws-auth.md     # first frame, close codes, new messages
└── tasks.md                 # /speckit-tasks
```

### Source code

```text
crates/micold-core/src/orchestrator/
├── auth.rs              # AuthStore: + local links, bootstrap reset, link_identity checks (extend)
├── token.rs             # NEW: access token (EdDSA JWS), KeySet, kid rotation, Claims (no I/O)
├── signin.rs            # NEW: SignInService: decide(identity, presented credential) -> Outcome; refresh; local link; audit
├── flow.rs              # NEW: SignInFlow records (state, PKCE challenge, redirect URI, purpose), 10 min expiry
├── ratelimit.rs         # NEW: per-key token-bucket/window limiter, injectable clock
└── redact.rs            # NEW: Secret<T> wrapper with redacted Debug (FR-020)
crates/micold-daemon/src/orchestrator/
├── auth_http.rs         # NEW: /auth/{providers,start,callback,token,refresh,logout,local,link/*}
├── http_min.rs          # NEW: head/body parser, cookie, JSON reply extracted from enroll_http.rs (shared)
├── idp.rs               # NEW (adds `ring` dep): GitHub and Google clients (ureq in spawn_blocking), JWKS RS256 verify via ring
├── authn.rs             # NEW: socket Principal, first-frame check, per-message revalidation, AuthEvents
├── authz.rs             # extend: roles come from Principal; owner-only ops (invite, role, remove, link)
├── ws.rs                # replace ApiOptions.role with Authenticator; peek-route /auth vs /api/ws
├── config.rs            # [auth] section, bind rule, new flags
├── auth_cli.rs          # NEW: `auth local-link`, `bootstrap-code [--reset]`, `config check`
└── db/auth.rs           # SQL for the new AuthStore methods
crates/micold-e2e/
├── src/fake_idp.rs      # NEW: GitHub-shaped + Google-shaped fake, request log (adds `ring` dep)
├── src/ws.rs            # extend (M1): first `auth` frame from a redeemed local link for every kind suite
├── src/bin/micold-fake-idp.rs
└── tests/auth/          # NEW suite (kind and process)
packages/protocol/src/real/httpAuth.ts   # NEW: AuthService over /auth/*, replaces localAuth for network builds
packages/protocol/src/real/index.ts      # RealOrchestratorApi: first auth frame (M1, from a local-link token), reconnect (M3)
packages/protocol/src/mock/              # extend mock auth outcomes (FR-023)
apps/client/app/sign-in.tsx, src/auth/*  # silent refresh, session loss, return route
apps/client/e2e/stack/signin.spec.ts     # NEW
apps/client/src/i18n/{en,pl}.json        # new keys
deploy/helm/micold/ci/auth.yaml, deploy/e2e/fake-idp.yaml  # e2e only
```

**Structure Decision**: existing split (core logic, daemon adapter, e2e crate, protocol package, client app). No new crate.

## Design

### D-Token (FR-006, FR-020) — core `token.rs`
Compact JWS `EdDSA`, header `{alg, typ:"JWT", kid}`, claims `{iss, sub: user id, iat, exp, jti}`; the role is NOT in the token (FR-003: the role is read at message time). `KeySet` holds Ed25519 key pairs (current signs; all verify) loaded from `signing_key_file` (PKCS#8 PEM, one or more, first is current); a new file entry added beside the old keeps old tokens valid until `exp` (FR-006, US5-5). `ring::signature::Ed25519KeyPair` signs, `UnparsedPublicKey` verifies; 30 s leeway. If no key file is configured the orchestrator generates one under the data dir with `0600` and logs only its id.

### D-Socket (FR-001..003) — `authn.rs`, `ws.rs`
`ws.rs::serve` peeks the request line (`TcpStream::peek`, no bytes consumed): `/api/ws` continues to tungstenite `accept_hdr` with the existing origin check, anything else goes to `auth_http`. After upgrade the connection is in state `Unauthenticated`: the first text frame must be `{"type":"auth","token":"…"}` within `handshake_auth` (10 s, configurable); anything else closes with code 4401 and sends nothing. On success a `Principal {user, role-at-connect}` exists; `Connection.role` (the old default) is deleted. Before every request `Principal::current()` reads the user snapshot: removed user or role change takes effect on the next message (SC-006); a 1 s ticker and an `AuthEvents` broadcast (published by service operations) close the socket on removal within 2 s (SC-005) and at token `exp` (close 4401, FR-003). Several sockets of one user all subscribe. Close codes are in `contracts/ws-auth.md`.

### D-Sign-in (FR-004, FR-005, FR-009..011, FR-018) — `signin.rs`, `flow.rs`, `idp.rs`, `auth_http.rs`
1. `POST /auth/start {provider, redirect_uri, code_challenge, invite?}`: redirect URI checked against the allow-list before anything else; the orchestrator stores a `SignInFlow` (state, the client's PKCE challenge, redirect URI, optional invite token hash, purpose `signin|link`, expiry 10 min; memory, single node, R5) and returns the provider authorize URL (client redirects the page). The orchestrator also sends its own PKCE challenge to Google and a `nonce`.
2. `GET /auth/callback?code&state` (the provider's redirect target): state consumed once; the orchestrator exchanges the code at the provider with its client secret, reads the identity (GitHub `GET /user` numeric `id`; Google ID token: `iss`, `aud`, `exp`, `nonce`, `sub`, `email`, `email_verified`, RS256 against the JWKS), then `SignInService::decide`. Outcome is one of `Existing(user)`, `Invited(role)`, `Bootstrap`, `Refused`. It redirects to the client `redirect_uri` with a one-time `auth_code` (random, hashed in memory, 60 s).
3. `POST /auth/token {auth_code, code_verifier}`: verifies `SHA256(verifier) == challenge`, consumes the code, and issues `{access_token, expires_in}` + the refresh `Set-Cookie`. Tampered, replayed or expired state/code/verifier all give `refused` with the same body shape (FR-005).
`decide` order: existing identity -> sign in; else bootstrap code (only while no owner) -> owner; else invite token -> new user; else refuse. Nothing is consumed before every check passed: `decide` first reads the invite with the read-only `AuthStore::invite_by_hash(hash)` (pending, unexpired, role) and runs the FR-010 email rule (provider-verified and equal case-insensitively when the invite has an email), so a wrong email or expired invite burns nothing and creates no row. Only then one transactional store call `redeem_invite_creating(hash, NewUser, Identity, at)` marks the invite redeemed, inserts the user and links the identity; a loser of a race gets a typed `AlreadyRedeemed` and no row (FR-009, FR-011, SC-003, SC-004). Bootstrap is the same shape: `consume_bootstrap_creating_owner(hash, NewUser, Identity, at)` (checks live code and no owner, consumes, creates the owner, links, one transaction); no user row exists before it. Else refuse with an audit entry and no rows (FR-009, SC-003). The refusal body never says whether the identity exists. An unlinked identity with a verified email equal to a user's email is just uninvited (FR-018); explicit linking is purpose `link` on an authenticated start (M4).

### D-Refresh (FR-007, FR-008, FR-014) — `signin.rs`
Cookie `__Host-`-style is not usable (needs `Path=/`), so `micold_refresh=<token>; HttpOnly; Secure; SameSite=Strict; Path=/auth; Max-Age=2592000`. `Secure` is dropped only for plain http on a loopback listener with no provider configured, because WebKit does not exempt loopback (contracts/auth-http.md). `POST /auth/refresh`: `Origin` must be on the allow-list (else 403, nothing read), hash the cookie, `AuthStore::rotate_refresh`; a revoked token revokes its family (already in the store) and writes an audit `refresh_replay`; two concurrent refreshes resolve in the store's atomic rotate (one wins, the loser is the replay; FR-014). Removed user: `rotate_refresh` is preceded by a user lookup; refused. `POST /auth/logout` revokes the family.

### D-Local link (FR-015, FR-016, US6) — `signin.rs`, `auth_cli.rs`
Core: `create_local_link(hash, created_at, expires_at)` and `redeem_local_link(hash, at, NewUser) -> UserId` on `AuthStore` (atomic, once, expiry by server clock, hash only). The result is an owner: when an owner exists it is that owner (the earliest created); when none exists (a fresh loopback install has no provider, so provider sign-in and bootstrap cannot make one) the same transaction creates a local owner from `NewUser` (name `owner`, no identity, so `unlink_identity` rules do not apply) and redeems the link. The first local-link redemption on a fresh install therefore creates the owner; afterwards the bootstrap code is not armed (an owner exists, FR-013) and a later provider sign-in needs an invite like anyone else. `POST /auth/local {token}` (no auth, the only token-less redemption besides sign-in) issues the owner's tokens through the same `TokenIssuer`. Creation is offered as the offline command `micold-daemon orchestrator auth local-link` (prints the one-time token; #1951 calls the same core function at `--serve-web` start). The endpoint answers 404 unless the bind is loopback. Non-loopback bind with no configured provider: `config` validation refuses to start (FR-016).

### D-Bootstrap (FR-013, US4) — `signin.rs`, `auth_cli.rs`
Start-up: no owner and a Secret file `bootstrap_code_file` -> hash and `set_bootstrap`; no owner and no file -> generate (160 bits, base32), print once as one dedicated WARN line carrying the fixed marker `BOOTSTRAP-CODE-ONCE` (FR-013 requires showing a generated code once in the log; this is the single, marked exception to FR-020, and it is never printed again), `set_bootstrap`; owner exists -> do nothing and log nothing. 24 h expiry is checked at use by the server clock (the store holds `created_at`). `bootstrap-code --reset`: new `AuthStore::reset_bootstrap(hash, at)` that refuses (typed error) when an owner exists, replaces consumed or expired or live codes otherwise (the relaxed path; `set_bootstrap` keeps its current refusals).

### D-Operations (FR-012, FR-018, FR-021) — `signin.rs`, `authz.rs`, new WS messages
Owner-only WS requests (linking a further identity is not a WS request: the signed-in user calls `POST /auth/link/start`, the one link-start mechanism) `invite_create {role, email?, ttl}` (returns the token once), `user_set_role`, `user_remove`, `identity_unlink`, generated into `packages/protocol` by `scripts/api-types.sh`. `authz::may_manage_users(role)` gates them. The last-owner rule is enforced in the store, not by a count then an unguarded write: `AuthStore::set_role_keeping_owner(user, role)` and `remove_user_keeping_owner(user)` refuse with `LastOwner` when the change would leave zero owners (SQL: one conditional `UPDATE`/`DELETE ... WHERE (SELECT count(*) FROM users WHERE role='owner' AND id<>?) > 0`; memory: under the store lock). `owners()` stays for display only. A concurrent-demote unit test (two owners demote each other x20) always leaves one. Removal: `remove_user` + `revoke_refresh_for` + `AuthEvents::Removed`. Every operation and every sign-in, refusal, replay writes `SqlAuditStore` (existing `audit.rs`) with a field allow-list (no free text from the caller).

### D-Rate limit (FR-017) — `ratelimit.rs`
Sliding window, default 10 per minute, per client address AND per account key (`provider:subject`, or invite email); a key's exhaustion answers 429 `Retry-After` for that key only. Peer address from the socket, never from `X-Forwarded-For` unless a `trusted_proxies` list is configured (R7). Bounded map with eviction.

### D-Config (FR-016, FR-019, US7) — `config.rs`, `auth_cli.rs`
`[auth]` in the orchestrator config: `providers.github|google.{client_id, client_secret_file, authorize_url?, token_url?, api_url?, discovery_url?}` (the URL overrides are how tests point at the fake, FR-024), `redirect_uris`, `signing_key_file`, `bootstrap_code_file`, `access_ttl`, `refresh_ttl`, `flow_ttl`, `socket_auth_timeout`, `rate_limit_per_minute`. `config check` returns every problem as `key: reason` and never prints a value of a secret file; same validator runs at start-up.

### D-Client (FR-004, FR-007, FR-022, FR-023) — `packages/protocol`, `apps/client`
`httpAuth.ts` implements `AuthService`: `listProviders` (`GET /auth/providers`), `signIn` generates the PKCE verifier with WebCrypto (all three browsers have `crypto.subtle`), stores the verifier and the intended route in `sessionStorage` (neither is a token), posts `/auth/start`, and navigates; the return page calls `completeSignIn` which posts `/auth/token`. The access token lives only in the session store memory (existing `createAuthSession`, non-enumerable). `SessionProvider` schedules a silent `POST /auth/refresh` at 80% of `expires_in`; a refusal fires `onSessionLost`. `RealOrchestratorApi` sends the token as the first frame and reconnects after a refresh (US1-3). The mock gets deterministic outcomes: `signedIn`, `refused`, `cancelled`, `expired`, `removed`. `sign-in.tsx` keeps its layout, adds only the new refusal reason `uninvited` message and an invite-token field read from the URL (`?invite=`), not an input.

### D-Fake IdP (FR-024) — `micold-e2e`
`fake_idp.rs`: GitHub-shaped `/login/oauth/authorize`, `/login/oauth/access_token`, `/user`; Google-shaped `/.well-known/openid-configuration`, `/authorize`, `/token`, `/jwks` with a fixture RSA key signing RS256 ID tokens (ring `RsaKeyPair`). Test controls (`POST /_control/identity`, `/_control/next-error`) choose the identity and failure; a request log lets e2e assert which secrets the orchestrator sent. Binary `micold-fake-idp`, Dockerfile target next to `fake-github`, manifest `deploy/e2e/fake-idp.yaml`.

## Requirement map

| Requirement | Where |
|---|---|
| FR-001, SC-001 | D-Socket; `authn.rs`; route-enumeration test in M1 |
| FR-002, FR-003 | D-Socket; `contracts/ws-auth.md` |
| FR-004, FR-005 | D-Sign-in; `contracts/auth-http.md` |
| FR-006 | D-Token |
| FR-007, FR-008, FR-014 | D-Refresh; data-model *RefreshToken* |
| FR-009, FR-010, FR-011 | D-Sign-in `decide` |
| FR-012 | D-Operations |
| FR-013 | D-Bootstrap; data-model *Bootstrap* |
| FR-015, FR-016 | D-Local link; D-Config |
| FR-017 | D-Rate limit |
| FR-018 | D-Sign-in, D-Operations (purpose `link`) |
| FR-019 | D-Config |
| FR-020 | `redact.rs` `Secret<T>`; M4 secret-scan e2e (SC-007) |
| FR-021 | D-Operations (audit) |
| FR-022, FR-023 | D-Client |
| FR-024 | D-Fake IdP |

## Test strategy

| Layer | Covers |
|---|---|
| core unit (`micold-core`, `MemoryAuthStore`) | token sign/verify/kid rotation/expiry/leeway/garbage; `decide` truth table (existing, invite with/without email, `email_verified` false, concurrent invite and bootstrap redeem x20, uninvited leaves no rows); refresh rotate/replay/family; local link once/expiry; bootstrap reset matrix; last owner (incl. concurrent mutual demote); local link on a fresh store creates the owner, with an owner returns it; invite email mismatch leaves invite pending; limiter with a fake clock; `Secret` Debug |
| daemon adapter (`micold-daemon`, in-process sockets) | first frame accepted/refused/timeout, token in URL refused, expiry close, role change on next message, removal close <2 s, every route returns 401 without token (enumerated from the router table), HTTP parser limits, cookie attributes, Origin check, 429 shape |
| e2e kind / process (`micold-e2e` suite `auth`) | per milestone, below |
| Playwright stack (`apps/client/e2e/stack/signin.spec.ts`, three browsers) | GitHub and Google sign-in through the fake IdP, uninvited refusal, cancel, reload keeps session via cookie, route restore |
| jest (`apps/client`, `packages/protocol`) | real `httpAuth` against a fetch stub, PKCE, silent refresh timer, mock outcomes (signedIn/refused/cancelled/expired/removed), `sign-in.tsx` states, i18n key parity en/pl (existing catalog test), session never in storage |
| geometry gates / quickstart §B | sign-in card unchanged geometry; one visual pass for the new refusal text (steps in quickstart §B) |

jest carries every client branch (CI diff coverage counts only jest); Playwright proves the browser path.

## Milestones

Each milestone: its e2e is written first and is red on the previous milestone's code, green after.

**M1 — Authenticated sockets and the local access link** (FR-001..003, 006, 007, 008, 014, 015, 016, 020, SC-001, 005, 006; US1, US5, US6)
Deliver `token.rs`, `redact.rs`, `ratelimit.rs`, `http_min.rs`, `authn.rs`, local link store + SQL migration, `/auth/local`, `/auth/refresh`, `/auth/logout`, `/auth/providers`, `auth local-link` CLI, bind rule, `[auth]` skeleton, `ws.rs` first frame, and the test clients with it: `micold-e2e/src/ws.rs` and `RealOrchestratorApi` (`packages/protocol/src/real/index.ts`) send the first `auth` frame from M1, fed by a local link that the stack setup (`local-stack.sh`, `e2e-kind.sh`, Playwright global setup) mints with `auth local-link` and redeems at `/auth/local`; `createLocalAuth` returns that token until M3 replaces it with `httpAuth.ts` (removes `ApiOptions.role` and the Owner default; `ApiOptions` takes an `Authenticator`; existing tests get a test authenticator helper). The local-stack and Helm `ci/*.yaml` set a signing key and mint a link so existing suites (Playwright stack, kind) keep running.
E2E (`micold-e2e` suite `auth`, run by `e2e-kind.sh` after `link`): socket with no frame / garbage / expired / unknown-key / malformed token is refused and no frame carrying data arrives; the same socket is accepted after `auth local-link` + `POST /auth/local` + first frame; the link fails on reuse; refresh rotates and the old cookie then revokes its family; role change and user removal reach an open socket through a test-only hook in the daemon (`AUTH_TEST_CONTROL`: cargo feature `auth-test-control` of `micold-daemon`, plus env var `MICOLD_AUTH_TEST_CONTROL=<loopback addr>`; built into the `:dev` image only, never the release image) that mutates the store and publishes `AuthEvents` like the M4 operations will, so the cache is invalidated and SC-006 (next message) is not racy; fresh data dir: the first `/auth/local` redemption creates the local owner. Pre-M1 this fails because every socket is served as Owner.
Exit: SC-001 route enumeration green; existing suites pass with the test authenticator.

**M2 — Provider sign-in, invites, bootstrap** (FR-004, 005, 009..011, 013, 017, 021, 024, SC-002 server side, 003, 004; US2, US3, US4)
Deliver `flow.rs`, `signin.rs::decide`, `idp.rs`, `/auth/start`, `/auth/callback`, `/auth/token`, bootstrap start-up and the `bootstrap-code` command (without `--reset` relax, which is M4), rate limiting wired, audit entries, fake IdP crate pieces and manifest.
E2E (suite `auth`, same cluster plus `fake-idp.yaml`, driven with an HTTP client playing the browser): invited GitHub identity and invited Google identity (email rule both ways) sign in end to end; uninvited leaves zero rows and one refusal audit entry; tampered state, replayed code, wrong verifier, unlisted redirect URI refuse; provider timeout and malformed JSON refuse with nothing stored; 20 concurrent invite redeems and 20 bootstrap attempts give one success; burst is throttled with `Retry-After` while another key is not. Pre-M2 `/auth/start` does not exist.

**M3 — Web client sign-in** (FR-004 client side, 007, 022, 023; SC-002)
Deliver `httpAuth.ts`, silent refresh, session loss, route restore, mock outcomes, sign-in screen changes, i18n (keys below), `RealOrchestratorApi` first frame and reconnect, `local-stack.sh` process mode starts the fake IdP and an orchestrator with auth, a seeded invite.
E2E: Playwright `signin.spec.ts` in Chromium, Firefox, WebKit: only the configured providers' buttons; GitHub flow lands signed in on the requested route; Google flow likewise; uninvited identity sees the translated refusal; cancel at the fake shows the cancelled message with retry; a reload restores the session from the cookie while `localStorage`, `sessionStorage` (after completion) and `document.cookie` hold no token. Pre-M3 the stack has no sign-in buttons for real providers.
jest: per list above. New i18n keys (en and pl, same change): `signin.uninvited`, `signin.rateLimited`, `signin.expired`, `signin.removed`, `signin.redirecting`, `signin.completing`, `signin.invalidInvite`.

**M4 — Operations, config check, secrets, docs** (FR-012, 013 reset, 018, 019, 020, 021; SC-005, 007, 008; US3-6, US4-5, US7)
Deliver the owner WS messages and generated types, last-owner rule, link/unlink flow (purpose `link`), `bootstrap-code --reset`, `config check`, secret scan helper, user guide and `docs/development/auth.md`, Helm `ci/auth.yaml` wiring.
E2E: invite created over the socket and redeemed through the fake IdP; role change and removal over the socket cut sockets and refresh within 2 s; last owner cannot be removed or demoted; link a second provider while signed in, a second sign-in via it works, an identity owned by another user is refused; `bootstrap-code --reset` allowed with no owner (incl. consumed/expired) and refused with one; `config check` reports every seeded fault with its key and a non-loopback bind without a provider refuses to start (kind: pod never Ready, log names the key, like `refusal`); SC-007 secret scan: every secret value the run used is searched for in pod logs (the scan excludes only the one `BOOTSTRAP-CODE-ONCE` line, and asserts there is exactly one such line and none after an owner exists; the e2e itself bootstraps with a code from a mounted Secret file, which is not logged and so is scanned like every other secret), API error bodies, audit rows and a DB dump, zero hits. Pre-M4 none of the operations exist.

## Complexity Tracking

None.
