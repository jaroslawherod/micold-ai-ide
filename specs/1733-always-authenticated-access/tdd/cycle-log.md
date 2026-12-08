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
