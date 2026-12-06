-- Each daemon's migration of its projects and per-daemon GitHub token into the registry (#2126 M6,
-- FR-024, contracts/migration.md), PostgreSQL dialect (the same table as migrations/sqlite/). Never
-- edited once shipped. Keyed by the daemon's own migration id, so a retry after a cut answers from
-- the row and imports nothing twice.
CREATE TABLE migrations (
  tenant_id TEXT COLLATE "C" NOT NULL, migration_id TEXT COLLATE "C" NOT NULL,
  daemon_id TEXT COLLATE "C" NOT NULL, state TEXT COLLATE "C" NOT NULL,
  project_ids TEXT COLLATE "C" NOT NULL, token_name TEXT COLLATE "C", renamed BIGINT NOT NULL,
  owner_user_id TEXT COLLATE "C" NOT NULL,
  PRIMARY KEY (tenant_id, migration_id));
