-- #3072. Never edited once shipped.
-- What the runtime remembers of failed checks and conflicts of a task (JSON); null: nothing.
ALTER TABLE queue_tasks ADD COLUMN trouble TEXT COLLATE "C";
-- The base branch of a pull request; null before a read that asked for it.
ALTER TABLE pr_monitors ADD COLUMN base TEXT COLLATE "C";
