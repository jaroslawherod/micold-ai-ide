# Contract: a worktree's parent on the wire (FR-022, M2)

Two hops, both JSON, both optional fields. Rationale and rejected shapes: [research.md](../research.md) R1.

## Hop 1: daemon → orchestrator (`WorktreeSnapshot`, link control frame)

```json
{ "daemon": "d1", "dir_name": "fix-login", "branch": "fix/login", "display_name": "fix-login",
  "status": "Clean", "path": "/repo/.claude/worktrees/fix-login", "included": false,
  "parent": { "name": "feature-auth", "removed": false },
  "parent_dir": "feature-auth" }
```

| Case | `parent` (existing) | `parent_dir` (new) |
|---|---|---|
| created from worktree `feature-auth`, which exists | `{name: <its display name>, removed: false}` | `"feature-auth"` |
| created from the project root | `{name: "default", removed: false}` | absent |
| parent worktree removed | `{name: <last name>, removed: true}` | absent |
| no link recorded (worktree made outside the app, or before 1857) | absent | absent |
| older daemon (protocol < 104) | as it sends | absent → `None` (serde default) |

"Absent" in this table is `None`: the daemon writes it as `"parent_dir": null` (`#[serde(default)]`
only, as `SessionCreate.first_prompt`: `WorktreeSnapshot` is postcard round-tripped and is not the last
field of its frame, so it cannot be left out; drift-M2.md). JSON without the field reads as `None`.

`PROTOCOL_VERSION` 103 → 104 (102 → 103 went to #2126 M5b, merged first); `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97. An orchestrator older than
104 ignores the unknown field (no `deny_unknown_fields` on the message types).

## Hop 2: orchestrator → client (`Location` in `snapshot` and in feed changes)

```json
{ "id": "p1#fix-login", "project_id": "p1", "name": "fix-login", "branch": "fix/login",
  "is_default": false, "parent_id": "p1#feature-auth" }
```

- `parent_id` = `location_id(project_id, Some(parent_dir))` = `"<project_id>#<parent_dir>"`, only when
  a location with that id is in the same project's snapshot; otherwise absent.
- Never present on the `is_default: true` location.
- Carried wherever a `Location` is (snapshot and change batches), so a removed parent re-nests its
  children under `default` live (Edge Cases).

## Client rule (`features/sidebar/tree.ts`)

`parentId` absent, naming a location not in the snapshot, naming a location of another project, or
closing a cycle → the worktree nests under its project's `default` location.

## Tests

- core: `ParentView::live_dir` and `ParentView::wire` for known, root, removed; `protocol_roundtrip.rs` with and without the
  field; `schema_hash.rs` (bump in the same edit); `client_api_schema.rs` + `scripts/api-types.sh --check`.
- daemon: a catalog-only `WorktreeSnapshot` (built in `catalog.rs` before discovery) carries
  `parent_dir` for a worktree created from a live worktree, so the first snapshot already nests.
- orchestrator: `add_project` unit test for each row of the Hop 1 table plus a `parent_dir` naming an
  unlisted worktree; socket test in `crates/micold-daemon/tests/orchestrator/ws_projects.rs`: a
  worktree created from another arrives with `parent_id`, and loses it after the parent is removed.
- protocol package: `wire.ts` mapping test; mock fixture covers present, unknown and absent.
