# Implementation Plan: Worktree parent registration (MCP + sidebar) and supervisor support

**Branch**: `docs/1857_design-worktree-parent-registration-mcp-sidebar` | **Date**: 2026-11-13 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/1857-worktree-parent/spec.md`

## Summary

Record, for each worktree an agent creates, the worktree whose session created it, keyed on a stable
worktree id kept in the per-project state file. Surface it as `parent` / `parent_state` on the MCP
worktree and session rows, a `parent` filter on `list_worktrees`, and an optional `parent` argument
on `create_worktree`; show it in the sidebar as a label and a filter; and give the supervisor
(#1813, #1814, #1816) a rule to scope itself by it. Milestones: M1 MCP and persistence, M1b one
visibility filter for every tool (FR-015 to FR-017, scope checked in the daemon, no new cross-session
state), M2 sidebar UI, M3 supervisor integration. All four shipped; see tasks.md and autopilot.md.

## Technical Context

**Language/Version**: Rust (workspace edition as in `Cargo.toml`); shell for `scripts/autopilot`

**Primary Dependencies**: existing `micold-core` (store, mcp tool schemas), `micold-daemon` (catalog, mcp tools, ops), `micold-client` (iced sidebar); no new crates

**Storage**: per-project state file in `micold-core/src/store.rs` (sits beside `worktree_display_names`); additive, defaulted, skipped when empty, no schema bump (same pattern as spec 010 and the per-project split)

**Testing**: `cargo test` (core unit and daemon `tests/mcp_*.rs`), client sidebar tests, `scripts/tests/*.test.sh` for the supervisor rule fixtures; sandbox suite not needed

**Target Platform**: Linux, macOS, Windows (no path semantics added: ids and dir names only)

**Project Type**: desktop app with background daemon and MCP server

**Performance Goals**: listing adds one map lookup per worktree; reconcile is O(worktrees) on the existing catalog refresh

**Constraints**: local-first, additive on-disk change readable by older builds (unknown fields ignored); parent drives caller visibility (FR-015); no other permission changes (FR-012)

**Scale/Scope**: tens of worktrees per project

## Constitution Check

- [x] **I. Test-First**: tasks.md orders a failing test before each change; TDD plan derives the list.
- [x] **II. Multi-Session Support**: parent is per worktree, not per session; session rows only read it from their worktree; no cross-session state.
- [x] **III. Worktree Integration**: the feature is worktree-aware; the app records the link at create, no manual git step.
- [x] **IV. Local-First Storage**: only the local per-project state file changes; nothing leaves the device.
- [x] **V. Rust + iced**: `ParentRef` is an enum (`Default` | `Worktree(WorktreeId)`) with a `removed` flag; an unparented worktree is the absence of an entry, so "parent that is neither" is unrepresentable.
- [x] **VI. Cross-Platform Parity**: no OS-specific code.
- [x] **VII. Documentation**: M1 updates `docs/user-guide/agent-tools.md`, M2 `docs/user-guide/worktrees-and-sessions.md`, in the same change as the code.
- [x] **VIII. Reusable UI**: the label reuses the existing worktree tag chip and `TagFilter`; a new `Parent` variant, no feature-local widget.

Re-checked after Phase 1: still PASS. No Complexity Tracking entries.

## Project Structure

### Documentation (this feature)

```text
specs/1857-worktree-parent/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── mcp-parent.md
│   └── storage-parent.md
└── tasks.md
```

### Source Code (repository root)

```text
crates/micold-core/src/
├── worktree.rs        # WorktreeId, ParentRef, ParentState (new types)
├── store.rs           # worktree_ids, worktree_parents in the per-project state
└── mcp/tools.rs       # schema: parent input on create_worktree / list_worktrees; row fields
crates/micold-daemon/src/
├── catalog.rs         # reconcile: mint ids, tombstone links, resolve parent for snapshot
├── ops.rs             # create/delete hooks: record link, mint id, tombstone children
└── mcp/tools.rs       # create_worktree_row, list_worktrees, session_row, get_session
crates/micold-client/src/features/
├── sidebar.rs         # TagFilter::Parent, available_tag_filters, parent label
└── worktree.rs        # worktree_tags gains the parent tag
docs/user-guide/       # agent-tools.md, worktrees-and-sessions.md
.claude/skills/autopilot-supervisor/ and scripts/autopilot/ # M3: ownership rule, ledger field
```

**Structure Decision**: extend the existing core/daemon/client split; no new crate. Milestones:
**M1** (core, daemon, MCP, docs; US1, US2, US3, US5), **M2** (client sidebar; US4, blocked by M1),
**M3** (supervisor rule and ledger; blocked by M1; consumed by #1813, #1814, #1816).

## Complexity Tracking

None.

## BUG-2600: `adopt_worktree` (FR-018)

Milestone **M4**, tier full (wire protocol, stored state). Design, against the code at `04ee592`:

- **Rule** (`micold-core/src/worktree_parent.rs`): `adopt(ids, links, roles, dir, expected, choice, max)`
  over the two maps, pure. It refuses a live link, the worktree itself, a parent below it (walk up from
  the parent over live links) and a depth past `max` for the worktree or any live descendant; else it
  writes the link, keeps the child's id and role (taking it from `roles`), and shifts the stored depth of
  each live descendant. It returns the directories moved with their new depth. `record` reads the
  parent's depth again when it stores a new worktree, and the limit is checked again then.
- **Store** (`micold-daemon/src/catalog.rs`, beside `record_worktree_parent`): one method that applies the
  rule through `edit_worktree_parents` and the new depths to the `standing` of the sessions in the moved
  worktrees, in the same write. Check and write are one step under the state's lock. A failed write
  restores the maps, so memory and disk agree. `record_worktree_parent` is not reused: it mints a new
  child id, which would orphan the worktree's own children.
- **Tool** (`micold-core/src/mcp/tools.rs`): `Operation::AdoptWorktree { worktree, parent }`, in
  `CONFIRMING_TOOLS`.
- **Policy** (`micold-core/src/mcp/policy.rs`): `decide` refuses a caller whose location is not `Default`
  and otherwise always answers `Confirm(ConfirmedOp::AdoptWorktree { dir_name, parent })`, reading neither
  `access` nor the rules. The `agent_parent` role row does not apply: here the user chooses the parent.
- **Handler** (`micold-daemon/src/mcp/tools.rs`, after `rename_worktree`): checks, `ask_user`, the store
  step with the ids read for the prompt, `broadcast_catalog`, `worktree_row`.
- **Confirmation** (`micold-daemon/src/mcp/confirm.rs`): the target is `ConfirmTarget::Worktree`, so a
  deleted worktree ends the prompt (`target_gone`); a new `Binding::Adoption { worktree: WorktreeId,
  parent: ParentRef }` holds the identities, so a recreated name does not pass a follow-up.
- **Wire**: `ConfirmOperation` and `ConfirmedOp` stop being `Copy` (the variant holds the directory names
  and the parent's display name, and tells the project root from a worktree: `AdoptParent`).
  `PROTOCOL_VERSION` 127 -> 128, `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97: an orchestrator that does
  not know the variant drops the push, no window shows it, and the request expires unanswered.
  `PendingConfirmation.parent` is optional in the client API; `scripts/dev/api-types.sh` regenerates the
  schema, types and vectors.
- **Rejected**: automatic adoption at a restart (the user's order is required), a `parent` argument on
  `rename_worktree` (it does not confirm), and a sidebar action (no user asked for one).

**Constitution re-check** (against 4.3.0): PASS, given the amendment T051 carries.

- **I**: T042 and T043 fail before the code. **II**: the write is one step under the state's lock.
- **III**: Principle III listed the worktree tools a Default session may call and did not name this one.
  4.3.0 adds `adopt_worktree`, always after the user's confirmation. The owner approved the
  amendment on 2026-12-23 (`constitution-history.md`).
- **IV**: only the project's stored state changes. **V**: the operation, the binding and the refusals are
  enums. **VII**: T049. **VIII**: the prompt is the existing `ConfirmationHost`.

**Bugfix**: 2026-12-23 — [BUG-2600] Updated from bugfix patch
