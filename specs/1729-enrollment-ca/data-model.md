# Data model: enrollment CA

Tenant id on every row, as elsewhere in the orchestrator store. Times are Unix seconds from the
injected `Clock`.

## CA (files, not SQL)

| Item | Where | Notes |
|---|---|---|
| CA key | `<data_dir>/ca/ca.key` PKCS#8 PEM, 0600, dir 0700 | Never in SQL, logs, API, audit (FR-004) |
| CA cert | `<data_dir>/ca/ca.crt` PEM | Public; `ca_sha256` = SHA-256 of its DER, lowercase hex |
| Server cert | `<data_dir>/ca/server.{crt,key}` | Issued by the CA for `--public-url` host; reissued when within 1/3 of lifetime |

## `enrollments` (existing, extended by migration NNNN, research R10)

| Column | Type | New | Meaning |
|---|---|---|---|
| tenant_id, token_hash | TEXT | | PK; SHA-256 of the secret |
| token_id | TEXT NOT NULL UNIQUE per tenant | yes | Public id for list/revoke/audit; existing rows backfilled with random hex (R10) |
| created_by | TEXT | | Owner user id |
| created_at, expires_at | BIGINT | | expires_at - created_at in 300..=86400 |
| label | TEXT NULL | yes | Optional (FR-008) |
| bound_daemon_id | TEXT NULL | yes | Refused at create if already enrolled |
| redeemed_daemon_id | TEXT NULL | | API name `used_by_daemon` |
| redeemed_at | BIGINT NULL | | |
| revoked_at | BIGINT NULL | yes | Pending token revoked |

State (derived, never stored): `revoked` if revoked_at; `redeemed` if redeemed_at; `expired` if
now ≥ expires_at; else `pending`. Transitions: pending → redeemed | revoked | expired; all terminal.

## `enrolled_daemons` (new)

| Column | Type | Meaning |
|---|---|---|
| tenant_id, daemon_id | TEXT | PK; id never reused (row never deleted) |
| enrolled_at | BIGINT | |
| token_id | TEXT | The token that enrolled it |
| current_serial | TEXT | Newest issued serial |
| current_expires_at | BIGINT | Its not_after |
| revoked_at, revoke_reason | NULL | Permanent once set |

Certificate state (FR-022): `revoked` if revoked_at; `expired` if now ≥ current_expires_at; else
`valid` (with expiry). "renewing" is a client hint only.

## `cert_serials`, `cert_revocations` (existing, unchanged)

Every issued serial is a `cert_serials` row; a serial is valid when unexpired, not in
`cert_revocations`, and its daemon is not revoked. Revoking a daemon inserts one revocation row
per unexpired serial and sets `enrolled_daemons.revoked_at` in one transaction. Index
`cert_revocations (tenant_id, revoked_at)` (new) backs the cross-replica `revoked_since` poll.

## Core types (`crates/micold-core/src/orchestrator/`)

- `ca.rs` (new): `trait CertificateAuthority`, `BuiltinCa`, `CertLifetime`, `CsrCheck`,
  `Issued { pem, serial, daemon_id, not_before, not_after }`, `CaError`.
- `enroll.rs` (new): `EnrollmentService { create, list, revoke_token, enroll, renew,
  revoke_daemon, check_connect }`, `EnrollRefusal` (`unknown_token`, `token_spent`,
  `token_expired`, `token_revoked`, `malformed_csr`, `bad_csr_signature`, `unsupported_key`,
  `id_mismatch`, `cert_expired`, `serial_revoked`, `daemon_revoked`, `bad_identity`).
- `auth.rs` (extended): `NewEnrollment { token_id, label, bound_daemon_id }`, `EnrollmentRow`,
  `AuthStore::{enrollments, revoke_enrollment, redeem_enrollment_issuing, enrolled_daemon,
  enrolled_daemons, revoke_daemon, revoked_since, record_renewal}`; `MemoryAuthStore` and the SQL
  store (`crates/micold-daemon/src/orchestrator/db/auth.rs`) both implement them.
