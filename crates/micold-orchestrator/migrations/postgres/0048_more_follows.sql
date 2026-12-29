-- #3155. Never edited once shipped.
-- What a task's worker said about the pull requests that follow, and the last part that merged, as
-- JSON (#2814 FR-039). Nothing for a task whose worker never said anything.
ALTER TABLE queue_tasks ADD COLUMN follow TEXT;
