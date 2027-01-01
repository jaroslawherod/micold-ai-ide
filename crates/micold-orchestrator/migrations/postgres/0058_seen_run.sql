-- #3266 (postgres dialect). Never edited once shipped.

-- The `SessionSummary::run` last seen of a unit's session; null: none seen.
ALTER TABLE units ADD COLUMN seen_run BIGINT;
