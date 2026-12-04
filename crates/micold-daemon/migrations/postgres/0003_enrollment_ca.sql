-- Enrollment CA (#1729, data-model.md), PostgreSQL dialect. Never edited once shipped.
-- `enrollments` gains a public `token_id` (existing rows are backfilled with a random one before
-- the column turns NOT NULL), a label, a bound daemon id and a revocation time.
ALTER TABLE enrollments ADD COLUMN token_id TEXT COLLATE "C";
ALTER TABLE enrollments ADD COLUMN label TEXT COLLATE "C";
ALTER TABLE enrollments ADD COLUMN bound_daemon_id TEXT COLLATE "C";
ALTER TABLE enrollments ADD COLUMN revoked_at BIGINT;
UPDATE enrollments SET token_id = substr(md5(random()::text || token_hash), 1, 16);
ALTER TABLE enrollments ALTER COLUMN token_id SET NOT NULL;
CREATE UNIQUE INDEX enrollments_token_id ON enrollments (tenant_id, token_id);
-- A daemon that enrolled: its id is never reused, so the row is never deleted.
CREATE TABLE enrolled_daemons (
  tenant_id TEXT COLLATE "C" NOT NULL, daemon_id TEXT COLLATE "C" NOT NULL, enrolled_at BIGINT NOT NULL,
  token_id TEXT COLLATE "C" NOT NULL, current_serial TEXT COLLATE "C" NOT NULL,
  current_expires_at BIGINT NOT NULL, revoked_at BIGINT, revoke_reason TEXT COLLATE "C",
  PRIMARY KEY (tenant_id, daemon_id));
-- The cross-replica revocation poll (`revoked_since`).
CREATE INDEX cert_revocations_at ON cert_revocations (tenant_id, revoked_at);
