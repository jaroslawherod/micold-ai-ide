-- Each project's issue tracker (#2341, research R6): the chosen tracker, what each side keeps, who
-- decided it and a pending notice, as one JSON object; NULL until migration step 3 or a save sets
-- it ("not set yet"). And the switches each daemon reported for the projects it placed when it
-- migrated (step 3), from which the setting is derived. Never a token value. SQLite dialect.
-- Never edited once shipped.
ALTER TABLE project_registry ADD COLUMN issue_tracker TEXT;
CREATE TABLE tracker_reports (
  tenant_id TEXT NOT NULL, daemon_id TEXT NOT NULL, project_id TEXT NOT NULL,
  github_issues_on BOOLEAN NOT NULL, jira_on BOOLEAN NOT NULL,
  PRIMARY KEY (tenant_id, daemon_id, project_id));
