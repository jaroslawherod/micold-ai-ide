-- #2811. Never edited once shipped.
-- What a coordinator's own session and its workers start on; null is "Default", which adds nothing
-- to a start.
ALTER TABLE coordinators ADD COLUMN model TEXT;
ALTER TABLE coordinators ADD COLUMN effort TEXT;
ALTER TABLE coordinators ADD COLUMN worker_model TEXT;
ALTER TABLE coordinators ADD COLUMN worker_effort TEXT;

-- What the session of a worker's pod starts on, resolved when its start was accepted: a delayed or
-- repeated start keeps it. `terminal` is 1 for a start that asked for a session that is not
-- structured.
ALTER TABLE worker_pods ADD COLUMN model TEXT;
ALTER TABLE worker_pods ADD COLUMN effort TEXT;
ALTER TABLE worker_pods ADD COLUMN terminal BIGINT NOT NULL DEFAULT 0;
