-- #2884. Never edited once shipped.
-- A worker a user started again is still to be told to go on: stored until the send succeeds.
ALTER TABLE units ADD COLUMN go_on_due BIGINT NOT NULL DEFAULT 0;
