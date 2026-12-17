# Data model: Metrics, rate limits, bandwidth caps and graceful shutdown (#1742)

All in memory, per replica. Nothing is persisted.

## Limit policy (`LimitSettings`, `crates/micold-daemon/src/orchestrator/config.rs`, new)

| Field | Type | Default | File key (`[limits]`) |
|---|---|---|---|
| `session_requests_per_second` | `Limit` | `On(20)` | `session_requests_per_second` |
| `session_request_burst` | `NonZeroU32` | `100` | `session_request_burst` |
| `upgrades_per_minute` | `Limit` | `On(60)` | `upgrades_per_minute` |
| `link_bytes_per_second` | `Limit` | `On(32 MiB)` | `link_bytes_per_second` |

- `Limit` (in `micold_core::orchestrator::limits`): `Off | On(NonZeroU32)`. Parsed from a positive
  integer or `"off"`; `0`, negatives and other strings fail startup naming the key (FR-006).
- `session_request_burst` is ignored when the session limit is `Off`.
- The sign-in limit stays `[auth] rate_limit_per_minute` (unchanged).

## Limiters (`micold_core::orchestrator::limits`, new)

- **`TokenBucket`**: `capacity`, `refill_per_sec`, `tokens: f64`, `last_ms`. `try_take(now_ms) ->
  Result<(), Limited>`. Owned by one `/api/ws` connection (the session key is the connection
  itself). `Limited` carries the time until a token is free.
- **`ByteBucket`**: `capacity = rate / 4`, `refill = rate`, may go negative (debt).
  `charge(bytes, now_ms) -> Duration` returns how long to wait before the next frame; never
  refuses. Two per link: `inbound` (charged and awaited in the `link.rs` read loop), `outbound`
  (charged in the sync `Hub::to_daemon`; awaited only by client connection readers via
  `Hub::outbound_ready_at(daemon) -> Instant`, research R4). Held in the hub's per-link entry
  behind a `std::sync::Mutex` never held across an await, so all routes of one link share them.
- **Request kinds**: every `/api/ws` request takes a session token except `terminal_input` and
  `terminal_resize` (research R2).
- **`KeyedLimiter<K>`** trait: `hit(&mut self, key, now_ms) -> Result<(), Limited>`. Implemented
  by the existing `RateLimiter<K>` (`ratelimit.rs`). Keys: source address (forwarded address behind
  a trusted proxy) for sign-in and for `/api/ws` upgrades, each its own instance.
- `Off` limits are modelled as no bucket (`Option<TokenBucket>` = `None`), not as an infinite rate.

## Metrics (`micold_core::orchestrator::metrics`, new)

`Metrics` (shared `Arc`, atomics only, no lock):

| Field | Kind | Labels |
|---|---|---|
| `linked_daemons` | gauge (`AtomicI64`) | none |
| `connected_clients` | gauge | none |
| `bytes` | counter `[AtomicU64; 4]` | `Channel { Link, Client }` x `Direction { In, Out }` |
| `refusals` | counter, one per `RefusalKind` | `RefusalKind { SessionRate, UpgradeRate, SignInRate, ShuttingDown }` |
| `shutting_down` | gauge 0/1 | none |

- Gauges move through RAII guards (`ConnectedGuard`) taken when a link is welcomed and when a client
  authenticates, dropped when the connection ends, so a panic or early return cannot leak a count.
- `render(&self) -> String` writes text exposition; see [contracts/metrics.md](contracts/metrics.md).
- Every refusal site calls `metrics.refused(kind)` (FR-009).

## Shutdown (`crates/micold-daemon/src/orchestrator/shutdown.rs`, new)

States: `Serving -> Draining { since, deadline = since + 25 s } -> Exited`.

- `Serving -> Draining`: first SIGTERM or SIGINT. Sets `Readiness::draining`, `metrics.shutting_down
  = 1`, cancels the `CancellationToken`, starts the watchdog thread.
- `Draining`: further signals are logged and ignored; the deadline never moves (FR-008). New
  connections that race the accept loop's stop are refused (client: close 1012 after `going_away`;
  counted as `ShuttingDown`).
- `Draining -> Exited`: when the `TaskTracker` is empty and the database pool closed (exit 0), or at
  the deadline by the watchdog (exit 3, logged as forced: not 0, so a stuck drain is told from a clean one).

`Readiness` (`ops.rs`) gains `draining: AtomicBool`; `is_ready()` is false while it is set.
