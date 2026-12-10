# Contract: migration step 3, tracker switches and Jira tokens (`migration/3`)

Extends `specs/2126-orchestrator-github-tokens/contracts/migration.md` (steps 1 and 2); same
exchange, same idempotency, a new format.

- **When**: right after step 2 (or its `MigrationDone`) with a daemon that announced `migration/3`
  and `issue-tracker/1`, on every connection until recorded confirmed.
- **Start**: `ClientMsg::MigrationStart { format: Some(3) }`. The daemon reuses the id in
  `migration-3.pending` or creates one and persists the marker first.
- **Upload** (`OperationResult::MigrationUpload`, format 3):
  ```text
  { format: 3, migration_id, github_issues_on, jira_on,
    projects: [ { path, identity, jira_token?: SecretToken } ] }
  ```
  `jira_token` only when a non-blank token file `<data_dir>/jira/<project>` exists. No other
  setting. A format 3 upload with a GitHub token, or a step 1/2 upload with switches, is refused.
- **Import** (orchestrator, one transaction per upload):
  1. upsert a `tracker_reports` row per project and daemon (a retry rewrites the same row);
  2. for each project, compute `tracker_from_reports` over all its rows and apply it by origin:
     `NULL` or `origin = default` (no report yet): take the result whole, higher or lower;
     `origin = migrated`: take the kind only when it raises it, and set the notice when the result
     carries one and `notice_dismissed` is false, whether or not the kind rose (so the notice does
     not depend on the order of reports); `origin = user`: change nothing (FR-012);
  3. if the project holds no Jira credential and the upload has a token, write it to
     `jira-tokens/<project-id>`;
  4. ack: `MigrationAck { migration_id, project_ids, credential_held: [path…] }`, the paths
     whose project now holds a Jira credential (whether from this upload or earlier).
- **Complete**: as steps 1 and 2 (`MigrationComplete`, then `MigrationConfirmed`). Only on
  `MigrationConfirmed` the daemon deletes the token files of `credential_held` and records
  `migration-3.confirmed`; a token of a project not in `credential_held` stays (US2 scenario 7).
- **Retry**: a cut link or a restart resends the same id; the import is a function of the stored
  reports, so nothing changes twice (FR-013, US2 scenario 5).
- **Order independence**: the result depends on the set of `tracker_reports` rows, not their order
  (US2 scenario 6).
- **Local mode**: no exchange; the daemon keeps its files (D2). It runs on the first link.
