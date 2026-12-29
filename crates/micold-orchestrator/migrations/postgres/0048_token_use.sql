-- #3141 (postgres dialect). Never edited once shipped.
-- Token use: what each session cost, by day, and the time of a board move in milliseconds.
-- No foreign key: history outlives project, coordinator, daemon and task. Nothing deletes a row.
ALTER TABLE board_moves ADD COLUMN at_ms BIGINT;            -- null in old rows: at * 1000
CREATE TABLE token_use_sessions (
  tenant_id TEXT NOT NULL, session_id TEXT NOT NULL, daemon_id TEXT NOT NULL,
  project TEXT,                -- registry identity; null for a coordinator
  coordinator_id TEXT,         -- the session IS this coordinator's
  handed_by TEXT,              -- the coordinator that handed out its task
  task_id TEXT, unit_id TEXT,
  terminal BIGINT NOT NULL DEFAULT 0,
  first_at BIGINT NOT NULL, last_at BIGINT NOT NULL,        -- Unix ms, of its requests
  at_least BIGINT NOT NULL DEFAULT 0,                       -- the last batch's; analysis.md §5
  incomplete TEXT, incomplete_at BIGINT,                    -- reason; time of the last collected turn
  PRIMARY KEY (tenant_id, session_id));
CREATE INDEX token_use_by_project ON token_use_sessions (tenant_id, project, last_at);
CREATE INDEX token_use_by_coordinator ON token_use_sessions (tenant_id, coordinator_id);
CREATE INDEX token_use_by_task ON token_use_sessions (tenant_id, task_id);
CREATE INDEX token_use_by_handed ON token_use_sessions (tenant_id, handed_by, last_at);
CREATE TABLE token_use_days (
  tenant_id TEXT NOT NULL, session_id TEXT NOT NULL, day BIGINT NOT NULL,   -- days since 1970-01-01 UTC
  body TEXT NOT NULL, PRIMARY KEY (tenant_id, session_id, day));
CREATE TABLE token_use_requests (
  tenant_id TEXT NOT NULL, request_id TEXT NOT NULL, session_id TEXT NOT NULL,
  PRIMARY KEY (tenant_id, request_id));
CREATE TABLE token_use_marks (
  tenant_id TEXT NOT NULL, subject TEXT NOT NULL,           -- 'project' or 'coordinator'
  subject_id TEXT NOT NULL, rule TEXT NOT NULL, key TEXT NOT NULL,
  state TEXT NOT NULL,                                      -- 'done' or 'not_useful'
  done_on BIGINT,                                           -- day; only for 'done'
  set_by TEXT NOT NULL, set_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, subject, subject_id, rule, key));
