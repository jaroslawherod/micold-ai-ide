-- A daemon's one-time upgrade notice of the explicit session environment (#2175, FR-046): the
-- names of the variables it no longer passes on to sessions, kept until the owner has seen them.
-- Names only, as a JSON array; never values. One row per daemon. SQLite dialect. Never edited once
-- shipped.
CREATE TABLE env_notices (
  tenant_id TEXT NOT NULL, daemon_id TEXT NOT NULL, names TEXT NOT NULL,
  PRIMARY KEY (tenant_id, daemon_id));
