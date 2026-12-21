# Feature Specification: Metrics, rate limits, bandwidth caps and graceful shutdown

**Feature Branch**: `feat/1742_triage-health-metrics`
**Created**: 2026-12-08
**Status**: Closed 2026-12-17 — shipped in PRs #2358, #2516, #2565, #2654, #2656 (open test-strength follow-ups: tasks.md Phase 8, T051)
**Input**: Issue #1742 (part of #1722, M5). Covers FR-029R and FR-038 of `specs/1722-rn-client-k8s/spec.md`.

`/healthz` and `/readyz` on the ops listener already exist (#1983). This spec adds the rest of
FR-029R and FR-038.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Operators scrape metrics (Priority: P1)

An operator points Prometheus at the ops listener and sees how many daemon links and web clients are
connected, how many bytes moved, and how many requests were refused and why.

**Why this priority**: Without it the replica is a black box; it replaces the 404 `/metrics` answers today.

**Independent Test**: Start an orchestrator with an ops address, link one daemon, connect one client, move
data, trigger a refusal, then `GET /metrics` and read the values.

**Acceptance Scenarios**:

1. **Given** one linked daemon and two connected clients, **When** `GET /metrics` is requested on the
   ops listener, **Then** the response is Prometheus text exposition reporting 1 link and 2 clients.
2. **Given** traffic has flowed in both directions, **When** `/metrics` is scraped twice, **Then** the byte
   counters are monotonic and the second scrape is not lower than the first.
3. **Given** a request was refused by a limit, **When** `/metrics` is scraped, **Then** a refusal counter
   labelled by reason increased.
4. **Given** the gateway routes, **When** `/metrics` is requested on a gateway port, **Then** it is not served.

---

### User Story 2 - A noisy client is limited, others are not (Priority: P1)

A client that exceeds its request rate is refused with a stated reason. Other clients, and
other daemons' traffic, keep their normal service.

**Why this priority**: One misbehaving client must not degrade a shared orchestrator.

**Independent Test**: Drive one client above the limit while a second client stays below it; the first is
limited and told why, the second sees no change.

**Acceptance Scenarios**:

1. **Given** a client over its rate limit, **When** it sends another request, **Then** it is refused, and
   the refusal carries a reason that names the limit.
2. **Given** client A over its limit and client B within it, **When** both send requests, **Then** B's are
   served as normal.
3. **Given** a limited client stops sending for the limit window, **When** it sends again, **Then** it is
   served.
4. **Given** one user with two open sessions, one over its limit, **When** both send requests, **Then** only
   the over-limit session is limited.
5. **Given** repeated unauthenticated requests from one address above the pre-auth limit, **When** more
   arrive, **Then** they are refused with a reason, and other addresses are served.
6. **Given** a refusal, **When** the web client receives it, **Then** it shows the reason the same way on
   Chromium, Firefox and Safari.
7. **Given** a daemon whose link carries more than its bandwidth cap, **When** it keeps sending,
   **Then** its traffic in that direction is slowed to the cap, the other direction keeps its own
   cap, and other daemons' links are unaffected.

---

### User Story 3 - Graceful shutdown on SIGTERM (Priority: P1)

When Kubernetes stops a replica, it leaves rotation, tells links and clients to reconnect elsewhere,
finishes writes in flight and exits within the grace period.

**Why this priority**: Rolling deploys must not drop data or strand clients.

**Independent Test**: Hold a link and a client open with a write in flight, send SIGTERM, and observe
readiness, the reconnect notice, the completed write and process exit time.

**Acceptance Scenarios**:

1. **Given** a ready orchestrator, **When** it receives SIGTERM, **Then** `/readyz` answers 503 from then on
   and no new link or client connection is accepted.
2. **Given** connected links and clients, **When** SIGTERM arrives, **Then** each receives a reconnect
   notice.
3. **Given** a write in flight at SIGTERM, **When** shutdown proceeds, **Then** the write completes before
   exit.
4. **Given** a peer that never disconnects or a write that never finishes, **When** 25 s have passed since
   SIGTERM, **Then** the process exits anyway.

### Edge Cases

- A second SIGTERM or SIGINT during shutdown is ignored: the deadline is unchanged.
- One user with several concurrent sessions: one over its limit is limited, the others are served (FR-003).
- Unauthenticated floods (login, token exchange, upgrade) are limited per source address (FR-003a).
- `/metrics` scraped while connections open and close concurrently: values are consistent, no panic.
- A client behind a shared proxy address: authenticated limits do not key on the address, so users behind one proxy do not share a budget.
- Many replicas: limits and caps apply per replica; the aggregate is therefore the per-replica value times
  replicas, which is documented.
- Ops listener not configured: no metrics served, nothing else changes.
- Browser differences: the refusal reason is shown and the client reconnects identically on Chromium, Firefox and Safari; the behaviour is server-defined and the web client uses one code path.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The ops listener MUST answer `GET /metrics` with Prometheus text exposition, never on a
  port a gateway routes.
- **FR-002**: Metrics MUST report current linked daemons, current connected clients, bytes transferred
  per direction, and refusals counted by reason.
- **FR-003**: The orchestrator MUST enforce a per-session request rate limit for authenticated
  clients: each concurrent session or tab of one user has its own budget, so one noisy session never
  throttles the same user's other sessions.
- **FR-003a**: Requests made before authentication (login, token exchange, connection upgrade) MUST be
  limited per source address with their own limit; behind a trusted proxy the forwarded address is used,
  as the existing sign-in rate limiter does. That limiter stays and counts as the pre-auth limit for
  sign-in and token exchange; the plan decides what the new limit adds for the connection upgrade.
- **FR-004**: A request from a client over its request-rate limit MUST be refused, not delayed, and the
  refusal MUST state a reason the client can show. Other clients MUST NOT be affected.
- **FR-005**: The orchestrator MUST enforce a per-daemon bandwidth cap on each daemon link, so one
  daemon cannot starve others. The cap counts each direction separately: one configured value applies
  to daemon-to-orchestrator and, independently, to orchestrator-to-daemon traffic, and traffic over the
  cap is slowed, not refused.
- **FR-006**: Limits and caps MUST be configurable and apply per replica. Zero is rejected at startup;
  disabling a limit is an explicit setting.
- **FR-007**: On SIGTERM the orchestrator MUST make `/readyz` fail, stop accepting new links and
  clients, and send each existing link and client a reconnect notice.
- **FR-008**: On SIGTERM the orchestrator MUST finish writes in flight (frames already accepted from a
  peer and database writes already begun) and exit within 25 s of the signal, forcing exit at that
  deadline so it beats the 30 s Kubernetes grace period. A second signal during shutdown neither
  extends nor shortens the deadline.
- **FR-009**: Every refusal MUST increment the refusal metric with its reason.
- **FR-010**: No metric label may carry a per-client, per-session or per-daemon identifier.

### Key Entities

- **Limit policy**: the rate and bandwidth values in force, per replica.
- **Limiter**: decides, per key (client session or source address, daemon link and direction), whether
  to allow or refuse a request, or how long to delay link traffic.
- **Shutdown**: the state from SIGTERM until exit, with a deadline.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A scrape of `/metrics` shows link, client, byte and refusal figures matching the test
  traffic exactly.
- **SC-002**: With one client at 10x its limit, a second client's request success rate stays 100%.
- **SC-003**: From SIGTERM to process exit is under 25 s with connected peers and a stuck write.
- **SC-004**: Every connected peer gets a reconnect notice before exit in the normal (non-stuck) case.
- **SC-005**: A daemon sending above its cap, in either direction, is held to within 10% of the cap in
  that direction over a 10 s window.

## Assumptions

- Per-replica limits are enough for now; shared limits across replicas are out of scope.
- The chart sets no `terminationGracePeriodSeconds`, so Kubernetes' default 30 s applies; the plan decides
  whether to set it explicitly.
- The design puts the limiter behind a trait so a shared store can replace the per-replica one later
  (FR-046); that is a plan matter, not a requirement here.
- The reconnect notice uses existing link and client protocol messages where one fits, else a new one.
- Default limits are generous so existing use is unaffected; exact numbers are chosen in the plan.

## Out of Scope

- `/healthz` and `/readyz` (done, #1983); readiness gating on the database beyond what exists.
- Shared limits across replicas; per-tenant quotas; billing.
- ServiceMonitor chart template changes unless the plan finds one missing.
- The retired desktop app.

## Clarifications

### Session 2026-12-10

- Q: Is a client over its request-rate limit delayed (back pressure), refused outright, or handled per request kind? → A: Refused with a reason the client can show; never delayed. _(decided by user)_
- Q: Does the per-daemon bandwidth cap count both directions together or each separately? → A: Each direction separately; one configured value applies to each direction. _(decided by user)_
