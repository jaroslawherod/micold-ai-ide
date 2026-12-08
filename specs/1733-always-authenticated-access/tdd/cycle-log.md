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
