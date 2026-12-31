-- #3159 (postgres dialect). Never edited once shipped.

-- The handoff report its worker last gave, as JSON with the phase it was given in.
ALTER TABLE queue_tasks ADD COLUMN handoff TEXT;
