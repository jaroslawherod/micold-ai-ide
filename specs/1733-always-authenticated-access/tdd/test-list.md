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

## M2

| Behaviour | Level | Test | Traces to |
|---|---|---|---|
| An invited GitHub identity signs in end to end and its token opens a socket; the orchestrator sends the client secret from its file | outer | kind `signin.rs::invited_github_and_google_identities_sign_in_with_the_email_rule_both_ways`; `ws_signin.rs::an_invited_github_identity_signs_in_and_its_token_opens_a_socket` | US2-2, FR-004 (T019) |
| A Google invite for an email needs it verified and equal; a refusal spends nothing | outer | same kind case; `ws_signin.rs::a_google_invite_for_an_email_needs_it_verified_and_equal` | US2-3, FR-010 (T019) |
| An uninvited identity is refused with no row and one audit entry | outer | kind `an_uninvited_identity_leaves_zero_rows_and_one_refusal_entry`; `ws_signin.rs` | US3-1, SC-003, FR-009, FR-021 (T019) |
| An unlinked identity with an existing user's email is refused and not linked | outer + inner | kind `an_unlinked_identity_with_an_existing_users_email_is_refused_and_not_linked`; `decide_tests` | FR-018 (T019, T020) |
| Tampered state, replayed callback and code, wrong verifier, unlisted redirect URI are refused | outer | kind `tampered_state_replayed_code_wrong_verifier_and_unlisted_redirect_are_refused`; `ws_signin.rs` | US2-4, US2-5, FR-005 (T019) |
| Provider timeout, malformed answer, error status and cancel store nothing | outer | kind `a_provider_timeout_or_malformed_answer_refuses_and_stores_nothing`; `ws_signin.rs` | US2-6 server side (T019) |
| 20 concurrent invite redeems and 20 bootstrap attempts give one success | outer + inner | kind `twenty_concurrent_redeems_of_one_invite_give_one_success`, `a_generated_bootstrap_code_is_logged_once_binds_one_owner_of_twenty_and_never_again`; `ws_signin.rs`; `decide_tests` | SC-004, FR-011 (T019, T020) |
| A burst is throttled with `Retry-After` while another client is not | outer | kind `a_burst_is_throttled_with_retry_after_while_another_client_is_not`; `ws_signin.rs` | FR-017 (T019) |
| `/auth/local` is 404 on the provider release; both providers are listed | outer | kind `the_local_link_does_not_exist_on_the_provider_release` | US6-3, US2-1 server side (T019, T048b) |
| A generated code is logged once on one marked line and never once an owner exists; a Secret-file code is never logged | outer | kind bootstrap cases | US4-1..4, FR-013 (T019, T027, T048b) |
| `decide` truth table, claims leave no row on loss, bootstrap expiry and second use, arming | inner | `signin.rs::decide_tests`, `store_suite.rs` claim cases | FR-009..011, FR-013 (T020, T023, T024) |
| Flow table once/expiry/bound; PKCE S256 | inner | `flow.rs` tests | FR-005 (T022) |
| ID-token claim checks and JWS shape; fake key signs what its JWKS verifies | inner | `idp.rs` tests, `fake_idp.rs` tests | FR-004, FR-024 (T021, T025) |

## M3

| Behaviour | Level | Test | Traces to |
|---|---|---|---|
| Only configured provider buttons show; GitHub and Google flows land signed in on the requested route; an uninvited identity sees the translated refusal; cancel offers retry; a reload restores the session from the cookie with no token in storage | outer | `apps/client/e2e/stack/signin.spec.ts` | US2 (T029) |
| Provider sign-in start, callback completion, one restore per auth service, retry keeps the kept `returnTo` | inner | `packages/protocol/tests/real/httpAuth.test.ts`, `tokenSession` cases | FR-004..007 (T030, T031) |
| Sign-in screen words each refusal; the route guard waits for restore | inner | `apps/client/tests/app/signIn.test.tsx`, `tests/auth/AuthGate.test.tsx`, `tests/i18n/catalog.test.ts` (en/pl) | US2-3, US2-6 (T032, T033) |

## M4

| Behaviour | Level | Test | Traces to |
|---|---|---|---|
| Invite created over the socket and redeemed; role change and removal cut sockets and refresh within 2 s; last owner cannot be removed or demoted; second provider links, another user's identity refused; `bootstrap-code --reset` only with no owner; `config check` names every fault by key; non-loopback bind without a provider refuses to start; secret scan of logs, error bodies, audit rows and a DB dump | outer | kind `crates/micold-e2e/tests/auth/ops.rs` | US3, US4, US7, SC-007 (T036, T044) |
| The same operations in process, SQLite and memory, including 20 rounds of two mutual demotions | outer + inner | `ws_users.rs`, `store_suite.rs`, core `orchestrator::users` | FR-014..018 (T037..T040) |
| `config check` validators; `--reset` matrix | inner | `auth_check.rs` tests, `auth_cli.rs` tests | FR-019 (T041, T042) |
| Generated message types and mock rules | inner | `packages/protocol/tests/real/users.test.ts` | FR-023 (T043) |
| Secret scan helper | inner | `crates/micold-e2e` `secret_scan` tests | SC-007 (T044) |

State: every row above is test-after (see `verification.md`); mutation evidence for six mutants is in the cycle log.
