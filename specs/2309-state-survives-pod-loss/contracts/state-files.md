# Contract: state written by this feature (2309)

No wire or HTTP change. These are the durable interfaces; each is internal to the orchestrator or the
daemon and versioned by its migration or `schema_version`.

## SQL: migration 0013 (sqlite and postgres, same names)

```sql
CREATE TABLE task_book_rows (
    tenant_id TEXT NOT NULL, daemon_id TEXT NOT NULL, task_id TEXT NOT NULL,
    project TEXT NOT NULL, identity TEXT NOT NULL, path TEXT NOT NULL, dir TEXT NOT NULL,
    state TEXT NOT NULL, restarted BOOLEAN NOT NULL,
    PRIMARY KEY (tenant_id, daemon_id, task_id)
);
CREATE TABLE daemon_boots (
    tenant_id TEXT NOT NULL, daemon_id TEXT NOT NULL, boot_id TEXT NOT NULL,
    PRIMARY KEY (tenant_id, daemon_id)
);
```

Migration 0014 adds `handover_notes` as in [data-model.md](../data-model.md). The migration tests
need `tests/fixtures/orchestrator/{sqlite,postgres}/v0013.sql` and `v0014.sql` as the earlier
versions have. A migration is additive: an orchestrator downgraded past it ignores the tables.

## Session record file

```json
{
  "schema_version": 1,
  "project": "/var/lib/micold/daemon-0/repos/acme",
  "session": { "id": "…uuid…", "worktree_dir": "feat-x", "kind": "structured",
               "permission_mode": "plan", "model": "…", "effort": "…", "main": true,
               "unread": false, "conversation": "…uuid…", "title": "…" }
}
```

`session` is `StoredSession` as `projects.json` already writes it. Rules: owner-only, written by temp
file and rename, one file per session, no secret value, additive fields defaulted so an older record
reads.

## Lock file

`<data_dir>/orchestrator.lock`, `<data_dir>/daemon.lock`: created if missing (mode 0600), exclusive
`File::lock`. `/healthz` is served before the lock is taken and `/readyz` stays false until it and
(Postgres mode) `pg_advisory_lock` are held and state is loaded; the wait has no timeout of its own,
it logs every 10 s naming the file. See research D3.
