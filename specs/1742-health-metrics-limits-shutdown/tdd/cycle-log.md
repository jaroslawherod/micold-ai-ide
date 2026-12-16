# TDD cycle log, #1742

No `tdd/test-list.md`: as in #2309, the tasks' test entries are the list and this log records the
evidence. Where a test and its code were written in the same cycle (M1 unit 1 could not build: the
shared build lock was held throughout), red is shown by a deliberate mutant of the code instead.
The mutants were run in M1 unit 3, each alone: core ones with `cargo test -p micold-core --lib
orchestrator::metrics` (5 tests), daemon ones with `cargo test -p micold-daemon --test orchestrator
metrics::` (5 tests). A first attempt in unit 2 matched none of its rustfmt-split
patterns and proved nothing; the results below are from the rerun.

## M1

| Task | Behaviour | Test | Red (before the change) | Green |
|---|---|---|---|---|
| T003/T004 | A fresh `Metrics` renders the contract text byte for byte | `micold_core orchestrator::metrics::tests::a_fresh_render_is_the_contract_text` | mutant: `render` returns after the first family: `a_fresh_render_is_the_contract_text`, `counted_values_are_rendered_in_their_series`, `every_label_value_is_rendered` fail | yes |
| T003/T004 | Every `Channel`, `Direction`, `RefusalKind` label is rendered; label sets closed (FR-010) | `every_label_value_is_rendered`, `counted_values_are_rendered_in_their_series` | label test: the `render` mutant above; values: mutant `add_bytes` adds `n / 2` fails `counted_values_are_rendered_in_their_series` and `concurrent_counts_are_exact` | yes |
| T003/T004 | A guard counts until dropped, also through a panic | `a_guard_counts_until_dropped_even_through_a_panic` | mutant: `ConnectedGuard::drop` does nothing: it and `concurrent_counts_are_exact` fail | yes |
| T003/T004 | Counts from 8 threads are exact | `concurrent_counts_are_exact` | fails under the `n / 2` and the `drop` mutants | yes |
| T007/T009 | `GET /metrics` on the ops listener is 200 with the rendered text and type; `POST` is 405 | `orchestrator::ops::tests::metrics_answers_200_with_the_rendered_text` | on `origin/main` the route answered 404 (the replaced assertion) | yes |
| T006/T010/T011 | One link and two clients read 1 and 2; a client leaves and it reads 1 (US1.1, SC-001) | `tests/orchestrator metrics::links_and_clients_are_counted_while_connected` | written after the code; red by mutant (unit 3): `ws.rs` takes no `ConnectedClients` guard → this test alone fails | yes |
| T006/T010/T011 | Byte series grow with traffic both ways and never go back (US1.2) | `metrics::byte_counters_grow_with_traffic_and_never_go_back` | written after the code; red by mutant (unit 3): `link.rs` counts no link bytes in → this test alone fails | yes |
| T006/T012 | Each sign-in 429 is one `sign_in_rate` refusal (US1.3, FR-009) | `metrics::each_sign_in_429_is_one_sign_in_rate_refusal` | written after the code; red by mutant (unit 3): `auth_http.rs` counts no `SignInRate` refusal → this test alone fails | yes |
| T006 | The client API port answers `/metrics` as any unknown path; ops `POST` 405 (US1.4, FR-001) | `metrics::only_a_get_on_the_ops_port_is_served` | guard test, no red (no listener but ops ever routed it). First run failed: a request without upgrade headers is dropped unanswered by the API port; the test now sends a WebSocket upgrade, which the path check answers 404 | yes |
| T006 | With no ops address the client API port answers `/metrics` 404 (edge case "ops listener not configured") | `metrics::without_an_ops_address_no_port_serves_metrics` | guard test, no red (added after Review B F5) | yes |
| T008 | The deployed ops port serves `/metrics` and counts a held link | `micold-e2e link::metrics::metrics_counts_a_held_link_on_the_ops_port` | CI only (no kind here) | CI |
| T013 | Scrape annotations render with ops on, follow `ops.port`, yield to `podAnnotations`, vanish with ops off | `scripts/tests/chart-defaults.test.sh` | skips without helm here; CI's `kube-chart` job runs it | CI |

## M2

Reds below were observed before the code existed: each new symbol was a stub calling
`unimplemented!()`, and the run failed with `not implemented`.

| Task | Behaviour | Test | Red (before the change) | Green |
|---|---|---|---|---|
| T015/T019 | `Limit` parses a positive integer to `On(n)`, `"off"` to `Off` (FR-006) | `micold_core orchestrator::limits::tests::a_positive_integer_is_on_and_off_is_off` | `cargo test -p micold-core --lib orchestrator::limits`: `panicked at crates/micold-core/src/orchestrator/limits.rs:34:9: not implemented` (5 failed) | 5 passed |
| T015/T019 | `0`, negatives, > u32 and other words fail naming the key (FR-006) | `zero_negative_and_other_words_fail_naming_the_key` | same run, `not implemented` | yes |
| T015/T019 | A full bucket admits `burst` at once, refuses the next with the time to one token (US2.1) | `a_full_bucket_admits_its_burst_at_once_and_refuses_the_next` | same run, `limits.rs:62:9: not implemented` | yes |
| T015/T019 | One token refills after `1/rate` s, and only one (US2.3) | `one_token_refills_after_one_over_the_rate` | same run | yes |
| T015/T019 | After a full window the burst is back, never more | `the_burst_is_back_after_a_full_window_and_never_more` | same run | yes |
| T021 | `ServerMessage::rate_limited` is the contract frame | `micold_core client_api::messages::tests::a_rate_limited_refusal_is_the_contract_frame` | `cargo test -p micold-core --lib client_api::messages::tests::a_rate_limited_refusal_is_the_contract_frame`: `panicked at crates/micold-core/src/client_api/messages.rs:1697:9: not implemented` | 1 passed (unit 2) |
| T016/T020 | No `[limits]` → `On(20)`, burst 100; `"off"` → `Off`; `0` rate or burst fails naming the key (FR-006) | `micold-daemon orchestrator::config::tests::{without_a_limits_table_the_session_limit_is_20_per_second_burst_100, the_session_limit_can_be_turned_off_explicitly, a_zero_session_rate_or_burst_fails_startup_naming_the_key}` | `cargo test -p micold-daemon --lib orchestrator::config::tests`: `panicked at crates/micold-daemon/src/orchestrator/config.rs:308:9: not implemented`, `FAILED. 6 passed; 18 failed` (every `resolve` test reaches the stub) | `cargo test -p micold-daemon --lib orchestrator::config`: 24 passed |
| T017/T022 | Over-budget request refused `rate_limited`, connection open, refill, per-connection isolation, terminal input exempt, metric count, `off` (US2.1-2.4, FR-009) | `micold-daemon --test orchestrator ws_rate_limit::*` (6) | red observed before `request()` enforced (stub accepted every request) | `cargo test -p micold-daemon --test orchestrator ws_rate_limit`: 6 passed |
| T018/T023/T024 | Client copy for `rate_limited`; Playwright `rate-limit.spec.ts`; chart `[limits]` | `apps/client/tests/session/errors.test.ts`, `e2e/rate-limit.spec.ts`, `scripts/tests/chart-defaults.test.sh` | CI-only (jest env and helm are not installed in this worktree; `tsc --noEmit` clean) | CI |
| T026/T031 | `ByteBucket` holds a sender above the rate within 10% over 10 s (SC-005); a frame over the capacity is debt and the wait covers it; below the rate no wait | `micold_core orchestrator::limits::tests::{a_sender_above_the_rate_is_held_within_ten_percent_of_it_over_ten_seconds, a_frame_over_the_capacity_is_debt_and_the_wait_covers_it, below_the_rate_there_is_no_wait}` | written with the type (the unit run is seconds): red = no `ByteBucket` (compile error) | 9 passed |
| T026/T031 | `KeyedLimiter` refuses one key over its limit, admits another | `a_keyed_limiter_refuses_one_key_over_its_limit_and_admits_another` | no trait (compile error) | passed |
| T027/T032 | Defaults `upgrades_per_minute` 60, `link_bytes_per_second` 32 MiB; `"off"`; zero names the key (FR-006) | `micold-daemon orchestrator::config::tests::{the_upgrade_and_link_limits_default_to_60_and_32_mib_and_accept_off, a_zero_upgrade_or_link_limit_fails_startup_naming_its_key}` | fields absent (compile error) | passed |
| T028/T033/T034 | Upgrade over the per-address limit closed 4429 `rate_limited` before any frame; other address served; forwarded address behind a trusted proxy; untrusted peer cannot pick its key; `upgrade_rate` counted (US2.5, FR-003a, FR-009) | `--test orchestrator ws_upgrade_limit::*` (3) | the test module compiled against the stub options; passed on first run with the limiter in place; red run afterwards (review B F2): `UpgradeLimit::hit` made to return `None`, `ws_upgrade_limit` rerun: 3 of 3 failed, then reverted | 3 passed |
| T029/T035 | Inbound daemon traffic held within 10% of the cap over 5 s, another daemon served meanwhile; terminal input above the outbound cap is slowed to the cap, never `busy` (SC-005, R4) | `--test orchestrator link_bandwidth::*` (2) | outbound: red observed, 468017 bytes in 5 s = 2.34x the cap (the next frame was judged before the relay had charged the last: the relay's charge raced the socket's readiness check) | fixed by `TerminalHandle::drained`; 2 passed |
| T030/T036 | A 4429 close is the rate-limited reconnecting state and retries after the normal backoff; 1008 unchanged | `packages/protocol/tests/connection.test.ts`, `real/RealOrchestratorApi.test.ts`, `real/BrowserTransport.test.ts`; `apps/client/e2e/rate-limit.spec.ts` | jest run after the code (the state field did not exist: type error) | 47 passed in the three suites; Playwright left to CI. No red run kept: accepted deviation, see drift-M3.md |
| T037 | Chart and guide keys | `scripts/tests/chart-defaults.test.sh` | helm not installed here | CI |

The bucket counts in thousandths of a token (integers), not the data model's `f64`: a refill of
`rate` per second is exactly `rate` per millisecond, so the boundary tests cannot round wrong.
