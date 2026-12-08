# Tasks: Always-authenticated access (#1733)

**Input**: `specs/1733-always-authenticated-access/` (spec.md, plan.md, research.md, data-model.md, contracts/auth-http.md, contracts/ws-auth.md, quickstart.md)

**Tests**: mandatory (Constitution I). In every milestone the e2e test task comes first and must be red on the previous milestone's code. Client mocks and every client branch are covered by jest (the only suite CI diff coverage counts); Playwright proves the browser path. i18n keys land in en and pl in the same change as the screen that uses them. Each story's user-guide task sits in that story's milestone (Constitution VII).

**Format**: `[ID] [P?] [Story] Description` — [P] = different files, no dependency.

## Phase 1: Setup and tests first (M1)

- [x] T001 Add `ring = { workspace = true }` to `crates/micold-daemon/Cargo.toml` and `crates/micold-e2e/Cargo.toml`; no version change.

### Tests first (red on pre-M1 code; every test task precedes the code it covers)

- [x] T008 [US1] `crates/micold-e2e/tests/auth/main.rs` (new suite `auth`, wired into `scripts/e2e-kind.sh` after `link`): socket with no frame / garbage / expired / unknown-key / malformed token is closed 4401 and no data frame arrives; same socket accepted after `auth local-link` + `POST /auth/local` + first frame; link refused on reuse and after expiry; refresh rotates and the old cookie then revokes its family; role change and user removal reach an open socket through `AUTH_TEST_CONTROL` (SC-005, SC-006); against the loopback fresh-install release (T048a, empty data dir, reinstalled empty per case): the first `/auth/local` creates the local owner. The shared release is never used for the owner-creation case. Fails pre-M1 because every socket is served as Owner.
- [x] T009 [P] [US1] Core unit tests in `token.rs`, `ratelimit.rs`, `redact.rs`, `auth.rs` (written first, red until T002–T006): sign/verify/kid rotation/expiry/leeway/garbage; limiter with a fake clock; `Secret` Debug; local link once/expiry; local link on a fresh store creates the owner, with an owner returns it.
- [x] T046 [P] [US1] Config tests in `crates/micold-daemon/src/orchestrator/config.rs` tests (written before T007, red): non-loopback `--api-addr` without a provider is refused and the error names the key; loopback `--api-addr` and a non-loopback `--ops-addr` start; a signing key is generated `0600` under the data dir when none is configured and reused on restart.
- [x] T010 [P] [US1] Daemon adapter tests (in-process sockets) in `crates/micold-daemon/src/orchestrator/authn.rs` tests: first frame accepted/refused/timeout, token in URL refused, expiry close, role change on next message, removal close under 2 s, every route returns 401 without a token enumerated from the router table (SC-001), HTTP parser limits, cookie attributes, Origin check on refresh, CORS (allowed Origin gets `Access-Control-Allow-Origin` echo, `Allow-Credentials: true`, `Vary: Origin`; preflight answered 204 with methods/headers/max-age; foreign Origin gets no CORS header), and `/auth/local` is 404 when a non-loopback bind is injected into the router (the e2e cannot cover this: a non-loopback bind without a provider refuses to start, T007).
- [x] T011 [P] [US1] jest in `packages/protocol`: `RealOrchestratorApi` sends the `auth` frame first and nothing before; `createLocalAuth` returns the redeemed token; reconnect after refresh resumes by sequence.
- [x] T048a [US6] M1 fresh-install release for the owner-creation case: a loopback-bound release (no provider), in its own namespace with an empty data dir and reinstalled empty per case, wired in `deploy/helm/micold/ci/auth.yaml` and `scripts/e2e-kind.sh`. It runs with `--api-addr 127.0.0.1` and `--ops-addr` unchanged, so it starts under T007; the link is minted by `kubectl exec` and redeemed through `kubectl port-forward`. T008 mints a link against it, so the first `/auth/local` creates the local owner (T006). Kind suites that need a logged-in browser or socket use the shared release, whose first link redemption creates its local owner (T006); the shared release is never used for the owner-creation case.

## Phase 2: Foundations and implementation, US1 + US5 (refresh) + US6 (local link) — M1 🎯 MVP

- [x] T002 [P] `crates/micold-core/src/orchestrator/redact.rs`: `Secret<T>` with redacted `Debug`/`Display`, no `Clone` of the inner value into logs; register the module.
- [x] T003 [P] `crates/micold-core/src/orchestrator/ratelimit.rs`: sliding-window limiter, injectable clock, bounded map with eviction, per-key (FR-017 core).
- [x] T004 [P] `crates/micold-core/src/orchestrator/token.rs`: EdDSA JWS access token, `KeySet` (current signs, all verify, kid rotation), `Claims`, 30 s leeway (FR-006).
- [x] T005 [P] `crates/micold-daemon/src/orchestrator/http_min.rs`: head/body parser with limits, cookie, JSON reply, extracted from `enroll_http.rs`; `enroll_http.rs` uses it.
- [x] T006 `crates/micold-core/src/orchestrator/auth.rs` + `crates/micold-daemon/src/orchestrator/db/auth.rs` + migration `NNNN_local_links.sql` (SQLite and Postgres): `create_local_link`, `redeem_local_link(hash, at, NewUser)` (atomic, once, expiry, hash only; with an owner returns the earliest owner; with none creates a local owner without identity), memory and SQL.
- [x] T007 `crates/micold-daemon/src/orchestrator/config.rs`: `[auth]` skeleton (`signing_key_file`, `access_ttl`, `refresh_ttl`, `socket_auth_timeout`, `rate_limit_per_minute`, `redirect_uris`), bind rule (a non-loopback `--api-addr` without a provider refuses to start, error names the key; the rule covers only `--api-addr`, not `--ops-addr`, which Helm binds to `0.0.0.0`), signing key generated under the data dir with `0600` when none is configured (FR-016).
- [x] T012 [US1] `crates/micold-daemon/src/orchestrator/authn.rs`: `Principal`, first-frame check, per-message revalidation (user snapshot read at most once per second per user), 1 s ticker and `AuthEvents` broadcast, close codes per `contracts/ws-auth.md`.
- [x] T013 [US1] `crates/micold-daemon/src/orchestrator/ws.rs` + `authz.rs`: peek-route `/auth` vs `/api/ws`; `ApiOptions.role` and the Owner default removed; `ApiOptions` takes an `Authenticator`; roles come from `Principal`; existing tests get a test authenticator helper.
- [x] T014 [US5] `crates/micold-core/src/orchestrator/signin.rs` (new): `TokenIssuer`, refresh rotation with family revoke on replay and audit `refresh_replay`, logout, local link redeem issuing tokens; concurrent refresh resolved in the store (FR-014).
- [x] T015 [US5] `crates/micold-daemon/src/orchestrator/auth_http.rs` (new): `/auth/providers`, `/auth/refresh` (Origin allow-list, cookie `micold_refresh` HttpOnly Secure SameSite=Strict Path=/auth), `/auth/logout`, `/auth/local` (404 unless loopback), and CORS for the client origin served from the allow-list the daemon already has (`--allow-origin`): `Access-Control-Allow-Origin` echoed for a listed Origin only, `Allow-Credentials: true`, `Vary: Origin`, preflight `OPTIONS` answered 204; the client (8731) calls the API (8730) cross-origin with `credentials: include` (`contracts/auth-http.md`, *CORS*).
- [x] T016 [US6] `crates/micold-daemon/src/orchestrator/auth_cli.rs` (new): `micold-daemon orchestrator auth local-link --data-dir D` (offline, opens the store directly) prints the one-time token; `AUTH_TEST_CONTROL` hook: compiled only with the cargo feature `auth-test-control` of `micold-daemon` and then enabled only when the env var `MICOLD_AUTH_TEST_CONTROL=<loopback addr>` is set; the release image has neither. The `:dev` image built by `mise run image` (Dockerfile build arg `CARGO_FEATURES=auth-test-control`) carries the feature; `deploy/helm/micold/ci/e2e.yaml` and `ci/auth.yaml` set the env var; `local-stack.sh` builds with the feature.
- [x] T017 [US1] `crates/micold-e2e/src/ws.rs` and `packages/protocol/src/real/RealOrchestratorApi.ts`, `real/index.ts`, `real/localAuth.ts`: send the first `auth` frame from a minted local link; `createLocalAuth` redeems the token in the page URL (`?link=<token>`) at `/auth/local` with `credentials: include`, then drops the parameter from the URL; `local-stack.sh`, `scripts/e2e-kind.sh` and `deploy/helm/micold/ci/*.yaml` set a signing key and mint a fresh link per client/kind-suite session (links are single use, so never one shared token) so existing suites keep running; browser specs get their token through T047.
- [x] T047 [US1] `apps/client/e2e/stack/fixtures.ts` and `playwright.stack.config.ts`: a per-test fixture mints a link with `micold-daemon orchestrator auth local-link --data-dir $MICOLD_STACK_DATA_DIR` (exported by `local-stack.sh`) and opens each page with `?link=<token>`, so every Playwright context redeems its own single-use link and no token lives in Node global setup; the CORS-with-credentials call from 8731 to 8730 is what the stack specs then exercise.
- [x] T018 [US1] Docs: `docs/user-guide/orchestrator-mode.md` (every request needs a token, local access link, `auth local-link`) and `docs/development/auth.md` stub for M1 pieces.

**Checkpoint M1**: T008 green, SC-001 route enumeration green, existing suites pass.

## Phase 3: US2 + US3 + US4 — M2

- [x] T049 [US3] Invite seeding for M2/M3 tests: `AuthStore::create_invite` (hash only, role, optional email; the same function T039 exposes over the socket) and an `invite` operation on the `AUTH_TEST_CONTROL` hook (T016) that returns the token; used by T019, T034 and the T029 stack fixture before the owner operations of M4 exist.
- [x] T048b [US6] M2 fresh-install release for the bootstrap cases (after T021, which supplies `fake-idp.yaml`): a release with `--api-addr 0.0.0.0` and a provider from `fake-idp.yaml`, in its own namespace with an empty data dir and reinstalled empty per case, wired in `deploy/helm/micold/ci/auth.yaml` and `scripts/e2e-kind.sh`. No suite mints a link against it (`/auth/local` is 404 there, T015); T019 (404, bootstrap) and T036 (`BOOTSTRAP-CODE-ONCE`) use it. The shared release is never used for the bootstrap or `BOOTSTRAP-CODE-ONCE` cases.
- [x] T019 [US2] `crates/micold-e2e/tests/auth/signin.rs` against the cluster plus `fake-idp.yaml`, HTTP client playing the browser: invites seeded through T049; invited GitHub and invited Google identity (email rule both ways) sign in end to end; uninvited leaves zero rows and one refusal audit entry; tampered state, replayed code, wrong verifier, unlisted redirect URI refuse; provider timeout and malformed JSON refuse with nothing stored; 20 concurrent invite redeems and 20 bootstrap attempts give one success; `/auth/local` is 404 on the non-loopback fresh-install release with a provider configured (T048b); an unlinked identity whose verified email equals an existing user's email is refused and not linked (FR-018); burst throttled with `Retry-After` while another key is not; bootstrap from a mounted Secret and generated (each on the T048b release, reinstalled empty per case) (one `BOOTSTRAP-CODE-ONCE` line, none once an owner exists). Fails pre-M2: `/auth/start` does not exist.
- [x] T020 [P] [US3] Core unit tests: `decide` truth table (existing, invite with/without email, `email_verified` false, uninvited leaves no rows, invite email mismatch leaves invite pending), concurrent invite and bootstrap redeem x20, bootstrap expiry and second use; an unlinked identity whose verified email equals an existing user's email is refused by `decide` and no rows are written (FR-018).
- [x] T021 [P] [US2] `crates/micold-e2e/src/fake_idp.rs`, `src/bin/micold-fake-idp.rs`, Dockerfile target, `deploy/e2e/fake-idp.yaml`: GitHub-shaped and Google-shaped fake with RS256 fixture key, `/_control/identity`, `/_control/next-error`, request log (FR-024).
- [x] T022 [US2] `crates/micold-core/src/orchestrator/flow.rs`: `SignInFlow` (state, PKCE challenge, redirect URI, invite hash, purpose, 10 min expiry, memory only).
- [x] T023 [US3] `auth.rs` + `db/auth.rs`: `invite_by_hash`, `redeem_invite_creating`, `consume_bootstrap_creating_owner` (single transactions, typed `AlreadyRedeemed`); `set_bootstrap` with hash and 24 h expiry.
- [x] T024 [US3] `signin.rs::decide` (existing, bootstrap while no owner, invite, refuse) with the FR-010 email rule, audit entries (FR-021), refusal body that never reveals whether the identity exists.
- [x] T025 [US2] `crates/micold-daemon/src/orchestrator/idp.rs`: GitHub client and Google client (ureq in `spawn_blocking`), ID-token checks (`iss`, `aud`, `exp`, `nonce`, `email_verified`) and RS256 JWKS verify via ring; provider URL overrides in `config.rs`.
- [x] T026 [US2] `auth_http.rs`: `/auth/start`, `/auth/callback`, `/auth/token` (one-time `auth_code`, 60 s, PKCE verifier check), rate limiting wired per address and per account key, peer address never from `X-Forwarded-For` unless `trusted_proxies`.
- [x] T027 [US4] Bootstrap start-up (pre-created Secret `bootstrap_code_file` or generated, one marked WARN line, nothing when an owner exists) and `auth_cli.rs` `bootstrap-code` without `--reset`.
- [x] T028 [US2] Docs: `docs/user-guide/orchestrator-mode.md` sign-in, invites, bootstrap code; `docs/development/auth.md` sign-in flow.

**Checkpoint M2**: T019 green on the cluster with the fake IdP.

## Phase 4: US2 client side — M3

- [x] T029 [US2] `apps/client/e2e/stack/signin.spec.ts` (invites from T049 via the T047 fixture; Chromium, Firefox, WebKit, process-mode stack with the fake IdP): only configured provider buttons; GitHub flow lands signed in on the requested route; Google likewise; uninvited identity sees the translated refusal; cancel shows the cancelled message with retry; reload restores the session from the cookie while `localStorage`, `sessionStorage` (after completion) and `document.cookie` hold no token. Fails pre-M3: no real-provider sign-in buttons.
- [x] T030 [P] [US2] jest in `packages/protocol` and `apps/client`: real `httpAuth` against a fetch stub, PKCE, silent refresh timer at 80% of `expires_in`, refusal fires `onSessionLost`, mock outcomes (`signedIn`, `refused`, `cancelled`, `expired`, `removed`), `sign-in.tsx` states, session never in storage, en/pl key parity.
- [x] T031 [US2] `packages/protocol/src/real/httpAuth.ts` (`listProviders`, `signIn` with WebCrypto PKCE, `completeSignIn`) replacing `createLocalAuth` for network builds; `real/index.ts` reconnect after refresh; `packages/protocol/src/mock/` deterministic outcomes (FR-023).
- [x] T032 [US2] `apps/client/src/auth/SessionProvider.tsx`, `sessionStore.ts`, `AuthGate.tsx`: silent refresh, session loss, return route restore; token only in memory.
- [x] T033 [US2] `apps/client/app/sign-in.tsx`: layout unchanged, new refusal messages, invite token read from `?invite=`; `apps/client/src/i18n/en.json` and `pl.json`: `signin.uninvited`, `signin.rateLimited`, `signin.expired`, `signin.removed`, `signin.redirecting`, `signin.completing`, `signin.invalidInvite`.
- [x] T034 [US2] `scripts/local-stack.sh` process mode starts the fake IdP and an orchestrator with auth (built with `auth-test-control`) and an invite seeded through the T049 hook; Playwright config.
- [x] T035 [US2] Docs: `docs/user-guide/web-client.md` sign-in screen and messages; quickstart §B visual pass noted for the close unit.

**Checkpoint M3**: T029 green in three browsers, jest green.

## Phase 5: US3 operations, US4 reset, US7 config check — M4

- [x] T036 [US3] `crates/micold-e2e/tests/auth/ops.rs`: invite created over the socket and redeemed through the fake IdP; role change and removal over the socket cut sockets and refresh within 2 s; last owner cannot be removed or demoted; link a second provider while signed in and sign in via it, an identity owned by another user refused; `bootstrap-code --reset` allowed with no owner (including consumed or expired) and refused with one; `config check` reports every seeded fault with its key; non-loopback `--api-addr` without a provider refuses to start (kind: a separate release's pod never Ready, log names the key); SC-007 secret scan of pod logs (excluding the one `BOOTSTRAP-CODE-ONCE` line; the exactly-one and none-after-an-owner checks run on the T048b release, reinstalled empty, never on the shared release whose local owner already exists), API error bodies, audit rows and a DB dump. Fails pre-M4: none of the operations exist.
- [x] T037 [P] [US3] Core unit tests: last owner including concurrent mutual demote x20 always leaves one owner; bootstrap reset matrix (no owner: live, consumed, expired; owner: refused); link identity owned by another user refused; `unlink_identity` of a user's last identity refused and the identity kept (FR-018).
- [x] T038 [US3] `auth.rs` + `db/auth.rs`: `set_role_keeping_owner`, `remove_user_keeping_owner` (typed `LastOwner`, conditional SQL), `reset_bootstrap(hash, at)`, link and unlink identity checks (refuse unlinking the last identity).
- [x] T039 [US3] `signin.rs`, `authz.rs` (`may_manage_users`), new WS messages `invite_create`, `user_set_role`, `user_remove`, `identity_unlink`; removal revokes refresh and publishes `AuthEvents::Removed`; audit field allow-list; `scripts/api-types.sh` regenerates `packages/protocol` types.
- [x] T040 [US3] `auth_http.rs`: `POST /auth/link/start` (purpose `link`) and callback handling for it.
- [x] T041 [US4] `auth_cli.rs`: `bootstrap-code --reset` (offline, refused with an owner).
- [x] T042 [US7] `auth_cli.rs` + `config.rs`: `config check` validating provider ids, client-secret files, redirect URIs (absolute, allowed scheme, https unless loopback), signing key file, bind rule; each problem as `key: reason`, never a secret; same validator at start-up (FR-019).
- [x] T043 [P] [US3] jest in `packages/protocol` for the new generated message types and mock handlers (FR-023) and any client surface that exposes them, with en/pl keys if a screen is touched.
- [x] T044 [US7] Secret-scan helper in `crates/micold-e2e` used by T036; extends the `ci/auth.yaml` wiring of T048a and T048b.
- [x] T045 [US3] Docs: `docs/user-guide/orchestrator-mode.md` (invites, roles, removal, linking, `bootstrap-code --reset`, `config check`) and `docs/development/auth.md` complete.

**Checkpoint M4**: T036 green, SC-005, SC-007, SC-008 verified.

## Dependencies

Inside M1 the tests (T008–T011, T046, T048a) come before T002–T007 and T012–T018. T048b comes after T021, inside M2 before T019. M1 before M2 (token issuer, `http_min`, `auth_http`). M2 before M3 (client talks to `/auth/start`/`/auth/token`). M4 after M2 (operations use the fake IdP and `decide`); M3 and M4 are independent, ordered M3 first. Inside a milestone: e2e and unit tests first, then implementation, then docs.

## Implementation Strategy

MVP is M1: after merge no socket is served without a token, and local stacks keep working through a minted local link. Then M2 server-side sign-in, M3 browser sign-in, M4 owner operations and hardening. Quickstart §B (visual pass) and final task ticks belong to the close unit.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Authenticated sockets and local access link 🎯 MVP

- **Tasks**: T001–T018, T046–T048a
- **Deliverable**: every WebSocket and `/auth/*` call needs a valid token; a local access link redeemed at `/auth/local` yields the owner's tokens; refresh, rotation and logout work; existing stacks run through a minted link.
- **Satisfies**: US1 acceptance scenarios 1–4; US5 scenarios 1–5; US6 scenarios 1–3; FR-001, FR-002, FR-003, FR-006, FR-007, FR-008, FR-014, FR-015, FR-016, FR-020 (Secret type); SC-001, SC-005, SC-006
- **Verify**: `scripts/e2e-kind.sh` suite `auth` (T008), `mise run test-core`, `cargo test -p micold-daemon authn`
- **Depends on**: —
- **Tier**: full

### M2 — Provider sign-in, invites, bootstrap

- **Tasks**: T019–T028, T048b, T049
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

## Phase 6: TDD remediation (from `tdd/verification.md`, verdict FAIL)

The feature is not done until T050-T052 are cleared: they are the blocking findings (1, 2, 3). T053-T057 are non-blocking.

- [ ] T050 [US1] (finding 1) For each M1, M2 and M4 behaviour on `tdd/test-list.md`, record a red: revert the behaviour's source change on a scratch branch (or apply the deliberate mutant), run its test with the single-test command, paste the failing output and the restore check into `tdd/cycle-log.md`. Done when every listed behaviour has a red entry; `/speckit.tdd.verify` then grades it `LIKELY`, not `PROVEN`, because history is squashed.
- [x] T051 (finding 2) Add M3 and M4 behaviour rows (outer and inner, `traces`, state) to `tdd/test-list.md`: `httpAuth`, `signIn`, `AuthGate`, `signin.spec.ts`, `ws_users.rs`, `ops.rs`, `users.rs`, `auth_check.rs`, `users.test.ts`, `secret_scan`. Done when every task T029-T045 with a test is named on the list and each row carries a state.
- [x] T052 (finding 3) Produce run evidence for the suites that were never run: `scripts/e2e-kind.sh` suite `auth` (T008, T019, T036, T048a, T048b, T044), `mise run client-e2e-stack` (T029, three browsers), `pnpm --filter client test` and `jest --config apps/client/jest.config.js`, and the Postgres store cases (`--ignored`). Link the green CI runs in `tdd/cycle-log.md`; untick any task whose run failed or cannot be shown. Done when the log names a run for each.
- [ ] T053 [P] [US1] (finding 4) Confirm the CI kind job runs `--test auth` with the cluster environment set and counts "skipped" cases as a failure there. Done when `scripts/e2e-kind.sh` output for the suite shows no `skipped` line; fix the gate if it does.
- [x] T054 [P] [US1] (finding 5) `crates/micold-daemon/tests/orchestrator/ws_auth.rs:101,106,146-149`: replace `assert_ne!(code, "forbidden")` with an assertion on the success reply `type`. Proof: `scripts/build-lock.sh cargo test -p micold-daemon --test main ws_auth::`.
- [x] T055 [P] [US3] (finding 6) `crates/micold-daemon/tests/orchestrator/ws_users.rs:227`: assert the refusal reason of the reused invite, not any `Landed::Error(_)`. Proof: `... ws_users::an_invite_made_over_the_socket`.
- [ ] T056 [P] [US1] (finding 7) Remove the fixed sleeps: `ws_auth.rs:145` (wait on a condition or an injected clock) and `crates/micold-e2e/tests/auth/ops.rs:407,410` (poll on the log condition only). Proof: the same suites, with the `ws_auth` run time lower.
- [ ] T057 [P] [US5] (findings 8, 10, 11) Split the eager tests at `ws_users.rs:204-231` and `ws_auth.rs:220-247`, extend `ws_support::http_post` to take a Cookie header instead of the hand-rolled `refresh` (`ws_auth.rs:269`), and add a foreign-Origin `/auth/refresh` case through the listener in `ws_auth.rs`. Proof: `mise run test-core` and `... --test main ws_auth::` green, and mutant `auth_http.rs:358` (`if false && !origin_ok`) now fails a listener-level test.
