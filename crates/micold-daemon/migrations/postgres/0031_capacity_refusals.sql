-- #2883 (postgres dialect). Never edited once shipped.
-- The coordinators whose start was refused for want of capacity: only they are told
-- `capacity_free`. A row goes once the event is stored for it, or its start succeeds.
CREATE TABLE IF NOT EXISTS capacity_refusals (
  tenant_id TEXT NOT NULL, coordinator_id TEXT NOT NULL, refused_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, coordinator_id));
