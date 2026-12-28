-- #3072. Never edited once shipped.
-- What the runtime remembers of failed checks and conflicts of a task (JSON); null: nothing.
ALTER TABLE queue_tasks ADD COLUMN trouble TEXT COLLATE "C";
-- The base branch of a pull request; null before a read that asked for it.
ALTER TABLE pr_monitors ADD COLUMN base TEXT COLLATE "C";
-- Whether a check of its head has no result yet (1), also beside one that failed.
ALTER TABLE pr_monitors ADD COLUMN checks_unfinished BIGINT NOT NULL DEFAULT 0;
-- Whether the workers of a coordinator fix failed checks and conflicts without being asked (1) or not.
ALTER TABLE coordinators ADD COLUMN auto_fix BIGINT NOT NULL DEFAULT 1;
-- The same for one task: `on` or `off`; null: as its coordinator.
ALTER TABLE queue_tasks ADD COLUMN auto_fix TEXT COLLATE "C";
