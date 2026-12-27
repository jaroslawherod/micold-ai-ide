-- Enrollment CA (#1729, data-model.md), SQLite dialect. Never edited once shipped.
-- `enrollments` gains a public `token_id` (existing rows get a random one), a label, a bound daemon
-- id and a revocation time. SQLite cannot add a NOT NULL UNIQUE column, so the table is rebuilt.
CREATE TABLE enrollments_new (
  tenant_id TEXT NOT NULL, token_hash TEXT NOT NULL, token_id TEXT NOT NULL, created_by TEXT,
  created_at BIGINT NOT NULL, expires_at BIGINT NOT NULL, label TEXT, bound_daemon_id TEXT,
  redeemed_daemon_id TEXT, redeemed_at BIGINT, revoked_at BIGINT,
  PRIMARY KEY (tenant_id, token_hash), UNIQUE (tenant_id, token_id));
INSERT INTO enrollments_new (tenant_id, token_hash, token_id, created_by, created_at, expires_at,
  redeemed_daemon_id, redeemed_at)
  SELECT tenant_id, token_hash, lower(hex(randomblob(8))), created_by, created_at, expires_at,
  redeemed_daemon_id, redeemed_at FROM enrollments;
DROP TABLE enrollments;
ALTER TABLE enrollments_new RENAME TO enrollments;
-- A daemon that enrolled: its id is never reused, so the row is never deleted.
CREATE TABLE enrolled_daemons (
  tenant_id TEXT NOT NULL, daemon_id TEXT NOT NULL, enrolled_at BIGINT NOT NULL, token_id TEXT NOT NULL,
  current_serial TEXT NOT NULL, current_expires_at BIGINT NOT NULL, revoked_at BIGINT, revoke_reason TEXT,
  PRIMARY KEY (tenant_id, daemon_id));
-- The cross-replica revocation poll (`revoked_since`).
CREATE INDEX cert_revocations_at ON cert_revocations (tenant_id, revoked_at);
