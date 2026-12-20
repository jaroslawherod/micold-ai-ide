-- #2778 M2 (postgres dialect). Never edited once shipped.
-- A project's repository id high-water mark (M1 review A followup): `r<n>` ids are never given out
-- again after the newest is removed, so a stale client's confirm cannot reach a later repository.
ALTER TABLE project_registry ADD COLUMN IF NOT EXISTS repository_seq BIGINT NOT NULL DEFAULT 0;
UPDATE project_registry SET repository_seq = coalesce((SELECT max(r.added_seq)
  FROM project_repositories r
  WHERE r.tenant_id = project_registry.tenant_id AND r.project = project_registry.identity), 0);
