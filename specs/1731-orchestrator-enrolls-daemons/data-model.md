# Data model (#1731)

No new table. Additions are derived or small.

- **PlacementRequest** (request only, not stored): `kind` = host | ssh | container | pod; ssh: `target`; container: `runtime`, `name`; pod: `kubeconfig context`, `namespace`, `pod name`. Validated before any token is made.
- **Enrollment token (existing)**: `bound_daemon_id`, expiry, state pending/used/expired/revoked. Added by new SQLite and Postgres migrations: `refused_reason` (nullable text) and a partial unique index on pending `bound_daemon_id`; also written when an enroll with that token is refused; lookup by bound daemon id; at most one pending per daemon id (enforced in the create transaction).
- **DeliveryAttempt** (memory, bounded to the last N per daemon id): `daemon_id`, `kind`, `outcome` ok | failed(step, reason), `at`. Cleared on a later success.
- **EnrollmentState** (derived, `micold_core::orchestrator::provisioning`): `Pending{expires_at}`, `Enrolled` (cert state follows), `Expired`, `Revoked`, `Refused{reason}`, `DeliveryFailed{step, reason}`. Precedence: Enrolled > DeliveryFailed (latest attempt) > token state.
- **DaemonDetail** gains `enrollment: Option<EnrollmentStateView>`; daemons with only a token appear as detail rows with no link.
- **Delivered configuration**: `daemon.toml` with `[orchestrator]` `url`, `enroll_url`, `ca_sha256`, `enrollment_token_file` only (validation rule O4 forbids `cert_file`/`key_file` beside `enrollment_token_file`; the daemon keeps `daemon.key` beside the config); token at `enrollment_token_file`. Mode 0600; in pods Secret `defaultMode` 0600.

Transitions: provision → Pending; daemon enrolls → Enrolled; expiry → Expired; token revoke → Revoked; refused enroll → Refused; failed delivery → DeliveryFailed (token revoked); provision again → Pending (previous revoked).
