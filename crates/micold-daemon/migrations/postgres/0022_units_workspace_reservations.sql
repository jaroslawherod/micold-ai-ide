-- #2778 M2 (postgres dialect). Never edited once shipped.
-- A project's repository id high-water mark (M1 review A followup): `r<n>` ids are never given out
-- again after the newest is removed, so a stale client's confirm cannot reach a later repository.
ALTER TABLE project_registry ADD COLUMN IF NOT EXISTS repository_seq BIGINT NOT NULL DEFAULT 0;
UPDATE project_registry SET repository_seq = coalesce((SELECT max(r.added_seq)
  FROM project_repositories r
  WHERE r.tenant_id = project_registry.tenant_id AND r.project = project_registry.identity), 0);
-- T028: the unit's session and workspace (FR-097: read once at start and kept).
ALTER TABLE units ADD COLUMN IF NOT EXISTS session_id TEXT;
ALTER TABLE units ADD COLUMN IF NOT EXISTS workspace TEXT;
-- A claim on a daemon's start-gate headroom while a start is in flight (FR-012).
CREATE TABLE IF NOT EXISTS placement_reservations (
  tenant_id TEXT NOT NULL, id TEXT NOT NULL, daemon_id TEXT NOT NULL, unit_ref TEXT NOT NULL,
  created_at BIGINT NOT NULL, expires_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, id));
CREATE UNIQUE INDEX IF NOT EXISTS placement_reservations_one_per_key
  ON placement_reservations (tenant_id, unit_ref);
-- Project settings warnings of a workspace (FR-095), one row per distinct warning.
CREATE TABLE IF NOT EXISTS project_settings_warnings (
  tenant_id TEXT NOT NULL, project TEXT NOT NULL, key TEXT NOT NULL, kind TEXT NOT NULL,
  args TEXT NOT NULL, last_seen BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, project, key));
