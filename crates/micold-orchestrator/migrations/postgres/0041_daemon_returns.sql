-- #3064. Never edited once shipped.
-- The certificate a daemon asked for its newest one with, until a link has shown the newest: the reply
-- may have been lost. `returned_at` is set while that one had expired.
ALTER TABLE enrolled_daemons ADD COLUMN previous_serial TEXT COLLATE "C";
ALTER TABLE enrolled_daemons ADD COLUMN returned_at BIGINT;
