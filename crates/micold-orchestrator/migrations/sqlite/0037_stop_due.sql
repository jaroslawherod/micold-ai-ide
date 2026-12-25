-- #2886. Never edited once shipped.
-- A unit of a finished item that was parked and whose session is still to be stopped. Stored with the
-- park, so that a restart of the orchestrator between the two still stops it.
ALTER TABLE units ADD COLUMN stop_due BIGINT NOT NULL DEFAULT 0;
