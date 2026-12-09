-- Daemons the orchestrator provisions itself (#1957, data-model.md), SQLite dialect. Never edited
-- once shipped. No secret value is here: the SSH private key and the pinned host key are
-- owner-only files under `provisioning/<id>/`. `settings`, `state`, `failure`, `steps` and
-- `created_resources` are JSON documents.
CREATE TABLE provisioned_daemons (
  tenant_id TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, kind TEXT NOT NULL,
  settings TEXT NOT NULL, desired TEXT NOT NULL, state TEXT NOT NULL, attempt BIGINT NOT NULL,
  failure TEXT, target_ref TEXT, created_by TEXT NOT NULL, created_at BIGINT NOT NULL,
  updated_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, id), UNIQUE (tenant_id, name));
CREATE TABLE ssh_trust (
  tenant_id TEXT NOT NULL, daemon_id TEXT NOT NULL, public_line TEXT NOT NULL,
  pending_fingerprints TEXT NOT NULL, pinned_fingerprint TEXT, pinned_at BIGINT,
  pinned_by TEXT,
  PRIMARY KEY (tenant_id, daemon_id),
  FOREIGN KEY (tenant_id, daemon_id) REFERENCES provisioned_daemons (tenant_id, id));
CREATE TABLE provision_attempts (
  tenant_id TEXT NOT NULL, daemon_id TEXT NOT NULL, attempt BIGINT NOT NULL,
  started_at BIGINT NOT NULL, finished_at BIGINT, steps TEXT NOT NULL,
  output_tail TEXT NOT NULL, created_resources TEXT NOT NULL, outcome TEXT NOT NULL,
  PRIMARY KEY (tenant_id, daemon_id, attempt),
  FOREIGN KEY (tenant_id, daemon_id) REFERENCES provisioned_daemons (tenant_id, id));
