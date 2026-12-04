# Implementation Plan: Daemon link over TLS WebSocket, with reconnect and resumable streams

**Branch**: `claude/project-thread-jjgqxi` | **Date**: 2026-12-04 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/1730-tls-websocket-resumable-link/spec.md` (reviewed,
clarified; FR-013 provisional).

## Summary

Two parts, one link protocol.

1. **Resumable routed conns, both carriers (FR-007, FR-008, FR-012).** A "stream" is one direction
   of a routed conn (#1726); `RoutedHeader.seq` becomes a dense per-direction sequence. The sender
   keeps a bounded `Backlog` until the receiver's `LinkAck`; on link loss both ends park the conns
   for `RESUME_WINDOW` (15 min) instead of ending them; on relink the daemon announces each conn's
   positions in the preamble, the orchestrator answers `LinkResume` with its last received seq,
   and each side replays only what follows, with an explicit `StreamGap` where a backlog overflowed.
   Protocol 97 -> 98. Pure rules in `micold_core::orchestrator::resume` (research R4-R6).
2. **TLS WebSocket carrier with mTLS (FR-001..006, FR-009..011).** `tokio-rustls` over the
   workspace's `rustls`/ring, then `tokio-tungstenite`'s upgrade on `/link`; an adapter turns the
   WebSocket into an `AsyncRead + AsyncWrite` byte pipe so `dial::attempt`, `dial::steady` and
   `link::serve_connection` run unchanged on it (research R1, R2). Identity comes from SAN URIs of
   the client certificate (R3); a `RevocationSource` trait with an empty default is consulted
   before `Welcome` (R7). Credential files are read per dial / per accept on change (R8). The
   daemon's `[orchestrator]` table selects the carrier; rule L2 rejects it beside an enabled
   `[orchestrator_link]` (FR-013, provisional, R11).

Prior art (Piko, Towonel, selftunnel; research R0) confirms the dial-out + backoff shape #1725
already has; none resumes in-flight streams, so part 1 is our own design.

## Technical Context

**Language/Version**: Rust 1.97 (workspace).

**Primary Dependencies**: existing `tokio`, `tokio-util`, `futures-util`, `tokio-tungstenite` 0.29
(kept at kube's version; 0.30 exists, R2), `rustls` 0.23 (ring, in lock), `rustls-pki-types` 1.x
(`pem` feature, in lock). New: `tokio-rustls` 0.26.6 (daemon), `x509-parser` 0.18.1 (core, for
`cert_identity`), `rcgen` 0.14.11 (dev-dependency of core and daemon). All MIT/Apache-2.0; no C toolchain.

**Storage**: none. Backlogs and parked conns are in memory; `status.json` `link` gains additive fields.

**Testing**: `scripts/gate.sh` (cloud override of `mise run gate`); core unit tests; daemon
integration binaries `tests/orchestrator_tls/` and `tests/orchestrator_resume/`; the 20-run 60 s
soak is `#[ignore]` and run once per carrier before the milestone PR, its result recorded in the PR.

**Target Platform**: Linux daemons and orchestrator (Principle VI). macOS/Windows builds unaffected
(no `cfg(unix)` in the new code; rustls is portable).

**Project Type**: Rust workspace (core + daemon/orchestrator). No UI.

**Performance Goals**: SC-002 (no loss, no duplicate at 50 lines + 10 events/s across 60 s);
SC-003 (one dial per capped delay). Ack traffic at most one frame per conn per second.

**Constraints**: memory per parked conn bounded at 64 MiB / 65,536 frames per direction; the
link task still takes no session lock (#1725 FR-008); no listener and no new task when
`[link_listener]` / `[orchestrator]` are absent (SC-005).

**Scale/Scope**: a few daemons per orchestrator, tens of conns per link.

## Constitution Check

- [x] **I. Test-First**: every task starts from a failing test of [quickstart.md](quickstart.md)'s
  layers; the resume rules are pure and unit tested before any socket code; `tdd-plan` derives the list.
- [x] **II. Multi-Session Support**: resume state is per conn, never shared; a link outage parks
  conns and touches no session (US4, SC-003).
- [x] **III. Worktree Integration**: N/A, no file or VCS operation.
- [x] **IV. Local-First Storage**: the TLS listener and `[orchestrator]` are opt-in and absent by
  default; local mode is unchanged (SC-005).
- [x] **V. Rust core**: all Rust; `TlsFailure`, `RefuseReason`, `CertIdentity` are enums/structs,
  a certificate without a daemon URI cannot produce an identity. No client UI change; the
  `/api/ws` gap message is generated types (#1732).
- [x] **VI. Linux daemons**: tested on Linux; no platform-specific code.
- [x] **VII. Documentation**: `docs/user-guide/daemon-configuration.md` (rule L2, `[orchestrator]`
  now dials), the orchestrator configuration doc (`[link_listener]`), `docs/daemon.md` "Linking to an
  orchestrator" (carriers, certificate profile, resume window, status reasons) in the milestones
  that change them.
- [x] **VIII. UI components**: N/A.

Post-design re-check: no violation. Complexity Tracking: one entry.

## Project Structure

### Documentation (this feature)

```text
specs/1730-tls-websocket-resumable-link/
├── spec.md, autopilot.md
├── plan.md          # this file
├── research.md      # R0 prior art, R1-R11 decisions
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── link-carrier.md   # TLS, upgrade, identity checks, failure classification
│   └── resume.md         # seq, ack, park, relink, gap
└── tasks.md         # next unit
```

### Source Code (repository root)

```text
Cargo.toml                                         # + workspace deps tokio-rustls, x509-parser, rcgen
crates/micold-core/src/orchestrator/resume.rs      # NEW pure: Backlog, Receiver, ConnPosition, ConnResume, Gap
crates/micold-core/src/orchestrator/cert_identity.rs # NEW pure: identity_of(der)
crates/micold-core/src/orchestrator/revocation.rs  # NEW: RevocationSource, NoRevocations
crates/micold-core/src/orchestrator/announce.rs    # + streams in LinkAnnouncement; RefuseReason variants + messages
crates/micold-core/src/orchestrator/dial.rs        # + LinkStatus::TlsFailed(TlsFailure)
crates/micold-core/src/protocol/messages.rs        # + LinkResume, LinkAck (both ways), StreamGap control
crates/micold-core/src/protocol/version.rs         # 97 -> 98 + changelog line
crates/micold-core/src/protocol/routing.rs         # seq doc: dense per direction
crates/micold-core/src/daemon_config/validate.rs   # + rule L2
crates/micold-core/src/ssh/status.rs               # LinkStatusReport + carrier, reason
crates/micold-core/src/client_api/messages.rs      # + stream_gap server body (/api/ws)
crates/micold-daemon/src/orchestrator_link/mod.rs  # carrier choice; park conns across loss
crates/micold-daemon/src/orchestrator_link/dial.rs # preamble streams; LinkResume handling; acks; replay
crates/micold-daemon/src/orchestrator_link/virtual_conn.rs # outbound Backlog, inbound Receiver
crates/micold-daemon/src/orchestrator_link/tls.rs  # NEW: ClientConfig from files, dial_tls_ws(url), classify_tls
crates/micold-daemon/src/carrier/ws_stream.rs      # NEW: WsStream<S> AsyncRead+AsyncWrite over WebSocketStream
crates/micold-daemon/src/orchestrator/link_listener.rs # NEW: TLS accept, cached ServerConfig, /link upgrade
crates/micold-daemon/src/orchestrator/link.rs      # identity + revocation checks; LinkResume; acks
crates/micold-daemon/src/orchestrator/hub.rs       # park/resume routes instead of ending at loss
crates/micold-daemon/src/orchestrator/config.rs    # [link_listener], --link-listen
crates/micold-daemon/src/orchestrator/{terminal,ws}.rs # StreamGap -> stream_gap to sockets
crates/micold-daemon/tests/orchestrator_tls/       # NEW test binary
crates/micold-daemon/tests/orchestrator_resume/    # NEW test binary (cut proxies)
docs/user-guide/daemon-configuration.md, docs/daemon.md, orchestrator config doc
```

**Structure Decision**: rules (sequence, backlog, identity, refusal text, status mapping) in
`micold-core`; TLS, WebSocket, tasks in `micold-daemon`, where the orchestrator and the dialer
already live. The carrier adapter makes the TLS WebSocket just another `AsyncRead + AsyncWrite`,
which #1725's plan anticipated ("generic so #1730 can supply another stream").

## Design

### Requirement map

| Requirement | Where |
|---|---|
| FR-001 listener, off by default | `orchestrator/link_listener.rs` spawned only with `[link_listener]`; accepted streams go to `link::serve_connection` with a `Carrier::Tls { identity }` |
| FR-002 mTLS before any link byte | `WebPkiClientVerifier` (mandatory) in the cached `ServerConfig`; handshake failure closes before upgrade |
| FR-003 identity from certificate | `cert_identity::identity_of`; checks of contracts/link-carrier.md before `Registry::claim`; record id/tenant from the certificate |
| FR-004 daemon dials `[orchestrator]` | `orchestrator_link::tls::dial_tls_ws`: TCP, rustls with `ca_file` only, client cert, upgrade `/link`, `WsStream` |
| FR-005 same link protocol | `WsStream` byte pipe; `dial::attempt`/`steady` and `serve_connection` unchanged in shape |
| FR-006 backoff, sessions untouched | the existing `RetryPolicy` loop in `orchestrator_link/mod.rs`, carrier-agnostic; TLS failures use `after_refusal` |
| FR-007 per-stream seq, bounded backlog, announce | `resume::Backlog` per conn direction; preamble `streams`; `LinkResume`; `LinkAck` trim |
| FR-008 subscriptions held, gap notice | `Hub` parks routes for `RESUME_WINDOW`; `StreamGap` -> client (socket: routed control; `/api/ws`: `stream_gap`) |
| FR-009 revocation | `RevocationSource` in `Shared`, default `NoRevocations`; `Refused(Revoked)` logged with id and serial |
| FR-010 files re-read | daemon: build `ClientConfig` per dial; orchestrator: stat-and-rebuild per accept (R8) |
| FR-011 status distinguishes TLS | `LinkStatus::TlsFailed(TlsFailure)`, `classify_tls`; `remote status` and `status.json` print reason |
| FR-012 version bump | `PROTOCOL_VERSION` 98; schema hash covers the new messages |
| FR-013 one carrier (provisional) | rule L2 in `daemon_config::validate` |

### Resume flow

See [contracts/resume.md](contracts/resume.md). The daemon's link task owns a `ParkedConns` map
that survives a lost carrier: `steady` returns it instead of dropping the `VirtualConn`s, and the
next `attempt` puts its positions into the preamble. Server tasks of parked conns keep running
(they write into the backlog, not the link), so a session's output during the outage is captured
in order. The orchestrator side mirrors it in `Hub` (`parked` keyed by daemon id, holding route
queues, the client keys and each conn's `Receiver`/inbound `Backlog`). `link_lost` becomes
`park`; a timer per parked link calls today's ending code at `RESUME_WINDOW`. `AlreadyLinked`
for a new link of the same id while the old one is merely silent keeps #1724's rule; a relink of a
parked id is not "already linked".

Gap counting: when `replay_from(last_seq)` finds `oldest_seq > last_seq + 1`, the gap is the
evicted frames and bytes after `last_seq` (`Backlog` counts evictions by seq range). After an
orchestrator restart the gap is `None` (unknown).

### Carrier selection (daemon)

`orchestrator_link::spawn_for`: `[orchestrator]` with `cert_file` and `key_file` -> TLS WebSocket;
`[orchestrator_link] enabled` -> Unix socket (#1725); neither -> no task. `[orchestrator]` with only
`enrollment_token_file` (no certificate pair yet) -> no task and a status line "awaiting
enrollment" (#1729's path, FR-004). L2 makes "both" unreachable at runtime; the code still picks
TLS and logs once if it ever sees both.

### Milestones (for the tasks unit)

| ID | Deliverable | FRs |
|---|---|---|
| M1 | Resumable routed conns on the existing Unix carrier: resume rules, wire 98, daemon park/replay, hub park/resume, gap notice to socket and `/api/ws` clients; resume integration tests with a Unix cut-proxy | FR-007, FR-008, FR-012; US3 on Unix; US4.2 |
| M2 | TLS WebSocket carrier: `[link_listener]`, cached `ServerConfig`, `/link` upgrade, `WsStream`, daemon `dial_tls_ws`, cert identity, revocation trait, refusal reasons, `TlsFailed` status, rule L2; `orchestrator_tls` tests (SC-004 per case, FR-010) | FR-001..006, FR-009..011, FR-013 |
| M3 | Both-carrier proof and docs: resume tests on the TLS carrier (TCP cut-proxy), non-loopback SC-001, SC-003 outage test, 20-run soak per carrier recorded, user docs | SC-001..003, SC-005; Principle VII |

M1 lands first and is independent of #1729; M2 needs only rcgen certificates.

## Test strategy

| Requirement | Layer |
|---|---|
| FR-007 seq density, ack trim, eviction counts, replay, gap | core unit `resume.rs` (property-style loops over push/ack/replay) |
| FR-003 identity fields | core unit `cert_identity.rs` with rcgen-made DER (dev-dep of core too) |
| FR-009, FR-011 messages and status mapping | core unit `announce.rs`, `dial.rs`; daemon unit `tls.rs` (`classify_tls`) |
| FR-005 adapter | daemon unit `ws_stream.rs` over `tokio::io::duplex` + `tokio-tungstenite` client/server |
| US1, US2, SC-004, FR-010 | `tests/orchestrator_tls/`: real orchestrator, real dialer, rcgen CA; one test per refusal case; certs replaced between dials |
| US3, US4, Edge Cases, FR-008 | `tests/orchestrator_resume/`: cut-proxy that stalls without close; overflow with a tiny backlog bound (bound injectable in tests); ended stream; subscribe/unsubscribe while down; orchestrator restart; two clients |
| SC-002 | same binary, `#[ignore]` soak, 20 x 60 s per carrier |
| SC-001 | `orchestrator_tls` on a non-loopback address, skipped with a reason if none |
| SC-005, FR-013 | existing suites; `config check` integration test for L2 |

## Documentation

`docs/daemon.md`: carriers, certificate profile (SAN URIs, serial), resume window and gap notice,
status reasons. `docs/user-guide/daemon-configuration.md`: `[orchestrator]` dials, rule L2.
Orchestrator configuration doc: `[link_listener]` and `--link-listen`. Note for #1729: the
issuance profile of research R3.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Parked conns held on both sides for 15 min | FR-008: subscriptions survive a drop with no loss | Ending conns at loss and letting clients resubscribe by position works only for terminal output (#2061 cursor), not for events or in-flight requests |
