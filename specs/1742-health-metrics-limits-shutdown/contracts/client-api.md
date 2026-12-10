# Contract: client API (`/api/ws`) and daemon link changes

Extends `specs/1732-client-ws-api/contracts/ws-protocol.md`. Types are defined in
`crates/micold-core/src/client_api/messages.rs`; the JSON Schema
(`packages/protocol/schema/client-api.schema.json`) and TypeScript
(`packages/protocol/src/generated/client-api.ts`) are regenerated from them, never hand-edited.

## Over the session request limit (FR-003, FR-004)

New `ErrorCode::RateLimited` (`"rate_limited"`). The answer to the refused request:

```json
{"id": 42, "type": "error", "code": "rate_limited", "reason": "session_rate",
 "message": "session request limit: 20/s, burst 100"}
```

- The connection stays open; the next request after a token refills is served (US2.3).
- `message` is for logs; the client shows its own translated copy for `rate_limited`.
- Requests of other connections, of the same user or not, are unaffected.

## Over the pre-auth upgrade limit (FR-003a)

The upgrade completes, then the server closes with code **4429**, reason `rate_limited`, before
reading an authentication frame. The client shows the translated rate-limit copy and retries after
its normal backoff. Sign-in and token exchange keep HTTP 429 `rate_limited` (unchanged).

## Shutdown notice (FR-007)

New unsolicited `ServerBody::GoingAway` (`{"type":"going_away"}`, no `id`), then close code
**1012** (Service Restart). The client reconnects at once with jitter (0 to 1 s) rather than its
backoff, and shows no error. A close 1012 without `going_away` is treated the same.

## Daemon link (FR-007)

On a TLS WebSocket link the orchestrator closes with code **1012**. The daemon's dial loop
(`crates/micold-daemon/src/orchestrator_link/mod.rs`) redials after a jittered 0 to 1 s instead of
its failure delay, and does not report the link as failed. No daemon message type changes; no
`PROTOCOL_VERSION` bump. Unix-socket links (local mode) close as today.

## Configuration file (`[limits]`, FR-006)

```toml
[limits]
session_requests_per_second = 20     # or "off"
session_request_burst = 100
upgrades_per_minute = 60             # or "off"
link_bytes_per_second = 33554432     # per direction, or "off"
```

`0` or any value that is neither a positive integer nor `"off"` fails startup with an error naming
the key. Values apply per replica.
