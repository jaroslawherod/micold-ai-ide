-- A removed coordinator keeps its row, for the foreign keys and the history, and gives up its
-- name (#3032), PostgreSQL dialect. Never edited once shipped.
ALTER TABLE coordinators ADD COLUMN removed_at BIGINT;
UPDATE coordinators SET removed_at = (
  SELECT r.updated_at FROM coordinator_runtime r
  WHERE r.tenant_id = coordinators.tenant_id AND r.coordinator_id = coordinators.id
    AND r.state = 'removed');
DROP INDEX coordinators_name;
CREATE UNIQUE INDEX coordinators_name ON coordinators (tenant_id, name) WHERE removed_at IS NULL;
