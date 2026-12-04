# Contract: renewal and connect check on the link (FR-011..FR-016)

Core calls every link uses (local socket now, #1730 TLS WebSocket later):

- `check_connect(cert_der, nonce, signature) -> Result<LinkIdentity, EnrollRefusal>` (socket link,
  R12: signature over `"micold-link-v1" || nonce || orchestrator_id` with the cert's key; nonce
  single-use, 30 s) or `check_connect_tls(verified_peer_cert)` (#1730 mTLS): chain to CA, unexpired,
  exactly one `urn:micold:daemon:<wire id>` URI SAN (an optional `urn:micold:tenant:<id>` URI SAN must match the tenant), serial known and not revoked, daemon not revoked. The
  returned identity is the link's identity; announcement ids are ignored (mismatch logged and audited).
- `renew(&LinkIdentity, csr) -> Result<Issued, EnrollRefusal>`; `LinkIdentity` is only built by
  the check calls, so no caller can supply an id or serial.
- `EnrollmentService` implements `micold_core::orchestrator::revocation::RevocationSource` (`fn is_revoked(&self, daemon: &WireDaemonId, serial: &str) -> bool`, serial as hex; default `NoRevocations`; defined by M2 at that path with that signature if #1730 has not merged); #1730 checks it in `link::serve_connection` after the announcement and before `Welcome`, refusing with `RefuseReason::Revoked`, replacing its empty default; `check_connect_tls` uses the same lookup.
- `RevocationWatch::subscribe() -> broadcast::Receiver<Revoked { daemon_id, serials }>`; fires
  within 5 s on every replica.

Link frames: `CertChallenge { nonce, orchestrator_id }` → `CertProof { cert_pem, signature }` at connect.
Other frames (daemon ↔ orchestrator, added to the orchestrator link protocol, versioned by
capability `cert-renew` so an old peer just never renews):
`RenewRequest { csr_pem }` → `RenewReply { certificate_pem, not_after } | RenewRefused { error }`.
