-- Whether an owner set a project's approval before a merge (#3499), PostgreSQL dialect: without it a
-- chosen "required" and the default one read the same. Every project was "required" until someone
-- said otherwise, so one that merges without approval was set. Never edited once shipped.
ALTER TABLE project_registry ADD COLUMN require_approval_set BIGINT NOT NULL DEFAULT 0;
UPDATE project_registry SET require_approval_set = 1 WHERE require_approval = 0;
