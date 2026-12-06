# Contract: migration of a daemon's projects, settings and token (FR-012, FR-024, D8)

Runs per daemon, outside local mode, in two steps so that no milestone deletes what a later one
still needs (the daemon runs stateless only from M9):

- **Step 1, `migration/1` (M6)**: projects (identity, URL, branch, no Jira or review settings) and the
  token. On `MigrationConfirmed` the daemon deletes only the token file and the marker; `projects.json`
  and the per-project settings stay.
- **Step 2, `migration/2` (M8)**: the same exchange with `format: 2`, carrying the Jira and review
  settings of each project already imported. It deletes no project data. `projects.json` and the per-project
  settings are deleted when step 2 is recorded confirmed (persisted with the marker's removal) and the
  daemon runs stateless (M9), checked at startup and on each confirmation, so a daemon that confirmed
  under M8 and is upgraded to M9 deletes them at its first start.

Each step runs on the first connection where both sides announce its capability (`work-order/1` and
`migration/N`). The steps below describe the exchange; where they differ, the note says which step.

1. Daemon creates `migration_id` (UUID v4) and persists the marker `<data_dir>/migration.pending`
   (the id only), then sends `DaemonMsg::MigrationUpload { format: 1 or 2, migration_id, projects, token? }`.
   - `projects[]`: `{path, name, remote_url?, identity, default_branch?}` read from `projects.json`
     (format 2 adds `jira?, review?` from the per-project `settings.json` entries and nothing else); `identity` as derived by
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
4. Only on `MigrationConfirmed` the daemon deletes what its step allows (step 1: the token file and the
   marker; step 2: the marker and a persisted "step 2 confirmed" record; `projects.json` plus per-project settings follow by the M9 rule above). A retry (link cut, either side restarted) resends the upload with the same
   id; the orchestrator answers from the ledger and finishes the remaining step; nothing is
   duplicated (SC-010). Sessions in flight keep their old files until step 4 of the last step.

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
