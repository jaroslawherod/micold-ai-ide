# Feature Specification: Daemon link over TLS WebSocket, with reconnect and resumable streams

**Feature Branch**: `claude/project-thread-jjgqxi`

**Created**: 2026-12-04

**Status**: Closed 2026-12-05 — shipped in PRs #2146, #2158, #2162, #2167, #2170

**Input**: GitHub issue #1730, part of epic #1722 (plans: `specs/orchestrator/`, revised by
`specs/1722-rn-client-k8s/`). "Carry the daemon link over a TLS WebSocket with mTLS, alongside the
reverse-forward carrier of M1. Reconnect with backoff and resume streams by sequence number so a
client that stayed connected to the orchestrator sees nothing lost or duplicated. Plan step (prior
art): compare Piko, Towonel and selftunnel for the dial-out and reconnect pattern; none carries our
routed envelope or resumable streams." Covers orchestrator FR-014 and FR-015. Blocked by #1725
(done: `specs/1725-daemons-dial-orchestrator/`) and #1729 (built-in CA and enrollment tokens, in
progress in parallel).

This feature adds a second **carrier** for the daemon link of #1724/#1725: a TLS WebSocket with
mutual TLS, so a daemon on another network can link without an SSH reverse forward. It also makes
the daemon's **streams resumable** across a lost link on either carrier. It consumes certificates;
it does not issue them. The CA, enrollment tokens, certificate signing, renewal and revocation are
#1729's. This feature defines only what it reads: the `[orchestrator]` table of #1728 (`url`,
`ca_file`, `cert_file`, `key_file`) on the daemon, and a server certificate, key and client-CA
bundle on the orchestrator, each by file path.

## Clarifications

### Session 2026-12-04

- Q: A daemon has both `[orchestrator]` and `[orchestrator_link] enabled = true`; which carrier does it use? → A: Neither: `config check` rejects the combination (one daemon, one link; #1724's `AlreadyLinked` would refuse a second link anyway). _(provisional, pending user decision)_

- Q: Does revoking a certificate drop a daemon that is already linked? → A: No, not in this feature: revocation is checked at each link handshake (FR-009), as expiry is (Edge Cases: the link stays up until the next reconnect). Dropping live links on revocation belongs with #1729's revocation store. _(agent-resolved: specs/1730-tls-websocket-resumable-link/spec.md#FR-009, #Edge Cases)_
- Q: What scheme does `url` use for the WebSocket? → A: The `https` URL that #1728 rule set requires; the daemon upgrades to WebSocket over it (no `wss` scheme in config). _(agent-resolved: specs/1728-orchestrator-config-section/spec.md#FR-003; this spec, Assumptions on the pairing link)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A daemon on another network links over mTLS (Priority: P1)

A user runs a daemon on a machine that the orchestrator cannot dial and has no SSH path to. The
daemon holds a client certificate (issued by #1729's enrollment, or placed by hand), the orchestrator
CA and the orchestrator's `https` URL. It dials out, links, and shows `online` in the registry with
the identity taken from its certificate.

**Why this priority**: The issue's first acceptance item; orchestrator FR-014, FR-015.

**Independent Test**: With throwaway certificates from a test CA, start an orchestrator listening for
TLS WebSocket links and a daemon with `[orchestrator]` pointing at it on a non-loopback-only
address; read the daemon `online` with the daemon id its certificate names.

**Acceptance Scenarios**:

1. **Given** a daemon with a valid client certificate and the orchestrator's CA, **When** it starts,
   **Then** it links over TLS WebSocket and shows `online`.
2. **Given** a daemon whose `Hello` announces a daemon id other than the one in its certificate,
   **When** it links, **Then** the orchestrator refuses the link with a reason naming both the
   announced and the certificate's id, and no registry entry appears (FR-003, orchestrator FR-014).
3. **Given** an orchestrator whose server certificate is not signed by the pinned CA, **When** the
   daemon dials, **Then** the daemon refuses the connection and reports a certificate error in its
   link status.

---

### User Story 2 - A client without a valid certificate cannot open a link (Priority: P1)

**Why this priority**: The issue's fourth acceptance item; a link carries session control.

**Independent Test**: Dial the TLS WebSocket listener with no client certificate, an expired one, one
from another CA (each fails the TLS handshake before any link message is read), and one whose serial
the revocation source (FR-009) lists (refused at the link handshake, after the certificate is read
and before `Welcome`).

**Acceptance Scenarios**:

1. **Given** no client certificate, a certificate from another CA, or an expired certificate,
   **When** a peer connects, **Then** the TLS handshake fails and no daemon appears in the registry.
2. **Given** a certificate the revocation source lists, **When** a peer connects, **Then** the link is
   refused and the refusal is logged with the daemon id and serial.

---

### User Story 3 - A 60 s network drop loses and duplicates nothing for a connected client (Priority: P1)

A client stays connected to the orchestrator and watches a session's structured events and terminal
output while the daemon's network drops for 60 s. When the link returns, the client receives every
event and every byte of output produced during the drop, once each, in order.

**Why this priority**: The issue's second acceptance item; orchestrator SC-005.

**Independent Test**: Run a session that emits numbered output lines and structured events; with a
client subscribed through the orchestrator, cut the carrier for 60 s (drop the connection without a
close, as a network drop does) while the session keeps emitting, restore it, and compare the client's
received sequence with the session's: no gap, no repeat. Run it on both carriers.

**Acceptance Scenarios**:

1. **Given** a subscribed client and a session producing output, **When** the link drops for 60 s and
   returns, **Then** the client receives every item produced before, during and after the drop,
   exactly once and in order.
2. **Given** the daemon's retained backlog for a stream no longer reaches back to what the
   orchestrator last received, **When** the link resumes, **Then** the client is told explicitly that
   a gap occurred (which stream, how many items or bytes) instead of silently missing items, and the
   stream continues.
3. **Given** a stream that ended during the drop, **When** the link resumes, **Then** the client
   receives its remaining items and then its end, once.

---

### User Story 4 - Reconnect backs off and gives up no session (Priority: P1)

**Why this priority**: The issue's third acceptance item; orchestrator FR-010 carried to this carrier.

**Independent Test**: Make the orchestrator unreachable for several minutes; the daemon's dial
attempts follow the backoff of #1725 FR-006 (growing, capped, with jitter); every session keeps
running; on return the daemon links again and its sessions and subscriptions are intact.

**Acceptance Scenarios**:

1. **Given** an unreachable orchestrator, **When** the daemon retries, **Then** the delay grows to the
   cap and stays there, and no session is ended, paused or restarted.
2. **Given** the orchestrator returns, **When** the daemon links, **Then** the orchestrator keeps the
   client subscriptions it held for that daemon's streams and resumes them; the client does not
   resubscribe.

---

### Edge Cases

- The daemon's certificate expires while linked: the link stays up until the next reconnect, which
  then fails with a certificate error in the link status (renewal over the link is #1729/FR-013).
- The certificate files change on disk (renewal by #1729): the next dial uses the new files without
  a daemon restart.
- A second daemon presents the same certificate while the first is linked: the existing
  `AlreadyLinked` refusal of #1724 applies.
- The orchestrator restarts (not just the network): it has lost its resume positions; the daemon
  treats the link as new and the orchestrator's clients are told of a gap for each stream they had,
  rather than receiving duplicates. On relink the daemon announces, per stream, its current and
  oldest retained sequence. The orchestrator's clients are disconnected by its restart and
  resubscribe; a client that resubscribes with a known position (its own last received sequence)
  gets a replay from the daemon's backlog, and one without, or whose position is older than the
  backlog, gets a gap notice of unknown amount.
- A half-open TCP connection (peer vanished, no FIN): detected by the existing `LinkPing` deadline of
  #1724, not by TCP alone.
- An HTTP proxy or load balancer in between: out of scope for this feature (see Assumptions).
- Several streams of one daemon resume at once: each resumes from its own position independently;
  one stream's overflow does not affect the others.
- Two clients on the same stream at different positions: the orchestrator resumes the daemon from
  the last sequence it received and forwards to each client from that client's own position; neither
  sees a duplicate.
- A client subscribes while the link is down: it is attached when the link resumes and receives items
  from the resume point on (with a gap notice if the backlog could not cover the orchestrator's
  position). A client that unsubscribes while the link is down receives nothing further.
- One stream overflows its backlog during a drop: every client subscribed to that stream receives one
  gap notice for it (stream and amount lost), then the stream continues; clients of other streams see
  nothing unusual.
- A daemon with only the reverse-forward link configured: behaves exactly as after #1725, apart
  from gaining stream resumption.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-013**: `config check` MUST reject a `daemon.toml` with both an `[orchestrator]` table and `[orchestrator_link] enabled = true`, naming both; a daemon has one link carrier. _(provisional)_

- **FR-001**: The orchestrator MUST accept daemon links on a TLS WebSocket listener whose address is
  configured; with no listener configured it MUST behave as before this feature. (Orchestrator FR-015)
- **FR-002**: The listener MUST require a client certificate that chains to the configured client CA
  bundle and is within its validity period; any other peer MUST fail the TLS handshake before any link
  message is read. (Orchestrator FR-014)
- **FR-003**: The orchestrator MUST take a linked daemon's identity (daemon id, and tenant when the
  certificate carries one) from its certificate only; an announced identity that disagrees MUST
  refuse the link with a reason. The certificate fields used are fixed in the plan, aligned with
  #1729's issuance.
- **FR-004**: A daemon whose `[orchestrator]` table (#1728) is present MUST dial `url` as a TLS
  WebSocket, present `cert_file`/`key_file` as its client certificate, and trust only `ca_file` for
  the server certificate (CA pinning, orchestrator FR-014). An enrollment token without a certificate
  is #1729's path; this feature dials only once a certificate pair exists.
- **FR-005**: The TLS WebSocket carrier MUST carry the same link protocol as the reverse-forward
  carrier (#1724 handshake, `LinkPing`, routed envelope), so routing, registry and status code do not
  depend on the carrier.
- **FR-006**: Reconnect over TLS WebSocket MUST use the backoff and refusal handling of #1725
  (FR-006, FR-007) and MUST NOT end, pause or restart any session (FR-008 of #1725).
- **FR-007**: Every daemon-to-orchestrator stream a client can subscribe to (structured events and
  terminal output) MUST carry a per-stream sequence number; the daemon MUST retain a bounded backlog
  per stream, and on relink the orchestrator MUST tell the daemon the last sequence it received per
  stream so the daemon resends only what follows. The backlog bound is per stream (bytes and count),
  not shared across streams. On relink the daemon MUST announce each stream's current and oldest
  retained sequence. This applies to both carriers.
- **FR-008**: The orchestrator MUST hold each client's subscriptions across a daemon's link loss and
  forward resumed items to them with no duplicate and no gap; where the daemon's backlog cannot cover
  the gap, the client MUST receive an explicit gap notice naming the stream and the amount lost, or
  "unknown" when the orchestrator has no prior position (after its own restart).
- **FR-009**: The orchestrator MUST consult a revocation source (daemon id and serial) at each link
  handshake, after the TLS handshake and before `Welcome`, refusing with a reason; this feature defines the interface and an empty default, and #1729 supplies the store.
- **FR-010**: Certificate, key and CA files MUST be read at each dial (daemon) and at each handshake or
  on change (orchestrator), so a renewal on disk takes effect without a restart.
- **FR-011**: The link status (#1725 FR-012) MUST distinguish a TLS or certificate failure (with the
  reason: expired, unknown CA, hostname mismatch, revoked) from an unreachable orchestrator. A
  revoked certificate passes TLS, so the daemon learns it from a refusal reason carried in the link
  protocol's refusal message.
- **FR-012**: The protocol change MUST bump `PROTOCOL_VERSION`; a peer of another version MUST be
  refused with `VersionMismatch` as today.

### Key Entities

- **Carrier**: the byte transport under the link: the reverse-forward Unix socket (#1725) or the TLS
  WebSocket (this feature). The link protocol above it is one.
- **Link credentials (daemon)**: `url`, `ca_file`, `cert_file`, `key_file` of `[orchestrator]`;
  produced by #1729 enrollment or by hand.
- **Listener credentials (orchestrator)**: listen address, server certificate and key files, client
  CA bundle file; the built-in CA of #1729 supplies them when it lands.
- **Revocation source**: answers "is this daemon id and serial revoked"; #1729 implements it.
- **Stream position**: per stream, the last sequence the orchestrator received; the daemon's backlog
  holds items after it up to a bound.
- **Gap notice**: what a client receives when a resume cannot cover the drop.

## Success Criteria *(mandatory)*

- **SC-001**: A test links a daemon over mTLS from a separate network namespace or host address (not
  the orchestrator's loopback) with test-CA certificates and reads it `online` with its certificate's
  id.
- **SC-002**: With a client subscribed, cutting the carrier for 60 s while a session emits produces
  zero missing and zero duplicate items at the client, on both carriers, in repeated runs
  (orchestrator SC-005), in 20 consecutive runs per carrier with the session emitting at least 50
  output lines and 10 structured events per second.
  The events are `SessionTitleChanged` pushes from the daemon's broadcast (`Rig::events`), ten a second.
- **SC-003**: Over a 5-minute outage every session on the daemon is still running afterwards and the
  dial attempts never exceed one per capped delay once the backoff has grown.
- **SC-004**: Each of: no certificate, wrong CA, expired, revoked serial, mismatched announced id,
  fails to produce a registry entry, in a test per case.
- **SC-005**: A daemon and orchestrator with no TLS listener or `[orchestrator]` table pass the
  existing suites unchanged, but for the edits FR-008 makes necessary: a lost link now parks its
  routes instead of ending them, so `link_drop.rs` (`the_client_reattaches_after_the_daemon_links_again`,
  `a_request_in_flight_across_a_link_drop...`, `an_answered_request_is_not_reported_unknown`) and
  `ws_terminal.rs` (`input_after_the_daemon_link_went_is_refused_as_ended`) relink before they look for
  the end, and the rule-L2 test of `daemon_config` uses a socket instead of `enabled`.

## Assumptions

- Certificate issuance, enrollment tokens, renewal over the link and the revocation store are #1729's.
  Tests generate throwaway certificates (for example with `rcgen`). Either feature can merge first:
  this one reads files and a revocation trait; #1729 writes the files and implements the trait.
- `[orchestrator]` and its `config check` rules exist (#1728); this feature adds orchestrator-side
  listener keys and may extend `config check`, but changes no #1728 rule.
- The daemon needs no CA fingerprint input: #1729 owns the fingerprint check and the `ca_file`
  write; its enrollment checks the CA fingerprint carried by the pairing link and enrolls against
  the pinned CA (2126 FR-027, FR-028). This feature only pins what `ca_file` holds.
- The daemon's backlog bound is per stream, by bytes and count sized in the plan so a 60 s drop of a
  busy terminal fits; beyond it the gap notice applies.
- Direct TLS connections only: dialing through an HTTP CONNECT proxy or behind a TLS-terminating load
  balancer (which would strip the client certificate) is not supported in this feature.
- Prior art (Piko, Towonel, selftunnel) is compared in the plan's research for the dial-out and
  reconnect pattern only; none carries the routed envelope or resumable streams.
- Sub-epic D of `specs/2126-orchestrator-github-tokens/` (M11 pairing link) builds on this carrier
  and #1729's tokens; this feature keeps the `[orchestrator]` URL a plain `https` URL so a pairing
  link can render it.

## Out of Scope

- The built-in CA, enrollment tokens, certificate signing and renewal, the revocation store (#1729).
- The app enrolling the daemons it manages (orchestrator FR-016).
- The client-facing network API (#1732) and its TLS.
- Proxies, load balancers, end-to-end encryption between client and daemon.
