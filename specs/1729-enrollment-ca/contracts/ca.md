# Contract: CA interface (FR-001)

```rust
pub trait CertificateAuthority: Send + Sync {
    /// PEM of the CA certificate daemons pin.
    fn ca_certificate(&self) -> &str;
    /// SHA-256 of the CA certificate DER, lowercase hex (`ca_sha256`).
    fn fingerprint(&self) -> &str;
    /// Sign a validated CSR for `daemon` with `lifetime` starting `now - 60 s`.
    fn sign(&self, csr: &ValidCsr, daemon: &DaemonId, tenant: Option<&TenantId>,
            lifetime: CertLifetime, now: u64)
        -> Result<Issued, CaError>;
}
```

- `ValidCsr` is only built by `ValidCsr::parse(pem_or_der)`: signature verified, key in
  {P-256, P-384, Ed25519}; subject daemon id (if any) exposed for the FR-008 check.
- `Issued` carries one `urn:micold:daemon:<wire id>` URI SAN, plus `urn:micold:tenant:<id>` only when `tenant` is `Some`.
- `Issued.serial` is unique (128-bit random); the caller records it in the store.
- The CA never touches the store; serials, revocation and tokens are the service's.
- Implementations: `BuiltinCa` (rcgen); `FakeCa` in tests (fixed serial sequence) proves an
  external CA can replace it.
