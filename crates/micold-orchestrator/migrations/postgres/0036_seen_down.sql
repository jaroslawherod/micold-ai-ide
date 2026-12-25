-- #2885. Never edited once shipped.
-- A failed or stopped worker whose session was seen without a process: one that runs after that was
-- started again. Stored, so that a restart of the orchestrator does not forget it.
ALTER TABLE units ADD COLUMN seen_down BIGINT NOT NULL DEFAULT 0;
