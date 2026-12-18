-- Coordinator creation (#2451, data-model.md), SQLite dialect. Never edited once shipped.
-- `coordinators` gains a name (unique per tenant), the creating actor and a creation time; the
-- backfill names M5's `implicit` row after its id. `coordinator_projects` is the selection: no
-- foreign key to the project registry, so a project removed from it keeps its row.
ALTER TABLE coordinators ADD COLUMN name TEXT NOT NULL DEFAULT '';
ALTER TABLE coordinators ADD COLUMN creator TEXT;
ALTER TABLE coordinators ADD COLUMN created_at BIGINT NOT NULL DEFAULT 0;
UPDATE coordinators SET name = id WHERE name = '';
CREATE UNIQUE INDEX coordinators_name ON coordinators (tenant_id, name);
CREATE TABLE coordinator_projects (
  tenant_id TEXT NOT NULL, coordinator_id TEXT NOT NULL, project TEXT NOT NULL,
  PRIMARY KEY (tenant_id, coordinator_id, project),
  FOREIGN KEY (tenant_id, coordinator_id) REFERENCES coordinators (tenant_id, id));
