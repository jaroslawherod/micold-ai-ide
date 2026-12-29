-- #2947 (sqlite dialect). Never edited once shipped.
-- A unit of a DONE item whose parked session a user started: it is parked no more, and the runtime
-- does not stop it.
ALTER TABLE units ADD COLUMN by_hand BIGINT NOT NULL DEFAULT 0;
