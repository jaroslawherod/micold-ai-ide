-- #2904 (postgres dialect). Never edited once shipped. Times are Unix seconds.
-- Since when the task's worker is dead: the first of the marks that say so since it last ran.
ALTER TABLE queue_tasks ADD COLUMN dead_since BIGINT;
-- 1 while the task gave its slot up for that. Set only while `holds_slot` is 0.
ALTER TABLE queue_tasks ADD COLUMN slot_released BIGINT NOT NULL DEFAULT 0;
-- A worker that is dead already counts from its earliest mark.
UPDATE queue_tasks SET dead_since = (
  SELECT MIN(b.since) FROM task_blocks b
  WHERE b.tenant_id = queue_tasks.tenant_id AND b.task_id = queue_tasks.id
  AND b.cause IN ('worker_failed', 'worker_stopped', 'workspace_lost', 'unreachable'));
