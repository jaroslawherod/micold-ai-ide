# Implementation Plan: Stored role and depth (coordinator|worker) (M1b of #2286)

**Branch**: `feat/2414_m1b-stored-role-and-depth-coordinator-worker-2286` | **Date**: 2026-12-16 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2414-stored-role-and-depth/spec.md` (clarified CLEAN).

## Summary

The daemon records a `role` (`coordinator|worker`) and a `depth` when it creates a worktree or a
session, never changes them, and `neighbourhood` reports the stored values. The derived
`Role::of` (`bot|lead|worker`) in `crates/micold-core/src/depth.rs` is removed. The role is made
unforgeable by the type system: `Placement` (worktrees) and a new `Standing` (sessions) are built
only by daemon code, and no constructor takes a role from a tool argument. In this milestone every
constructor yields `worker`; M12a adds the coordinator constructor for its user flow. Old records
(no role) load as `worker` through `#[serde(default)]` and keep their depth. The M1a depth limit is
untouched.

## Technical Context

**Language/Version**: Rust (workspace edition, `rust-toolchain.toml`).

**Primary Dependencies**: existing only: `serde`/`serde_json` (additive defaulted fields), `uuid`. No new crate.

**Storage**: the daemon's session record files (`crates/micold-daemon/src/session_records.rs`, one JSON file per session, `schema_version` stays 1) and the workspace store (`crates/micold-core/src/store.rs`, `worktree_parents`). On the cluster's persistent volume as before (Principle IV); no new store.

**Testing**: `cargo test` through `mise run`: core unit tests (`depth.rs`, `worktree_parent.rs`, `store.rs`), daemon integration tests in `crates/micold-daemon/tests/mcp/` (`mcp_depth_limit.rs`, `mcp_worktree_parent_neighbourhood.rs`, plus one new file `mcp_stored_role.rs` wired in `tests/mcp/main.rs`), and the e2e `tokens/mcp_depth.rs` from #2605.

**Target Platform**: Linux daemon (pod); no client change.

**Project Type**: Rust workspace (core library + daemon).

**Performance Goals**: none; the role is a field copy.

**Constraints**: additive, defaulted fields only (no migration job, no `schema_version` bump); no widening of what a caller sees (spec 1857 FR-012/015/016); no new refusal.

**Scale/Scope**: about 6 source files, 3 docs, 4 test files.

## Dependency on #2605

PR #2605 (OPEN when this plan was written) makes `neighbourhood` report `depth`, `role` and `max_depth`, using `Role::of`. This milestone builds on it: the implementation milestone starts from main after #2605 merges (or rebases onto its branch `feat/2413_depth-limit-for-orchestrator-roles`), and replaces its `Role::of(depth, max)` call in daemon `mcp/tools.rs` (`let placed = |depth| json!({"depth": .., "role": Role::of(depth, max)})`) with the stored lookup, and rewrites its role assertions in `mcp_depth_limit.rs`, `mcp_worktree_parent_neighbourhood.rs` and `tokens/mcp_depth.rs`, its `docs/user-guide/agent-tools.md` text and `.claude/skills/orchestrator-bot/SKILL.md`.

## Constitution Check

*GATE: passes before Phase 0 and again after Phase 1 design.*

- [x] **I. Test-First (NON-NEGOTIABLE)**: PASS. Every item in the test table below is written red first (stored role on a link, old record load, ignored `role` argument, report from stored value); the tasks unit orders each test task before its implementation task. The daemon test goes through the real MCP path (Constitution I e2e rule); `Role::of` tests are deleted with the code, not left dead.
- [x] **II. Multi-Session Support**: PASS. Role and depth live per session record and per worktree; creation reads only the creator and the parent, both fixed before the call, so concurrent creates cannot disagree. Nothing leaks across sessions.
- [x] **III. Worktree Integration**: PASS. The worktree's role is recorded by the same create path as its id and link (`worktree_parent::record`); no manual git or user step. Sessions in `default` (the sanctioned location) are `worker` at depth 0.
- [x] **IV. Kubernetes Runtime, User-Owned Data**: PASS. Daemon pods only; the new fields go into files the daemon already keeps on its volume; nothing leaves the cluster.
- [x] **V. TypeScript + React Native Client, Rust Core**: PASS. Rust core and daemon only; no client or generated-type change (the `neighbourhood` result is MCP JSON, not the client API). Invalid states made unrepresentable: `Role` has two variants, `Placement` and `Standing` have private fields, and no constructor accepts a caller's value.
- [x] **VI. Linux Daemons, Web Client Reach**: PASS. Linux daemon only; no browser-visible change.
- [x] **VII. Documentation First-Class**: PASS. `docs/user-guide/agent-tools.md`, the tool descriptions in core `mcp/tools.rs` and `.claude/skills/orchestrator-bot/SKILL.md` change in the same milestone (FR-006).
- [x] **VIII. Reusable UI Component Foundation**: PASS, not applicable: no UI.

Post-design re-check: unchanged, all PASS. No violation, so Complexity Tracking is empty.

## Design decisions (full reasoning in [research.md](research.md))

| # | Decision | FR |
|---|---|---|
| D1 | `Role { Coordinator, Worker }` replaces the three-valued type in `depth.rs`; serde `snake_case`; `Role::of` and its 4 tests are deleted. | FR-006 |
| D2 | A worktree's role and depth are fields of `ParentLink` (`role: Option<Role>`, `depth` exists), `#[serde(default, skip_serializing_if = "Option::is_none")]`. | FR-001, FR-007 |
| D3 | A worktree created with no parent link (the user's, or an agent caller whose own worktree is unknown) gets a role-only record in a new `worktree_roles: BTreeMap<WorktreeId, Standing>` beside `worktree_parents` in `store.rs`. A link to `default` is rejected: it would flip `recorded` and `implicit` in `neighbourhood` (spec 1945). | FR-001, FR-004, FR-010 |
| D4 | `Standing { role, depth }` is the new core type for "what was stored" (private fields; `Standing::worker(Depth)` is the only constructor this milestone). `Placement` carries a `Standing` (built in `place`, always worker) so the link records what was checked. | FR-001, FR-002, FR-003 |
| D5 | A session's role and depth are fields `role`, `depth` of `StoredSession` (`#[serde(default)]`, `Option`), loaded into `Session` and kept by `SessionRecords`; `catalog.rs` `create_session*` take a `Standing`. Each call site names its path: the MCP create paths pass the depth the check computed, every app path `Standing::worker` of the location's depth. | FR-001, FR-004 |
| D6 | Agent arguments cannot reach a `Standing`: the create-tool input structs have no role or depth field and do not use `deny_unknown_fields`, so serde drops them. The caller's own role is read by `caller_standing(state, session)` from the session record, never from arguments (used by `neighbourhood` and by M3 later). | FR-002, FR-003 |
| D7 | `neighbourhood` builds each worktree entry from the stored `Standing`, adds a top-level `session` (the caller's own standing) and `depth`/`role` on each session row, (link, `worktree_roles` or the migration default `worker`) instead of `Role::of`; `max_depth` stays. | FR-005, FR-007 |
| D8 | Migration: `None` reads as `worker`, depth as M1a (`backfill`/`depth_by_id`); `backfill` also stores the role on a link that lacks one, so a rewrite keeps both. | FR-007 |

## Requirement map

| FR | Where |
|---|---|
| FR-001 | D2, D3, D5; [data-model.md](data-model.md) (ParentLink, WorktreeStanding, SessionRecord) |
| FR-002, FR-003 | D4, D6; [contracts/mcp-role.md](contracts/mcp-role.md) (Ignored arguments) |
| FR-004 | D3, D5; contracts/mcp-role.md (Creation paths) |
| FR-005, FR-007 | D7, D8; contracts/mcp-role.md (`neighbourhood`), data-model.md (Migration) |
| FR-006 | D1; contracts/mcp-role.md (Descriptions), plus the docs list below |
| FR-008 | untouched `place`/`DepthRefusal` logic; the depth check order of [M1a contract](../2286-orchestrator-bots-m1-depth/contracts/mcp-depth.md) stays |
| FR-009 | test table below |
| FR-010 | D3 (no change to `recorded`/`implicit`), D7 (same entries, two more fields) |

## Callers of session creation

Every caller passes a `Standing`; all are `worker` this milestone. App paths build `Standing::worker(depth of the location)` in `catalog.rs` from the location (`default` is 0, a worktree its stored or derived depth), which is also where an old record's missing depth is computed at load.

| Caller | Path | FR |
|---|---|---|
| `daemon/src/mcp/tools.rs:2578` (`ops::create_session_with_prompt`) | agent: depth the M1a check computed | FR-002 |
| `daemon/src/ops.rs:778, 786, 1104`, `state.rs:5251, 6895, 6908, 6929`, `server.rs:1848` | app and client API | FR-004 |
| `daemon/src/runs.rs:478` (`ops::create_session_with_prompt`) | run started by the daemon, not by an agent | FR-004 |
| `daemon/src/orchestrator/ws.rs:1006` (`.create_session`) | orchestrator socket (user-side) | FR-004 |

A caller not on this list fails to compile (the parameter is required), so none is missed.

## Test strategy

| Requirement | Layer | Test |
|---|---|---|
| Role stored on a link, kept on rewrite | core unit, `worktree_parent.rs` | `record` with a placement stores `Worker`; `backfill`, `retire` and a rename keep role and depth |
| Old record without role loads | core unit, `store.rs` and `worktree.rs` | JSON of a `ParentLink` with a depth and no role loads, reports `worker`, round trips with both |
| Old session record loads | core unit, `store.rs` | a `StoredSession` JSON with neither field loads as `worker`, depth from location |
| Role has two values, no `Role::of` | core unit, `depth.rs` | serde of `Role` is `coordinator`/`worker`; the three `Role::of` tests and the three-label test are deleted |
| Forgotten or reconciled worktree drops its role entry | core unit, `worktree_parent.rs` | `retire`, `forget` and `reconcile` prune `worktree_roles` |
| Unlinked worktree has a role record | core unit, `worktree_parent.rs` | `record(.., None)` writes `worktree_roles`; `forget` removes it; `neighbourhood` result for the link-less case unchanged (`recorded`, `implicit`) |
| FR-009 refusal plus report | daemon integration, `tests/mcp/mcp_depth_limit.rs` | chain `default` to A to B up to max 3, refusal at the limit, then `neighbourhood` at each level reports stored depth and `worker` |
| A passed role is ignored | daemon integration, new `tests/mcp/mcp_stored_role.rs` | `create_worktree` and `create_session` with and without `role: "coordinator"`, `depth: 9`: identical results and identical records; no error |
| Coordinator caller creates a worker | daemon integration, same file | the caller's session record is written with `"role": "coordinator"` (JSON load path); its created worktree and session report `worker` |
| Caller and rows report own role | daemon integration, `mcp_stored_role.rs` | top-level `session` and each `sessions` row carry the stored role and depth; a coordinator caller in a worker worktree reports `coordinator` for `session`, `worker` for `worktree` |
| Max change does not move roles | daemon integration, same file | lower `session.max_depth` live; stored roles and depths unchanged in `neighbourhood` |
| Old data in the daemon | daemon integration | a workspace with a link (depth, no role) and a session record (neither) reports `worker` |
| End to end | e2e `tokens/mcp_depth.rs` (from #2605) | role assertions rewritten to the stored value |

## Project Structure

### Documentation (this feature)

```text
specs/2414-stored-role-and-depth/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/mcp-role.md
└── tasks.md             # tasks unit
```

### Source Code (repository root)

```text
crates/micold-core/src/
├── depth.rs             # Role { Coordinator, Worker }; Standing; Role::of removed
├── worktree.rs          # ParentLink.role
├── worktree_parent.rs   # Placement carries Standing; record, retire, forget, reconcile take the roles map and prune it; backfill; views; neighbourhood
├── store.rs             # StoredSession.role/depth; worktree_roles map
├── session.rs           # Session carries Standing
└── mcp/tools.rs         # descriptions: coordinator|worker, stored, not settable
crates/micold-daemon/src/
├── catalog.rs           # create_session* take Standing; edit_worktree_parents also hands out worktree_roles
├── ops.rs               # create paths pass Standing
├── session_records.rs   # keeps the fields on save and load
├── runs.rs, server.rs, state.rs, orchestrator/ws.rs   # pass Standing (table above)
└── mcp/tools.rs         # neighbourhood from stored values; caller_standing
crates/micold-daemon/tests/mcp/   # mcp_depth_limit.rs, mcp_worktree_parent_neighbourhood.rs, mcp_stored_role.rs
docs/user-guide/agent-tools.md
.claude/skills/orchestrator-bot/SKILL.md
```

**Structure Decision**: extend the existing M1a modules; no new crate or module except one test file.

## Complexity Tracking

No violations.
