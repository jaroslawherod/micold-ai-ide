-- Orchestrator-owned GitHub tokens (#2126, data-model.md), SQLite dialect. Never edited once
-- shipped. Values are not here: each lives in an owner-only file named by its id (research D1).
CREATE TABLE github_tokens (
  tenant_id TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, owner TEXT,
  created_at BIGINT NOT NULL, owner_user_id TEXT NOT NULL,
  PRIMARY KEY (tenant_id, id), UNIQUE (tenant_id, name));
CREATE TABLE project_tokens (
  tenant_id TEXT NOT NULL, project_identity TEXT NOT NULL, token_id TEXT NOT NULL,
  owner_user_id TEXT NOT NULL,
  PRIMARY KEY (tenant_id, project_identity),
  FOREIGN KEY (tenant_id, token_id) REFERENCES github_tokens (tenant_id, id));
CREATE INDEX project_tokens_token ON project_tokens (tenant_id, token_id);
