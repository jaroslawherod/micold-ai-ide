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
| T008 | The deployed ops port serves `/metrics` and counts a held link | `micold-e2e ops::endpoints::metrics_counts_a_held_link_on_the_ops_port` | CI only (no kind here) | CI |
| T013 | Scrape annotations render with ops on, follow `ops.port`, yield to `podAnnotations`, vanish with ops off | `scripts/tests/chart-defaults.test.sh` | skips without helm here; CI's `kube-chart` job runs it | CI |
