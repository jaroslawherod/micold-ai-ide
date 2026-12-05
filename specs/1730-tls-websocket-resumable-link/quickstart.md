# Quickstart: #1730

## By hand

1. Make a test CA and certificates (any tool; `rcgen` in tests). The daemon certificate needs SAN
   URI `urn:micold:daemon:<wire id>`; the server certificate the orchestrator's host name.
2. Orchestrator config:
   ```toml
   [link_listener]
   listen = "0.0.0.0:8443"
   cert_file = "/etc/micold/server.pem"
   key_file = "/etc/micold/server.key"
   client_ca_file = "/etc/micold/ca.pem"
   ```
3. Daemon `daemon.toml` on another machine:
   ```toml
   [orchestrator]
   url = "https://orch.example:8443"
   ca_file = "/etc/micold/ca.pem"
   cert_file = "/etc/micold/daemon.pem"
   key_file = "/etc/micold/daemon.key"
   ```
4. `micold-daemon remote status` shows `linked (tls-websocket)`; the orchestrator lists it `online`.
5. Cut the network for 60 s (`iptables -I OUTPUT -d <orch> -j DROP`, then remove): a client
   watching a session's terminal sees every line once.

## Test layers

| Layer | Where | Covers |
|---|---|---|
| core unit | `orchestrator/cert_identity.rs`, `resume.rs`, `revocation.rs`, `dial.rs`, `announce.rs`, `daemon_config` tests | FR-003 fields, Backlog/Receiver invariants and bounds, gap counts, refusal messages, rule L2, status mapping |
| daemon unit | `orchestrator_link/tls.rs` (`classify_tls`), `carrier/ws_stream.rs` (adapter over a duplex) | FR-011, FR-005 |
| integration `tests/orchestrator_tls/` | real orchestrator with `[link_listener]` + real dialer, rcgen certs | US1, US2, SC-004 (one test per case), FR-010 (replace files between dials) |
| integration `tests/orchestrator_resume/` | cut-proxy (TCP and Unix) between dialer and orchestrator, paused or real clock | US3 (incl. overflow gap, ended stream, subscribe while down), US4, Edge Cases (orchestrator restart, two clients) |
| soak (ignored by default, `--ignored`) | same binary, 60 s real drop, 20 runs per carrier | SC-002 |
| non-loopback | `tests/orchestrator_tls/` with the first non-loopback address, skipped without one | SC-001 |
| existing suites unchanged | `scripts/gate.sh` | SC-005 |

## Results (M3, cloud run)

| Check | Result |
|---|---|
| SC-002 soak, `cargo test -p micold-daemon --test orchestrator_resume -- --ignored twenty_60` | 20 x 60 s real cuts per carrier (Unix, mTLS WebSocket), session at 50 lines/s and 10 structured events/s (`SessionTitleChanged` from the daemon's broadcast): every line and every event once and in order, no gap notice, in all 40 runs (2358 s, both carriers in parallel; close-out re-run with the event source) |
| SC-003, same binary, `--ignored five_minute` | 5-minute outage on a paused clock, both carriers: dials after the backoff grew <= one per 15 s, session alive throughout, link restored and `online` |
| SC-001, `orchestrator_tls` `sc001_...` | mTLS link over the host's non-loopback address (listener bound there only), `online` with its certificate's id; skipped with a reason on a host with no route |
| SC-005 | `cargo test --workspace`: 7546 passed, 7 failed, all environment-only (root-run permission tests, `ssh-keygen` signing test); fmt and clippy green via `scripts/gate.sh`; `scripts/tests`: only `container-runtime` and `local-stack-kind` red (no container runtime, outside this diff). nextest is not installable here, so the test step was raw `cargo test --workspace` |
| "By hand" 1-5 | Not run by hand: it needs a second machine and `iptables`. Steps 1-4 are what `orchestrator_tls` runs (test CA, `[link_listener]`, `[orchestrator]`, `linked (tls-websocket)`, `online`); step 5 is the soak's cut |

Not covered: requests a client sends while the link is down are not events (600 queued requests
answered in one burst overrun the 64-frame live queue and end the route `SlowConsumer`, by design).
