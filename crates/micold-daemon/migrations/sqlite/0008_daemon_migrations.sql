-- Each daemon's migration of its projects and per-daemon GitHub token into the registry (#2126 M6,
-- FR-024, contracts/migration.md), SQLite dialect. Never edited once shipped. Keyed by the
-- daemon's own migration id, so a retry after a cut answers from the row and imports nothing twice.
CREATE TABLE migrations (
  tenant_id TEXT NOT NULL, migration_id TEXT NOT NULL, daemon_id TEXT NOT NULL,
  state TEXT NOT NULL, project_ids TEXT NOT NULL, token_name TEXT, renamed INTEGER NOT NULL,
  owner_user_id TEXT NOT NULL,
  PRIMARY KEY (tenant_id, migration_id));
