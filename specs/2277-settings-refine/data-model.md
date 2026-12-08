# Data Model: Refine Settings

## Changed

### `project_registry` (migration 0012, both dialects)

| Column | Type | Notes |
|---|---|---|
| `default_prompt` | TEXT NULL | `NULL` or empty: none. Validated by `PromptTemplate::parse`, at most `MAX_PROJECT_PROMPT_CHARS` (8000) characters. Not a secret. |

`ProjectRow` and `ProjectEntry` gain `default_prompt: Option<String>`; `RowChange.default_prompt:
Option<Option<String>>` (`Some(None)` clears). Existing rows read `NULL` (FR-015 holds).

### Client API (see contracts/client-api.md)

`Project.identity`, `RegistryProject.default_prompt`, `RegistryProject.default_prompt_max`,
`ProjectPatch.default_prompt`, request `delete_project`.

## Unchanged and reused

`project_registry`, `project_placements(tenant, identity, daemon_id, path)`, `project_tokens`,
`upstream_credentials`, `project_upstreams`, `project_setup`.

## Rules

### Entry is "empty" (removed when its last placement goes)

No token mapping, no stored repository URL or default branch, no Git author, no
Jira, empty allowlist, no default prompt, no `project_upstreams`. `ensure` writes only the identity and
the name `ProjectEntry::new` derives (with forge, owner and repository of a `remote:` identity);
those derived fields do not count as stored settings. Anything else makes the entry survive as placed
nowhere (FR-003).

### ensure(identity, daemon, path)

Insert the row when absent, add the placement when absent, in one transaction. Idempotent. The same
repository on two daemons is one row, two placements.

### drop_placement(identity, daemon, path)

Remove the placement; remove the row when "empty". Idempotent; unknown identity is a no-op.

### Commit before ack

`forget` calls `drop_placement` and waits for the commit before it acknowledges the daemon's reply
to the client; a failed commit is logged and retried by the next reconcile, never ignored. Tested:
a forget followed at once by a daemon reconnect never finds the placement again.

### reconcile(daemon, catalog, mode)

`mode = AddOnly | Full`, chosen from `restarted` (from `observe_restart`) alone: `restarted` is
`AddOnly`, otherwise `Full`. For each catalog project: `ensure`. Under `Full`, placements of
`daemon` not in the catalog are removed through `drop_placement`. Ordering: `link.rs` runs one
spawned task per connect: when `restarted`, `relist_placed` first and then the `AddOnly`
reconcile; otherwise the `Full` reconcile. The two never run concurrently (research R2).

### prune_empty_unplaced()

A startup sweep (run once when the store opens, before any daemon connects): delete every row that
is "empty" (rule above) and has zero placements. Covers rows no operation removes: rows left by
`migrate_daemon.rs`, by a manual add by identity, or by a placement dropped before this feature.
Idempotent. Rows holding any stored setting are kept, shown as placed nowhere (FR-003).

### delete(identity, expect_credentials)

Refused `still_placed` while a placement exists; refused `credentials_changed` (carrying the current
names) when `expect_credentials` differs from the names mapped only to this project. Otherwise in one
transaction: delete the token mapping, the `project_upstreams` rows, the registry row; then remove
each sole-use credential through `UpstreamService::remove` (deletes its value file, audits by name).
A failure removing a file is logged by name and does not undo the row deletion (same as #2175 remove).

### Audit

`project.created`, `project.placement_removed`, `project.deleted`, `project.default_prompt` (fields
changed by name, never the text), the existing `upstream.*` events. No event carries a token value.

## State

`placed nowhere` = registry entry with zero placements and some stored setting; shown, never
silently dropped. An empty one with zero placements is removed by `prune_empty_unplaced`.
