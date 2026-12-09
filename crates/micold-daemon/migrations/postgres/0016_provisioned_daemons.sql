-- Daemons the orchestrator provisions itself (#1957, data-model.md), PostgreSQL dialect (the same
-- tables as migrations/sqlite/). Never edited once shipped. No secret value is here: the SSH private
-- key and the pinned host key are owner-only files under `provisioning/<id>/`. `settings`, `state`,
-- `failure`, `steps` and `created_resources` are JSON documents.
CREATE TABLE provisioned_daemons (
  tenant_id TEXT COLLATE "C" NOT NULL, id TEXT COLLATE "C" NOT NULL, name TEXT COLLATE "C" NOT NULL, kind TEXT COLLATE "C" NOT NULL,
  settings TEXT COLLATE "C" NOT NULL, desired TEXT COLLATE "C" NOT NULL, state TEXT COLLATE "C" NOT NULL, attempt BIGINT NOT NULL,
  failure TEXT COLLATE "C", target_ref TEXT COLLATE "C", created_by TEXT COLLATE "C" NOT NULL, created_at BIGINT NOT NULL,
  updated_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, id), UNIQUE (tenant_id, name));
CREATE TABLE ssh_trust (
  tenant_id TEXT COLLATE "C" NOT NULL, daemon_id TEXT COLLATE "C" NOT NULL, public_line TEXT COLLATE "C" NOT NULL,
  pending_fingerprints TEXT COLLATE "C" NOT NULL, pinned_fingerprint TEXT COLLATE "C", pinned_at BIGINT,
  pinned_by TEXT COLLATE "C",
  PRIMARY KEY (tenant_id, daemon_id),
  FOREIGN KEY (tenant_id, daemon_id) REFERENCES provisioned_daemons (tenant_id, id));
CREATE TABLE provision_attempts (
  tenant_id TEXT COLLATE "C" NOT NULL, daemon_id TEXT COLLATE "C" NOT NULL, attempt BIGINT NOT NULL,
  started_at BIGINT NOT NULL, finished_at BIGINT, steps TEXT COLLATE "C" NOT NULL,
  output_tail TEXT COLLATE "C" NOT NULL, created_resources TEXT COLLATE "C" NOT NULL, outcome TEXT COLLATE "C" NOT NULL,
  PRIMARY KEY (tenant_id, daemon_id, attempt),
  FOREIGN KEY (tenant_id, daemon_id) REFERENCES provisioned_daemons (tenant_id, id));
