-- Each project's setup command (#2061 M6a2b T219), SQLite dialect. Never edited once shipped. Keyed
-- by the daemon and the project id the client API names, so `get_project_setup` answers after an
-- orchestrator or a daemon restart, and the command is sent to the daemon again before a run.
CREATE TABLE project_setup (
  tenant_id TEXT NOT NULL, daemon_id TEXT NOT NULL, project_id TEXT NOT NULL,
  command TEXT NOT NULL, owner_user_id TEXT NOT NULL,
  PRIMARY KEY (tenant_id, daemon_id, project_id));
