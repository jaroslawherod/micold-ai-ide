# Data model: #1730

Pure types live in `micold-core` (unit-tested with no runtime); sockets and tasks in `micold-daemon`.

## Configuration

### Daemon: `[orchestrator]` (exists, #1728)

`url` (`https://host[:port]`, rule set of #1728), `ca_file`, `cert_file`, `key_file`
(`SecretPath`). Unchanged. New rule **L2** (FR-013, provisional): `[orchestrator]` with
`[orchestrator_link] enabled = true` is an error naming both tables.

### Orchestrator: `[link_listener]` in the orchestrator config (new, FR-001)

| Key | Type | Required | Meaning |
|---|---|---|---|
| `listen` | `SocketAddr` | yes | TLS WebSocket address, e.g. `0.0.0.0:8443` |
| `cert_file` | `SecretPath` | yes | server certificate chain (PEM) |
| `key_file` | `SecretPath` | yes | server private key (PEM, PKCS#8 or SEC1) |
| `client_ca_file` | `SecretPath` | yes | CA bundle client certificates must chain to |

Absent table: no listener, behaviour as before (FR-001, SC-005). Present with a key missing: a
`config check` error naming the key. Also settable as `--link-listen <addr>` beside `--api-addr`;
the files only in the config file.

## Certificate identity (`micold_core::orchestrator::cert_identity`)

```text
CertIdentity { daemon: WireDaemonId, tenant: Option<TenantId>, serial: String }
fn identity_of(der: &[u8]) -> Result<CertIdentity, IdentityError>
IdentityError = NotParsable | NoDaemonUri | SeveralDaemonUris | BadDaemonId(String) | SeveralTenantUris
```
URIs: `urn:micold:daemon:<wire id>`, `urn:micold:tenant:<id>` (research R3).

## Revocation (`micold_core::orchestrator::revocation`)

```text
trait RevocationSource: Send + Sync { fn is_revoked(&self, daemon: &WireDaemonId, serial: &str) -> bool }
struct NoRevocations;  // default; #1729 supplies the store-backed one
```

## Refusals and link status

`RefuseReason` (announce.rs) gains `IdentityMismatch { announced, certificate }`,
`CertificateIdentity(IdentityError)` and `Revoked { serial }`; each with a `refusal_message` line
(FR-003, FR-009, FR-011). Additive in the JSON preamble.

`LinkStatus` (dial.rs) gains `TlsFailed(TlsFailure)` beside `NotLinked` (unreachable):

```text
TlsFailure = Expired | UnknownCa | HostnameMismatch | Revoked | BadCredentials(String) | Other(String)
fn classify_tls(err: &rustls::Error) -> TlsFailure      // daemon crate (rustls types), mapping table in contracts/link-carrier.md
```
`BadCredentials`: a credential file missing or unparsable at dial time. A `Refused(Revoked)` is
reported as `TlsFailed(Revoked)` in the status (FR-011). `status.json` `link` gains an optional
`carrier: "unix" | "tls-websocket"` and the reason text; additive.

## Stream resumption (`micold_core::orchestrator::resume`, pure)

```text
ConnPosition { conn: ConnectionId, oldest_seq: u64, next_seq: u64, inbound_last: u64, ended: bool }
ConnResume   { conn: ConnectionId, last_seq: u64 }

struct Backlog {                    // one per conn direction, on the sending side
    frames: VecDeque<(u64 /*seq*/, Bytes)>,
    bytes: usize, next_seq: u64, dropped_frames: u64, dropped_bytes: u64,
}
impl Backlog {
    fn push(&mut self, frame: Bytes) -> u64          // assigns seq, evicts oldest past the bound
    fn ack(&mut self, seq: u64)                      // trim <= seq
    fn replay_from(&self, last_seq: u64) -> Replay   // Replay { gap: Option<Gap>, frames: Vec<(u64, Bytes)> }
}
Gap { conn, frames: Option<u64>, bytes: Option<u64> }   // None = unknown (orchestrator restart)

struct Receiver { last_seq: u64 }   // receiving side: accept(seq) -> Accept::New | Duplicate | Gap(n)
```
Bounds (research R5): `MAX_BACKLOG_FRAMES = 65_536`, `MAX_BACKLOG_BYTES = 64 MiB`.
Constants: `ACK_INTERVAL = 1 s`, `ACK_EVERY = 256`, `RESUME_WINDOW = 15 min`.

Invariants: `seq` is dense per conn direction from 1; the receiver delivers seq `n` only after
`n - 1` (or after a gap notice covering it); a duplicate (`seq <= last_seq`) is dropped silently.

## Held conns

- Daemon: `VirtualConn` gains its outbound `Backlog` and inbound `Receiver`; on link loss the set of
  conns moves to a `Parked { since: Instant, conns }` held by the link task until relink or
  `RESUME_WINDOW`.
- Orchestrator: `Hub` keeps a lost link's routes in `parked: HashMap<WireDaemonId, ParkedLink {
  since, routes, inbound backlogs, receivers }>` instead of `link_lost` ending them; client
  requests and subscriptions made while parked queue in the route's inbound backlog (Edge Cases:
  subscribe while down). `RESUME_WINDOW` expiry ends them as `link_lost` does today.

## Wire (protocol 97 -> 98, FR-012)

- `DaemonMsg::LinkResume { conns: Vec<ConnResume> }` (orchestrator -> daemon, after `Welcome`)
- `DaemonMsg::LinkAck { conn, seq }` / `ClientMsg::LinkAck { conn, seq }`
- routed control `StreamGap { frames: Option<u64>, bytes: Option<u64> }` delivered on the conn to
  the client before the resumed frames (FR-008)
- `LinkAnnouncement` (JSON preamble, not schema-hashed) gains `streams: Vec<ConnPosition>`
  (`#[serde(default)]`).
