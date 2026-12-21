-- The orchestrator's task book and the last boot id of each daemon (#2309, FR-004, FR-006): the
-- tasks it handed to daemons and what it saw of their restarts, kept so a replaced orchestrator
-- still lists a running task and still tells a restarted daemon from a new one. Ids, names and
-- paths only, never a token value. SQLite dialect. Never edited once shipped.
CREATE TABLE task_book_rows (
  tenant_id TEXT NOT NULL, daemon_id TEXT NOT NULL, task_id TEXT NOT NULL,
  project TEXT NOT NULL, identity TEXT NOT NULL, path TEXT NOT NULL, dir TEXT NOT NULL,
  state TEXT NOT NULL, restarted BOOLEAN NOT NULL,
  PRIMARY KEY (tenant_id, daemon_id, task_id));
CREATE TABLE daemon_boots (
  tenant_id TEXT NOT NULL, daemon_id TEXT NOT NULL, boot_id TEXT NOT NULL,
  PRIMARY KEY (tenant_id, daemon_id));
