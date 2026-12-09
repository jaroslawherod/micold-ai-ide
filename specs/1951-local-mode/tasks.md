# Tasks: Local mode (orchestrator serves the web client on loopback)

**Input**: Design documents from `specs/1951-local-mode/` (plan.md, spec.md, research.md,
data-model.md, contracts/local-mode.md, quickstart.md)

**Tests**: mandatory (Constitution I). Every test task precedes the code it covers and is run red
before that code is written.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1, US2, US3 from spec.md

Paths: daemon `crates/micold-daemon/src/orchestrator/`, core `crates/micold-core/src/orchestrator/`,
SQL stores `crates/micold-daemon/src/orchestrator/db/auth.rs`, daemon integration tests
`crates/micold-daemon/tests/orchestrator/` (modules registered in `main.rs`), protocol
`packages/protocol/src/real/` with tests in `packages/protocol/tests/`, client `apps/client/`.

---

## Phase 1: Setup

- [x] T001 Add migration `0013_local_binding.sql` in both `crates/micold-daemon/migrations/sqlite/` and `crates/micold-daemon/migrations/postgres/`, kept in step: `local_links.superseded_at INTEGER NULL`; `users.sessions_valid_after INTEGER NULL`; `refresh_tokens.binding_hash TEXT NULL` ("SHA-256 of the 256-bit binding secret"). Add the matching schema fixtures `crates/micold-daemon/tests/fixtures/orchestrator/{sqlite,postgres}/v0013.sql` as for v0010–v0012 (if main has taken 0013 by then, use the next free number throughout). Run the existing store migration tests (`tests/orchestrator/store_migrations.rs`) green

---

## Phase 2: Foundational (blocking prerequisites)

- [x] T002 [P] Tests first (red): store tests for `AuthStore::discard_pending_local_links(at)` on SQLite and Postgres in the shared store suite `crates/micold-daemon/tests/orchestrator/store_suite.rs` (beside its existing `local_link` cases): it sets `superseded_at = at` on every row with `redeemed_at IS NULL AND superseded_at IS NULL` and on no other row; a redeem of a superseded link fails (redeem requires `superseded_at IS NULL`); clean-up on create deletes superseded rows older than the TTL (600 s)
- [x] T003 Implement `discard_pending_local_links(at)` on `AuthStore` in `crates/micold-core/src/orchestrator/auth.rs` (trait + any in-memory test store) and in `crates/micold-daemon/src/orchestrator/db/auth.rs` (SQLite and Postgres); make the redeem `UPDATE … WHERE redeemed_at IS NULL AND superseded_at IS NULL AND expires_at > now`; T002 green
- [x] T004 [P] Tests first (red) in `crates/micold-daemon/src/orchestrator/config.rs` tests: `--serve-web` turns on local mode (FR-001); with no `--api-addr` the client API address is `127.0.0.1:8737` (FR-002); a non-loopback `--api-addr` with `--serve-web` is refused with a message naming both; a configured Postgres `database` with `--serve-web` is refused (R4, FR-003); a `--web-dir` without a readable `index.html` is refused naming the path looked in (FR-006); `--web-dir` falls back to `MICOLD_WEB_DIR`, then `<exe dir>/../share/micold/web` (research R5 decision); the own origin `http://<addr>` is in the allowed origins without `--allow-origin` (FR-005)
- [x] T005 Implement `--serve-web` and `--web-dir` and the checks of T004 in `crates/micold-daemon/src/orchestrator/config.rs`; T004 green

**Checkpoint**: config and store ready; nothing is served yet.

---

## Phase 3: User Story 1 - Open Micold in the browser on my own machine (P1) 🎯 MVP

**Goal**: `--serve-web` serves the web export from the API's origin on loopback and prints one link
on a terminal; the browser signs in through it as the owner.

**Independent test**: quickstart steps 1, 2 and 7; `local_mode.rs`; the `local-mode` stack e2e on
Chromium, Firefox and WebKit.

### Tests for User Story 1 (mandatory, written first and run red)

- [x] T006 [P] [US1] Unit tests in `crates/micold-daemon/src/orchestrator/web.rs` (new module, tests first): a file under the web dir is served with its content type; `..`, percent-encoded `..` and absolute paths cannot leave the web dir; an unknown client route (`/projects/x`) gets `index.html`; a path under `/api/` or `/auth/` is never served from disk (404 for an unknown API path); `HEAD` sends headers without a body; any other method returns 405; every reply carries `X-Content-Type-Options: nosniff` and `Referrer-Policy: no-referrer` (FR-004, FR-007)
- [x] T007 [P] [US1] Integration tests in new `crates/micold-daemon/tests/orchestrator/local_mode.rs` (add `mod local_mode;` to `main.rs`), against an orchestrator started with `--serve-web --web-dir <temp dir with index.html>`: `GET /` and a deep link return `index.html`; `/api/ws` with `Origin: http://<addr>` passes the origin check and with a foreign origin is refused, with no `--allow-origin` (FR-005); an unauthenticated `/api/ws` is refused before any data (FR-014); a taken port makes start-up exit non-zero naming the address
- [x] T008 [US1] Integration tests in `crates/micold-daemon/tests/orchestrator/local_mode.rs` (after T007, same file) for start-up output (FR-008): stdout on a pty prints exactly one line containing `http://<addr>/?link=<token>` and one `local_links` row exists; stdout on a pipe prints exactly `local mode ready on http://<addr>; run "micold-daemon orchestrator local link" for a sign-in link` and creates no link; after a restart the link printed before the stop is refused (FR-010); the link token appears in no log line (FR-009)
- [x] T009 [P] [US1] Unit tests (red) in `packages/protocol/tests/localMode.test.ts`: with `EXPO_PUBLIC_ORCHESTRATOR_URL` unset the web build derives the API URL (`ws(s)://<host>/api/ws`) and auth URL (`<origin>/auth`) from `window.location`; with it set the configured URL wins (R5)
- [x] T010 [P] [US1] Playwright stack e2e `apps/client/e2e/stack/local-mode.spec.ts` on Chromium, Firefox and WebKit, with a `--serve-web` start of the orchestrator in `scripts/local-stack.sh` (or `apps/client/e2e/stack/stackProcess.ts`) on a port of its own: open a fresh link per engine, the home view loads, no `link=` in the address bar, reload keeps the session, every request goes to the orchestrator's origin (US1 scenarios 2-4, SC-005); runs in `mise run client-e2e-stack`; written now and run red until T013

### Implementation for User Story 1

- [x] T011 [US1] Implement `crates/micold-daemon/src/orchestrator/web.rs` (static files from the web dir, SPA fallback, 405, headers; hand-written HTTP of `http_min.rs`, no new framework); T006 green
- [x] T012 [US1] In `crates/micold-daemon/src/orchestrator/ws.rs` route a local-mode request whose path is neither `/api/ws` nor under `/auth/` to `web.rs`; in `crates/micold-daemon/src/orchestrator/mod.rs` at local-mode start call `discard_pending_local_links`, bind (a taken port exits non-zero naming the address), then on a TTY (`std::io::IsTerminal`) create and print one link, else print the ready line; audit `local_link_create` with source `start` and no secret; T007 and T008 green
- [x] T013 [US1] Implement the URL derivation in `packages/protocol/src/real/index.ts` and `packages/protocol/src/real/httpAuth.ts`; T009 and T010 green
- [x] T014 [US1] User guide `docs/user-guide/local-mode.md` (new): starting local mode, the default address, `--web-dir`, opening the printed link; link it from `docs/SUMMARY.md` and `docs/README.md` (FR-020, part)

**Checkpoint**: US1 works end to end on three engines.

---

## Phase 4: User Story 2 - Nobody else on the machine gets in (P1)

**Goal**: replayed cookies, spent links, foreign origins and forged tokens grant nothing; refusals
are audited by reason and coalesced.

**Independent test**: `local_mode.rs` refusal matrix (SC-002) and secret scan (SC-004); quickstart
step 3.

### Tests for User Story 2 (mandatory, written first and run red)

- [ ] T015 [P] [US2] Core unit tests in `crates/micold-core/src/orchestrator/signin.rs`: `redeem_local_link` returns typed refusals `Unknown`, `Used`, `Expired`, `Superseded`; of N concurrent redeems of one link exactly one succeeds (SC-003); a successful redeem issues a 256-bit binding secret and stores only its SHA-256 as the family's `binding_hash`, copied to each rotated token
- [ ] T016 [P] [US2] Unit tests in `crates/micold-daemon/src/orchestrator/auth_http.rs`: the `/auth/local` 200 body has `"binding":"<secret>"`; `/auth/refresh` and `/auth/logout` of a bound family without `X-Micold-Binding` or with a wrong one return 401 `refused` and rotate nothing, and audit `refresh_refused {reason: binding}`; in local mode an unbound family is refused too; a provider family outside local mode is unaffected; `OPTIONS /auth/*` allows the `X-Micold-Binding` header; in local mode `/auth/*` accepts the own origin without `--allow-origin` and refuses a foreign one (FR-005); a refused redeem audits `local_link_refused {reason}` (`unknown`, `used`, `expired`, `superseded`) with one generic reply and a log line naming the `local link` command (FR-010, FR-013, FR-016)
- [ ] T017 [P] [US2] Unit tests for the refusal coalescer in `crates/micold-daemon/src/orchestrator/ws.rs` tests: refusals with the same reason in one minute give one `api_refused` audit entry with `reason`, `minute` and `count`; a new reason or minute starts a new entry (FR-016)
- [ ] T018 [P] [US2] Integration tests in `crates/micold-daemon/tests/orchestrator/local_mode.rs`: no credentials, forged, expired and revoked access tokens and a foreign origin are each refused before any data (SC-002); a second listener on another loopback port that replays every cookie the browser got, with `Origin: http://<addr>`, gets 401 from `/auth/refresh` (US2-4); captured logs, audit rows and the database contain no link, refresh, binding or access secret (SC-004)
- [ ] T019 [P] [US2] Protocol unit tests (red) in `packages/protocol/tests/localMode.test.ts`: the token session stores the `binding` from `/auth/local` in `localStorage` and sends it as `X-Micold-Binding` on refresh and logout; a 401 `refused` clears it

### Implementation for User Story 2

- [ ] T020 [US2] Implement typed redeem refusal and binding issue/check in `crates/micold-core/src/orchestrator/signin.rs` and `crates/micold-core/src/orchestrator/auth.rs`, with the SQL in `crates/micold-daemon/src/orchestrator/db/auth.rs`; T015 green
- [ ] T021 [US2] Implement the binding reply, header check, typed refusal audit and CORS header in `crates/micold-daemon/src/orchestrator/auth_http.rs`, and the coalesced `api_refused` audit in `crates/micold-daemon/src/orchestrator/ws.rs`; T016, T017, T018 green
- [ ] T022 [US2] Implement binding storage and header in `packages/protocol/src/real/tokenSession.ts`, `localAuth.ts` and `httpAuth.ts`; T019 green; the US1 e2e (T010) and the existing `apps/client/e2e/stack/local-link.spec.ts` over `scripts/local-stack.sh` stay green on three engines
- [ ] T023 [US2] First extend `apps/client/e2e/stack/local-mode.spec.ts` with a spent link and with no session, expecting the local-access page, and run it red; then the local-access page strings in `apps/client/app/sign-in.tsx` and `apps/client/src/i18n/{en,pl}.json`: with no valid session in local mode and for a spent link, name the `micold-daemon orchestrator local link` command and the start-up output, never the provider sign-in (FR-017, US2-2); the extended spec green
- [ ] T024 [US2] `docs/user-guide/local-mode.md`: why loopback still requires a link, and what a spent or expired link shows (FR-020, part)

**Checkpoint**: US1 and US2 hold; local mode is safe to leave running.

---

## Phase 5: User Story 3 - It is there when I log in, and I control who stays signed in (P2)

**Goal**: `local link`, `local reset` over the Unix socket, and `local install-unit|remove-unit`.

**Independent test**: quickstart steps 4-6; `local_mode.rs`, `ws_auth.rs`, `local.rs` tests.

### Tests for User Story 3 (mandatory, written first and run red)

- [ ] T025 [P] [US3] Integration tests in `crates/micold-daemon/tests/orchestrator/local_mode.rs`: `micold-daemon orchestrator local link` prints `http://<addr>/?link=<token>` alone on stdout and an earlier unused link is then refused as superseded (US3-2); `local reset` prints the revoked count; both against an orchestrator without `--serve-web` get `Refused { NotLocalMode }` and exit 1; with no orchestrator running both exit 1 with a clear message (FR-011); a control frame from a peer uid other than the orchestrator's gets `Refused { PeerUid }` (unit test in `link.rs` when a foreign uid cannot be produced in the test)
- [ ] T026 [P] [US3] Integration tests in `crates/micold-daemon/tests/orchestrator/ws_auth.rs`: after `local reset` every open socket of the owner closes within 5 s (SC-007) and an access token whose `iat` is at or before `sessions_valid_after` is refused with 4401; a socket whose access token expires closes within 5 s of the expiry (FR-015, SC-007; #1733's 4401-at-expiry path, asserted here for local mode); after an orchestrator restart an unexpired session refreshes and connects (SC-006, US3-4)
- [ ] T027 [P] [US3] Unit tests in `crates/micold-daemon/src/orchestrator/local.rs` (new module, tests first) with a fake `systemctl` on `PATH` and a temp `XDG_CONFIG_HOME`: `install-unit` writes `systemd/user/micold-orchestrator.service` with `ExecStart=<this binary> orchestrator --serve-web` `Restart=on-failure` and `WantedBy=default.target`, then runs `systemctl --user daemon-reload` and `enable --now`; `remove-unit` disables it and deletes the file; a failing `systemctl` gives a non-zero exit; nothing else writes a unit (FR-018)

### Implementation for User Story 3

- [ ] T028 [US3] Core: `FirstFrame::LocalControl(LocalControl::Link | LocalControl::Reset)` and `LocalControlReply::{Link { url }, Reset { revoked }, Refused { reason: NotLocalMode | PeerUid }}` in `crates/micold-core/src/orchestrator/announce.rs`; `users.sessions_valid_after` set/read on `AuthStore` (`auth.rs`, `db/auth.rs`); `TokenAuthenticator::authenticate` in `crates/micold-daemon/src/orchestrator/authn.rs` refuses a token with `iat` at or before it
- [ ] T029 [US3] Daemon: in `crates/micold-daemon/src/orchestrator/mod.rs` read the peer uid at accept (`peer_cred`) and pass it to `link::serve_connection`; in `crates/micold-daemon/src/orchestrator/link.rs` dispatch `LocalControl` to a `LocalAccess` handle (defined in `local.rs`, held in `Shared`): `Link` discards pending links then issues one (audit `local_link_create {source: command}`), `Reset` revokes every owner refresh family, sets `sessions_valid_after` and closes the owner's sockets (`AuthEvent::Removed` path), audit `local_reset {revoked}`; T026 and the control-frame and `PeerUid` parts of T025 green
- [ ] T030 [US3] CLI in `crates/micold-daemon/src/orchestrator/local.rs`: `orchestrator local link|reset|install-unit|remove-unit` per contracts/local-mode.md (exit codes as listed), wired into the orchestrator subcommand parser; T027 and the CLI parts of T025 (stdout, exit 1) green
- [ ] T031 [US3] `docs/daemon.md` packaging statement (FR-019): installing Micold leaves no service-manager artefact; the orchestrator's local-mode unit exists only after `local install-unit`; the app stays the only starter of the session daemon
- [ ] T032 [US3] `docs/user-guide/local-mode.md`: getting a new link, resetting access, installing and removing the unit, the journal line (FR-020, rest)

**Checkpoint**: all three stories work.

---

## Phase 6: Polish

- [ ] T033 Run quickstart.md steps 1-7 and record the result in quickstart.md (close unit)

---

## Dependencies & Execution Order

- Setup (T001) → Foundational (T002-T005) → US1 → US2 → US3 → Polish.
- US2 relies on US1's local-mode listener and e2e; US3 relies on US1's start-up and US2's binding
  (reset revokes bound families).
- Within a story: tests first and red, then core, then daemon, then client, then docs.

## Parallel Opportunities

- T002 and T004 (store tests, config tests).
- US1: T006, T007 (then T008), T009, T010. US2: T015-T019. US3: T025-T027.

## Parallel Example: User Story 1

```text
T006 web.rs unit tests | T007 then T008 local_mode.rs | T009 protocol URL tests | T010 local-mode e2e
```

## Implementation Strategy

MVP first: Setup, Foundational and US1 (M1) give a working local mode on #1733's auth. US2 (M2)
adds the binding and refusal auditing, US3 (M3) the control commands and the unit. Each is merged
and green before the next starts.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Serve the web client on loopback 🎯 MVP

- **Tasks**: T001–T014
- **Deliverable**: `micold-daemon orchestrator --serve-web` serves the web client on `127.0.0.1:8737`, prints one link on a terminal (the ready line otherwise), and the link signs a browser in as the owner on Chromium, Firefox and WebKit.
- **Satisfies**: US1 acceptance scenarios 1–4; US2 scenario 5; FR-001–FR-008, FR-009 (start-up output), FR-010 (restart), FR-012, FR-014, FR-016 (link create), FR-020 (start); SC-001, SC-005
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- local_mode store_suite store_migrations`; `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::`; `pnpm --filter @micold/client test --selectProjects protocol`; `mise run client-e2e-stack` (local-mode spec); quickstart steps 1, 2, 7
- **Depends on**: —
- **Tier**: full

### M2 — Cookie replay and spent links grant nothing

- **Tasks**: T015–T024
- **Deliverable**: a server on another loopback port replaying the browser's cookies gets 401, spent/expired/superseded links show one "not valid" page, and refusals are audited by reason and coalesced per minute.
- **Satisfies**: US2 acceptance scenarios 1–4; FR-009, FR-010 (refusals), FR-013, FR-014, FR-016 (refusals), FR-017, FR-020 (why a link); SC-002, SC-003, SC-004
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- local_mode`; `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::`; `scripts/build-lock.sh cargo test -p micold-core signin`; `pnpm --filter @micold/client test --selectProjects protocol`; `mise run client-e2e-stack`; quickstart step 3
- **Depends on**: M1
- **Tier**: full

### M3 — Link and reset commands, systemd user unit

- **Tasks**: T025–T032
- **Deliverable**: `orchestrator local link` issues a fresh link from the running orchestrator, `local reset` signs every browser out within 5 s, and `local install-unit`/`remove-unit` manage the systemd user unit.
- **Satisfies**: US3 acceptance scenarios 1–6; FR-011, FR-015, FR-016 (link command, reset), FR-018, FR-019, FR-020 (rest); SC-006, SC-007
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- local_mode ws_auth`; `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::local`; `scripts/build-lock.sh cargo test -p micold-core announce`; quickstart steps 4–6
- **Depends on**: M1, M2
- **Tier**: full

T033 (quickstart run, no code) is left to the close unit.
