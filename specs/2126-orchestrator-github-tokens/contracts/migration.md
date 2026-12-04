# Contract: migration of a daemon's projects, settings and token (FR-012, FR-024, D8)

Runs once per daemon, on the first connection where both sides announce the capabilities
(`work-order/1` and `migration/1`), outside local mode.

1. Daemon creates `migration_id` (UUID v4) and persists the marker `<data_dir>/migration.pending`
   (the id only), then sends `DaemonMsg::MigrationUpload { format: 1, migration_id, projects, token }`.
   - `projects[]`: `{path, name, remote_url?, identity, default_branch?, jira?, review?}` read from
     `projects.json` and the per-project `settings.json` entries; `identity` as derived by
     `project_identity.rs`.
   - `token?`: `{value: SecretToken}` from the M5d2 file, present only if saved and non-blank.
   - Bounded to 1 MiB; a daemon with more splits nothing: it fails `too_large` and keeps its files.
2. Orchestrator records `migrations(received)`, imports per identity at most once (merge rules in
   `micold-core/src/migration.rs`), imports the token named `daemon-<daemon_id>` unless an existing token has the
   same name and equal value (kept) or the same name and another value (`<name>-<daemon>`; the user is
   told), maps it to the projects, sets `imported`, replies `MigrationAck { migration_id, project_ids,
   token_name? }`. Any failure replies `MigrationFailed { migration_id, code }`; the daemon keeps its files.
3. Daemon, on `MigrationAck`, adopts the registry data without ending sessions, sends
   `MigrationComplete { migration_id }`; orchestrator sets `confirmed`, replies `MigrationConfirmed`.
4. Only on `MigrationConfirmed` the daemon deletes `projects.json`, per-project settings, the token
   file and the marker. A retry (link cut, either side restarted) resends the upload with the same
   id; the orchestrator answers from the ledger and finishes the remaining step; nothing is
   duplicated (SC-010). Sessions in flight keep their old files until step 4.

The user is told once (a notice row in the client) with the token name, the projects mapped and any rename.
