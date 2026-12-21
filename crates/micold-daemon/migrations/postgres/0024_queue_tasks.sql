-- #2778 M5 (postgres dialect). Never edited once shipped.
-- A coordinator's task queue (FR-060..FR-069) and the per-tenant capacity counter that keys
-- capacity_free events (FR-062).
CREATE TABLE IF NOT EXISTS queue_tasks (
  tenant_id TEXT NOT NULL, id TEXT NOT NULL, coordinator_id TEXT NOT NULL, project TEXT NOT NULL,
  title TEXT NOT NULL, brief TEXT NOT NULL, position BIGINT NOT NULL, after_task TEXT,
  state TEXT NOT NULL, cause TEXT, version BIGINT NOT NULL DEFAULT 1, unit_id TEXT,
  created_at BIGINT NOT NULL, updated_at BIGINT NOT NULL, started_at BIGINT,
  PRIMARY KEY (tenant_id, id));
CREATE INDEX IF NOT EXISTS queue_tasks_by_queue
  ON queue_tasks (tenant_id, coordinator_id, state, position);
CREATE TABLE IF NOT EXISTS capacity_versions (
  tenant_id TEXT NOT NULL, version BIGINT NOT NULL,
  PRIMARY KEY (tenant_id));
