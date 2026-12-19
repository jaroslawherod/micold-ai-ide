-- Coordinator runtime and state areas (#2460, data-model.md), SQLite dialect. Never edited once
-- shipped. `coordinator_runtime` is one row per coordinator this feature started or removed;
-- `coordinator_areas` is where a coordinator's state area exists. M12a's tables are not altered.
CREATE TABLE coordinator_runtime (
  tenant_id TEXT NOT NULL, coordinator_id TEXT NOT NULL, placement TEXT NOT NULL,
  state TEXT NOT NULL, cause TEXT, cause_detail TEXT, instance TEXT,
  attempts BIGINT NOT NULL DEFAULT 0, series_started_at BIGINT NOT NULL, running_since BIGINT,
  session_id TEXT, last_briefing TEXT, unlinked_since BIGINT, updated_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, coordinator_id),
  FOREIGN KEY (tenant_id, coordinator_id) REFERENCES coordinators (tenant_id, id));
CREATE TABLE coordinator_areas (
  tenant_id TEXT NOT NULL, coordinator_id TEXT NOT NULL, daemon_id TEXT NOT NULL,
  state TEXT NOT NULL, created_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, coordinator_id, daemon_id),
  FOREIGN KEY (tenant_id, coordinator_id) REFERENCES coordinators (tenant_id, id));
CREATE INDEX coordinator_areas_by_daemon ON coordinator_areas (tenant_id, daemon_id, state);
