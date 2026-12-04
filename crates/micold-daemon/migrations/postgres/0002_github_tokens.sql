-- Orchestrator-owned GitHub tokens (#2126, data-model.md), PostgreSQL dialect (the same tables as
-- migrations/sqlite/). Never edited once shipped. Values are not here: each lives in an owner-only
-- file named by its id (research D1).
CREATE TABLE github_tokens (
  tenant_id TEXT COLLATE "C" NOT NULL, id TEXT COLLATE "C" NOT NULL, name TEXT COLLATE "C" NOT NULL,
  owner TEXT COLLATE "C", created_at BIGINT NOT NULL, owner_user_id TEXT COLLATE "C" NOT NULL,
  PRIMARY KEY (tenant_id, id), UNIQUE (tenant_id, name));
CREATE TABLE project_tokens (
  tenant_id TEXT COLLATE "C" NOT NULL, project_identity TEXT COLLATE "C" NOT NULL,
  token_id TEXT COLLATE "C" NOT NULL, owner_user_id TEXT COLLATE "C" NOT NULL,
  PRIMARY KEY (tenant_id, project_identity),
  FOREIGN KEY (tenant_id, token_id) REFERENCES github_tokens (tenant_id, id));
CREATE INDEX project_tokens_token ON project_tokens (tenant_id, token_id);
