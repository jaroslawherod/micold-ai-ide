-- The orchestrator's project registry (#2126 M4, data-model.md), PostgreSQL dialect (the same
-- tables as migrations/sqlite/). Never edited once shipped. The token mapping stays in
-- `project_tokens` (0002); every mapped project gets its entry here, so the M1 mapping moves into
-- the registry without loss. An empty name is derived from the identity.
CREATE TABLE project_registry (
  tenant_id TEXT COLLATE "C" NOT NULL, identity TEXT COLLATE "C" NOT NULL,
  name TEXT COLLATE "C" NOT NULL DEFAULT '', repository_url TEXT COLLATE "C",
  default_branch TEXT COLLATE "C", git_author_name TEXT COLLATE "C", git_author_email TEXT COLLATE "C",
  owner_user_id TEXT COLLATE "C" NOT NULL,
  PRIMARY KEY (tenant_id, identity));
CREATE TABLE project_placements (
  tenant_id TEXT COLLATE "C" NOT NULL, identity TEXT COLLATE "C" NOT NULL,
  daemon_id TEXT COLLATE "C" NOT NULL, path TEXT COLLATE "C" NOT NULL,
  owner_user_id TEXT COLLATE "C" NOT NULL,
  PRIMARY KEY (tenant_id, identity, daemon_id, path),
  FOREIGN KEY (tenant_id, identity) REFERENCES project_registry (tenant_id, identity));
INSERT INTO project_registry (tenant_id, identity, owner_user_id)
  SELECT tenant_id, project_identity, owner_user_id FROM project_tokens;
