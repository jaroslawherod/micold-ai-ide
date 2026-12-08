# Research: Local mode (#1951)

## R1. What #1733 delivered, and the split

- **Decision**: reuse #1733's link primitives, `/auth/local`, cookie rule, WS first-frame auth,
  revocation events and client `?link=` redemption as listed in plan.md; #1951 adds only start-up
  printing, supersede/restart invalidation, the link/reset commands, same-origin serving, the
  per-origin binding, the unit, and strings.
- **Rationale**: #1733 is merged (`signin.rs`, `auth_http.rs`, `db/auth.rs`, migration 0010,
  `sign-in.tsx`). Its spec FR-015 hands "printing it at `--serve-web` start, serving the page and
  the client-side exchange" to #1951; the client-side exchange already exists, so #1951 only points
  its text at the new link command.
- **TTL**: the link lives 10 minutes (`LOCAL_LINK_TTL_SECS = 600`), #1733's value. The spec's
  FR-010 is aligned to it rather than adding a second TTL.
- **Not reused**: the offline `orchestrator auth local-link` stays for `local-stack`; it neither
  checks a running orchestrator nor supersedes, so it is not the FR-011 link command.

## R2. Link and reset commands: through the running process

- **Decision**: `micold-daemon orchestrator local link` and `... local reset` connect to the
  orchestrator's Unix socket (the endpoint `--socket`/`--data-dir` resolve, as today) and send a
  new first frame `FirstFrame::LocalControl(LocalControl::{Link, Reset})`, added to
  `micold_core` `announce.rs` beside `Announcement` and `Query` and carried in the existing u32
  length-delimited preamble (`link.rs` codec, `decode_first_frame`). The accept loop in
  `orchestrator/mod.rs` reads the peer's uid (`UnixStream::peer_cred`) at accept and passes it into
  `link::serve_connection`; the control handler answers only when local mode is on and that uid
  equals the process's own, otherwise it replies `refused` and closes. Local mode is Linux-only
  (Constitution VI); on the non-Unix `interprocess` listener path (`singleton.rs`) the peer uid is
  unknown and `LocalControl` is always refused. No socket or a refusal: the command prints "no
  local-mode orchestrator is running at <socket>" and exits 1.
- **Reaching auth from the socket side**: in local mode `run_with_api` puts a `LocalAccess` handle
  (the `AuthStore`, the `TokenIssuer`, the API address, and the sender of the `AuthEvent` broadcast
  the API's `TokenAuthenticator` publishes on) into the link side's `Shared`; without
  `--serve-web` it is `None`.
- `link`: `discard_pending_local_links`, then `create_local_link`, audit `local_link_create`,
  reply `{"url": "http://<addr>/?link=<token>"}`; the CLI prints the URL alone on stdout.
- `reset`: set the owner's `sessions_valid_after` to now, `revoke_refresh_for(owner)`, publish
  `AuthEvent::Removed(owner)` (closes every socket at once, SC-007), audit `local_reset`.
  `TokenAuthenticator::authenticate` (`authn.rs`) refuses an access token whose `iat` is at or before the
  user's `sessions_valid_after`, so a token issued before the reset cannot reopen `/api/ws` during
  its remaining 15 minutes (FR-011 b, FR-014). Access tokens already carry `iat` in whole seconds
  (`crates/micold-core/src/orchestrator/token.rs`); a token issued in the reset's own second is
  refused too, so a sign-in right after a reset may need a second attempt a second later.
- **Alternatives**: a new HTTP route on the API listener (reachable by every local user; rejected);
  offline store writes plus polling (misses the 5 s bound); removing the owner on reset (loses the
  owner's identity links and audit attribution; rejected); a token deny-list of every issued access
  token (unbounded state; rejected).
- **Rationale**: reset must reach live sockets within 5 s, which an offline store write cannot do
  (access tokens live 15 min). The socket already exists, is single-instance, and lives in the
  owner's data directory; the uid check makes "same OS user only" explicit.
- **Alternatives**: a new HTTP route on the API listener (reachable by every local user; rejected);
  offline store writes plus polling (misses the 5 s bound).

## R3. Cookie replay by another loopback port (FR-013)

- **Decision**: a per-origin binding. `/auth/local` in local mode generates a 256-bit `binding`
  secret, stores its hash on the refresh family, returns it once in the JSON body. The client keeps
  it in `localStorage` (scoped to scheme+host+port, so a page on another port cannot read it) and
  sends it as `X-Micold-Binding` on `/auth/refresh` and `/auth/logout`. A family with a binding
  refuses those calls without a matching header (401, audited `refresh_refused`, reason
  `binding`). Rotation keeps the binding (same family). In local mode a family with **no**
  binding (one redeemed without `--serve-web` on the same data directory, or before the upgrade)
  is refused too: in local mode a cookie alone never refreshes, and the user takes a new link.
  `/auth/local` always issues a binding, in and out of local mode, so the local-stack flow gains
  it as well.
- **Client**: `packages/protocol/src/real/tokenSession.ts` / `localAuth.ts` keep the binding and
  send it; `httpAuth.ts` adds the header.
- **Rationale**: cookies are not port-scoped, `Origin` can be forged by a non-browser replayer, and
  `__Host-`/`Secure` are unavailable on plain-http loopback for WebKit. Web storage is
  origin-scoped on all three engines. The binding alone is useless without the HttpOnly cookie, and
  it is not an access token, so #1733's "access token never in storage" rule holds.
- **Alternatives**: port in the cookie name (still sent to every port; rejected); access token in
  `sessionStorage` (breaks new tabs, violates #1733 FR-007); TLS on loopback (certificate trust
  burden; rejected).

## R4. Start-up, bind and storage

- **Decision**: `--serve-web` sets `api_addr` to `127.0.0.1:8737` when `--api-addr`/env is unset;
  a non-loopback address with `--serve-web` is refused naming both; `::1` is accepted as loopback.
  A configured non-SQLite `database` with `--serve-web` is refused (FR-003). Exactly the own origin
  `http://<bound addr>` is added to the allow-list (not `localhost`: FR-005 says exactly its own
  origin, and the cookie and binding would not carry across hosts); extra `--allow-origin` values
  still apply (FR-005). Port 8737 avoids the local-stack ports 8730/8731. A taken port fails with
  the address (existing bind error path).
- **Alternatives**: an ephemeral port (breaks bookmarks, FR-002; rejected); reusing 8731 (clashes
  with a running local stack; rejected); IPv4 only (`::1` costs nothing and some hosts resolve
  loopback to it; kept as an explicit opt-in through `--api-addr`, never the default).
- At start: `discard_pending_local_links` (FR-010 restart rule). Then, if
  `std::io::stdout().is_terminal()`, create a link and print `Open http://<addr>/?link=<token>`
  once; else print `local mode ready on http://<addr>; run "micold-daemon orchestrator local link"
  for a sign-in link` (FR-008). The token never goes through `tracing`.

## R5. Serving the bundle (FR-004, FR-006, FR-007)

- **Decision**: `--web-dir DIR` / `MICOLD_WEB_DIR`, default `<exe dir>/../share/micold/web`;
  start fails unless `<dir>/index.html` is readable, naming the path. `web.rs` serves `GET`/`HEAD`
  for paths outside `/api/` and `/auth/`: the decoded path is joined to the canonical web dir and
  must stay inside it (no `..`, no symlink escape); an existing file is served with its content type
  by extension; anything else gets `index.html` (SPA fallback); other methods 405. Headers:
  `Cache-Control: no-cache` for `index.html`, long-lived for hashed `_expo/static/*`,
  `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer` (keeps `?link=` out of
  referrers). No application data in the bundle.
- **Same-origin API URL**: today `createRealApi` defaults to `ws://127.0.0.1:8730/api/ws`
  (`packages/protocol/src/real/index.ts`) or `EXPO_PUBLIC_ORCHESTRATOR_URL`, fixed at export time.
  The web build instead derives the API and auth URLs from `window.location` (`ws[s]://<host>/api/ws`,
  `<origin>/auth/…`) when `EXPO_PUBLIC_ORCHESTRATOR_URL` is unset; the native build keeps the
  default. So one export works on any `--api-addr` (FR-004, SC-001).
- **Alternatives**: embedding the bundle in the binary (bigger binary, rebuild per client change;
  rejected for now); injecting the URL into `index.html` at serve time (rewrites a hashed asset's
  host page, needs a template marker; rejected for the simpler location rule).

## R6. Refusal audit coalescing (FR-016)

- **Decision**: refused WS opens and refused `/auth/*` calls go through one in-memory coalescer keyed
  by `(reason, minute)`; on the minute change (or shutdown) it writes one audit entry
  `api_refused {reason, count}`. Link create/exchange/refusal and reset are written directly.
  The `/auth/local` refusal reason stays audit-only; the reply stays the one generic error the client
  renders as `localLinkUsed` (FR-010). Today `TokenIssuer::redeem_local_link` folds every store
  refusal into one `Refusal::Refused` and `auth_http.rs` drops it; it gains a typed reason
  (`Unknown`, `Used`, `Expired`, `Superseded`) carried to `local_link_refused {reason}`, and the
  refusal log text there stops naming `mise run local-stack-link` alone.
- **Alternatives**: one audit row per refusal (a local flood fills the audit table; rejected);
  dropping refusals from the audit (loses the FR-016 record; rejected); a fixed-size ring buffer
  (loses counts; rejected).

## R7. Systemd user unit (FR-018)

- **Decision**: `orchestrator local install-unit` writes
  `$XDG_CONFIG_HOME/systemd/user/micold-orchestrator.service` (`ExecStart=<absolute current exe>
  orchestrator --serve-web`, `Restart=on-failure`, `WantedBy=default.target`), then runs
  `systemctl --user daemon-reload` and `enable --now`. `remove-unit` runs `disable --now`, deletes
  the file, reloads. No package step writes it. Under the unit stdout is not a TTY, so no link
  reaches the journal (US3-6).
- **Alternatives**: `systemd-run --user` transient units (do not start on login; rejected); an XDG
  autostart `.desktop` file (graphical sessions only, no restart on failure; rejected); shipping the
  unit in the package (violates FR-018 and `docs/daemon.md`'s packaging rule; rejected).

## R8. Client (FR-017)

- **Decision**: no new page. #1733's sign-in page already shows the local-access text when no
  provider is configured; its `signin.localNoLink`/`localLinkUsed` strings are changed to name
  `micold-daemon orchestrator local link` (and keep the `mise run local-stack-link` hint for the dev
  stack). The auth client stores the `binding` from `/auth/local` and sends it on refresh/logout,
  and clears it on logout or a refused refresh.
- **Alternatives**: a separate local-access route (duplicates #1733's page and its redemption;
  rejected); a `mode` field on `/auth/providers` (changes its array shape for one string; rejected).
