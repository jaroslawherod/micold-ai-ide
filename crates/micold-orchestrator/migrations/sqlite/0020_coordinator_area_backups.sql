-- The latest state-area backup of each dedicated coordinator (#2460 M4, FR-023, data-model.md),
-- SQLite dialect. Never edited once shipped. One row per coordinator; the bundle is at most 4 MiB.
CREATE TABLE coordinator_area_backups (
  tenant_id TEXT NOT NULL, coordinator_id TEXT NOT NULL, head TEXT NOT NULL,
  size BIGINT NOT NULL, bundle BLOB NOT NULL, received_at BIGINT NOT NULL, cause TEXT,
  updated_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, coordinator_id),
  FOREIGN KEY (tenant_id, coordinator_id) REFERENCES coordinators (tenant_id, id));
