-- Returns, bounces and parked workers (#2814 M2, specs/2814-kanban-phase-capacity/data-model.md).
-- The runtime stopped the session of a unit whose item needs none; the claim and the failures of its resume.
ALTER TABLE units ADD COLUMN parked_at BIGINT;
ALTER TABLE units ADD COLUMN resume_started_at BIGINT;
ALTER TABLE units ADD COLUMN resume_failures BIGINT NOT NULL DEFAULT 0;
-- The new session of a replaced worker still waits for the brief and the plan.
ALTER TABLE units ADD COLUMN brief_due BIGINT NOT NULL DEFAULT 0;
-- The sessions (JSON) in the workspace before one was made to replace the worker's; null when none is.
ALTER TABLE units ADD COLUMN replace_known TEXT;
-- How often failed checks brought the item back, their summaries (JSON), and what already returned it (JSON).
ALTER TABLE queue_tasks ADD COLUMN bounces BIGINT NOT NULL DEFAULT 0;
ALTER TABLE queue_tasks ADD COLUMN failure_log TEXT;
ALTER TABLE queue_tasks ADD COLUMN return_evidence TEXT;
ALTER TABLE queue_tasks ADD COLUMN machine_wait BIGINT NOT NULL DEFAULT 0;
-- Why its plan does not hold, from the report until the item is in PLAN.
ALTER TABLE queue_tasks ADD COLUMN plan_invalid TEXT;
-- What a return needs of a pull request.
ALTER TABLE pr_monitors ADD COLUMN check_details TEXT;
ALTER TABLE pr_monitors ADD COLUMN checks_at TEXT NOT NULL DEFAULT '';
ALTER TABLE pr_monitors ADD COLUMN changes_review TEXT;
ALTER TABLE pr_monitors ADD COLUMN mergeable TEXT NOT NULL DEFAULT 'unknown';
ALTER TABLE pr_monitors ADD COLUMN merge_state TEXT NOT NULL DEFAULT '';
ALTER TABLE pr_monitors ADD COLUMN draft BIGINT NOT NULL DEFAULT 0;
