# Contract: renewal and connect check on the link (FR-011..FR-016)

Core calls every link uses (local socket now, #1730 TLS WebSocket later):

- `check_connect(presented_cert_der) -> Result<DaemonId, EnrollRefusal>`: chain to CA, unexpired,
  exactly one `urn:micold:daemon:` URI SAN, serial known and not revoked, daemon not revoked. The
  returned id is the link's identity; announcement ids are ignored (mismatch logged and audited).
- `renew(link_id: &DaemonId, presented_serial, csr) -> Result<Issued, EnrollRefusal>`.
- `RevocationWatch::subscribe() -> broadcast::Receiver<Revoked { daemon_id, serials }>`; fires
  within 5 s on every replica.

Link frames (daemon ↔ orchestrator, added to the orchestrator link protocol, versioned by
capability `cert-renew` so an old peer just never renews):
`RenewRequest { csr_pem }` → `RenewReply { certificate_pem, not_after } | RenewRefused { error }`.
