# Tasks: Always-authenticated access (#1733)

**Input**: `specs/1733-always-authenticated-access/` (spec.md, plan.md, research.md, data-model.md, contracts/auth-http.md, contracts/ws-auth.md, quickstart.md)

**Tests**: mandatory (Constitution I). In every milestone the e2e test task comes first and must be red on the previous milestone's code. Client mocks and every client branch are covered by jest (the only suite CI diff coverage counts); Playwright proves the browser path. i18n keys land in en and pl in the same change as the screen that uses them. Each story's user-guide task sits in that story's milestone (Constitution VII).

**Format**: `[ID] [P?] [Story] Description` — [P] = different files, no dependency.

## Phase 1: Setup and Foundational (M1)

- [ ] T001 Add `ring = { workspace = true }` to `crates/micold-daemon/Cargo.toml` and `crates/micold-e2e/Cargo.toml`; no version change.
- [ ] T002 [P] `crates/micold-core/src/orchestrator/redact.rs`: `Secret<T>` with redacted `Debug`/`Display`, no `Clone` of the inner value into logs; register the module.
- [ ] T003 [P] `crates/micold-core/src/orchestrator/ratelimit.rs`: sliding-window limiter, injectable clock, bounded map with eviction, per-key (FR-017 core).
- [ ] T004 [P] `crates/micold-core/src/orchestrator/token.rs`: EdDSA JWS access token, `KeySet` (current signs, all verify, kid rotation), `Claims`, 30 s leeway (FR-006).
- [ ] T005 [P] `crates/micold-daemon/src/orchestrator/http_min.rs`: head/body parser with limits, cookie, JSON reply, extracted from `enroll_http.rs`; `enroll_http.rs` uses it.
- [ ] T006 `crates/micold-core/src/orchestrator/auth.rs` + `crates/micold-daemon/src/orchestrator/db/auth.rs` + migration `NNNN_local_links.sql` (SQLite and Postgres): `create_local_link`, `redeem_local_link(hash, at, NewUser)` (atomic, once, expiry, hash only; with an owner returns the earliest owner; with none creates a local owner without identity), memory and SQL.
- [ ] T007 `crates/micold-daemon/src/orchestrator/config.rs`: `[auth]` skeleton (`signing_key_file`, `access_ttl`, `refresh_ttl`, `socket_auth_timeout`, `rate_limit_per_minute`, `redirect_uris`), bind rule (non-loopback without a provider refuses to start, error names the key), signing key generated under the data dir with `0600` when none is configured (FR-016).

## Phase 2: US1 + US5 (refresh) + US6 (local link) — M1 🎯 MVP

### Tests first (red on pre-M1 code)

- [ ] T008 [US1] `crates/micold-e2e/tests/auth/main.rs` (new suite `auth`, wired into `scripts/e2e-kind.sh` after `link`): socket with no frame / garbage / expired / unknown-key / malformed token is closed 4401 and no data frame arrives; same socket accepted after `auth local-link` + `POST /auth/local` + first frame; link refused on reuse and after expiry; refresh rotates and the old cookie then revokes its family; role change and user removal reach an open socket through `AUTH_TEST_CONTROL` (SC-005, SC-006); fresh data dir: first `/auth/local` creates the local owner; `/auth/local` is 404 on a non-loopback bind. Fails pre-M1 because every socket is served as Owner.
- [ ] T009 [P] [US1] Core unit tests in `token.rs`, `ratelimit.rs`, `redact.rs`, `auth.rs`: sign/verify/kid rotation/expiry/leeway/garbage; limiter with a fake clock; `Secret` Debug; local link once/expiry; local link on a fresh store creates the owner, with an owner returns it.
- [ ] T010 [P] [US1] Daemon adapter tests (in-process sockets) in `crates/micold-daemon/src/orchestrator/authn.rs` tests: first frame accepted/refused/timeout, token in URL refused, expiry close, role change on next message, removal close under 2 s, every route returns 401 without a token enumerated from the router table (SC-001), HTTP parser limits, cookie attributes, Origin check on refresh.
- [ ] T011 [P] [US1] jest in `packages/protocol`: `RealOrchestratorApi` sends the `auth` frame first and nothing before; `createLocalAuth` returns the redeemed token; reconnect after refresh resumes by sequence.

### Implementation

- [ ] T012 [US1] `crates/micold-daemon/src/orchestrator/authn.rs`: `Principal`, first-frame check, per-message revalidation (user snapshot read at most once per second per user), 1 s ticker and `AuthEvents` broadcast, close codes per `contracts/ws-auth.md`.
- [ ] T013 [US1] `crates/micold-daemon/src/orchestrator/ws.rs` + `authz.rs`: peek-route `/auth` vs `/api/ws`; `ApiOptions.role` and the Owner default removed; `ApiOptions` takes an `Authenticator`; roles come from `Principal`; existing tests get a test authenticator helper.
- [ ] T014 [US5] `crates/micold-core/src/orchestrator/signin.rs` (new): `TokenIssuer`, refresh rotation with family revoke on replay and audit `refresh_replay`, logout, local link redeem issuing tokens; concurrent refresh resolved in the store (FR-014).
- [ ] T015 [US5] `crates/micold-daemon/src/orchestrator/auth_http.rs` (new): `/auth/providers`, `/auth/refresh` (Origin allow-list, cookie `micold_refresh` HttpOnly Secure SameSite=Strict Path=/auth), `/auth/logout`, `/auth/local` (404 unless loopback).
- [ ] T016 [US6] `crates/micold-daemon/src/orchestrator/auth_cli.rs` (new): `micold-orchestrator auth local-link --data-dir D` prints the one-time token; `AUTH_TEST_CONTROL` hook (off by default, loopback test builds only).
- [ ] T017 [US1] `crates/micold-e2e/src/ws.rs` and `packages/protocol/src/real/RealOrchestratorApi.ts`, `real/index.ts`, `real/localAuth.ts`: send the first `auth` frame from a minted local link; `local-stack.sh`, `scripts/e2e-kind.sh`, Playwright global setup and `deploy/helm/micold/ci/*.yaml` set a signing key and mint and redeem a link so existing suites keep running.
- [ ] T018 [US1] Docs: `docs/user-guide/orchestrator-mode.md` (every request needs a token, local access link, `auth local-link`) and `docs/development/auth.md` stub for M1 pieces.

**Checkpoint M1**: T008 green, SC-001 route enumeration green, existing suites pass.

## Phase 3: US2 + US3 + US4 — M2

- [ ] T019 [US2] `crates/micold-e2e/tests/auth/signin.rs` against the cluster plus `fake-idp.yaml`, HTTP client playing the browser: invited GitHub and invited Google identity (email rule both ways) sign in end to end; uninvited leaves zero rows and one refusal audit entry; tampered state, replayed code, wrong verifier, unlisted redirect URI refuse; provider timeout and malformed JSON refuse with nothing stored; 20 concurrent invite redeems and 20 bootstrap attempts give one success; burst throttled with `Retry-After` while another key is not; bootstrap from a mounted Secret and generated (one `BOOTSTRAP-CODE-ONCE` line, none once an owner exists). Fails pre-M2: `/auth/start` does not exist.
- [ ] T020 [P] [US3] Core unit tests: `decide` truth table (existing, invite with/without email, `email_verified` false, uninvited leaves no rows, invite email mismatch leaves invite pending), concurrent invite and bootstrap redeem x20, bootstrap expiry and second use.
- [ ] T021 [P] [US2] `crates/micold-e2e/src/fake_idp.rs`, `src/bin/micold-fake-idp.rs`, Dockerfile target, `deploy/e2e/fake-idp.yaml`: GitHub-shaped and Google-shaped fake with RS256 fixture key, `/_control/identity`, `/_control/next-error`, request log (FR-024).
- [ ] T022 [US2] `crates/micold-core/src/orchestrator/flow.rs`: `SignInFlow` (state, PKCE challenge, redirect URI, invite hash, purpose, 10 min expiry, memory only).
- [ ] T023 [US3] `auth.rs` + `db/auth.rs`: `invite_by_hash`, `redeem_invite_creating`, `consume_bootstrap_creating_owner` (single transactions, typed `AlreadyRedeemed`); `set_bootstrap` with hash and 24 h expiry.
- [ ] T024 [US3] `signin.rs::decide` (existing, bootstrap while no owner, invite, refuse) with the FR-010 email rule, audit entries (FR-021), refusal body that never reveals whether the identity exists.
- [ ] T025 [US2] `crates/micold-daemon/src/orchestrator/idp.rs`: GitHub client and Google client (ureq in `spawn_blocking`), ID-token checks (`iss`, `aud`, `exp`, `nonce`, `email_verified`) and RS256 JWKS verify via ring; provider URL overrides in `config.rs`.
- [ ] T026 [US2] `auth_http.rs`: `/auth/start`, `/auth/callback`, `/auth/token` (one-time `auth_code`, 60 s, PKCE verifier check), rate limiting wired per address and per account key, peer address never from `X-Forwarded-For` unless `trusted_proxies`.
- [ ] T027 [US4] Bootstrap start-up (pre-created Secret `bootstrap_code_file` or generated, one marked WARN line, nothing when an owner exists) and `auth_cli.rs` `bootstrap-code` without `--reset`.
- [ ] T028 [US2] Docs: `docs/user-guide/orchestrator-mode.md` sign-in, invites, bootstrap code; `docs/development/auth.md` sign-in flow.

**Checkpoint M2**: T019 green on the cluster with the fake IdP.

## Phase 4: US2 client side — M3

- [ ] T029 [US2] `apps/client/e2e/stack/signin.spec.ts` (Chromium, Firefox, WebKit, process-mode stack with the fake IdP): only configured provider buttons; GitHub flow lands signed in on the requested route; Google likewise; uninvited identity sees the translated refusal; cancel shows the cancelled message with retry; reload restores the session from the cookie while `localStorage`, `sessionStorage` (after completion) and `document.cookie` hold no token. Fails pre-M3: no real-provider sign-in buttons.
- [ ] T030 [P] [US2] jest in `packages/protocol` and `apps/client`: real `httpAuth` against a fetch stub, PKCE, silent refresh timer at 80% of `expires_in`, refusal fires `onSessionLost`, mock outcomes (`signedIn`, `refused`, `cancelled`, `expired`, `removed`), `sign-in.tsx` states, session never in storage, en/pl key parity.
- [ ] T031 [US2] `packages/protocol/src/real/httpAuth.ts` (`listProviders`, `signIn` with WebCrypto PKCE, `completeSignIn`) replacing `createLocalAuth` for network builds; `real/index.ts` reconnect after refresh; `packages/protocol/src/mock/` deterministic outcomes (FR-023).
- [ ] T032 [US2] `apps/client/src/auth/SessionProvider.tsx`, `sessionStore.ts`, `AuthGate.tsx`: silent refresh, session loss, return route restore; token only in memory.
- [ ] T033 [US2] `apps/client/app/sign-in.tsx`: layout unchanged, new refusal messages, invite token read from `?invite=`; `apps/client/src/i18n/en.json` and `pl.json`: `signin.uninvited`, `signin.rateLimited`, `signin.expired`, `signin.removed`, `signin.redirecting`, `signin.completing`, `signin.invalidInvite`.
- [ ] T034 [US2] `scripts/local-stack.sh` process mode starts the fake IdP and an orchestrator with auth and a seeded invite; Playwright config.
- [ ] T035 [US2] Docs: `docs/user-guide/web-client.md` sign-in screen and messages; quickstart §B visual pass noted for the close unit.

**Checkpoint M3**: T029 green in three browsers, jest green.

## Phase 5: US3 operations, US4 reset, US7 config check — M4

- [ ] T036 [US3] `crates/micold-e2e/tests/auth/ops.rs`: invite created over the socket and redeemed through the fake IdP; role change and removal over the socket cut sockets and refresh within 2 s; last owner cannot be removed or demoted; link a second provider while signed in and sign in via it, an identity owned by another user refused; `bootstrap-code --reset` allowed with no owner (including consumed or expired) and refused with one; `config check` reports every seeded fault with its key; non-loopback bind without a provider refuses to start (kind: pod never Ready, log names the key); SC-007 secret scan of pod logs (excluding the one `BOOTSTRAP-CODE-ONCE` line, asserting exactly one and none after an owner exists), API error bodies, audit rows and a DB dump. Fails pre-M4: none of the operations exist.
- [ ] T037 [P] [US3] Core unit tests: last owner including concurrent mutual demote x20 always leaves one owner; bootstrap reset matrix (no owner: live, consumed, expired; owner: refused); link identity owned by another user refused.
- [ ] T038 [US3] `auth.rs` + `db/auth.rs`: `set_role_keeping_owner`, `remove_user_keeping_owner` (typed `LastOwner`, conditional SQL), `reset_bootstrap(hash, at)`, link and unlink identity checks.
- [ ] T039 [US3] `signin.rs`, `authz.rs` (`may_manage_users`), new WS messages `invite_create`, `user_set_role`, `user_remove`, `identity_unlink`; removal revokes refresh and publishes `AuthEvents::Removed`; audit field allow-list; `scripts/api-types.sh` regenerates `packages/protocol` types.
- [ ] T040 [US3] `auth_http.rs`: `POST /auth/link/start` (purpose `link`) and callback handling for it.
- [ ] T041 [US4] `auth_cli.rs`: `bootstrap-code --reset` (offline, refused with an owner).
- [ ] T042 [US7] `auth_cli.rs` + `config.rs`: `config check` validating provider ids, client-secret files, redirect URIs (absolute, allowed scheme, https unless loopback), signing key file, bind rule; each problem as `key: reason`, never a secret; same validator at start-up (FR-019).
- [ ] T043 [P] [US3] jest in `packages/protocol` for the new generated message types and mock handlers (FR-023) and any client surface that exposes them, with en/pl keys if a screen is touched.
- [ ] T044 [US7] Secret-scan helper in `crates/micold-e2e` used by T036; `deploy/helm/micold/ci/auth.yaml` wiring.
- [ ] T045 [US3] Docs: `docs/user-guide/orchestrator-mode.md` (invites, roles, removal, linking, `bootstrap-code --reset`, `config check`) and `docs/development/auth.md` complete.

**Checkpoint M4**: T036 green, SC-005, SC-007, SC-008 verified.

## Dependencies

M1 before M2 (token issuer, `http_min`, `auth_http`). M2 before M3 (client talks to `/auth/start`/`/auth/token`). M4 after M2 (operations use the fake IdP and `decide`); M3 and M4 are independent, ordered M3 first. Inside a milestone: e2e and unit tests first, then implementation, then docs.

## Implementation Strategy

MVP is M1: after merge no socket is served without a token, and local stacks keep working through a minted local link. Then M2 server-side sign-in, M3 browser sign-in, M4 owner operations and hardening. Quickstart §B (visual pass) and final task ticks belong to the close unit.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Authenticated sockets and local access link 🎯 MVP

- **Tasks**: T001–T018
- **Deliverable**: every WebSocket and `/auth/*` call needs a valid token; a local access link redeemed at `/auth/local` yields the owner's tokens; refresh, rotation and logout work; existing stacks run through a minted link.
- **Satisfies**: US1 acceptance scenarios 1–4; US5 scenarios 1–5; US6 scenarios 1–3; FR-001, FR-002, FR-003, FR-006, FR-007, FR-008, FR-014, FR-015, FR-016, FR-020 (Secret type); SC-001, SC-005, SC-006
- **Verify**: `scripts/e2e-kind.sh` suite `auth` (T008), `mise run test-core`, `cargo test -p micold-daemon authn`
- **Depends on**: —
- **Tier**: full

### M2 — Provider sign-in, invites, bootstrap

- **Tasks**: T019–T028
- **Deliverable**: an invited GitHub or Google identity signs in against the fake IdP and receives tokens; uninvited identities are refused with no rows; the first owner is bound by the bootstrap code; `/auth/*` is rate limited.
- **Satisfies**: US2 scenarios 2–5 (server side); US3 scenarios 1–5; US4 scenarios 1–4; FR-004, FR-005, FR-009, FR-010, FR-011, FR-013, FR-017, FR-021, FR-024; SC-003, SC-004
- **Verify**: `scripts/e2e-kind.sh` suite `auth` signin tests (T019)
- **Depends on**: M1
- **Tier**: full

### M3 — Web client sign-in

- **Tasks**: T029–T035
- **Deliverable**: the web client signs in with GitHub or Google through the orchestrator, keeps the session by silent refresh, shows translated refusals and restores the route.
- **Satisfies**: US2 scenarios 1, 6; FR-004 (client side), FR-007, FR-022, FR-023; SC-002
- **Verify**: `mise run client-e2e-stack` runs `signin.spec.ts`; `pnpm --filter client test`; quickstart §B
- **Depends on**: M2
- **Tier**: full

### M4 — Operations, config check, secrets

- **Tasks**: T036–T045
- **Deliverable**: the owner invites, changes roles, removes users and links identities over the socket; `bootstrap-code --reset` and `config check` work; no secret appears in logs, errors, audit or DB.
- **Satisfies**: US3 scenario 6; US4 scenario 5; US7 scenarios 1–2; FR-012, FR-013 (reset), FR-018, FR-019, FR-020, FR-021; SC-005, SC-007, SC-008
- **Verify**: `scripts/e2e-kind.sh` suite `auth` ops tests (T036)
- **Depends on**: M2
- **Tier**: full
