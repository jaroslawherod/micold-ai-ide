# Implementation Plan: Depth limit and roles on the worktree parent chain (orchestrator bots M1)

**Branch**: `feat/2286_epic-orchestrator-bots-top-level-sessions-that` | **Date**: 2026-12-09 |
**Spec**: [spec.md](spec.md)

## Summary

Give every location a depth (0 for `default`, parent + 1, 1 when unparented), store it on the spec
1857 parent link when the worktree is created so it survives an ancestor's removal, and check it in
the daemon's MCP `create_worktree` and `create_session` before anything is created. The limit is a
new live key `session.max_depth` (1 to 4, default 3, rule V20). A refusal is a new seventh error
category, `depth_limit`. `neighbourhood` reports `max_depth`, and `depth` and `role` (`bot`, `lead`,
`worker`) on every entry. Docs, spec 1857's "no nesting limit" note and the orchestrator-bot skill
follow (FR-010, FR-010a).

## Technical Context

**Language/Version**: Rust stable (workspace toolchain via `mise`)
**Primary Dependencies**: existing only: `serde`, `toml`, `serde_json`, `tokio`. No new crate.
**Storage**: the daemon's project state file (`worktree_parents`, spec 1857
`contracts/storage-parent.md`): one optional field `depth` per link.
**Testing**: `cargo test` (core unit and integration, daemon in-process MCP tests under
`crates/micold-daemon/tests/mcp/`, `config_reload.rs`), one real-stack test in
`crates/micold-e2e/tests/tokens/`.
**Target Platform**: Linux daemon. No client change (no UI, Principle VI not touched).
**Project Type**: Rust workspace: `micold-core` (pure rules), `micold-daemon` (MCP tools, catalog).
**Performance Goals**: the depth of a location is a map lookup plus at most `max_depth` steps; no
extra I/O on any tool call.
**Constraints**: refusal before any git, file or record change (FR-004); a live config change in
force within 5 s (existing watcher); no change in outcome for trees no deeper than 3 (SC-005).
**Scale/Scope**: about 10 source files, 1 new core module, 1 new daemon test file, 1 new e2e test,
3 docs, 1 skill.

## Constitution Check

*GATE: passed before Phase 0, re-checked after Phase 1: passed.*

| Principle / gate | How the plan meets it |
|---|---|
| I. Test-first | Every rule has a failing test first: core unit tests for depth, role, the limit, V20 and the stored depth; in-process daemon tests for refusal, `neighbourhood` and live reload; a real-stack e2e test (`tokens/mcp_depth.rs`) through the orchestrator and daemon, no stub standing in for the daemon. |
| II. Multi-session | A new worktree's depth depends only on its parent, fixed before the call; check and record use the same admitted value (D4), so concurrent creates answer as serial ones. No session state is shared. |
| III. Worktrees | No new way to create a worktree; the `default` exception is unchanged (a `default` session still creates only through `create_worktree`, now at depth 1). |
| IV. Local-first | State stays in the daemon's state file; nothing leaves the machine. |
| V. Rust core, typed | `MaxDepth` can hold only 1 to 4; a parent link is recorded from a `Placement` that only the depth check produces, so an unchecked MCP-parented create does not compile (D2, D4). No client change, no generated type changes. |
| VI. Linux, browsers | No UI; nothing browser-specific. |
| VII. Docs | `agent-tools.md`, `daemon-configuration.md`, spec 1857 note, orchestrator-bot skill, same PR (D8). |
| VIII. UI components | Not touched. |
| Task-size gate | Fits one milestone: core rules, daemon wiring, docs; each task under a day. |
| Isolation & lifecycle gate | Refusal and roles covered by in-process daemon integration tests and the e2e test, not unit tests alone. |

## Project Structure

### Documentation (this feature)

```text
specs/2286-orchestrator-bots-m1-depth/
├── plan.md              # this file
├── research.md          # Phase 0: decisions R1-R8
├── data-model.md        # Phase 1: Depth, MaxDepth, Role, Placement, stored link depth
├── quickstart.md        # Phase 1: how to see it work
├── contracts/
│   ├── mcp-depth.md     # neighbourhood additions, depth_limit refusals
│   └── config-max-depth.md  # session.max_depth, V20, resolved print, storage field
└── tasks.md             # next unit
```

### Source Code (repository root)

```text
crates/micold-core/src/
├── depth.rs                    # NEW: Depth, MaxDepth, Role, DepthRefusal, admit rules
├── lib.rs                      # pub mod depth
├── worktree.rs                 # ParentLink gains `depth: Option<u8>`
├── worktree_parent.rs          # Placement; record() stores depth; views() carry parent_depth;
│                               #   reconcile() backfills; depth_of()
├── mcp/errors.rs               # ErrorCategory::DepthLimit ("depth_limit"), ALL has 7
├── mcp/tools.rs                # neighbourhood / create_worktree / create_session descriptions
├── mcp/jsonrpc.rs              # server instructions: one sentence on the depth limit
└── daemon_config/{mod,validate,resolved,tests}.rs   # session.max_depth, V20, printed value
crates/micold-core/tests/mcp_jsonrpc.rs              # category list of 7

crates/micold-daemon/src/
├── state.rs                    # max_depth() from config_current(); record takes Placement
├── catalog.rs                  # record_worktree_parent(Option<&Placement>)
├── ops.rs                      # StartDefinition.parent: Option<&Placement>
└── mcp/tools.rs                # place() after parent_choice (literal + derived);
                                #   create_session check; neighbourhood depth/role/max_depth
crates/micold-daemon/tests/
├── mcp/mcp_depth_limit.rs      # NEW: US1, US2, US3 s4-s6 in-process
├── mcp/main.rs                 # mod line
└── config_reload.rs            # (or the new file) live change and invalid edit of max_depth
crates/micold-e2e/tests/tokens/mcp_depth.rs           # NEW: real stack, explicit-parent chain

docs/user-guide/agent-tools.md, docs/user-guide/daemon-configuration.md
specs/1857-worktree-parent/spec.md                    # edge case marked amended
.claude/skills/orchestrator-bot/SKILL.md              # FR-010, FR-010a
```

**Structure Decision**: the pure rules (depth arithmetic, role, the limit, the range) go in a new
core module `depth.rs`, beside the pure link rules of `worktree_parent.rs`, so they are tested
without a daemon. The daemon only reads the live maximum and calls them.

## Design

### D1. Depth of a location (FR-002, FR-003; research R1, R2)

- `default` is 0. A worktree with no link is 1 (this covers a live directory named `default` and
  a worktree the app's dialog created).
- A linked worktree's depth is the `depth` stored on its link. A link without one (written before
  this feature) is derived: parent `default` → 1; live worktree parent → parent's depth + 1;
  removed parent → 2 (the removed parent counts as depth 1, spec edge case).
- `reconcile` backfills `depth` on every link lacking it, from that derivation, so from the first
  catalog refresh after upgrade the value is stored and no later removal or rename changes it.
  `retire` (the `forget` path of an MCP delete) first backfills the depth of every link lacking one,
  so a delete that lands before the first refresh does not lose the chain.
- `ParentView` gains `parent_depth: u8`: 0 for the root, the live parent's depth, or stored − 1 for
  a removed parent. `depth_of(views, dir)` = `views[dir].parent_depth + 1`, else 1; `None` (root)
  = 0. The derivation is bounded by the number of links (no cycle can be recorded: a parent exists
  before its child and `record` refuses self-parenting), and saturates rather than loops.

### D2. Maximum depth setting (FR-001; R3, R4)

- `[session] max_depth`: stored raw as `Option<toml::Value>` so any wrong type or value reaches
  rule **V20** ("`session.max_depth` must be a whole number from 1 to 4") instead of a serde
  message without the range. `Session::max_depth() -> MaxDepth` returns the valid value or the
  default 3 (only called on a validated config).
- `MaxDepth(u8)`: `TryFrom<i64>` for 1..=4, `Default` = 3, `HARD_MAX` = 4, `get()`.
- Live: `[session]` is already a live table. `DaemonState::max_depth()` reads `config_current()` on
  every call (a daemon without a file uses 3). An invalid live edit is dropped whole by the
  existing watcher, so the last good maximum stays and `last_error` names V20.
- `resolved.rs` prints `session.max_depth: <n>` always (default included), so `config check` and
  the `config` diagnostic show the value in force.

### D3. Role (FR-007)

`Role::of(depth, max)`: 0 → `bot`; `depth >= max` → `worker`; else `lead`. Serialised snake_case.
Never stored.

### D4. Admission: refusal before creation (FR-004, FR-006, FR-009; R5, R6)

- `worktree_parent::place(choice: Option<ParentChoice>, views, max) -> Result<Option<Placement>,
  DepthRefusal>`: `None` choice (caller's worktree unknown) is `Ok(None)`, depth 1, never refused.
  Otherwise new depth = `depth_of(parent) + 1`; refused when > max. `Placement { parent, depth }`
  has private fields and is built only here.
- Daemon `create_literal_worktree` and `create_derived_worktree`: after `parent_choice` (which
  already applies scope, FR-016 of 1857, so a refusal never names an invisible worktree) and, in
  the literal form, after its `dir_name` check, call `place` with `state.max_depth()`; a refusal returns
  `OpError::new(ErrorCategory::DepthLimit, refusal.message(...))` before the repo, policy, git or
  catalog is touched.
- `record_worktree_parent(project, dir, Option<&Placement>)` stores the placement's depth on the
  link, the value the check admitted; the app's dialog and other non-MCP paths pass `None` as
  today. `StartDefinition.parent` becomes `Option<&Placement>`. So check and record cannot
  disagree, and a parent deleted in flight leaves the admitted depth, never 0 or unbounded.
- `create_session` (MCP): after the scope check, depth of the target (`default` 0, else
  `depth_of`) > max → `depth_limit` refusal, before policy, occupancy, CLI probe or record.
  `start_session` and resume are not checked (FR-005).
- Messages (contract `mcp-depth.md`):
  `creating worktree "<name>" would put it at depth <d>, deeper than the maximum depth <max> set by
  session.max_depth; do not create it: hand this work to your parent session (send_parent_input)`
  and the session form `worktree "<name>" is at depth <d>, deeper than the maximum depth <max> set
  by session.max_depth; no new session may be created there: hand this work to your parent
  session`. The derived form names no worktree name (none exists yet): it says "a new worktree".

### D5. Error category (FR-006; R5)

`ErrorCategory::DepthLimit`, wire `depth_limit`, appended to `ALL` (7). The closed-set test and the
category doc comment are updated. Existing categories keep their meaning.

### D6. `neighbourhood` (FR-008, SC-003)

Top level `"max_depth": <n>` always (also in the unknown-worktree answer). Every entry object
(`worktree`, `parent` including a removed one, each sibling and child) gains `"depth"` and
`"role"`. The caller's entry for `default` is depth 0, role `bot`. A removed parent: `depth` =
the caller's depth − 1, role by D3. All existing fields keep their meaning; no entry appears that
scope did not already allow.

### D7. Tool text

`neighbourhood`, `create_worktree` and `create_session` descriptions in `mcp/tools.rs` mention
depth/role and the `depth_limit` refusal; the server instructions in `mcp/jsonrpc.rs` gain one
sentence. The catalog test (`mcp_tools_catalog.rs`) is updated if it pins the text.

### D8. Docs and skill (FR-010, FR-010a)

- `agent-tools.md`: `neighbourhood` row gains depth, role, max_depth; new section "How deep a tree
  of worktrees can grow" (depth, role, `session.max_depth` default 3 range 1 to 4, the
  `depth_limit` refusal, existing deeper worktrees stay and allow start/resume only, the limit binds
  agent tools only, not the app).
- `daemon-configuration.md`: `session.max_depth` row in the `[session]` table; V20.
- `specs/1857-worktree-parent/spec.md` line "no nesting limit": marked "amended by spec 2286 M1".
- `orchestrator-bot/SKILL.md`: remove "Nothing in the daemon enforces it yet"; `depth=` optional,
  absent = daemon maximum from `neighbourhood`'s `max_depth`, above it lowered with a note to the
  user; children learn their depth from `neighbourhood`; a child at the bot's limit is told to act
  as a worker.

## Requirement map

| Requirement | Design | Evidence (test) |
|---|---|---|
| FR-001, US3 s1-s3 | D2 | core config tests (absent, 1, 4, 0, 5, "3", 2.5); resolved print test |
| FR-001 live, US3 s5-s6, SC-004 | D2 | daemon: edit 3→2 then create at 3 refused within 5 s; edit →5 ignored, 2 kept, `last_error` V20 |
| FR-002, FR-003, edge cases | D1 | core `worktree_parent` tests: unlinked, root, chain, removed parent, rename, backfill, delete before first refresh; restart round trip and project relocation (catalog store tests, reusing spec 1857's relocation test) |
| FR-004, US1 s1-s4, SC-001, SC-002 | D4 | daemon `mcp_depth_limit.rs`: chain by caller location and by explicit parent; refusal leaves no branch, dir, link; e2e explicit-parent chain |
| FR-005, US1 s5, US3 s4 | D4 | daemon: lower max to 2, `create_session` in depth-3 worktree refused, `start_session` there allowed |
| FR-006 | D4, D5 | category test; daemon tests assert `depth_limit` and message parts |
| FR-007 | D3 | core `Role::of` table incl. max 1 |
| FR-008, US2, SC-003 | D6 | daemon `neighbourhood` at depths 0-3, entries' depth/role, removed parent, unparented |
| FR-009 | D4 | daemon: `default` session limited too (max 1 chain); hidden explicit parent still `invalid_input` not `depth_limit` |
| FR-010, FR-010a, US2 s6 | D8 | docs build; skill text review |
| SC-005 | — | existing spec 1857/1945 tests unchanged and green |

## Test strategy

1. Core first (red then green): `depth.rs` unit tests; `worktree_parent.rs` tests for stored and
   derived depth; config V20 and print; category list.
2. Daemon in-process (`mcp_depth_limit.rs`, using the `mcp_worktree_parent_visibility` fixture
   style and `set_config` with a `ConfigRuntime` for a non-default maximum and live edits).
3. E2E (`crates/micold-e2e/tests/tokens/mcp_depth.rs`, pattern of `mcp_structured.rs`): one
   Claude Code session in `default` on the real stack calls `neighbourhood` (depth 0, bot,
   max_depth 3), creates A, B (parent A), C (parent B), then D (parent C) → `depth_limit`, and D's
   branch does not exist. Uses explicit parents so a single session drives the chain.
4. `mise run gate` before push.

## Complexity Tracking

None: no principle is violated. The one added category (7 instead of 6) is required by FR-006 and
is a closed-set extension, not a new mechanism.
