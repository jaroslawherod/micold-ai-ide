# Authentication of the client API (#1733, milestone M1)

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
| Offline `auth local-link` command | `auth_cli.rs` |

Rules to keep:

- A socket cannot exist without a `Principal`; there is no default role. `ApiOptions.authenticator`
  is `None` only in tests that do not serve sockets: a listener without one refuses every socket.
- An orchestrator bound to a non-loopback `--api-addr` refuses to start without a sign-in provider
  (`auth.providers`). `--ops-addr` is not covered by the rule.
- `/auth/local` exists on a loopback bind only. It never sees a plain token: only its hash is stored.
- Nothing logs a token, a cookie or a key; only key ids appear in logs.

## Tests

- `cargo test -p micold-core orchestrator::` (token, limiter, redaction, local link, refresh).
- `cargo test -p micold-daemon --lib orchestrator::` and `--test orchestrator ws_auth` (adapters over
  in-process sockets; the route-table test enumerates every `/auth/*` route).
- `crates/micold-e2e/tests/auth` (kind, `scripts/e2e-kind.sh`): a real socket without a token is
  closed; link, refresh and rotation; role change and removal through `AUTH_TEST_CONTROL`; the first
  link on an empty loopback install creates the owner (`scripts/e2e-fresh-release.sh`).
- Jest: `packages/protocol/tests/real/socketAuth.test.ts`.

## `AUTH_TEST_CONTROL`

The `auth-test-control` cargo feature of `micold-daemon` adds a loopback endpoint that changes a
user's role (`POST /users/<id>/role`, body `owner|operator|viewer`) or removes a user
(`POST /users/<id>/remove`) and publishes the matching `AuthEvent`, as the owner operations of M4
will. It is on only when the environment variable `MICOLD_AUTH_TEST_CONTROL=<loopback address>` is
set. The e2e image is built with `--build-arg CARGO_FEATURES=auth-test-control`
(`scripts/e2e-kind.sh`); `scripts/local-stack.sh` builds the daemon with the feature. The release
image has neither.

## Existing suites

`scripts/local-stack.sh` exports `MICOLD_STACK_DATA_DIR`; the Playwright stack specs import
`test` from `apps/client/e2e/stack/fixtures.ts`, which mints a link for each page (links are single
use). The kind suites mint one per socket with `Cluster::sign_in`.

## The kind-mode local stack

`mise run local-stack` (kind) runs the orchestrator with Postgres state, so a link is made inside the
pod: `scripts/local-stack-link.sh` runs `micold-daemon orchestrator auth local-link --data-dir
/var/lib/micold --config /etc/micold/daemon.toml` there and prints the token. `scripts/local-stack.sh` prints a
one-time web URL (`http://127.0.0.1:8731/?link=<token>`) once the forwards are up; rerun it for
another link. `scripts/local-stack-probe.sh`, `local-stack-session-probe.sh` and
`local-stack-doctor.sh` sign in through `scripts/local-stack-signin.mjs` (mint a link with
`MICOLD_LOCAL_LINK_CMD`, redeem it at `POST /auth/local`, send the `auth` frame first).
