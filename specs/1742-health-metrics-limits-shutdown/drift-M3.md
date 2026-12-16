# Plan drift, M3

Unplanned (touched, needed by a task):
- `crates/micold-daemon/src/orchestrator/directory.rs` (`LinkDirectory::outbound_ready_at`, default none; `ws.rs` has no hub, only the directory), `terminal.rs` (`TerminalHandle::drained`: the socket waits until the relay charged the input before judging the next frame, T035).
- `crates/micold-core/src/daemon_config/mod.rs` (the two `[limits]` keys, T032), `crates/micold-daemon/src/orchestrator/mod.rs` (trusted proxies to the client API options; the link rate to the hub).
- `packages/protocol/src/api.ts` (`RATE_LIMITED_CLOSE`), `types.ts` (`rateLimited` on the reconnecting state), `real/RealOrchestratorApi.ts` (the live client's close handling; T036 named `ConnectionManager.ts` and `BrowserTransport.ts`), `mock/index.ts` (`dropConnectionRateLimited` for the Playwright case), `apps/client/src/components/ConnectionBanner.tsx` (the copy), `scripts/tests/chart-defaults.test.sh`, `deploy/helm/micold/templates/_helpers.tpl`, `templates/orchestrator-config.yaml`, `values.schema.json` (T037: as in M2, the config is rendered in orchestrator-config.yaml).
- `crates/micold-daemon/tests/orchestrator/ws_rate_limit.rs` (the `LimitSettings` literal gains `..default()`).

Missing (planned, not touched):
- `templates/deployment.yaml`: T037 landed in orchestrator-config.yaml, as in M2.
- `crates/micold-daemon/src/orchestrator/ws.rs` waits per frame bound for a daemon, and `client.rs` `relay` waits at its start: the shape matches T035; `Conversation::send` and the terminal relay keep their sync signatures.

Known limit: the link rate reaches the hub from the client API's options, so an orchestrator started without `--api-addr` leaves links uncapped.

Review A findings left open (recorded, not fixed here):
- A frame bound for a capped daemon makes the client socket's loop wait its turn (T035 and research R4 say so): another daemon's traffic on the same socket waits behind it for up to the debt. Left as designed.
- The buckets are per link entry (T035): a relink starts with full ones. The link rate is applied only when a client API listener is configured.
- T029 now has all five cases (review B F1): inbound at the cap with another daemon unaffected; terminal input held to its own cap while the daemon's terminal output floods inbound (outbound and inbound each within bounds, output frames keep arriving, no `busy`/end); an ordinary request toward a daemon whose outbound link is saturated is answered and the route stays open. A request whose reply must cross a saturated inbound link waits behind the daemon's queued output (past the 2 s list deadline), by design of the inbound cap.

Review B round 1 notes:
- plan-drift.sh UNPLANNED `apps/client/e2e/rate-limit.spec.ts`, `connection.test.ts`, `BrowserTransport.test.ts`, `RealOrchestratorApi.test.ts`, `ConnectionManager.ts`, `BrowserTransport.ts`: the tests and client code of T030/T036. MISSING `list.rs`: unchanged by design (R4).
- T030/T036 have no kept red run (the jest suites were run after the code; the state field did not exist, a type error). Accepted deviation. T028/T034 got a real red run (limiter disabled, 3 of 3 failed).
