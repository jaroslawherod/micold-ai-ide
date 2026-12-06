-- Orchestrator-owned upstream credentials for the MCP credential relay (#2175 M16, data-model.md),
-- SQLite dialect. Never edited once shipped. Values are not here: each lives in an owner-only file
-- named by its id under `upstream-credentials/`. `auth` is a JSON document without a value.
CREATE TABLE upstream_credentials (
  tenant_id TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, url TEXT NOT NULL,
  auth TEXT NOT NULL, created_at BIGINT NOT NULL, owner_user_id TEXT NOT NULL,
  PRIMARY KEY (tenant_id, id), UNIQUE (tenant_id, name));
CREATE TABLE project_upstreams (
  tenant_id TEXT NOT NULL, project_identity TEXT NOT NULL, upstream_id TEXT NOT NULL,
  PRIMARY KEY (tenant_id, project_identity, upstream_id),
  FOREIGN KEY (tenant_id, upstream_id) REFERENCES upstream_credentials (tenant_id, id));
CREATE INDEX project_upstreams_upstream ON project_upstreams (tenant_id, upstream_id);
