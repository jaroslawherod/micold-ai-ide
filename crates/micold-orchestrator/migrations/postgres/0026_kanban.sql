-- #2814 M1 (postgres dialect). Never edited once shipped.
-- The kanban board: every queue task is an item with a phase (data-model.md, *Migration 0026*).
-- `phase` replaces `state` and `cause` for every reader; `state` is still written.
ALTER TABLE queue_tasks ADD COLUMN phase TEXT NOT NULL DEFAULT 'todo';
ALTER TABLE queue_tasks ADD COLUMN phase_since BIGINT NOT NULL DEFAULT 0;
ALTER TABLE queue_tasks ADD COLUMN want TEXT;
ALTER TABLE queue_tasks ADD COLUMN want_cause TEXT;
ALTER TABLE queue_tasks ADD COLUMN want_since BIGINT;
ALTER TABLE queue_tasks ADD COLUMN holds_slot BIGINT NOT NULL DEFAULT 1;
ALTER TABLE queue_tasks ADD COLUMN issue_repository TEXT;
ALTER TABLE queue_tasks ADD COLUMN issue_number BIGINT;
ALTER TABLE queue_tasks ADD COLUMN fast_path BIGINT NOT NULL DEFAULT 0;
ALTER TABLE queue_tasks ADD COLUMN reported_at BIGINT;
ALTER TABLE queue_tasks ADD COLUMN no_checks_since BIGINT;
ALTER TABLE queue_tasks ADD COLUMN no_checks_told BIGINT;
-- The lock row of every board transaction.
CREATE TABLE IF NOT EXISTS board_versions (
  tenant_id TEXT NOT NULL, version BIGINT NOT NULL,
  PRIMARY KEY (tenant_id));
-- One row per move (FR-005).
CREATE TABLE IF NOT EXISTS board_moves (
  tenant_id TEXT NOT NULL, seq BIGINT NOT NULL, task_id TEXT NOT NULL, from_phase TEXT NOT NULL,
  to_phase TEXT NOT NULL, cause TEXT NOT NULL, at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, seq));
CREATE INDEX IF NOT EXISTS board_moves_by_task ON board_moves (tenant_id, task_id, seq);
-- An item is BLOCKED while it has a row.
CREATE TABLE IF NOT EXISTS task_blocks (
  tenant_id TEXT NOT NULL, task_id TEXT NOT NULL, cause TEXT NOT NULL, detail TEXT,
  since BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, task_id, cause));
-- The latest plan of an item and the state of its issue comment.
CREATE TABLE IF NOT EXISTS task_plans (
  tenant_id TEXT NOT NULL, task_id TEXT NOT NULL, body TEXT NOT NULL,
  plan_version BIGINT NOT NULL DEFAULT 1, recorded_at BIGINT NOT NULL, comment_id TEXT,
  posted_version BIGINT NOT NULL DEFAULT 0, posting_at BIGINT, post_error TEXT, next_try_at BIGINT,
  PRIMARY KEY (tenant_id, task_id));
-- The project's overrides of the board's limits and rules, as JSON.
ALTER TABLE project_registry ADD COLUMN kanban TEXT;
-- Unix milliseconds at which the last successful read of the pull request started.
ALTER TABLE pr_monitors ADD COLUMN facts_at BIGINT NOT NULL DEFAULT 0;
-- Placement of the tasks of version 25 (FR-003). Nothing is stopped and no limit is checked.
UPDATE queue_tasks SET phase_since = updated_at, phase = CASE
  WHEN state IN ('done', 'failed', 'cancelled') THEN state
  WHEN state = 'running' AND EXISTS (
    SELECT 1 FROM pr_monitor_units u
    JOIN pr_monitors m ON m.tenant_id = u.tenant_id AND m.id = u.monitor_id
    WHERE u.tenant_id = queue_tasks.tenant_id AND u.unit_id = queue_tasks.unit_id
      AND m.state = 'open') THEN 'ci'
  WHEN state = 'running' THEN 'implement'
  ELSE 'todo' END;
UPDATE queue_tasks SET reported_at = updated_at * 1000 WHERE phase = 'ci';
INSERT INTO task_blocks (tenant_id, task_id, cause, detail, since)
  SELECT tenant_id, id, COALESCE(cause, 'dependency'), NULL, updated_at
  FROM queue_tasks WHERE state = 'blocked';
