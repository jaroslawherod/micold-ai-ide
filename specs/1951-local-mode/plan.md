# Implementation Plan: Local mode (orchestrator serves the web client on loopback)

**Branch**: `feat/1951_triage-local-mode` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/1951-local-mode/spec.md`

## Summary

`micold-daemon orchestrator --serve-web` turns the existing client API listener (`/api/ws` plus
`/auth/*`, #1732/#1733) into a self-contained local mode: loopback-only bind on a fixed default
port, the web export served from the same origin, its own origin allowed without configuration, a
one-time link printed only to a terminal, `orchestrator local link|reset` commands that reach the
running process over its owner-only Unix socket, a per-origin binding that makes a replayed cookie
useless to another loopback port, and `orchestrator local install-unit|remove-unit` for a systemd
user unit. Storage is the default SQLite store (#1948).

**What #1733 already built and this plan reuses, unchanged unless listed in "Changes to #1733 code"**
(research R1):

| Piece | Where |
|---|---|
| Link token create/redeem, hash-only, one-time, 10-minute TTL (`LOCAL_LINK_TTL_SECS`) | `micold_core::orchestrator::signin::{create_local_link, TokenIssuer::redeem_local_link}`, `AuthStore::{create_local_link, redeem_local_link}` |
| `local_links` table (SQLite + Postgres) | `crates/micold-daemon/migrations/*/0010_local_links.sql`, `db/auth.rs` |
| `POST /auth/local` (loopback only; first redeem creates the local owner), audit `local_link_redeem` | `crates/micold-daemon/src/orchestrator/auth_http.rs` |
| Refresh cookie without `Secure` on plain-http loopback with no provider (WebKit) | `AuthHttp::secure_cookie` |
| Access token in the first WS frame, socket closes 4401 at expiry, `AuthEvent::Removed` closes a user's sockets | `ws.rs`, `authn.rs` |
| Refresh family revocation | `AuthStore::revoke_refresh_for`, `revoke_family` |
| Client: `?link=` moved to the sign-in page and redeemed there; `localNoLink`/`localLinkUsed` page | `apps/client/src/auth/guard.ts`, `apps/client/app/sign-in.tsx` |
| Offline `orchestrator auth local-link` (prints the bare token) | `auth_cli.rs` (kept for `local-stack`; not the FR-011 link command) |
| Non-loopback bind without a provider refused | `config.rs` (FR-016 of #1733) |

## Technical Context

**Language/Version**: Rust (workspace toolchain), TypeScript (Expo web client)

**Primary Dependencies**: tokio, sqlx (SQLite), serde_json; the hand-written HTTP of `http_min.rs`
(no new HTTP framework); `std::io::IsTerminal`; `systemctl --user` invoked as a process

**Storage**: SQLite in the orchestrator's data directory through #1948's store traits; one new
migration `0013_local_binding.sql` (SQLite and Postgres, kept in step)

**Testing**: `cargo test` (unit in `auth_http.rs`, `config.rs`, new `local.rs`/`web.rs`, the store suite `tests/orchestrator/store_suite.rs`;
integration in `crates/micold-daemon/tests/orchestrator/`), Playwright on Chromium, Firefox and
WebKit (`mise run client-e2e-stack`); the unit file in `local.rs` tests with a fake `systemctl`

**Target Platform**: Linux (systemd user manager for the unit; the rest is portable)

**Project Type**: daemon binary mode + web client

**Performance Goals**: revocation closes connections within 5 s (SC-007); static files served from
disk without caching layers

**Constraints**: no secret in any log, error, audit or stored record (SC-004); no new listener,
port or state directory beyond the existing client API listener and data directory

**Scale/Scope**: one owner, one machine

## Constitution Check

- [x] **I. Test-First**: every requirement maps to a test layer in *Test strategy* and is driven
  red-green in tasks; e2e for SC-005 on three engines.
- [x] **II. Multi-Session**: no session state changes; local mode only gates and serves.
- [x] **III. Worktree Integration**: untouched.
- [x] **IV. Local-First Storage**: the point of the feature: SQLite, loopback, no provider, no
  external service; a configured Postgres `database` with `--serve-web` is refused (R4).
- [x] **V. TS client, Rust core**: the client still talks only to the orchestrator API; the binding
  header is added to the existing generated auth client code.
- [x] **VI. Linux daemons, web reach**: cookie attributes reuse #1733's per-engine rule; the binding
  uses `localStorage`, available on all three engines on `http://127.0.0.1`; CI e2e covers all three.
- [x] **VII. Documentation**: `docs/daemon.md` packaging statement (FR-019) and a local-mode user
  guide page (FR-020) in the same change.
- [x] **VIII. UI foundation**: the local-access page reuses #1733's sign-in page and its text
  primitives; only strings change.

Post-design re-check: PASS, no deviations.

## Project Structure

### Documentation (this feature)

```text
specs/1951-local-mode/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/local-mode.md
└── tasks.md            (tasks unit)
```

### Source Code

```text
crates/micold-daemon/src/orchestrator/
├── config.rs        --serve-web, --web-dir; default 127.0.0.1:8737; loopback/database checks; own origin
├── web.rs           NEW: static bundle + SPA fallback on the client API listener
├── local.rs         NEW: `LocalAccess` (link issue, reset), `local` CLI, unit install
├── auth_http.rs     /auth/local returns a binding, audits typed refusals; /auth/refresh checks binding
├── authn.rs         authenticate refuses tokens issued before sessions_valid_after
├── link.rs          serve_connection takes the peer uid; LocalControl dispatch to LocalAccess
├── ws.rs            route non-/api, non-/auth GETs to web.rs in local mode; coalesced refusal audit
└── mod.rs           start-up: discard pending links, bind, print link or hint; peer uid at accept
crates/micold-core/src/
├── orchestrator/auth.rs    AuthStore: discard_pending_local_links, binding hash, sessions_valid_after
├── orchestrator/signin.rs  typed redeem refusal; binding issue and check
└── orchestrator/announce.rs FirstFrame::LocalControl
crates/micold-daemon/migrations/{sqlite,postgres}/0013_local_binding.sql
packages/protocol/src/real/{index.ts,tokenSession.ts,localAuth.ts,httpAuth.ts}   URL from location, binding
apps/client/app/sign-in.tsx, apps/client/src/i18n/{en,pl}.json
docs/daemon.md, docs/user-guide/local-mode.md (NEW)
```

**Structure Decision**: two new daemon modules (`web.rs`, `local.rs`) beside the existing
orchestrator modules; everything else is an extension of #1733's code paths, not a parallel one.

## Changes to #1733 code (and why)

1. `AuthStore::discard_pending_local_links(at)`: new; marks unused links `superseded_at`. Local-mode
   start and every link-command issue call it first, so a restart (FR-010) and a new link
   (FR-011 a) leave at most one unused link. Redeem refuses superseded links.
2. `TokenIssuer::redeem_local_link` returns a typed refusal reason (`Unknown`, `Used`, `Expired`,
   `Superseded`); `auth_http.rs` audits it as `local_link_refused {reason}` (still one generic reply)
   and its refusal log text names the `local link` command.
3. Refresh family gains `binding_hash` (R3): `/auth/local` always returns a `binding` secret once;
   `/auth/refresh` and `/auth/logout` for a bound family require header `X-Micold-Binding`; in
   local mode an unbound family is refused too. Provider families outside local mode are unaffected.
4. `users.sessions_valid_after` (R2): set by `local reset`; `TokenAuthenticator::authenticate`
   refuses an access token whose `iat` (already issued, `token.rs`) is at or before it.
5. `FirstFrame::LocalControl` in `micold_core` `announce.rs`; the accept loop in `mod.rs` passes
   the peer uid into `link::serve_connection`; a `LocalAccess` handle in `Shared` (R2).
6. `ws.rs`: in local mode a path that is neither `/api/ws` nor `/auth/*` goes to `web.rs` instead of
   404.
7. Client: the web build derives API and auth URLs from `window.location` when
   `EXPO_PUBLIC_ORCHESTRATOR_URL` is unset (R5); the token session keeps and sends the binding (R3).

## Test strategy

| Requirement | Layer | Where |
|---|---|---|
| FR-001, FR-002, FR-003, FR-006 | daemon unit (config parsing, refusals) | `config.rs` tests |
| FR-004, FR-007 | daemon unit (path containment, SPA fallback, 405, headers) + integration (served over the listener) | `web.rs` tests, `tests/orchestrator/local_mode.rs` (new) |
| FR-005 | integration: own origin accepted, foreign refused, no `--allow-origin` | `tests/orchestrator/local_mode.rs` |
| FR-008 | integration: child process with a pty vs a pipe; output has link vs hint only | `tests/orchestrator/local_mode.rs` |
| FR-009, SC-004 | integration: grep captured logs, audit rows and DB for the secrets | `tests/orchestrator/local_mode.rs` |
| FR-010, SC-003 | core unit (supersede, typed reasons, concurrent redeem) + SQL store tests | `signin.rs`, `tests/orchestrator/store_suite.rs` |
| FR-011 | integration over the Unix socket: link, reset, refused without local mode, CLI exit 1 with no orchestrator | `tests/orchestrator/local_mode.rs` |
| FR-012 | existing #1733 tests + binding in the 200 body | `auth_http.rs` tests |
| FR-013, SC-002 | `auth_http.rs` unit (bound, unbound, wrong binding) + integration replay from another port | `auth_http.rs`, `tests/orchestrator/local_mode.rs` |
| FR-014, FR-015, SC-006, SC-007 | integration: reset closes within 5 s, old access token refused, restart keeps a session | `tests/orchestrator/ws_auth.rs` |
| FR-016 | unit: coalescer by reason and minute; integration audit rows | coalescer tests, `local_mode.rs` |
| FR-017, SC-005 | client unit (URL from location, binding storage) + Playwright on Chromium, Firefox, WebKit against `--serve-web` | `packages/protocol` tests, `apps/client/e2e` (`mise run client-e2e-stack`) |
| FR-018 | unit test with a fake `systemctl` on `PATH` and a temp `XDG_CONFIG_HOME` | `local.rs` tests |
| FR-019, FR-020 | docs check in the gate | `docs/daemon.md`, `docs/user-guide/local-mode.md` |
| SC-001 | quickstart steps 1-2 (manual) | quickstart.md |

## Complexity Tracking

None.
