-- Coordinator runtime and state areas (#2460, data-model.md), PostgreSQL dialect (the same tables
-- as migrations/sqlite/). Never edited once shipped. M12a's tables are not altered.
CREATE TABLE coordinator_runtime (
  tenant_id TEXT COLLATE "C" NOT NULL, coordinator_id TEXT COLLATE "C" NOT NULL,
  placement TEXT COLLATE "C" NOT NULL, state TEXT COLLATE "C" NOT NULL, cause TEXT COLLATE "C",
  cause_detail TEXT COLLATE "C", instance TEXT COLLATE "C", attempts BIGINT NOT NULL DEFAULT 0,
  series_started_at BIGINT NOT NULL, running_since BIGINT, session_id TEXT COLLATE "C",
  last_briefing TEXT COLLATE "C", unlinked_since BIGINT, updated_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, coordinator_id),
  FOREIGN KEY (tenant_id, coordinator_id) REFERENCES coordinators (tenant_id, id));
CREATE TABLE coordinator_areas (
  tenant_id TEXT COLLATE "C" NOT NULL, coordinator_id TEXT COLLATE "C" NOT NULL,
  daemon_id TEXT COLLATE "C" NOT NULL, state TEXT COLLATE "C" NOT NULL, created_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, coordinator_id, daemon_id),
  FOREIGN KEY (tenant_id, coordinator_id) REFERENCES coordinators (tenant_id, id));
CREATE INDEX coordinator_areas_by_daemon ON coordinator_areas (tenant_id, daemon_id, state);
