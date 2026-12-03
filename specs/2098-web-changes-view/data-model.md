# Data model: 2098

Wire types, defined once in `micold-core` (daemon protocol: `protocol/messages.rs`; client API:
`client_api/messages.rs`, which schemars turns into `packages/protocol/src/generated/client-api.ts`).
Field names snake_case on the wire.

## ChangeList (answer of `list_changes`)
| Field | Type | Notes |
|---|---|---|
| branch | string? | the catalog worktree's `branch` (root: read-only `git symbolic-ref -q --short HEAD` via `run_read`); absent when detached |
| base | `Base` | `{kind:"merge_base", branch}`, `{kind:"unknown", reason:"no_default_branch"\|"no_common_history"}`, `{kind:"head"}` (project root, or no commits) |
| ahead, behind | u32? | only with `merge_base` |
| files | ChangedFile[] | sorted by path, one per path, at most 1000 |
| total | u32 | all changed files |
| omitted | u32 | `total - files.length` |

## ChangedFile
| Field | Type | Notes |
|---|---|---|
| path | string | new path |
| from | string? | old path of a rename |
| status | `added\|modified\|deleted\|renamed\|mode_only` | from `ChangeKind` |
| untracked | bool | |
| added, removed | u32 | 0 for binary |
| binary | bool | binary or non-UTF-8 (`Content`) |
| large | bool | over R8 limits: diff needs `force_large` |

Mapping from core `ChangeKind`: Added, Modified, Deleted, Renamed map one to one; ModeOnly maps to
`mode_only` (added to the status enum); Untracked maps to status `added` with `untracked: true`. Both
covered by mapping tests.

Validation: `path`/`from` are `RelPath` (relative, `/`-separated).

## FileDiff (answer of `file_diff`)
Tagged `kind`: `text{hunks}`, `binary`, `not_utf8`, `mode_only`, `too_large{added,removed}`.
Hunk: `{old_start, old_len, new_start, new_len, section, lines, old_no_newline, new_no_newline}`.
Line: `{kind:"context"|"added"|"removed", old?:u32, new?:u32, text}` (no line ending).

## Location addressing
Client API: `daemon`, `project`, `location` (`project#dir`, empty dir = root). Daemon protocol:
`project: PathBuf`, `worktree: Option<String>`. `file_diff` adds `path`, `from?`, `force_large`.

State: none stored. Client-side transient state (M2): list state, selected path, diff state, stale flag.
