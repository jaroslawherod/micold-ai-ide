# Data Model: state survives a restart or a deleted pod (2309)

Everything here holds ids, names, paths and settings. No token, key or password value (FR-012).

## Orchestrator SQL store

### `task_book_rows` (migration 0013, slice 1)

| Column | Type | Meaning |
|---|---|---|
| `tenant_id` | text | the store's tenant, as every table |
| `daemon_id` | text | the daemon holding the task |
| `task_id` | text | `TaskId` |
| `project` | text | the project id on the wire |
| `identity` | text (JSON) | `ProjectIdentity`, to build the order again |
| `path` | text | the project's path on the daemon |
| `dir` | text | the location directory, empty for the project's checkout |
| `state` | text | `pending`, `running` or `interrupted` |
| `restarted` | boolean | the daemon restarted while the order was pending: re-send once |

Primary key `(tenant_id, daemon_id, task_id)`. Written on `begin`, `running`, `end`, `observe_restart`
(state changes), `take_resend`, `restart`, `interrupted_again`. Loaded at start. Deleted with the task
(`end`) and with the daemon (`forget_daemon`).

### `daemon_boots` (migration 0013, slice 1)

`tenant_id`, `daemon_id`, `boot_id` (text); primary key `(tenant_id, daemon_id)`. Upserted by
`observe_restart`. A missing row is a first-seen boot id (a restart, FR-005).

### `handover_notes` (migration 0014, slice 2)

`tenant_id`, `daemon_id`, `task_id`, `token_id`, `token_name`, `upstreams` (text, JSON array of
credential names). Primary key `(tenant_id, daemon_id, task_id)`. Written by `Handovers::record` and the
upstream recording; deleted by `forget_task` (task end) and `forget_daemon`. Not deleted when the
daemon restarts: Restart does not read the note; `restart_task_of` ends the restarted row, and the order `create` sends (`hold_location`, task `for_location`) hands the current token again and replaces the note of a location task; the note of a generated-id worktree task is forgotten after every successful Restart, including when `hold_location` returns `Ok(None)`. Without tokens `hold_location` sends no order and no note exists. Clone hand-overs are not stored.

State of a row: `pending -> running -> interrupted -> (restart: pending -> running)`; `end` deletes
from any state. Unchanged from `task_book.rs`; only its home changes.

## Daemon session record (slice 2)

File `<data_dir>/sessions/<session-id>.json`, mode 0600, replaced atomically (temp then rename in the
same directory).

| Field | Source |
|---|---|
| `schema_version` | 1 |
| `project` | the project's path on the daemon |
| `session` | `micold_core::store::StoredSession` (made public in M2, with its conversion): `id`, `worktree_dir` (absent for Default), label (`title` or derived `label`), `provider`, `kind`, `permission_mode`, `auto_unavailable`, `model`, `effort`, `main`, `unread`, `conversation`, plus its other existing defaulted fields |

Transient fields (lifecycle, activity, shells, hook activity) are not stored. Lifecycle:
created with the session or on any change of a stored field (via `Catalog::persist` /
`pending_write`); removed when the session is closed or deleted, or its project is removed. Restored
at start and at relist before discovery. Unreadable file: moved to `<name>.bad`, logged, others used.

## Lock files

`<data_dir>/orchestrator.lock` (M1) and `<data_dir>/daemon.lock` (M2, orchestrated daemon only):
empty, exclusive `flock` held for the process lifetime. Not state. In Postgres mode the process also
holds `pg_advisory_lock` on a dedicated connection.

## State inventory

The table of `BUG-2309.md` is the reference. After this feature every row is "Yes" except the rows
marked "by nature": terminal and shell processes and live output, a partial reply, and the scratch
`emptyDir`s (`/run/micold`, `/tmp`, `tmp-daemon-*`). `docs/user-guide/orchestrator-storage.md` carries
it (M1) and the session records and lock (M2). `helm uninstall` of a non-local install may delete the
claim; documented.
