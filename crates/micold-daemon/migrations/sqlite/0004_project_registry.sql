-- The orchestrator's project registry (#2126 M4, data-model.md), SQLite dialect. Never edited once
-- shipped. The token mapping stays in `project_tokens` (0002); every mapped project gets its entry
-- here, so the M1 mapping moves into the registry without loss. An empty name is derived from the
-- identity.
CREATE TABLE project_registry (
  tenant_id TEXT NOT NULL, identity TEXT NOT NULL, name TEXT NOT NULL DEFAULT '',
  repository_url TEXT, default_branch TEXT, git_author_name TEXT, git_author_email TEXT,
  owner_user_id TEXT NOT NULL,
  PRIMARY KEY (tenant_id, identity));
CREATE TABLE project_placements (
  tenant_id TEXT NOT NULL, identity TEXT NOT NULL, daemon_id TEXT NOT NULL, path TEXT NOT NULL,
  owner_user_id TEXT NOT NULL,
  PRIMARY KEY (tenant_id, identity, daemon_id, path),
  FOREIGN KEY (tenant_id, identity) REFERENCES project_registry (tenant_id, identity));
INSERT INTO project_registry (tenant_id, identity, owner_user_id)
  SELECT tenant_id, project_identity, owner_user_id FROM project_tokens;
