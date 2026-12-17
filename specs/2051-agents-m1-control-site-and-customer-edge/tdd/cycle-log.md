# TDD cycle log, M1 (#2051)

Exceptions, stated plainly: M1 was written over three units; the daemon code (`edge_registry`, `edge_controller`, link routing, `edge` subcommand) was committed as WIP before it compiled, and its integration tests (`edge_enroll.rs`, `edge_controller.rs`) landed in the following commit, so red-before-green is not visible in git history for those. Their value was checked afterwards instead:

| Behaviour | Test | Evidence |
|---|---|---|
| New edge is `Offline(NeverConnected)`; link makes `Online`; drop `Offline(LinkClosed)`; `CertificateExpired`; `lastSeen` throttle 15 s; foreign status overwritten | `tests/edge_controller.rs` (5) | green; first run failed to build only for a missing `[[test]]` entry |
| Bound token enrolls and links; second enrollment of a bound name refused; no `Edge` -> `CertificateNotEnrolled`; no `edge-mcp` -> `KindMismatch`; second link -> `DuplicateName`; edge link without certificate refused | `tests/edge_enroll.rs` | first run red: the second-enrollment test panicked at token creation (the service already refuses a second token), test corrected to treat that as the refusal; the certificate-less link case was added after review A found the gap (red by reading: `certify` returned `Linked(None)`) |
| Committed CRD equals `crd()` | `committed_crd_matches_the_generated_one` | red until `edge.yaml` generated |
| rfc3339 round trip | `edge_controller::tests` | red on the first expected string (`09:33:20` vs `10:13:20`), fixed |

# TDD cycle log, M2 (#2051)

Exception, stated plainly: the M2 code (`edge/upstream.rs`, `orchestrator/edge_proxy.rs`, link frames, order grants) was committed as WIP in 08f2920a9 before its integration tests, which landed in eed571c01. Red-before-green is not visible in git history for T020-T024; the tests' value was checked after. The review A fixes added unit tests in the same commit as the fix, so their red run is not recorded either:

| Behaviour | Test | Evidence |
|---|---|---|
| `tools/list` and `tools/call` proxied over a real link; two sessions' concurrent calls not mixed | `edge_mcp_proxy::tools_list_and_call_cross_the_link_and_concurrent_calls_are_not_mixed` | tests after code; green |
| A dropped link fails a waiting call `-32001 edge "<name>" is offline` within 1 s; a new link serves the same session without restart | `edge_mcp_proxy::a_dropped_link_fails_a_waiting_call_offline_and_a_new_link_serves_the_same_session` | tests after code; green |
| `Mcp-Session-Id` and bearer checked; an ended task loses its grant | `edge_mcp_proxy::the_session_id_and_the_bearer_are_checked_and_an_ended_task_loses_its_grant` | tests after code; green |
| Relay presents the minted grant, relay name `edge-<name>-<server>`, tool prefix | `edge_relay::a_session_reaches_an_edge_server_through_its_relay_with_the_minted_grant` | tests after code; green |
| CRLF event stream split into its events (review A F5) | `edge::upstream` unit `a_crlf_event_stream_is_split_into_its_events` | added with the fix (d7a424e8e); green; red not recorded |
| End hook runs for a removed row only, and for a forgotten daemon (review A F2, F3) | `task_book` unit `the_end_hook_runs_for_a_removed_row_only_and_for_a_forgotten_daemon` | added with the fix (d7a424e8e); green; red not recorded |
| Two control-site sessions with the same JSON-RPC id get distinct upstream ids on the shared upstream session and their own id back; a notification keeps no id (review A full round F1) | `edge::upstream` units `two_callers_with_the_same_request_id_get_distinct_upstream_ids_and_their_own_back`, `a_notification_keeps_no_id` | red first: did not compile (`own_id`, `restore_id` missing); green after the edge rewrites ids |
