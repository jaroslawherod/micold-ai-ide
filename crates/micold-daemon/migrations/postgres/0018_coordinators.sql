-- Coordinator creation (#2451, data-model.md), PostgreSQL dialect (the same tables as
-- migrations/sqlite/). Never edited once shipped. `coordinator_projects` has no foreign key to the
-- project registry, so a project removed from it keeps its row.
ALTER TABLE coordinators ADD COLUMN name TEXT COLLATE "C" NOT NULL DEFAULT '';
ALTER TABLE coordinators ADD COLUMN creator TEXT COLLATE "C";
ALTER TABLE coordinators ADD COLUMN created_at BIGINT NOT NULL DEFAULT 0;
UPDATE coordinators SET name = id WHERE name = '';
CREATE UNIQUE INDEX coordinators_name ON coordinators (tenant_id, name);
CREATE TABLE coordinator_projects (
  tenant_id TEXT COLLATE "C" NOT NULL, coordinator_id TEXT COLLATE "C" NOT NULL,
  project TEXT COLLATE "C" NOT NULL,
  PRIMARY KEY (tenant_id, coordinator_id, project),
  FOREIGN KEY (tenant_id, coordinator_id) REFERENCES coordinators (tenant_id, id));
