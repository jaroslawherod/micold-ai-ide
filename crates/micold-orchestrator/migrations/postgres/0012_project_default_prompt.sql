-- Each project's default prompt (#2277 M3, FR-016): the text a new session there starts from, in
-- place of the daemon-wide default. NULL or empty: none. Not a secret. PostgreSQL dialect
-- (migrations/sqlite/ has the same version). Never edited once shipped.
ALTER TABLE project_registry ADD COLUMN default_prompt TEXT COLLATE "C";
