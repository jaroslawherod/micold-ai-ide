# Research: depth limit and roles (M1)

No `NEEDS CLARIFICATION` was left in the Technical Context. These are the design choices made from
reading the code.

## R1. Store the depth, or derive it on every read?

- **Decision**: store it on the parent link (`ParentLink.depth: Option<u8>`, serde default, omitted
  when `None`), written at creation from the admitted value; derive only for links written before
  this feature, and backfill those in `reconcile`.
- **Rationale**: FR-003 fixes a worktree's depth across an ancestor's removal. Today a removed
  parent leaves only a tombstone (`removed`, `last_name`, `crates/micold-core/src/worktree_parent.rs`
  `retire`): its own link is gone, so the chain above it cannot be followed afterwards. Only a value
  stored before the removal survives it.
- **Alternatives**: derive always (breaks FR-003 when a grandparent is removed); store the whole
  chain of ids (more state, same answer).

## R2. Links written before this feature

- **Decision**: derive (`default` parent → 1, live worktree parent → its depth + 1, removed parent
  → 2) and backfill the derived value on the next `reconcile`, which runs at every catalog refresh.
- **Rationale**: the spec's edge case counts a removed parent as a direct child of `default`; from
  the first refresh on, the stored value makes later removals harmless. Old builds ignore the new
  field (same rule as `contracts/storage-parent.md` of spec 1857).

## R3. Where the setting lives and its type

- **Decision**: `[session] max_depth` (clarify D3, D4), held as `Option<toml::Value>` and checked by
  a new rule **V20** (next free number; V6 and V11 are historical gaps, not reused).
- **Rationale**: a typed `Option<u8>` would turn `0`'s neighbour `-1`, `"3"` and `2.5` into serde
  messages that name neither the range nor, reliably, the key; US3 s3 wants both. The validated
  value is exposed only as `MaxDepth`, which cannot be out of range.
- **Alternatives**: `[orchestrator]` (rejected in clarify: its presence means linking, O1, L2);
  per project (spec: one value per daemon).

## R4. Reading the live value

- **Decision**: `DaemonState::max_depth()` reads `config_current()` per call, default 3 when the
  daemon runs without a file.
- **Rationale**: `config_current()` already returns the watcher's last good config
  (`crates/micold-daemon/src/state.rs`), which is what `env_allowlist_for` does for the same live
  table. No cache to invalidate; a 5 s reload bound is the watcher's.

## R5. Error kind

- **Decision**: a seventh `ErrorCategory`, `DepthLimit` → `depth_limit`.
- **Rationale**: FR-006 asks for a kind distinct from the others; reusing `refused_by_policy`
  (the policy file's refusals and a user's decline) or `conflict` (scope and occupancy) would make
  the agent parse the message to learn it must pass the work up. The set is closed and pinned by
  `crates/micold-core/tests/mcp_jsonrpc.rs`; that test is updated with it.
- **Alternatives**: `refused_by_policy` with a marker in the message (not a kind); a JSON-RPC error
  (tool failures are results, `mcp/errors.rs` header).

## R6. Where the check runs, and race safety

- **Decision**: right after `parent_choice` in both create paths, before repo lookup, policy and
  naming; the result (`Placement`) is what `record_worktree_parent` stores.
- **Rationale**: `parent_choice` has already applied scope, so a refusal cannot reveal a hidden
  worktree (FR-009); nothing is created yet (FR-004). Passing the admitted depth to the record makes
  the stored depth the checked one even if the parent is deleted meanwhile (edge case). The parent's
  depth is fixed once it exists, so two concurrent creates compute the same answer (Principle II).
  A `max_depth` edit landing between check and record applies from the next call, which the spec's
  "for the next create call" allows.

## R7. Role for a depth above the maximum

- **Decision**: `worker` for `depth >= max` (FR-007), so a worktree left deeper after the maximum
  was lowered reads `worker`, never an invalid role.

## R8. End-to-end evidence (Principle I)

- **Decision**: `crates/micold-e2e/tests/tokens/mcp_depth.rs` on the real cluster, modelled on
  `mcp_structured.rs`: a single Claude Code session in `default` builds the chain with explicit
  `parent`s and is refused at depth 4.
- **Rationale**: explicit parents let one session drive the chain; no stub replaces the daemon or
  orchestrator. The in-process daemon tests carry the full matrix (spec Assumptions).
