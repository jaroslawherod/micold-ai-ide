# Contract: the TLS WebSocket carrier (#1730)

## Connection

1. Daemon resolves `[orchestrator] url` host:port (default port 443) and opens TCP.
2. TLS 1.2/1.3 (rustls, ring). Daemon trusts only `ca_file`; checks the server name against the
   URL host; presents `cert_file`/`key_file`. Orchestrator requires a client certificate chaining
   to `client_ca_file`, within validity; any failure ends the TCP connection before step 3
   (FR-002). No ALPN other than `http/1.1`.
3. HTTP/1.1 upgrade: `GET /link`, `Sec-WebSocket-Protocol: micold-link`. Any other path: 404;
   missing subprotocol: 400. No `Origin` check (not a browser endpoint).
4. Binary messages carry the link's byte stream; the existing length-delimited frames run over it
   unchanged (research R2). Text message or Close: the carrier ends (a lost link).
5. Link protocol as on the Unix carrier: `LinkAnnouncement` preamble -> `LinkVerdict` -> `Hello` ->
   `Welcome` -> `LinkResume` -> steady (`LinkPing`/`LinkPong`, `LinkAck`, routed frames).

## Identity and refusals (orchestrator, between preamble and `Accepted`)

In order, each a `LinkVerdict::Refused` with a logged line naming daemon id (and serial):

| Check | Reason |
|---|---|
| `identity_of(peer cert)` fails | `CertificateIdentity` |
| announcement `id` != certificate daemon id (or tenant differs) | `IdentityMismatch { announced, certificate }` |
| `RevocationSource::is_revoked(id, serial)` | `Revoked { serial }` |
| version | `VersionMismatch` (as today) |
| live link for the id | `AlreadyLinked` (as today) |

The registry is claimed only after all pass; the record's id and tenant are the certificate's.
On the Unix carrier the identity checks are skipped (no certificate; the local socket's owner-only
mode is the trust, as #1724).

## Daemon TLS failure classification (FR-011)

| rustls error | `TlsFailure` |
|---|---|
| `InvalidCertificate(Expired)` | `Expired` |
| `InvalidCertificate(UnknownIssuer)`, `InvalidCertificate(BadSignature)` (another CA of the same name) | `UnknownCa` |
| `InvalidCertificate(NotValidForName…)` | `HostnameMismatch` |
| alert `CertificateExpired` / `BadCertificate` / `UnknownCa` received (our client cert refused) | `Expired` / `Other` / `UnknownCa` |
| credential file missing/unparsable | `BadCredentials(path)` |
| `Refused(Revoked)` verdict | `Revoked` |
| TCP connect refused / timeout / DNS, or an I/O error carrying no rustls error | `NotLinked` (unreachable), not a TLS failure |
| any other rustls error | `Other` |

All TLS failures retry on the refusal delay (`RetryPolicy::after_refusal`, #1725 FR-007).
