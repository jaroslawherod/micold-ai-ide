# Feature Specification: Built-in CA, enrollment tokens and CSR, short-lived certificates, renewal, revocation

**Feature Branch**: `claude/project-thread-3g0bgq`

**Created**: 2026-12-04

**Status**: Closed 2026-12-06 — shipped in PRs #2145, #2153, #2159, #2186 and the close PR

**Input**: Issue #1729, part of #1722 (orchestrator epic, `specs/orchestrator/spec.md` FR-012 to FR-014, FR-016). Comment of 2026-12-04: the web Daemons-settings token UI is delivered here (moved from #2061 M5g3b).

## Overview

Today a daemon is accepted on the socket alone (#2061 M5g3b design: daemons link only over the local
socket, #1730 open). This feature gives a daemon on another machine a cryptographic identity. The
orchestrator runs a certificate authority (CA) behind an interface. An Owner creates a one-time,
expiring enrollment token; the daemon generates its own key, sends a certificate signing request (CSR)
with the token, and receives a short-lived certificate (24 h by default). The daemon renews it over its
link before expiry, without a restart. An Owner can revoke a daemon; a revoked daemon is disconnected
and can neither reconnect nor renew. The daemon's identity is read from its certificate only.

Boundaries: the TLS WebSocket link that carries the certificate is #1730 (open). This feature delivers
the CA, the enrollment and renewal exchange, the revocation list and the connect-time check as a
transport-independent service plus an enrollment endpoint, so #1730 only has to call the check. The
pairing link and installer of #2142 (#2126 sub-epic D, M11) render a token created here.

## Clarifications

Decisions taken in this spec (no open question needs the user):

- **Build or buy** (issue plan step): the plan evaluates step-ca, Teleport, headscale, NetBird and
  Nebula against the CA interface before any CA code is written, and records the verdict with the
  evidence. The spec fixes only the interface behaviour (FR-001 to FR-004), so either answer meets it.
  The built-in CA is the default because the orchestrator must run with nothing else installed.
- **Daemon identity in the certificate**: one URI subject alternative name `urn:micold:daemon:<id>`
  (assumption, refined in the plan); the common name is not trusted. #1730 reads the id from there.
- **Where enrollment runs**: before a daemon has a certificate it cannot use mTLS, so enrollment is one
  server-TLS-only request (the daemon verifies the pinned CA) outside the link. Renewal runs over the
  authenticated link (FR-013 of the epic).
- **Token lifetime**: default 1 hour; an Owner may choose from 5 minutes to 24 hours (#2142 uses 30
  minutes by default within this range).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Enroll a daemon with a one-time token (Priority: P1)

An Owner creates an enrollment token, copies the one-time command or config line shown with it, and
runs it on the machine that hosts a daemon. The daemon generates its key, enrolls, and appears in the
Daemons list.

**Why this priority**: nothing else (renewal, revocation, #1730, #2142 pairing) works without a
certificate and a record of the daemon.

**Independent Test**: create a token through the service, enroll with a CSR, check the certificate
verifies against the CA, carries the daemon id and the lifetime; enroll again with the same token.

**Acceptance Scenarios**:

1. **Given** a valid token, **When** a daemon presents it with a CSR, **Then** it receives a certificate
   signed by the orchestrator CA, the token is spent and the daemon is recorded with its id and serial.
2. **Given** a spent token, **When** it is presented again, **Then** it is refused and no certificate is issued.
3. **Given** an expired or revoked token, **When** it is presented, **Then** it is refused.
4. **Given** two daemons presenting the same token at once, **When** both race, **Then** exactly one
   succeeds.
5. **Given** a CSR whose key is weak, **When** it is presented, **Then** it is refused and the token
   stays unspent.
6. **Given** a CSR whose subject names a daemon id, **When** it is presented with a token that binds no
   id, **Then** the orchestrator assigns a fresh id and the CSR's id is ignored; **When** the token
   binds an id and the CSR names a different one, **Then** it is refused and the token stays unspent.

---

### User Story 2 - Certificates renew without a restart (Priority: P1)

A daemon renews its certificate over the link before it expires and keeps its sessions and streams.

**Why this priority**: 24 h certificates are only usable if renewal is invisible.

**Independent Test**: with a short lifetime in a test clock, call the renew service at the renewal window
and observe a new serial, then the same on the local-socket link; advance past expiry without renewing and observe the daemon refused.

**Acceptance Scenarios**:

1. **Given** a daemon at two thirds of its certificate lifetime, **When** it renews, **Then** it gets a
   new certificate (new serial, same daemon id) and the link does not drop.
2. **Given** a renewal failing while the orchestrator is down, **When** it recovers, **Then** the daemon
   retries with backoff and renews before expiry.
3. **Given** a certificate past its expiry, **When** the daemon connects, **Then** the connection is
   refused and a renewal is not possible; the daemon must enroll again.

---

### User Story 3 - Revoke a daemon (Priority: P1)

An Owner revokes a daemon. It is disconnected at once, cannot reconnect or renew, and shows as revoked.

**Why this priority**: the response to a lost machine or a leaked key.

**Independent Test**: revoke a connected daemon; check the link closes, connect and renew are refused by
daemon id and by serial, and the list shows `revoked`.

**Acceptance Scenarios**:

1. **Given** a connected daemon, **When** an Owner revokes it, **Then** the disconnect signal fires and
   its (local-socket) link closes within 5 seconds; the TLS link-drop check is #1730's.
2. **Given** a revoked daemon, **When** it connects or renews with any of its certificates, **Then** it
   is refused.
3. **Given** a revoked serial of a daemon whose other serial is valid, **When** the old one connects,
   **Then** it is refused and the valid one still works.
4. **Given** a revoked daemon, **When** an Owner enrolls a new daemon on the same machine with a new
   token, **Then** it gets a new daemon id; the revoked id is never reused.

---

### User Story 4 - The daemon pins the CA; the certificate decides identity (Priority: P1)

The daemon trusts only the orchestrator CA it was given and refuses any other. The orchestrator ignores
any identity a daemon claims after connecting.

**Why this priority**: the security core (epic FR-014).

**Independent Test**: present a server certificate from another CA to the daemon; send an announcement
claiming another daemon id on a valid link.

**Acceptance Scenarios**:

1. **Given** a daemon configured with CA A, **When** the server presents a certificate from CA B,
   **Then** the daemon refuses to enroll, renew or link.
2. **Given** a daemon enrolled as `d1`, **When** it announces itself as `d2`, **Then** the announcement's
   id is ignored or rejected, and the link stays `d1`.
3. **Given** a certificate from the right CA with a wrong or missing daemon id SAN, **When** it connects,
   **Then** it is refused.

---

### User Story 5 - Manage enrollment tokens in the web client (Priority: P2)

In the web client's **Daemons** settings section an Owner creates an enrollment token (shown once, with
the command or config line a new daemon uses), lists pending and redeemed tokens, and revokes a pending
one. They can also revoke an enrolled daemon.

**Why this priority**: enrollment without the UI works through the API; the UI makes it usable.

**Independent Test**: mock Playwright for the dialog; a stack run where a new daemon enrolls and
appears in the list.

**Acceptance Scenarios**:

1. **Given** an Owner on Daemons, **When** they create a token, **Then** a dialog shows the token once
   with the command and config line and the expiry; closing it and reopening never shows the token again.
2. **Given** pending and redeemed tokens, **When** the list loads, **Then** each row shows state,
   creator, created and expiry times and, for redeemed, the daemon; no row shows the token.
3. **Given** a pending token, **When** the Owner revokes it, **Then** it is refused if presented and
   shows as revoked.
4. **Given** a non-Owner, **When** they open Daemons, **Then** the token controls are absent and the API
   answers `forbidden`.
5. **Given** the language is Polish, **When** the section renders, **Then** every new string is Polish.

---

### User Story 6 - Operate the CA safely (Priority: P3)

An operator reads how to back up and restore the CA key, and what happens on loss.

**Why this priority**: losing the CA key strands every daemon.

**Independent Test**: follow the doc: back up, wipe, restore; a daemon enrolled before still links.

**Acceptance Scenarios**:

1. **Given** the docs, **When** an operator follows the backup steps, **Then** a restored orchestrator
   verifies certificates issued before the backup.
2. **Given** a lost CA key, **When** the operator creates a new CA, **Then** the docs state that every
   daemon must enroll again and show how.

### Edge Cases

- Empty or malformed CSR, a CSR with a bad signature, an unsupported key type or size: refused with a
  distinct reason; the token is not spent.
- Enrollment racing a token revoke: one wins; the other is refused; never both.
- Clock skew between daemon and orchestrator: certificates start 60 s in the past; the daemon renews by
  the orchestrator's `not_after`, not its own clock alone.
- Renewal of a certificate that is already revoked or whose daemon was revoked: refused.
- Orchestrator restart during enrollment: the token is spent in the same atomic step that records the
  serial; either both happened or neither.
- Concurrent renewals by one daemon (two links): both succeed with distinct serials. The newest issued
  serial is current; older unexpired, unrevoked serials stay valid until their expiry (a link already
  using one is not dropped). Revoking the daemon revokes all of them.
- Multiple orchestrator replicas share the store: spend, revoke and serial checks hit the store, not a
  per-process cache, so a revoke on one replica is seen by all within 5 seconds.
- External CA replaces the built-in: the same enroll, renew, revoke behaviour holds through the interface.
- Browsers: the Daemons section works in Chromium, Firefox and WebKit (Principle VI); the token is copied
  with a button and a visible manual-select fallback where the clipboard API is denied.
- A token shown once and lost: the Owner revokes it and creates another; the original is never retrievable.
- Daemon id collisions: ids are assigned by the orchestrator (FR-008), never taken from the CSR, so a
  collision cannot be requested; a token binding an id already enrolled is refused at creation.

## Requirements *(mandatory)*

### Functional Requirements

**CA and certificates**

- **FR-001**: The orchestrator MUST run a CA behind an interface with `ca_certificate`, `sign` (CSR,
  daemon id, lifetime) and `fingerprint`; an external CA MUST be able to replace the built-in one without
  changing enrollment, renewal or revocation behaviour.
- **FR-002**: Certificates MUST be short-lived: 24 h by default, configurable from 1 h to 7 days, and
  MUST carry the daemon id as exactly one URI SAN `urn:micold:daemon:<wire id>` (plus an optional `urn:micold:tenant:<id>` URI SAN, the profile #1730 reads) and a unique serial.
- **FR-003**: The daemon's private key MUST be generated on the daemon and MUST NOT leave it; only the
  CSR travels.
- **FR-004**: The CA key MUST be stored encrypted at rest or readable by the orchestrator process only,
  never logged, and never present in an API reply, audit entry or backup of the application database
  without the operator's explicit action.

**Enrollment tokens**

- **FR-005**: An Owner MUST be able to create an enrollment token: random (at least 128 bits), stored
  only as a hash, shown once, one use, expiring (default 1 hour; 5 minutes to 24 hours).
- **FR-006**: An Owner MUST be able to list tokens (pending, redeemed, expired, revoked) without ever
  seeing the secret, and revoke a pending one; a revoked, expired or spent token MUST be refused.
- **FR-007**: Redeeming a token MUST be atomic with recording the daemon and its first serial; exactly
  one of any concurrent presentations succeeds.
- **FR-008**: The orchestrator MUST assign the daemon id: the token's bound id when it has one,
  otherwise a fresh random id. An id in the CSR subject MUST be ignored when the token binds none and
  MUST equal the bound id otherwise (else refused). A token MAY carry an optional label. A token MUST record the daemon that used it (`used_by_daemon`), which
  #2142's pairing link renders.
- **FR-009**: Creating, spending, refusing and revoking a token MUST each be audited (actor, token id,
  daemon id, reason), and the audit MUST NOT contain the token.
- **FR-010**: Enrollment MUST require the daemon to verify the server against the pinned CA fingerprint
  (or the CA file); an enrollment reply MUST include the CA certificate so a daemon given only a
  fingerprint can store it.

**Renewal**

- **FR-011**: The orchestrator MUST expose renewal as a transport-independent service call (current
  certificate in, CSR in, new certificate out) that the link calls; a daemon MUST renew over its
  authenticated link without a restart, starting at two thirds
  of the lifetime, retrying with backoff; the renewal MUST issue a new serial for the same daemon id.
- **FR-012**: A daemon whose certificate has expired MUST NOT be able to renew; it MUST enroll again.

**Revocation**

- **FR-013**: The orchestrator MUST keep a revocation list by daemon id and by serial. Revoking a
  daemon MUST revoke all its serials and fire a disconnect signal within 5 seconds, which the link layer subscribes to and closes the
  link on; the signal is testable here against the local-socket link, and the TLS link-drop assertion
  belongs to #1730.
- **FR-014**: A revoked daemon id or serial MUST be refused at connect and at renew, and the daemon MUST
  show as `revoked` in the list; revocation MUST be permanent and the id never reused.
- **FR-015**: Revocation MUST be recorded and audited with its reason.

**Identity**

- **FR-016**: The daemon id MUST be taken from the verified certificate only; any id in an announcement
  or other message after connect MUST be ignored or rejected.
- **FR-017**: The daemon MUST pin the orchestrator CA and MUST refuse a server certificate that does not
  chain to it, for enrollment, renewal and the link.
- **FR-018**: The daemon configuration MUST accept the CA file or fingerprint, the key file, the
  certificate file and the token file by path only (epic FR-011, #1521), and the key file MUST be
  readable by the daemon process only (mode 0600) and never by its sessions.

**Client API and web**

- **FR-019**: The client API MUST offer create, list and revoke for enrollment tokens and revoke for a
  daemon, Owner only (`forbidden` otherwise), backed by the store's `enrollments` table.
- **FR-020**: The create reply MUST return the secret once together with a ready command, a config
  line, the expiry, the orchestrator's public enrollment URL and the CA fingerprint (`ca_sha256`),
  so #2142 can build its `{url, ca_sha256, token}` link; no later reply returns the secret. The create
  dialog leaves a slot for #2142's pairing link and install command.
- **FR-021**: The web client's Daemons section MUST let an Owner create, list and revoke tokens and
  revoke a daemon, in English and Polish, with the token shown once with a copy control.
- **FR-022**: The Daemons list MUST show each daemon's certificate state: valid (with expiry), expired
  or revoked; "renewing" is shown only as a transient UI hint derived from the expiry window, not a
  stored state.

**Documentation**

- **FR-023**: The docs MUST say how to back up and restore the CA key, what loss means, and how to
  rotate the CA.

### Key Entities

- **CA**: the issuer; certificate, fingerprint, key in protected storage; behind an interface.
- **Enrollment token**: hash, creator, created, expires, optional label and bound daemon id, state,
  `used_by_daemon`; the secret is never stored.
- **Daemon certificate**: serial, daemon id, issued, expires; many per daemon over time.
- **Revocation**: serial or daemon id, time, reason; permanent.
- **Daemon record**: id, enrolled at, current serial, state (valid, expired, revoked; the same set as FR-022).

## Success Criteria *(mandatory)*

- **SC-001**: A new daemon enrolls and shows in the Daemons list within 10 seconds of running the
  command.
- **SC-002**: A certificate renews with zero dropped sessions and zero restarts across a full renewal
  cycle in a test with a 10-minute lifetime, on the renew service and the local-socket link.
- **SC-003**: A revoked daemon's disconnect signal fires and its local-socket link closes within 5 seconds and 100% of its connect and renew attempts
  are refused afterwards.
- **SC-004**: In 100 concurrent presentations of one token, exactly 1 succeeds.
- **SC-005**: No API reply, log line or audit entry after create contains a token or private key
  (checked by a scan test).
- **SC-006**: A daemon pinned to another CA refuses all of enroll, renew and link in 100% of cases.
- **SC-007**: The mock Playwright and the stack/kind e2e for the Daemons token flow pass in Chromium,
  Firefox and WebKit (mock) and on kind (stack).

## Assumptions

- The store's `enrollments`, `cert_serials` and `cert_revocations` tables and the `AuthStore` methods
  (`create_enrollment`, `redeem_enrollment`, `record_serial`, `revoke_serial`, `is_revoked`) exist
  (`crates/micold-core/src/orchestrator/auth.rs`); this feature extends them (revoke token, list, label,
  `used_by_daemon`) through a migration.
- Owner is the role of #2126's D11 and the epic's authorization (FR-019 of the epic); the web client's
  Daemons section exists (#2061 M5g3a).
- #1730 builds the TLS WebSocket link; until it merges, tests drive the connect-time check directly and
  the e2e stack enrolls over the enrollment endpoint.
- A single tenant id is carried in every record as elsewhere in the orchestrator.

## Out of Scope

- The TLS WebSocket link and its resume (#1730); this feature supplies its certificate check.
- The pairing link, installer and `micold-daemon pair` (#2142, #2126 M11); only the token fields they
  need are provided.
- OCSP or CRL distribution to third parties; revocation is checked by the orchestrator.
- Hardware-backed keys, and an HSM for the CA key.
- User (not daemon) certificates; users sign in as in #1732.

## Milestones (sizing guide)

- **M1 CA and issuance core**: CA interface, built-in CA, buy-vs-build verdict, CSR validation, serial
  and daemon-id SAN, store extension (migration), unit tests.
- **M2 Enrollment**: token create, list, revoke, atomic redeem, enrollment endpoint, daemon side (key,
  CSR, CA pin, config keys), audit.
- **M3 Renewal, revocation and identity**: renewal over the link service, revocation by id and serial,
  connect-time check for #1730, identity from certificate only, disconnect on revoke, CA-key docs.
- **M4 Client API and web**: Owner-only API, Daemons-section dialog and list, en and pl strings, mock
  Playwright, stack/kind e2e.
