-- The latest state-area backup of each dedicated coordinator (#2460 M4, FR-023, data-model.md),
-- PostgreSQL dialect (the same table as migrations/sqlite/). Never edited once shipped.
CREATE TABLE coordinator_area_backups (
  tenant_id TEXT COLLATE "C" NOT NULL, coordinator_id TEXT COLLATE "C" NOT NULL,
  head TEXT COLLATE "C" NOT NULL, size BIGINT NOT NULL, bundle BYTEA NOT NULL,
  received_at BIGINT NOT NULL, cause TEXT COLLATE "C", updated_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, coordinator_id),
  FOREIGN KEY (tenant_id, coordinator_id) REFERENCES coordinators (tenant_id, id));
