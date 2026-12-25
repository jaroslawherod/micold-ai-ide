-- Coordinators and units (#2450, data-model.md), PostgreSQL dialect (the same tables as
-- migrations/sqlite/). Never edited once shipped. `units.daemon_id` is plain text with no foreign
-- key to `daemons`: a unit keeps its daemon when that daemon leaves the registry.
CREATE TABLE coordinators (
  tenant_id TEXT COLLATE "C" NOT NULL, id TEXT COLLATE "C" NOT NULL,
  PRIMARY KEY (tenant_id, id));
CREATE TABLE units (
  tenant_id TEXT COLLATE "C" NOT NULL, id TEXT COLLATE "C" NOT NULL, project TEXT COLLATE "C" NOT NULL,
  worktree TEXT COLLATE "C" NOT NULL, coordinator_id TEXT COLLATE "C" NOT NULL, attempt BIGINT NOT NULL,
  state TEXT COLLATE "C" NOT NULL, pr BIGINT, daemon_id TEXT COLLATE "C" NOT NULL, created_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, id),
  FOREIGN KEY (tenant_id, coordinator_id) REFERENCES coordinators (tenant_id, id));
CREATE UNIQUE INDEX units_one_live_per_worktree ON units (tenant_id, project, worktree)
  WHERE state = 'running';
