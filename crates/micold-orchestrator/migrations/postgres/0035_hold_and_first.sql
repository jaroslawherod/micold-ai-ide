-- #2956 (postgres dialect). Never edited once shipped. Times are Unix seconds.
-- On hold since when, who ordered it (JSON: a user or the coordinator), and the task that was run
-- first with it. Set only while `holds_slot` is 0.
ALTER TABLE queue_tasks ADD COLUMN on_hold_at BIGINT;
ALTER TABLE queue_tasks ADD COLUMN on_hold_by TEXT;
ALTER TABLE queue_tasks ADD COLUMN on_hold_for TEXT;
-- Resumed, and waits for room since then. Never set together with `on_hold_at`.
ALTER TABLE queue_tasks ADD COLUMN resumed_at BIGINT;
-- JSON of the hold, until its worker was told about it.
ALTER TABLE queue_tasks ADD COLUMN hold_note TEXT;
-- It runs first: the highest order goes before the others.
ALTER TABLE queue_tasks ADD COLUMN first_order BIGINT;
ALTER TABLE queue_tasks ADD COLUMN first_by TEXT;
ALTER TABLE queue_tasks ADD COLUMN first_at BIGINT;
-- One more at each hold, resume, mark and removal of a mark: part of the keys of their messages.
ALTER TABLE queue_tasks ADD COLUMN orders BIGINT NOT NULL DEFAULT 0;

-- 1 while the cluster has given the worker's present pod a node.
ALTER TABLE worker_pods ADD COLUMN on_node BIGINT NOT NULL DEFAULT 0;
UPDATE worker_pods SET on_node = 1 WHERE running_since IS NOT NULL;
