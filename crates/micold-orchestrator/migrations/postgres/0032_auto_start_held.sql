-- #2910 M1 (postgres dialect). Never edited once shipped.
-- Auto-start tried to start this task and the start failed: it is not tried again until the
-- coordinator starts or moves the task.
ALTER TABLE queue_tasks ADD COLUMN auto_start_held BIGINT NOT NULL DEFAULT 0;
