# TDD test list, #1733 M1

| Behaviour | Level | Test | Traces to |
|---|---|---|---|
| A socket with no or an invalid first frame is closed 4408/4401 and receives nothing | outer | `crates/micold-e2e/tests/auth/sockets.rs::a_socket_without_a_valid_first_frame_is_closed_and_sent_nothing`; daemon `ws_auth.rs` | US1, SC-001 (T008, T010) |
| The same socket is accepted after a local link is redeemed; the link works once | outer | `sockets.rs::the_same_socket_is_accepted_after_a_link_is_redeemed_and_the_link_works_once`; `ws_auth.rs::a_redeemed_link_gives_a_token_the_socket_accepts_and_a_second_use_is_refused` | US1 (T008, T010) |
| A role change reaches the next message; a removal closes the socket within 2 s | outer | `sockets.rs::a_role_change_applies_to_the_next_message_and_a_removal_closes_the_socket_within_two_seconds`; `ws_auth.rs` | SC-005, SC-006 (T008, T010) |
| Refresh rotates; the old cookie revokes its family; refresh needs an allowed Origin | outer | `crates/micold-e2e/tests/auth/refresh.rs`; `ws_auth.rs::refresh_over_the_listener_rotates_and_the_old_cookie_is_a_replay` | US1 (T008, T010) |
| The first local link on an empty install creates the local owner; a reinstall is empty again | outer | `crates/micold-e2e/tests/auth/fresh.rs` | US6 (T008, T048a) |
| Token sign, verify, kid rotation, expiry, leeway, garbage; limiter; `Secret` Debug; local link once/expiry/owner creation | inner | core unit tests in `token.rs`, `ratelimit.rs`, `redact.rs`, `store_suite.rs` | US1, US6 (T009) |
| A non-loopback `--api-addr` without a provider is refused naming the key; loopback and non-loopback ops start; the signing key is generated 0600 and reused | inner | `config.rs` tests `a_non_loopback_api_address_without_a_provider_is_refused_naming_the_key`, `a_loopback_api_address_and_a_non_loopback_ops_address_start`, `a_signing_key_is_generated_private_under_the_data_dir_and_reused` | US5 (T046) |
| `/auth/local` is 404 on a non-loopback bind | inner | `ws_auth.rs::the_local_link_does_not_exist_on_a_non_loopback_bind` | US6 (T010) |
| `RealOrchestratorApi` sends the auth frame first, resumes by sequence after refresh, sends a renewal frame, closes on deauthenticate; `createLocalAuth` returns the redeemed token | inner | `packages/protocol/tests/real/socketAuth.test.ts` | US1 (T011) |
