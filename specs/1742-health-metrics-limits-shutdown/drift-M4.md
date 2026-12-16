# Plan drift, M4

Unplanned (touched, needed by a task):
- `crates/micold-daemon/src/carrier/ws_stream.rs`: `WsStream::closing_with` (a TLS link's shutdown sends Close 1012) and `peer_close` (the dialing side reads the code); T046/T048 named `link.rs`, `link_listener.rs` and `tls.rs`.
- `crates/micold-daemon/src/orchestrator/db/mod.rs`: `StoreHandle::close` (async, runs `pool.close()` on the store's own runtime) for the last step of the drain (T047).
- `crates/micold-daemon/src/orchestrator/mod.rs`: `Shared` carries the `Shutdown`; `serve_all` takes it; `run` installs the signal handlers.
- `packages/protocol/src/api.ts` (`GOING_AWAY_CLOSE`, `GOING_AWAY_JITTER_MS`), `types.ts` (`rollout` on the reconnecting state), `real/RealOrchestratorApi.ts` (the live client's close handling; T049 named `ConnectionManager.ts` and `BrowserTransport.ts` only, as in M3), `mock/index.ts` (`goingAway` for the Playwright case), `apps/client/src/components/ConnectionBanner.tsx` (a rollout shows nothing).
- Test supports: `tests/orchestrator/support.rs` (`Orchestrator::exited`), `orchestrator_tls/tls_support.rs` (`tls_orchestrator_draining`), `tests/support/enroll_rig.rs` (a stop token), `crates/micold-e2e/tests/restart/main.rs` (the tokens helpers declared once for two tests), `scripts/e2e-kind.sh` (runs `restart shutdown` on the tokens release).
- `crates/micold-daemon/src/orchestrator/enroll_http.rs`: `serve` and `EnrollListener::start` take the stop token.

Missing (planned, not touched):
- `crates/micold-daemon/src/orchestrator_link/tls.rs`: the close code is read by `WsStream`, so the dialer needed no change.

Accepted limits:
- US3.3 is proved with a request held in the `LinkDirectory` (the hook every client request goes through), not with a stalled SQL write: the connection task is the same, so the drain waits for it either way.
- A unix-socket link is closed as today (the transport shuts down); only the TLS carrier has a close code to carry 1012.
- Playwright `reconnect.spec.ts` runs against the mock build; the real wire (frame, close code, jitter) is the jest suites.
- The kind test cannot run here; it runs in CI's `kube-e2e` job. #1740's T042 (pod delete, SC-002 in the gateway suite) and T048 (metrics scrape) wait on this milestone and are left to #1740.
