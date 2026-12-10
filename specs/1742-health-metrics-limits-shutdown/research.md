# Research: Metrics, rate limits, bandwidth caps and graceful shutdown (#1742)

Each decision names what was chosen, why, and what was rejected.

## R1. Metrics exposition: hand-rolled text in `micold-core`

- **Decision**: A new `micold_core::orchestrator::metrics` module holds a `Metrics` struct of
  atomics (gauges and counters) and renders Prometheus text exposition 0.0.4 itself. The ops
  listener (`crates/micold-daemon/src/orchestrator/ops.rs`, hand-rolled HTTP over `TcpListener`)
  routes `GET /metrics` to it. Label values are closed Rust enums (`Channel`, `Direction`,
  `RefusalKind`), so a per-client, per-session or per-daemon label cannot be written (FR-010). Every
  label combination is rendered from startup with value 0, so series exist before the first event.
- **Rationale**: Four metric families with fixed label sets; the format is a few lines of text.
  The ops listener has no HTTP framework to plug an exporter into. No new dependency (constitution,
  *Dependencies*).
- **Alternatives rejected**: `prometheus` crate (global registry, free-form string labels that
  would let FR-010 be broken at runtime, extra dependency tree); `metrics` +
  `metrics-exporter-prometheus` (brings its own hyper-based HTTP listener, which would duplicate
  the ops listener and needs a gateway-free port of its own anyway).

## R2. What "session" means for FR-003, and the per-session limiter

- **Decision**: A session is one authenticated `/api/ws` connection (one browser tab). Each
  connection's state in `ws.rs` owns its own `TokenBucket` (new, in
  `micold_core::orchestrator::limits`). Every client request frame takes one token, except the
  terminal stream frames (`terminal_input`, `terminal_resize`): the client sends one per keystroke
  chunk (`packages/protocol/src/real/RealOrchestratorApi.ts`, `write` fires `terminal_input`), so
  key auto-repeat (an estimate: typically 25 to 33/s) or a long paste would empty any request budget sized for
  user actions. Those frames are bounded by the link bandwidth cap (R4) instead, which is what
  protects the daemon from them. An empty
  bucket refuses the request with `ServerBody::Error { code: rate_limited, reason:
  "session_rate" }` and leaves the connection open. Defaults: 20 requests/s sustained, burst 100.
- **Rationale**: A bucket owned by the connection is per-session by construction: no shared map,
  no key, nothing to evict, and two tabs of one user never share a budget (US2.4) and users behind
  one proxy never share one (edge case). A token bucket rather than the existing fixed window
  allows the burst a client sends on (re)subscribe and attach. The defaults are about 10x what the
  client sends in normal use (one burst at connect, then about one request per user action).
- **Alternatives rejected**: charging terminal frames too with a default above paste rates (a
  budget that large stops limiting anything else); keying a shared map by user id (breaks US2.4); keying by source
  address (breaks the shared-proxy edge case); delaying requests (rejected by D1, FR-004);
  closing the socket on overflow (other requests of that session in flight would be lost, and
  US2.3 expects the same session to be served again after the window).

## R3. Pre-auth limit for the connection upgrade (FR-003a)

- **Decision**: The existing sign-in limiter (`RateLimiter<String>` in `auth_http.rs`, 10/min per
  address, HTTP 429 `rate_limited`) stays as is for sign-in and token exchange. The new limit adds
  a per-source-address limit on `/api/ws` upgrades, checked in `ws::serve` before the
  authentication frame is awaited, using the same `RateLimiter` type and the same forwarded-address
  rule (the trusted-proxy code at `auth_http.rs` ~394 is moved to one shared function both use).
  Default: 60 upgrades per minute per address. An over-limit upgrade is completed and then closed
  with close code **4429**, reason `rate_limited`.
- **Rationale**: A browser cannot read the HTTP status of a refused WebSocket upgrade: every engine
  reports only a generic error with close code 1006. A close frame with an application code is the
  one refusal all three engines expose identically (US2.6). The client does not branch on
  application close codes today (`BrowserTransport.ts` treats only 1008 as fatal), so a 4429
  branch is new client work (plan, *Wire and client*). 60/min allows a reconnect storm of a whole office behind
  one NAT after a replica restart.
- **Alternatives rejected**: HTTP 429 before the upgrade (reason invisible in browsers); one
  limiter shared with sign-in (an office reconnecting would lock out its own sign-ins); limiting
  daemon-link upgrades the same way (links are mTLS: an unauthenticated peer fails the TLS
  handshake before any upgrade, so there is no unauthenticated upgrade to flood).

## R4. Bandwidth cap per daemon link and direction (FR-005, D2)

- **Decision**: Each daemon link gets two `ByteBucket`s (token bucket counted in bytes), one per
  direction, both from the one configured value. Inbound: the link read loop in `link.rs` awaits
  the bucket for each frame's length after reading it and before reading the next, so a fast daemon
  is slowed by TCP back pressure. Outbound: **charging and waiting are split**.
  - *Charge*: the existing sync `Hub::to_daemon` charges the link's outbound bucket for every
    frame it queues (a `std::sync::Mutex` held only for the arithmetic, never across an await).
    Every path toward a daemon goes through it, including the sync `Conversation::send`
    (`list.rs` ~204) and the terminal relay's `SessionInput`/`SessionResize` (`terminal.rs`
    ~248-268), so accounting is exact and no signature changes from sync to async.
  - *Wait*: only a client connection's own reader waits. After the `/api/ws` connection loop in
    `ws.rs` (`serve`, ~418) handles a frame, it records `pace_until = outbound_ready_at(D)` for
    each daemon D the frame touched (a request naming D, or `terminal_input` / `terminal_resize`
    for a terminal open on D), and gates its `socket.next()` `select!` arm on a `sleep_until`
    of it. It never awaits inline, so the ticker and the auth-revalidation arms keep running. The
    local-socket client loop in `client.rs` (~295) does the same. That stops reading the client's
    socket, so the client is slowed by TCP back pressure. Terminal input is charged later, when
    the relay sends it, so the gate can lag the reader by at most the frames in `CONTROL_QUEUE`.
  - Nothing waits in `Conversation::send`, in the terminal relay task, or under a lock. The relay's
    `select!` keeps draining `conversation.recv()`, so daemon output keeps flowing while input is
    paced, and its control queue (`CONTROL_QUEUE`, whose `Full` closes the terminal as `busy`,
    `ws.rs` ~1897) does not fill, because the reader stops feeding it.
  - Frames the orchestrator originates (pings, `LinkResume`, background `Conversation` requests)
    are charged but do not wait; they are small and bounded. A frame larger than the bucket is
  let through and puts the bucket in debt, so no frame is ever refused (traffic is slowed, not
  refused). Burst = cap / 4 (250 ms of traffic), which keeps a 10 s window within 2.5% of the cap
  (SC-005 allows 10%). Default 32 MiB/s per direction.
- **Rationale**: Slowing at the read side pushes back on the sender without buffering in the
  orchestrator. Each link owns its buckets (held in the hub's per-link entry, shared by the routes
  of that link), so other links are untouched (US2.7). Charging upstream of the hub matters: the
  route queues toward a link are bounded (`ROUTE_QUEUE`) and a full one ends the route as
  `slow-consumer` (`Hub::to_daemon`, hub.rs ~487). Throttling the link writer instead would fill
  those queues and refuse the client's route, which FR-005 forbids. With pacing upstream, the
  queues stay short and `slow-consumer` keeps meaning only "the daemon stopped reading".
- **Alternatives rejected (outbound placement)**: in the link writer task (`link.rs` `out_rx` loop)
  or per-route forwarders (both end routes as `slow-consumer` under sustained load, see above);
  raising `ROUTE_QUEUE` (delays the failure, does not remove it, and buffers in memory); an async
  paced `to_daemon` awaited by `Conversation::send` (about 23 sync callers would turn async, and the
  terminal relay would wait under its serial lock and stop reading daemon output); waiting inside
  the terminal relay (fills `CONTROL_QUEUE`, which closes the terminal as `busy`, a refusal).
- **Alternatives rejected**: one bucket for both directions (rejected by D2); refusing or dropping
  frames over the cap (FR-005 says slowed); a global cap across links (one daemon would starve
  others, the thing FR-005 forbids).

## R5. Configuration (FR-006)

- **Decision**: A new `[limits]` table in the orchestrator configuration file, parsed beside
  `[auth]` in `crates/micold-daemon/src/orchestrator/config.rs` into `LimitSettings`. Each key takes
  a positive integer or the string `"off"`; `0`, a negative number or any other string fails
  startup with an error naming the key. In Rust each limit is `Limit = Off | On(NonZeroU32)`, so a
  zero limit is unrepresentable after parsing. The chart passes the table through values
  (`orchestrator.limits.*`).
- **Rationale**: The orchestrator's other policy (sign-in rate) already lives in the file; per
  replica is automatic because each process reads its own copy.
- **Alternatives rejected**: CLI flags (the file is where policy lives; flags are for addresses);
  `0` meaning off (FR-006 forbids it).

## R6. Limiter behind a trait (spec assumption, FR-046 of #1722)

- **Decision**: A `KeyedLimiter<K>` trait in `micold_core::orchestrator::limits`
  (`fn hit(&mut self, key: &K, now_ms: u64) -> Result<(), Limited>`), implemented by the existing
  `RateLimiter<K>`. The sign-in and upgrade limiters are held as `Box<dyn KeyedLimiter<String> +
  Send>`, so a shared store can replace them later. The per-session and per-link buckets are not
  behind the trait: they belong to one connection and would never move to a shared store.
- **Alternatives rejected**: a trait over every limiter (no second implementation is planned for
  per-connection buckets; YAGNI).

## R7. Graceful shutdown (FR-007, FR-008)

- **Decision**: A `Shutdown` handle in `crates/micold-daemon/src/orchestrator/shutdown.rs` built
  on `tokio_util::sync::CancellationToken` and `tokio_util::task::TaskTracker` (`tokio-util` is
  already a dependency; the root `Cargo.toml` entry gains the `rt` feature, which `TaskTracker`
  needs: today it has only `codec`). Order on the first
  SIGTERM or SIGINT:
  1. `Readiness` gains a `draining` flag; `/readyz` answers 503 from then on.
  2. Accept loops (`ws::serve`, the link listener, the enrollment listener) stop accepting.
  3. Each connection task is told to drain: it finishes the frame it is handling, sends its
     notice, flushes its outbound queue, and ends.
     - Web client: unsolicited `{"type":"going_away"}`, then close code **1012** (Service
       Restart). The client reconnects at once with jitter instead of its backoff.
     - Daemon link (TLS WebSocket carrier): close code **1012**; the daemon's dial loop treats
       1012 as "redial now, jittered" rather than a failure. The unix-socket carrier (local mode,
       no Kubernetes) just closes, as today.
  4. The tracker is closed and awaited; then the database pool is closed with `pool.close()`,
     which waits for queries already begun; then the process exits 0.
  5. A watchdog **std thread** started at the first signal calls `std::process::exit` at 25 s
     after it, whatever the runtime is doing (a stuck write, a blocked `spawn_blocking`).
  A second signal is logged and ignored; the deadline is fixed at the first.
- **Rationale**: 1012 is the standard WebSocket code for this case and needs no change to the
  daemon message schema, so no `PROTOCOL_VERSION` bump and no version skew during a rolling deploy
  (an older daemon sees a normal close and redials after its usual delay). A std-thread watchdog
  cannot be starved by a blocked runtime, unlike a tokio timer.
- **Alternatives rejected**: a new `ClientMsg` variant for the link notice (protocol version bump;
  older daemons fail to decode it mid-rollout); `tokio::time::timeout` on the whole shutdown as the
  only deadline (does not fire if a worker thread is blocked); aborting tasks at once (FR-008 needs
  writes in flight to finish).

## R8. Chart

- **Decision**: Keep `orchestrator.terminationGracePeriodSeconds: 30` (already in
  `deploy/helm/micold/values.yaml`); document that the orchestrator exits by 25 s. Add the
  `prometheus.io/scrape`, `/port`, `/path` pod annotations when `ops.enabled`. No ServiceMonitor:
  the chart does not assume the Prometheus Operator; README's "No `/metrics` yet" line is replaced.
- **Alternatives rejected**: a ServiceMonitor template (requires the operator's CRDs; out of scope
  per spec); a `preStop` sleep (readiness flips at SIGTERM already, and a sleep eats into the 25 s).

## R9. Which bytes are counted (FR-002)

- **Decision**: `micold_orchestrator_bytes_total{channel, direction}` with `channel` in `link`,
  `client` and `direction` in `in`, `out` (as seen from the orchestrator). Link bytes are counted
  where the bandwidth buckets are charged; client bytes where `ws.rs` reads and writes frames.
- **Alternatives rejected**: per-daemon byte counters (FR-010).
