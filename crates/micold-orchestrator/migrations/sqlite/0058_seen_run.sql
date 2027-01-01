-- #3266 (sqlite dialect). Never edited once shipped.

-- The `SessionSummary::run` last seen of a unit's session; null: none seen.
ALTER TABLE units ADD COLUMN seen_run INTEGER;
