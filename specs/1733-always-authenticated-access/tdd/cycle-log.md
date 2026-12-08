# TDD cycle log, #1733

## M1 (T001-T018, T046-T048a)

Gap, recorded honestly: no red phase was captured for any M1 behaviour. The tests (T008-T011, T046)
and the implementation (T002-T007, T012-T018) landed together in one commit (`7b2a87362`), and the
cloud session that wrote them could not run the kind suite or Playwright. Nothing below is a
red-then-green observation.

Green evidence (this session, cloud): the daemon orchestrator and core suites that cover US1, US5
and US6 pass in the gate run recorded in the ledger. The kind `auth` suite (T008, T048a) and the
client Playwright suites were not run in the cloud; CI's kind and Playwright jobs run them.

What the tests would have failed on before M1 (reasoned from the code, not observed): every socket
was served as Owner with no first frame, so `ws_auth.rs` first-frame cases, the e2e `sockets.rs`
cases and `socketAuth.test.ts` "sends the auth frame first" could not pass; `config.rs` had no
provider check, so the T046 refusal test could not pass.

Review A (code-review, high) found real gaps the first tests missed, each then given a test:
renewal frame on an open socket (`a_renewal_frame_keeps_an_open_socket_past_its_old_expiry`,
`a_renewal_frame_with_a_bad_token_closes_4401`), TS reconnect and sign-out handling, refresh retry
(`retries a renewal the server could not answer`), atomic signing-key creation, local-link purge.

M2 onward: write each behaviour's test, see it fail, then make it pass, and record both here.

## M2 (T019-T028, T048b, T049)

Gap, recorded honestly again: the M2 unit (cloud, one session) wrote each piece and its tests in the
same step, not test-first, so no red phase was observed before the code existed. Where a test was
run red, it is said below; everything else is green evidence only.

Green evidence (this session, cloud, 2026-12-08):

- `cargo test -p micold-core --lib orchestrator::` — `flow.rs` (take once, expiry, bound, RFC 7636
  S256 vector) and `signin.rs` `decide_tests` (truth table, email rule both ways, FR-018, expired
  invite, bootstrap once/expiry/arming, 20-way invite and bootstrap races): pass.
- `cargo test -p micold-daemon --test orchestrator store_suite` — the claim methods on memory and
  SQLite (`an_invite_creates_its_user_and_identity_once_with_the_invites_role`,
  `the_bootstrap_code_creates_the_owner_once_while_none_exists`,
  `the_bootstrap_code_is_refused_while_an_owner_exists`): pass; Postgres cases ignored (no server).
- `cargo test -p micold-daemon --test orchestrator ws_signin` — sign-in end to end against the fake
  identity provider in process (10 cases): pass, first run.
- Manual smoke of the real binaries (SQLite store): `micold-daemon orchestrator --api-addr
  0.0.0.0:…` with a GitHub provider pointed at `micold-fake-idp` listed the provider, answered 404 on
  `/auth/local`, logged one `BOOTSTRAP-CODE-ONCE` line; the logged code signed the first identity in
  as owner (cookie `Secure`), and the same code for a second identity was refused.
- Not run in the cloud: the kind suite `crates/micold-e2e/tests/auth/signin.rs` (no kind, kubectl or
  helm here); CI's kind job runs it.

What the tests fail on before M2 (reasoned, not observed): `/auth/start`, `/auth/callback` and
`/auth/token` are not in `ROUTES`, so every `ws_signin` and kind `signin.rs` case gets 404 at its
first step; `AuthStore` has no `invite_by_hash` or claim methods, so `decide_tests` and the new store
cases do not compile.

## M3 (T029-T035)

Tests first this time (cloud, one session, 2026-12-08). Red evidence, observed before any M3 source
change: `jest` over `packages/protocol/tests/real/httpAuth.test.ts`, `packages/protocol/tests/mock.test.ts`,
`apps/client/tests/app/signIn.test.tsx`, `apps/client/tests/auth/AuthGate.test.tsx` and
`apps/client/tests/i18n/catalog.test.ts` ended `Test Suites: 5 failed, 2 passed` and `Tests: 18 failed,
61 passed`: `httpAuth.test.ts` did not load (`Cannot find module '../../src/real/httpAuth'`), the mock
returned a session for the new outcomes (`uninvited`, `rateLimited`, `expired`, `removed`,
`invalidInvite`), the sign-in page had no refusal text, redirecting or completing state, `AuthGate`
redirected before a restore answered, and the catalog lacked the seven `signin.*` keys.

Green: the same command, then the whole client and protocol suite (`jest --config
apps/client/jest.config.js`: 169 suites, 1403 tests), `tsc --noEmit` in `apps/client` and
`packages/protocol`, `eslint` in `apps/client`, `scripts/tests/local-stack.test.sh` (a new case for the
identity-provider port) and `scripts/tests/e2e-kind.test.sh` (the M2 nit: the sign-in grep now names
the exact `MICOLD_E2E_SIGNIN_NAMESPACE="$ns-signin"` assignment).

T029 (`apps/client/e2e/stack/signin.spec.ts`) was written before `local-stack.sh`, `stackProcess.ts`
and the client changed. It could not be run red here: no Playwright browsers, and no orchestrator
with a provider in this sandbox's stack before M3. Reasoned failure before M3: the stack had no
`MICOLD_LOCAL_IDP_PORT` (the `idp` option sets variables nothing reads, so the first
`page.goto` finds the local-only sign-in page), `/auth/providers` is empty there, and the page offers
only **Sign in with Local orchestrator**, so `getByRole("button", { name: "Sign in with GitHub" })` never appears.


## M4 (T036-T045)

Honest record: the M4 tests and code were written together, not one red behaviour at a time, and the
kind suite (`crates/micold-e2e/tests/auth/ops.rs`) could not run here (no kind, docker or Postgres).
Red evidence is by construction on `origin/main`: `invite_create`, `user_set_role`, `user_remove` and
`identity_unlink` are not request types (`unknown_type`), `/auth/link/start` is a 404, the store has no
guarded calls, `bootstrap-code --reset` and `orchestrator config check` are refused by the argument
parser; so every case of `ws_users.rs`, `ops.rs` and the new store-suite cases fails there.

Green (this tree): `cargo test -p micold-core --lib orchestrator::users` (8: last owner incl. 20
rounds of two mutual changes on threads, unknown vs last owner, link of another user's identity, link of
a user removed meanwhile, last identity, the reset matrix, audit without token or email),
`--test orchestrator -- ws_users store_suite ws_signin ws_auth` (143, SQLite and memory),
`--lib orchestrator::auth_check` (4), `-p micold-e2e --lib secret_scan` (3), `jest` 170 suites 1411
tests (`tests/real/users.test.ts`: wire names, refusals, the mock's rules), `tsc` and clippy clean.
The e2e of T036 compiles (`cargo test -p micold-e2e --test auth --no-run`).

## Close (2026-12-08)

- Run evidence (T052): CI on the M4 head `1b15047ad` was green for build + test, fmt + clippy, `orchestrator end to end on kind` (suite `auth`, T008/T019/T036/T048a/T048b/T044), `local stack on kind`, `web client e2e on the real stack` (`signin.spec.ts`, T029), `web client` (jest, tsc) and the sandbox and sshd jobs. `mutants on the diff` was cancelled. The kind job does not run in the cloud; this is its only run.
- Mutants (T050, partial): six deliberate mutants (token expiry, invite email rule, last owner in memory and SQL, flow expiry, refresh Origin check) were caught by the named tests and restored (tdd-verify at close). No per-behaviour red was recorded for the rest: history is squashed and tests were written with the code (see above).
- T054, T055: `ws_auth.rs` and `ws_users.rs` now assert the exact reply (`reason: unsupported` past the role gate; `refused` for a reused invite) instead of "not forbidden" / any error.
