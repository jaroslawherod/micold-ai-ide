# Research: stored role and depth (M1b)

## R1: the role type

- **Decision**: one two-variant `Role { Coordinator, Worker }` in `crates/micold-core/src/depth.rs`, serde `snake_case`; delete `Role::of`, `Bot`, `Lead`.
- **Why**: FR-006 and the decisions log (entries 1 and 10): two roles, "bot" is a user-facing name.
- **Rejected**: keep `Role` three-valued and add `StoredRole` (two types that can disagree, the exact outcome User Story 3 forbids); put the type in `worktree.rs` (the session record needs it too, and `depth.rs` already holds `Depth`).

## R2: where a linked worktree keeps its role

- **Decision**: `ParentLink.role: Option<Role>` next to the existing `depth: Option<u8>`, same serde attributes (`default`, `skip_serializing_if`).
- **Why**: FR-001 names the link; old files load unchanged (the M1a precedent for `depth`); `backfill` already stores a missing depth on every link, and gains the role.
- **Rejected**: a separate role map for all worktrees (two places to keep in step with `retire`/`reconcile`). R3 accepts that upkeep only for the link-less case, where no link exists to hold the role.

## R3: a worktree with no link (FR-001's open choice)

- **Decision**: role-only record: `worktree_roles: BTreeMap<WorktreeId, Standing>` in `store.rs`, written by `worktree_parent::record` when it writes no link, dropped by `retire`/`forget`. Ids are already minted for every created worktree.
- **Why**: `neighbourhood` derives `recorded` and `implicit` from the presence of a link (spec 1945); a link to `default` for every user worktree would flip both for existing behavior (FR-010, SC-004). M12a's coordinator is created by the user, so it too has no link and needs this record to hold `coordinator`.
- **Rejected**: link to `default` for user worktrees (above); storing nothing and reading absence as `worker` (does not satisfy "recorded at creation", and M12a would need the record anyway).

## R4: the carrier at creation

- **Decision**: `Standing { role, depth }` (core, private fields). `place` builds the worktree's `Standing::worker(depth)` inside `Placement`; session creation takes a `Standing` too. This milestone has one constructor, `Standing::worker`.
- **Why**: FR-003 by construction: there is no path from a tool argument to a role, and the type shows it. A later milestone adds a coordinator constructor in one reviewed place.
- **Rejected**: a `role` parameter filled from a `Creator` enum at each call site (a wrong call site compiles); computing role in `neighbourhood` from the session's origin (recomputation, not storage).

## R5: where a session's role and depth live

- **Decision**: `StoredSession.role` and `.depth` (`Option`, `serde(default)`), loaded into `Session` and saved by `SessionRecords` (`session_records.rs`); no `schema_version` bump, as for `archived`, `provider`, `attention_seq`.
- **Why**: FR-001 ("with the session record"); additive and defaulted is this file's established rule.
- **Rejected**: deriving a session's depth from its worktree at read time only (a worktree can be removed, M1a FR-003; the session must keep what it was created with).

## R6: ignoring agent arguments

- **Decision**: do nothing new in the tool input structs: they define no `role` or `depth` field and none uses `deny_unknown_fields` (checked: grep finds none in `crates/micold-core/src/mcp/` or `crates/micold-daemon/src/mcp/`), so serde ignores extras. A test pins it, so a later `deny_unknown_fields` is caught.
- **Rejected**: an explicit "strip role" step (code for a case that cannot occur); rejecting the call with an error (spec FR-003 says no error).

## R7: the caller's role

- **Decision**: `caller_standing(state, session)` in daemon `mcp/tools.rs` reads the session record. It is the only source for the caller's role; `neighbourhood` returns it as the top-level `session` field and puts each session row's own stored role and depth on the rows; `worktree.role` stays the worktree's stored standing.
- **Rejected**: trusting the worktree entry's role for the caller (a session and its worktree can differ once M12a makes a coordinator session in a worker-worktree).

## R8: reuse from M1a

`Depth`, `MaxDepth`, `DepthRefusal`, `place`, `depth_of`, `backfill`, `depth_by_id`, the check order in `specs/2286-orchestrator-bots-m1-depth/contracts/mcp-depth.md` and the `mcp_depth_limit.rs` fixtures are reused unchanged. Only role handling is new.

## R9: #2605

Builds on it (see plan.md, Dependency on #2605). Rejected: re-implementing the report in this milestone (duplicate of an open PR).
