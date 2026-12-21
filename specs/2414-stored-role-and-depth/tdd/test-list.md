---
feature: 2414-stored-role-and-depth
loop: outside-in
profile: .specify/memory/tdd-profile.md
spec_criteria: 12
planned_at: ae8c77f14
updated_at: ae8c77f14
suite_baseline: unknown # the workspace suite is not run in an autopilot unit (tasks/gate.md); CI is the gate
---

# Test List: Stored role and depth, coordinator or worker (M1b of #2286)

Traces: `US<n>-<s>` is acceptance scenario `<s>` of User Story `<n>` in `spec.md`; `FR-*` as in `spec.md`.

## Outer loop: acceptance behaviors

Real entry point: the daemon's MCP endpoint driven in process (`crates/micold-daemon/tests/mcp/`),
and for the report also `crates/micold-e2e/tests/tokens/mcp_depth.rs`. A11 and A12 are the search
and the text of quickstart steps 1 and 4.

| id  | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| A1  | `create_worktree` from a session in `default` stores role `worker` and depth 1 | US1-1 | example | DONE | mcp/mcp_stored_role.rs a_worktree_created_from_default_is_stored_as_a_worker_at_depth_one |
| A2  | The same call carrying `role: "coordinator"` and `depth: 9` gives an identical result and identical records, with no error | US1-2, FR-003 | example | DONE | mcp/mcp_stored_role.rs role_and_depth_passed_by_an_agent_are_ignored |
| A3  | `create_session` from a depth-1 worktree stores role `worker` and the depth of its location | US1-3 | example | DONE | mcp_create_session.rs a_created_session_is_stored_as_a_worker_at_its_locations_depth |
| A4  | A worktree and a session made by the app are stored as `worker` | US1-4, FR-004 | example | DONE | mcp/mcp_stored_role.rs a_worktree_made_by_the_app_is_stored_as_a_worker |
| A5  | A create refused for depth records no role, depth or parent | US1-5, FR-008 | example | DONE | mcp/mcp_stored_role.rs a_refused_create_records_no_standing |
| A6  | `neighbourhood` reports the caller's stored depth and role `worker` for a worktree an agent created | US2-1 | example | DONE | mcp/mcp_stored_role.rs neighbourhood_reports_the_stored_standing_of_a_created_worktree |
| A7  | A session started in `default` reports depth 0 and role `worker` | US2-2, FR-004 | example | DONE | mcp/mcp_stored_role.rs a_session_in_default_reports_depth_zero_and_worker |
| A8  | Every listed parent, sibling and child, and the top-level `session` and each session row, carry stored depth and role; `max_depth` stays | US2-3, FR-005 | example | DONE | mcp/mcp_stored_role.rs every_entry_and_session_row_carries_depth_and_role |
| A9  | Lowering `session.max_depth` changes only `max_depth`; no stored role moves | US2-4 | example | DONE | mcp/mcp_stored_role.rs lowering_the_maximum_moves_no_stored_standing |
| A10 | A link without a role and a session record without role or depth report `worker` | US2-5, FR-007 | example | DONE | mcp/mcp_stored_role.rs a_session_record_without_standing_is_loaded_as_a_worker_at_its_locations_depth; link case in core: worktree_parent::tests::standing_of_reads_the_link_then_the_role_entry_then_the_worker_default |
| A11 | No `Role::of`, `lead` or `bot` role remains in code, descriptions, guide or skill | US3-1, FR-006 | example | DONE | grep -rn "Role::of\/\"lead\"\"bot\"" crates docs .claude/skills/orchestrator-bot: only design-doc history notes |
| A12 | Tool descriptions, guide and skill say `coordinator` and `worker`, stored at creation, not settable by an agent | US3-2, FR-006 | example | DONE | tool descriptions (core mcp/tools.rs), docs/user-guide/agent-tools.md, orchestrator-bot SKILL.md |

A coordinator caller (a seeded session whose standing reads back as a coordinator) still creates workers: FR-002, covered by `mcp_create_session.rs a_coordinator_caller_creates_workers` (a worktree and a session; test-after, no red kept).

A10 through `neighbourhood` covers the session record without role or depth (filled at load). The link without a role is covered in core (`worktree_parent::tests::standing_of_reads_the_link_then_the_role_entry_then_the_worker_default`), not through `neighbourhood`.

## Inner loop: unit behaviors

### `crates/micold-core/src/depth.rs`

| id  | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U1  | `Role` serialises as `coordinator` and `worker` only | FR-006 | example | DONE | |
| U2  | `Standing::worker(depth)` is a worker at that depth | FR-001 | example | DONE | |

### `crates/micold-core/src/worktree.rs`

| id  | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U3  | A `ParentLink` JSON with a depth and no role loads with role `None` | FR-007 | example | DONE | |
| U4  | A `ParentLink` with both fields round-trips; role `None` is not written | FR-001 | example | DONE | |

### `crates/micold-core/src/store.rs`

| id  | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U5  | A `StoredSession` JSON with neither `role` nor `depth` loads | FR-007 | example | DONE | |
| U6  | A store file without `worktree_roles` loads with an empty map | FR-007 | example | DONE | |
| U7  | A session with role and depth, and a `worktree_roles` map, round-trip | FR-001 | example | DONE | |

### `crates/micold-core/src/worktree_parent.rs`

| id  | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U8  | `record` with a placement stores role `Worker` and the placement's depth on the link | FR-001 | example | DONE | |
| U9  | `backfill` stores the migration role on a link that lacks one; `retire` and a rename keep role and depth | FR-001, FR-007 | example | DONE | |
| U10 | `record(.., None)` writes a `worktree_roles` entry; `retire`, `forget` and `reconcile` prune it | FR-001 | example | DONE | |
| U11 | `standing_of` falls back to worker at the derived depth for old data | FR-007 | example | DONE | |
| U12 | The link-less `recorded` and `implicit` result of `neighbourhood` is unchanged | FR-010 | example | DONE | |

### `crates/micold-core/src/mcp/tools.rs`

Added in the milestone (not in the design plan): `parse_operation` rejects an unknown argument as
`invalid_input` (a schema check, not serde), so FR-003's "dropped, no error" needs a drop-list.

| id  | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U13 | `role`, `depth` and `coordinator` among any tool's arguments are dropped by the parser: the operation equals the call without them; another unknown argument still fails | FR-003 | example | DONE | |

## Out of scope

- A coordinator constructor and any coordinator creation path: M12a.
- Policy on a stored role (what a coordinator may do): M3.

## Verification commands

- Single test: `scripts/build-lock.sh cargo test -p micold-core --lib <name>` or `scripts/build-lock.sh cargo test -p micold-daemon --test mcp mcp_stored_role`
- Fast subset: `mise run test-core`
- Suite: CI (an autopilot unit never runs the workspace suite)
