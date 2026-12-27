-- #2778 M6 (postgres dialect). Never edited once shipped.
-- One monitor per pull request (FR-070..FR-077): its record, version (keys the event messages) and
-- the units linked to it, in link order.
CREATE TABLE IF NOT EXISTS pr_monitors (
  tenant_id TEXT NOT NULL, id TEXT NOT NULL, coordinator_id TEXT NOT NULL, project TEXT NOT NULL,
  repository TEXT NOT NULL, number BIGINT NOT NULL, state TEXT NOT NULL, ci TEXT NOT NULL,
  ci_reason TEXT, failing_checks TEXT, review TEXT NOT NULL, head_sha TEXT, url TEXT,
  failed_head TEXT,
  version BIGINT NOT NULL DEFAULT 1, ended_at BIGINT, read_at BIGINT NOT NULL DEFAULT 0,
  created_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, id));
CREATE UNIQUE INDEX IF NOT EXISTS pr_monitors_open
  ON pr_monitors (tenant_id, project, repository, number) WHERE ended_at IS NULL;
CREATE TABLE IF NOT EXISTS pr_monitor_units (
  tenant_id TEXT NOT NULL, monitor_id TEXT NOT NULL, unit_id TEXT NOT NULL,
  linked_seq BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, monitor_id, unit_id));
