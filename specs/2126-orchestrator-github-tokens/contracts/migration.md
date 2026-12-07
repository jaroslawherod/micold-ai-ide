# Contract: migration of a daemon's projects, settings and token (FR-012, FR-024, D8)

Runs per daemon, outside local mode, in two steps so that no milestone deletes what a later one
still needs (the daemon runs stateless only from M9):

- **Step 1, `migration/1` (M6)**: projects (identity, URL, branch, no Jira or review settings) and the
  token. On `MigrationConfirmed` the daemon deletes only the token file and the marker; `projects.json`
  and the per-project settings stay.
- **Step 2, `migration/2` (M8)**: the same exchange with `format: 2`, carrying the Jira settings of
  each project (its connection and its Jira link base URL; the daemon keeps no per-project review
  settings, drift-M8.md) and no token. It deletes no project data. As built: the orchestrator runs it
  right after step 1 (or step 1's `MigrationDone`) with a daemon that announced `migration/2`, by
  `ClientMsg::MigrationStart { format: Some(2) }` (absent `format` is step 1, so an M6/M7
  orchestrator is unchanged); the daemon keeps its own marker `migration-2.pending` and record
  `migration-2.confirmed` beside step 1's, so neither step's retry is answered from the other's
  record. Step 2 adds no entry, placement, URL or branch: only an entry that still places the uploaded
  path on that daemon takes its Jira settings, and each part (connection, base URL) only when the
  entry lacks it (a part an earlier import, another daemon or a user's edit stored wins; review A
  F2, F3). A step 1 upload carrying Jira settings, a step 2 upload carrying a token and an unknown
  format are refused. `projects.json` and the per-project
  settings are deleted when step 2 is recorded confirmed (persisted with the marker's removal) and the
  daemon runs stateless (M9), checked at startup and on each confirmation, so a daemon that confirmed
  under M8 and is upgraded to M9 deletes them at its first start.

Each step runs on the first connection where the daemon announces `work-order/1`, `task-token/1`
and `migration/N` and the orchestrator has its token store (a daemon that cannot hold a task token
could never be handed its token back, so it keeps its file). The orchestrator drives the exchange
over a conversation with the daemon (as built in M6, drift-M6.md): requests are `ClientMsg`, the
daemon's answers ride `OperationOk`/`OperationResult`, not new `DaemonMsg` variants. The steps below
describe the exchange; where they differ, the note says which step.

1. Orchestrator sends `ClientMsg::MigrationStart`. The daemon reuses the id in its marker
   `migration.pending` or creates `migration_id` (UUID v4) and persists the marker (the id only, in
   its GitHub tokens directory beside the token file), then answers
   `OperationResult::MigrationUpload { upload: { format: 1 or 2, migration_id, projects, token? } }`,
   or `MigrationDone` once the step is recorded confirmed (`migration-1.confirmed`).
   - `projects[]`: `{path, name, remote_url?, identity, default_branch?}` from the daemon's catalog
     (format 2 adds `jira?, review?` from the per-project `settings.json` entries and nothing else);
     `identity` as derived by `project_identity.rs`.
   - `token?`: the M5d2 token, present only if saved and non-blank.
   - Bounded to 1 MiB; a daemon with more splits nothing: it fails `too_large` and keeps its files.
2. Orchestrator imports per identity at most once (merge rules in `micold-core/src/migration.rs`),
   imports the token named `daemon-<daemon_id>` unless an existing token has the same name and equal
   value (kept) or the same name and another value (renamed `daemon-<daemon_id>-<daemon_id>`, then
   with `-2`, `-3`… kept whole, the rest cut to the name limit; the user is told), maps it to the
   uploaded projects that have no mapping yet, records `migrations(imported)` and sends
   `ClientMsg::MigrationAck { ack: { migration_id, project_ids, token_name?, renamed } }`. A failed
   import sends `ClientMsg::MigrationFailed { migration_id, code }`; the daemon keeps its files.
3. Daemon, on `MigrationAck`, adopts the registry data without ending sessions and answers
   `OperationResult::MigrationComplete`; orchestrator records `confirmed` and sends
   `ClientMsg::MigrationConfirmed { migration_id }`.
4. Only on `MigrationConfirmed` the daemon deletes what its step allows (step 1: the token file and the
   marker, recording `migration-1.confirmed`; step 2: the marker and a persisted "step 2 confirmed"
   record; `projects.json` plus per-project settings follow by the M9 rule above) and answers
   `OperationOk(Ack)`. A retry (link cut, either side restarted) sends the upload with the same id;
   the orchestrator answers from its record and finishes the remaining step; nothing is duplicated
   (SC-010). Sessions in flight keep running and keep their old files until step 4 of the last step.

The user is told once (a notice row in the client) with the token name, the projects mapped and any rename.

## Sub-epic E: the session environment (#2175, FR-046)

An upgrade changes what sessions and setup scripts inherit, not what is stored. The registry gains
`projects.env_allowlist` (migration `0006`, default `[]`), so every existing project has an empty
allowlist and its sessions get the basics, the daemon-set variables and the daemon-wide
`session.env_allowlist` (empty unless configured). Nothing is migrated from a daemon. The first start
of the new daemon keeps the names of the variables it inherited that are no longer passed on in
`<data_dir>/env-notice.pending` (names only), sends `DaemonMsg::EnvNotice` on every connect until
`ClientMsg::EnvNoticeAck`, then writes `<data_dir>/env-notice`; the marker makes it once. A crash
before the acknowledgement repeats the notice. The orchestrator keeps one item per daemon in its
registry database (`env_notices`, migration `0007`: daemon id and a JSON array of names, never values),
writes it before it acknowledges the daemon, and drops it when the owner dismisses it
(`dismiss_env_notice`) or the daemon is forgotten, so a restart before the owner sees it loses nothing.
