-- The orchestrator's task book and the last boot id of each daemon (#2309, FR-004, FR-006): the
-- tasks it handed to daemons and what it saw of their restarts, kept so a replaced orchestrator
-- still lists a running task and still tells a restarted daemon from a new one. Ids, names and
-- paths only, never a token value. PostgreSQL dialect (migrations/sqlite/ has the same version).
-- Never edited once shipped.
CREATE TABLE task_book_rows (
  tenant_id TEXT COLLATE "C" NOT NULL, daemon_id TEXT COLLATE "C" NOT NULL,
  task_id TEXT COLLATE "C" NOT NULL,
  project TEXT COLLATE "C" NOT NULL, identity TEXT COLLATE "C" NOT NULL,
  path TEXT COLLATE "C" NOT NULL, dir TEXT COLLATE "C" NOT NULL,
  state TEXT COLLATE "C" NOT NULL, restarted BOOLEAN NOT NULL,
  PRIMARY KEY (tenant_id, daemon_id, task_id));
CREATE TABLE daemon_boots (
  tenant_id TEXT COLLATE "C" NOT NULL, daemon_id TEXT COLLATE "C" NOT NULL,
  boot_id TEXT COLLATE "C" NOT NULL,
  PRIMARY KEY (tenant_id, daemon_id));
