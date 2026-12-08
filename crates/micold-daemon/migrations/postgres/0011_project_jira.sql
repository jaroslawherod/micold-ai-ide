-- Each project's Jira settings (#2126 M8, FR-023): its connection (site, project key, account
-- email; never a token) and its issue-link base URL, as one JSON object. NULL until migration step
-- 2 or an edit stores them, so a work order leaves the daemon's own as they are. PostgreSQL dialect
-- (migrations/sqlite/ has the same version). Never edited once shipped.
ALTER TABLE project_registry ADD COLUMN jira_settings TEXT COLLATE "C";
