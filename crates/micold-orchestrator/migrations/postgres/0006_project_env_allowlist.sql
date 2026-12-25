-- Each project's environment allowlist (#2175, FR-044): the names of the daemon's variables its
-- sessions and setup scripts also get. Names only, as a JSON array; never values. PostgreSQL dialect
-- (migrations/sqlite/ has the same version). Never edited once shipped.
ALTER TABLE project_registry ADD COLUMN env_allowlist TEXT COLLATE "C" NOT NULL DEFAULT '[]';
