-- #2816 M1 (postgres dialect). Never edited once shipped.
-- What the project missed when the last start of the task was refused: JSON of `AccessRefusal`,
-- names only, never a token's value. Null when it was not refused for that, and once it starts.
ALTER TABLE queue_tasks ADD COLUMN start_refusal TEXT;
