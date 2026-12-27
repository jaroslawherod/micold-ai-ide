-- Orchestrator-owned upstream credentials for the MCP credential relay (#2175 M16, data-model.md),
-- PostgreSQL dialect (the same tables as migrations/sqlite/). Never edited once shipped. Values are
-- not here: each lives in an owner-only file named by its id under `upstream-credentials/`.
CREATE TABLE upstream_credentials (
  tenant_id TEXT COLLATE "C" NOT NULL, id TEXT COLLATE "C" NOT NULL, name TEXT COLLATE "C" NOT NULL,
  url TEXT COLLATE "C" NOT NULL, auth TEXT COLLATE "C" NOT NULL, created_at BIGINT NOT NULL,
  owner_user_id TEXT COLLATE "C" NOT NULL,
  PRIMARY KEY (tenant_id, id), UNIQUE (tenant_id, name));
CREATE TABLE project_upstreams (
  tenant_id TEXT COLLATE "C" NOT NULL, project_identity TEXT COLLATE "C" NOT NULL,
  upstream_id TEXT COLLATE "C" NOT NULL,
  PRIMARY KEY (tenant_id, project_identity, upstream_id),
  FOREIGN KEY (tenant_id, upstream_id) REFERENCES upstream_credentials (tenant_id, id));
CREATE INDEX project_upstreams_upstream ON project_upstreams (tenant_id, upstream_id);
