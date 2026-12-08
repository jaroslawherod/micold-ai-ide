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

### reconcile(daemon, catalog, mode)

`mode = AddOnly | Full`. For each catalog project: `ensure`. Under `Full`, placements of `daemon`
not in the catalog are removed through `drop_placement`. `AddOnly` after a stateless restart with an
empty catalog (research R2).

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

`placed nowhere` = registry entry with zero placements; shown, never silently dropped.
