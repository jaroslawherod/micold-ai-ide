-- A daemon's one-time upgrade notice of the explicit session environment (#2175, FR-046): the
-- names of the variables it no longer passes on to sessions, kept until the owner has seen them.
-- Names only, as a JSON array; never values. One row per daemon. PostgreSQL dialect (migrations/sqlite/
-- has the same version). Never edited once shipped.
CREATE TABLE env_notices (
  tenant_id TEXT COLLATE "C" NOT NULL, daemon_id TEXT COLLATE "C" NOT NULL,
  names TEXT COLLATE "C" NOT NULL,
  PRIMARY KEY (tenant_id, daemon_id));
