# Authentication of the client API (#1733, milestones M1 to M4)

Every request to the orchestrator's client API (`/api/ws` and `/auth/*`) is authenticated. The
design is `specs/1733-always-authenticated-access/`; this page lists what exists and where.

| Piece | Where |
|---|---|
| Access token (EdDSA JWS, key set, kid rotation) | `crates/micold-core/src/orchestrator/token.rs` |
| Token issuing, refresh rotation, logout, local link redemption | `crates/micold-core/src/orchestrator/signin.rs` |
| Local links and refresh families in the store | `AuthStore` (`auth.rs`, `db/auth.rs`, migration `0010_local_links.sql`) |
| `Secret<T>`, the sliding-window limiter | `redact.rs`, `ratelimit.rs` |
| Socket first frame, per-message revalidation, `AuthEvent` | `crates/micold-daemon/src/orchestrator/authn.rs`, `ws.rs` |
| `/auth/providers`, `/refresh`, `/logout`, `/local`, CORS | `auth_http.rs` (route table `ROUTES`), `http_min.rs` |
| `[auth]` settings, bind rule, signing key file | `config.rs` |
| Offline `auth local-link` and `auth bootstrap-code` commands | `auth_cli.rs` |
| Sign-in decision (`decide`), bootstrap arming, invite creation | `signin.rs` |
| Unfinished sign-ins and one-time `auth_code`s (memory, bounded), PKCE | `flow.rs` |
| Atomic invite and bootstrap claims (`redeem_invite_creating`, `consume_bootstrap_creating_owner`) | `AuthStore` (`auth.rs`, `db/auth.rs`) |
| GitHub and Google clients, ID-token checks, RS256 JWKS verify | `crates/micold-daemon/src/orchestrator/idp.rs` |
| `/auth/start`, `/auth/callback`, `/auth/token`, rate limiting | `auth_http.rs` |
| Fake identity provider, the browser-playing test client | `crates/micold-e2e/src/fake_idp.rs`, `signin.rs` |
| Owner operations (invite, role, removal, link, unlink, bootstrap reset), each audited | `crates/micold-core/src/orchestrator/users.rs` |
| Last owner, last identity, bootstrap reset in the store (`set_role_keeping_owner`, `remove_user_keeping_owner`, `unlink_identity`, `reset_bootstrap`) | `AuthStore` (`auth.rs`, `db/auth.rs`) |
| The four owner-only socket requests and their `AuthEvent`s | `user_ops.rs`, `ws.rs` (`user_ops`), `authz::may_manage_users` |
| `POST /auth/link/start` and the `link` callback | `auth_http.rs` (`link_start`, `finish_link`), `flow.rs` (`Purpose::Link`) |
| `auth bootstrap-code --reset`, `config check`, the start-up validator | `auth_cli.rs`, `auth_check.rs` |
| Secret scan (SC-007) | `crates/micold-e2e/src/secret_scan.rs` |

Rules to keep:

- A socket cannot exist without a `Principal`; there is no default role. `ApiOptions.authenticator`
  is `None` only in tests that do not serve sockets: a listener without one refuses every socket.
- An orchestrator bound to a non-loopback `--api-addr` refuses to start without a sign-in provider
  (`auth.providers`). `--ops-addr` is not covered by the rule.
- `/auth/local` exists on a loopback bind only. It never sees a plain token: only its hash is stored.
- Nothing logs a token, a cookie or a key; only key ids appear in logs.

## The sign-in flow (M2)

1. `POST /auth/start {provider, redirect_uri, code_challenge, invite?}`: the redirect URI must be on
   `auth.redirect_uris` (exact match) before anything else happens. The orchestrator keeps a
   `SignInFlow` under a random `state` (10 min), makes its own PKCE verifier and Google `nonce`, and
   answers the provider's authorize URL. `invite` carries an invite token or the bootstrap code;
   only its hash is kept.
2. `GET /auth/callback?code&state`: the flow is taken once by its state (unknown, used or expired:
   400, no redirect). The orchestrator exchanges the code with its client secret, reads the identity
   (GitHub `/user` id and primary verified email; Google ID token checked for signature, `iss`,
   `aud`, `exp`, `nonce`), runs `decide`, and redirects to the checked `redirect_uri` with a one-time
   `auth_code` (60 s) or `error=refused|cancelled|failed`.
3. `POST /auth/token {auth_code, code_verifier}`: the code is taken once and the verifier must match
   the client's challenge; the reply is the same as `/auth/local` (token and refresh cookie).

`decide` reads before it writes: an existing identity signs in; else the presented value is tried as
the bootstrap code (unspent, under 24 h old, no owner yet), then as an invite (pending, unexpired,
and the email rule). Only when every check passed does one store transaction claim it, create the
user and link the identity; a loser of a race gets `ClaimError::AlreadyRedeemed` and nothing is
written. Every outcome writes one audit entry (`signin` or `signin_refused`), never the presented
value.

Rate limiting counts each of `/auth/start`, `/auth/callback` and `/auth/token` per client address
(one window per route, so one sign-in is one attempt on each) and the account (`provider:subject`)
at the callback. `/auth/refresh`, `/auth/logout` and `/auth/local` are not counted: their
credentials are 256-bit random values. The client address is the peer, or the last
`X-Forwarded-For` entry when the peer is in `auth.trusted_proxies`.

A configured provider keeps `Secure` on the refresh cookie even on a loopback listener over plain
http (D-M1-cookie-scope), except in a daemon built with `auth-test-control` that has
`MICOLD_AUTH_TEST_CONTROL` set (the web e2e stack): Playwright's WebKit keeps no `Secure` cookie from
`http://127.0.0.1`. The bootstrap code is armed at start-up only when a provider is configured.

## Tests

- `cargo test -p micold-core orchestrator::` (token, limiter, redaction, local link, refresh).
- `cargo test -p micold-daemon --lib orchestrator::` and `--test orchestrator ws_auth` (adapters over
  in-process sockets; the route-table test enumerates every `/auth/*` route).
- `crates/micold-e2e/tests/auth` (kind, `scripts/e2e/e2e-kind.sh`): a real socket without a token is
  closed; link, refresh and rotation; role change and removal through `AUTH_TEST_CONTROL`; the first
  link on an empty loopback install creates the owner (`scripts/e2e/e2e-fresh-release.sh`).
- `--test orchestrator ws_signin` (M2): provider sign-in end to end against the fake identity
  provider in the test process: invites, the email rule, refusals, tampering, provider failures,
  20-way invite and bootstrap races, rate limiting. `store_suite` runs the claim methods on SQLite.
- `crates/micold-e2e/tests/auth/signin.rs` (kind, M2): the same against the provider sign-in release
  (`scripts/e2e/e2e-signin-release.sh`, `deploy/environments/e2e/signin.yaml`, `deploy/e2e/fake-idp/`), including the
  generated (`BOOTSTRAP-CODE-ONCE`) and Secret-file bootstrap codes.
- `--test orchestrator ws_users` (M4): the owner operations over a real socket against the fake
  identity provider: invite and redeem, role change on the next message, removal cutting sockets and
  refresh within 2 s, last owner, link and unlink, the secret scan over replies and audit rows.
  `store_suite` runs the guarded store calls on memory and SQLite, including 20 rounds of two owners
  demoting each other at once. `cargo test -p micold-daemon --lib orchestrator::auth_check` covers
  `config check`.
- `crates/micold-e2e/tests/auth/ops.rs` (kind, M4): the same against the provider sign-in release,
  plus `bootstrap-code --reset` and `config check` run in the pod, the bind-rule release
  (`scripts/e2e/e2e-bindrule-release.sh`: every pod address and no provider; the pod is never Ready and
  its log names `auth.providers`), and the secret scan of pod logs (all but the one
  `BOOTSTRAP-CODE-ONCE` line), API error bodies, audit rows and a database dump.
- On a pull request the kind suite runs only the five tests that need the real deployment: one provider sign-in, the
  bootstrap code from a mounted Secret, the refused non-loopback bind, the secret scan and the reinstalled release. The
  other twenty run in the full set; `scripts/ci/ci-kind-checks.txt` names the cluster-free twin of each, the seeded fault and
  how the twin failed (#2850).
- Jest: `packages/protocol/tests/real/socketAuth.test.ts`, `tests/real/users.test.ts` (the four
  operations on the real client and the mock's rules).

## `AUTH_TEST_CONTROL`

The `auth-test-control` cargo feature of `micold-daemon` adds a loopback endpoint that changes a
user's role (`POST /users/<id>/role`, body `owner|operator|viewer`) or removes a user
(`POST /users/<id>/remove`) and publishes the matching `AuthEvent`, as the owner operations of M4
do. M2 adds `POST /invites` (`{role, email?, ttl_seconds?}` -> `{token}`, through the same
`signin::create_invite` M4 uses) and reads for the suites: `GET /users`,
`GET /identities/<provider>/<subject>`, `GET /audit/<action>`; M4 adds `GET /audit` (every row) and
`GET /dump` (the printable text of the database file and its write-ahead log) for the secret scan.
The owner operations of M4 are the real socket requests; the hook's `/users` writes remain for
tests that need no owner. It is on only when the environment variable `MICOLD_AUTH_TEST_CONTROL=<loopback address>` is
set. The e2e image is built with `--build-arg CARGO_FEATURES=auth-test-control`
(`scripts/e2e/e2e-kind.sh`); `scripts/local-stack/local-stack.sh` builds the daemon with the feature. The release
image has neither.

## Existing suites

`scripts/local-stack/local-stack.sh` exports `MICOLD_STACK_DATA_DIR`; the Playwright stack specs import
`test` from `apps/client/e2e/stack/fixtures.ts`, which mints a link for each page (links are single
use). The kind suites mint one per socket with `Cluster::sign_in`.

## The kind-mode local stack

`mise run local-stack` (kind) runs the orchestrator with Postgres state, so a link is made inside the
pod: `scripts/local-stack/local-stack-link.sh` runs `micold-daemon orchestrator auth local-link --data-dir
/var/lib/micold --config /etc/micold/daemon.toml` there and prints the token. The stack prints the
`web client` URL with a one-time link in it (`http://127.0.0.1:8731/?link=<token>`): open that line, not the bare address. `mise run local-stack-link` prints a fresh URL;
`scripts/local-stack/local-stack-link.sh` alone prints the token. Opening the bare address shows "no sign-in
link" guidance, and a used or expired link says so; a network or server failure reads as a failed sign-in (#2270).
The orchestrator logs a refused local link and a refused `Origin`. `scripts/local-stack/local-stack-probe.sh`, `local-stack-session-probe.sh` and
`local-stack-doctor.sh` sign in through `scripts/local-stack/local-stack-signin.mjs` (mint a link with
`MICOLD_LOCAL_LINK_CMD`, redeem it at `POST /auth/local`, send the `auth` frame first).
