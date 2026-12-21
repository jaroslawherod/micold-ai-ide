-- A project's repositories (#2778 M1, FR-080, FR-081, FR-097, data-model.md), PostgreSQL dialect.
-- Never edited once shipped. Each registry row gets one repository from its URL and branch, marked
-- harness; a row with no URL gets one repository with no URL labelled by its identity (R16
-- deviation). The old `project_registry.repository_url` and `default_branch` stay and are no longer
-- read. Every insert is guarded, so a second run changes nothing.
CREATE TABLE IF NOT EXISTS project_repositories (
  tenant_id TEXT COLLATE "C" NOT NULL, project TEXT COLLATE "C" NOT NULL, id TEXT COLLATE "C" NOT NULL,
  label TEXT COLLATE "C" NOT NULL,
  url TEXT, default_branch TEXT, added_seq BIGINT NOT NULL, harness BOOLEAN NOT NULL DEFAULT FALSE,
  PRIMARY KEY (tenant_id, project, id),
  UNIQUE (tenant_id, project, url),
  UNIQUE (tenant_id, project, label),
  FOREIGN KEY (tenant_id, project) REFERENCES project_registry (tenant_id, identity));
ALTER TABLE project_placements ADD COLUMN IF NOT EXISTS repository TEXT;
-- The label is the last path segment (`:` counts as `/`) without `.git`, lower-cased.
INSERT INTO project_repositories
  (tenant_id, project, id, label, url, default_branch, added_seq, harness)
  SELECT r.tenant_id, r.identity, 'r1',
    lower(regexp_replace(regexp_replace(rtrim(coalesce(r.repository_url, r.identity), '/'),
                                        '^.*[/:]', ''), '\.git$', '')),
    r.repository_url, r.default_branch, 1, TRUE
  FROM project_registry r
  WHERE NOT EXISTS (SELECT 1 FROM project_repositories x
                    WHERE x.tenant_id = r.tenant_id AND x.project = r.identity);
UPDATE project_placements SET repository = 'r1' WHERE repository IS NULL;
