-- Coordinators and units (#2450, data-model.md), SQLite dialect. Never edited once shipped.
-- `units.daemon_id` is plain text with no foreign key to `daemons`: a unit keeps its daemon when
-- that daemon leaves the registry.
CREATE TABLE coordinators (
  tenant_id TEXT NOT NULL, id TEXT NOT NULL,
  PRIMARY KEY (tenant_id, id));
CREATE TABLE units (
  tenant_id TEXT NOT NULL, id TEXT NOT NULL, project TEXT NOT NULL, worktree TEXT NOT NULL,
  coordinator_id TEXT NOT NULL, attempt BIGINT NOT NULL, state TEXT NOT NULL, pr BIGINT,
  daemon_id TEXT NOT NULL, created_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, id),
  FOREIGN KEY (tenant_id, coordinator_id) REFERENCES coordinators (tenant_id, id));
CREATE UNIQUE INDEX units_one_live_per_worktree ON units (tenant_id, project, worktree)
  WHERE state = 'running';
