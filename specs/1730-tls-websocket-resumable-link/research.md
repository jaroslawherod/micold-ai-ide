# Research: Daemon link over TLS WebSocket, with reconnect and resumable streams (#1730)

Each entry: decision, why, alternatives rejected. Versions checked on crates.io on 2026-12-04.

## R0 Prior art: Piko, Towonel, selftunnel (issue's plan step)

Sources: each project's README (Piko `andydunstall/piko`, Towonel `codeberg.org/towonel/towonel`
mirrored as `eleboucher/towonel`, selftunnel `mgwn/selftunnel`), read 2026-12-04.

| | Piko (Go) | Towonel (Rust) | selftunnel (Go) |
|---|---|---|---|
| Dial-out | upstream opens an outbound-only connection to a Piko node, authenticated over TLS | agent dials the edge over QUIC (iroh) and holds it open | client dials the server's `/ws/tunnel` and keeps one long-lived WebSocket |
| Auth of the dialer | token (JWT) | invite token to the hub | authtoken; no mTLS toward the relay (mTLS only toward its own target) |
| Reconnect | upstream reconnects (to another node in a cluster); the cluster re-propagates routing | agent re-dials | client re-dials |
| What survives a drop | nothing in flight: proxied HTTP/TCP connections on the dropped tunnel fail | nothing in flight | nothing in flight |
| Framing | multiplexed streams (yamux-like) over the connection | QUIC streams | server slices HTTP requests into frames over the WebSocket |

**Taken**: the shape all three share and which #1725 already has: the daemon dials out, holds one
long-lived connection, the server routes to it by identity, and the dialer re-dials with backoff.
selftunnel confirms a single WebSocket at a fixed path is enough as a carrier (no multiplexer: our
routed envelope already multiplexes conns, #1726).
**Not taken**: QUIC/iroh (Towonel): UDP is often blocked where only 443/TCP leaves, and it needs a
second stack beside the existing tokio TCP; token-only dialer auth (all three): FR-002 needs mTLS;
a multiplexer crate (Piko): the routed envelope's `conn` already does it.
**Gap none of them fills**: resuming in-flight streams. Every one drops in-flight traffic on a lost
tunnel; FR-007/FR-008 (no loss, no duplicate across 60 s) are this feature's own design (R4-R6).

## R1 TLS: `rustls` 0.23 + `tokio-rustls` 0.26 on the `ring` provider

`rustls` 0.23.46 (ring) is already in `Cargo.lock` through `ureq`, `sqlx` and `kube`; latest 0.23.48
(take the lock's newest compatible on `cargo update -p rustls`). Add `tokio-rustls = { version =
"0.26.6", default-features = false, features = ["ring", "tls12"] }` (latest 0.26.6). Client side:
`ClientConfig` with a `RootCertStore` holding only `ca_file` (CA pinning, FR-004), client auth from
`cert_file`/`key_file`. Server side: `WebPkiClientVerifier::builder(client_ca_roots).build()`
(mandatory client auth, FR-002); expiry and chain are checked by webpki before any link byte.
PEM parsing: `rustls-pki-types` 1.x `PemObject` (`CertificateDer::pem_file_iter`,
`PrivateKeyDer::from_pem_file`), already in the lock; latest 1.16.0. `rustls-pemfile` is
deprecated in favour of it: rejected.
**Rejected**: OpenSSL/`native-tls` (C toolchain; the workspace rule is "rustls on ring, no C TLS");
`aws-lc-rs` provider (NASM/cmake).

## R2 WebSocket: `tokio-tungstenite` 0.29 (as #1732), byte-pipe adapter

Already a daemon dependency (`orchestrator/ws.rs`, features `handshake`); 0.30.0 is out, but kube
pins 0.29 in the lock, and a second copy is not worth it: stay on 0.29 and move with kube. TLS is
done by `tokio-rustls` first, then `client_async` / `accept_hdr_async` over the TLS stream, so no
`rustls-tls-*` feature of tungstenite is needed.
**Carrier adapter**: `WsStream<S>` implements `AsyncRead + AsyncWrite` over a `WebSocketStream`:
each write flush sends one Binary message, reads concatenate Binary payloads, Ping/Pong are
answered by tungstenite, Close/Text end the stream with an error. The existing
`LengthDelimitedCodec` framing, `dial::attempt`, `dial::steady` and `link::serve_connection` run
on top unchanged (FR-005: one link protocol). Rejected: one link frame per WS message with a new
codec: two framings of one protocol, and every link function would need a second generic path.
Path: `/link`; any other path is a 404 before upgrade (as `/api/ws`). Subprotocol header
`micold-link`.

## R3 Identity from the certificate: `x509-parser` 0.18

`x509-parser = "0.18.1"` (latest; MIT/Apache-2.0) reads the verified end-entity certificate rustls
hands back (`ServerConnection::peer_certificates()[0]`). Fixed fields (FR-003), offered to #1729
as its issuance profile:

- daemon id: SubjectAltName **URI** `urn:micold:daemon:<wire id>`, exactly one;
- tenant: optional SAN URI `urn:micold:tenant:<tenant id>`, at most one;
- serial: the certificate serial (hex, lower case, no leading zeros) for revocation (FR-009).

A certificate with no or two daemon URIs is refused with `CertificateIdentity`. Subject CN is not
read (free text, no uniqueness). Rejected: parsing with `rustls-webpki` (does not expose SANs);
a custom extension OID (harder for #1729 and for `openssl` by hand).
Coordination: #1729 MUST issue daemon certificates to exactly this profile (daemon URI, optional
tenant URI, serial). Any change to the profile on #1729's side means re-planning
`orchestrator::cert_identity` (and its tests) here before either feature merges.

Dependency cost: `x509-parser = { version = "0.18.1", default-features = false }` (no `verify`
feature: rustls already verified the chain; so neither `ring` nor `aws-lc-rs` is pulled). New
transitive crates: `asn1-rs` 0.7, `der-parser` 10, `nom` 7, `oid-registry` 0.8,
`rusticata-macros` 4, `time` 0.3 (all MIT OR Apache-2.0); `data-encoding`, `lazy_static`,
`thiserror` 2 are already in the lock. All pure Rust: no C code, no build script compiling C.

## R4 What a "stream" is: one routed conn's daemon-to-orchestrator direction

Structured events and terminal output reach a client over a routed conn (#1726): the daemon's
`VirtualConn` serves it and wraps each outbound frame in a `RoutedHeader { conn, seq, .. }`.
`seq` already exists and is per conn. So FR-007's "stream" is the outbound frame sequence of one
conn; the per-stream sequence is `RoutedHeader.seq`, now dense (1, 2, 3...) and owned by the
daemon side of the conn. Resuming a conn resumes every subscription inside it (events and
terminal), with no per-message-kind replay logic. The inbound direction (client requests) is
resumed the same way so a request is neither lost nor run twice.
Rejected: per-session resume keyed by message kind (terminal `pos`, attention `seq`): two schemes,
and the #2061 terminal cursor already serves the restart case (Edge Cases) for clients.

## R5 Backlog bound per conn

Count 65,536 frames and 64 MiB per conn direction, whichever first. Sizing (spec Assumptions):
SC-002's load is 50 lines + 10 events/s; a busy terminal is bounded by the PTY reader, which
`TerminalLog*` chunks at most 64 KiB; at a sustained 512 KiB/s for 60 s that is 30 MiB, inside
64 MiB. Memory: only conns of a lost link hold more than their unacknowledged window; the window
is trimmed on every `LinkAck`. Overflow drops the oldest frames and counts them (frames, bytes)
for the gap notice.

## R6 Acknowledgement and resume window

The orchestrator sends `LinkAck { conn, seq }` per conn at most every 1 s or every 256 frames;
the daemon trims its backlog to after `seq`, and the daemon acks inbound frames the same way
(`LinkAck` as a `ClientMsg`). On relink the daemon's `LinkAnnouncement` (additive JSON preamble,
#1724 D3) carries `streams: Vec<ConnPosition { conn, oldest_seq, next_seq, inbound_last, ended }>`
(FR-007's announce); after `Welcome` the orchestrator sends `DaemonMsg::LinkResume { conns:
Vec<ConnResume { conn, last_seq }> }`, the last outbound seq it received per conn it still holds,
and itself resends inbound frames after each conn's `inbound_last`. The daemon replays each named
conn after `last_seq` (or emits a gap marker first when `oldest_seq > last_seq + 1`) and closes
every conn not named (the orchestrator restarted or dropped it).
Resume window: both sides keep a lost link's conns for `RESUME_WINDOW` = 15 min, then end them as
today (`DaemonOffline`). 15 min covers SC-003's 5-minute outage with margin.
Rejected: TCP-level session resumption (does not survive a new TCP connection); unbounded hold.

## R7 Revocation interface

`trait RevocationSource: Send + Sync { fn is_revoked(&self, daemon: &WireDaemonId, serial: &str)
-> bool; }` in `micold_core::orchestrator::revocation`, default `NoRevocations`. Checked in
`link::serve_connection` between the announcement and `Welcome`; a hit refuses with the new
`RefuseReason::Revoked`. `serial` is the certificate serial as a lowercase hex string (agreed with
#1729). #1729's `EnrollmentService` implements the trait.

## R8 Reading files at each dial / handshake (FR-010)

Daemon: build the `ClientConfig` from the three files at every dial attempt (a few ms, at most one
per backoff delay). Orchestrator: keep an `Arc<ServerConfig>` cached with the files' `(mtime,
len)`; each accept stats the three files and rebuilds on change. No `notify` watcher: a stat per
accept is cheap and has no missed-event case.

## R9 Test certificates: `rcgen` 0.14 (dev-dependency)

`rcgen = { version = "0.14.11", default-features = false, features = ["ring", "pem"] }` (latest; no `aws_lc_rs`), dev-only, makes a test CA, a server
certificate for `localhost` and the test's non-loopback address, client certificates with the R3
URIs, an expired one (`not_after` in the past) and one from another CA.

## R10 Non-loopback test address (SC-001)

`ip netns` needs root; CI runs rootless. Use the host's first non-loopback interface address
(`getifaddrs` via `libc`, already a dependency) when one exists; the test binds the listener to
it and the daemon dials it. Where none exists the test is skipped with a logged reason. The
60 s drop test (SC-002) cuts the carrier with an in-test TCP proxy that stops forwarding without
a close (a network drop), so it runs on loopback; the reverse-forward carrier is cut the same way
with a Unix-socket proxy.

## R11 Carrier choice in config (FR-013, provisional)

Rule `L2` in `daemon_config::validate`: `[orchestrator]` present and `[orchestrator_link] enabled
= true` is an error naming both tables. Pending the user's answer (ledger Decision 1); the rule is
one function, so a different answer changes only it and its test.
