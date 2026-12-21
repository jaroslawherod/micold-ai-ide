# Research: Default session renames and deletes worktrees through the tool server

Feature #2327. Every finding below was read from the repository on 2026-12-10; nothing here needs
an outside source.

## R1: Where the refusal lives

- **Decision**: Remove the one match arm in `crates/micold-core/src/mcp/policy.rs` `decide` that
  refuses `Operation::RenameWorktree` and `Operation::DeleteWorktree` when `caller.is_default()`,
  and the `PRINCIPLE_III` message constant it uses. Nothing else in the daemon refuses a Default
  caller these two tools.
- **Rationale**: `decide` is the single policy table (feature 034, data-model TM7). Both handlers
  in `crates/micold-daemon/src/mcp/tools.rs` (`delete_worktree`, `rename_worktree`) reach it
  through `policy_for` / `check_policy` after scope resolution. With the arm gone:
  - `DeleteWorktree` falls through to the existing arm that returns
    `PolicyDecision::Confirm(ConfirmedOp::DeleteWorktree { stop_sessions, delete_branch })`,
    so the delete dialog applies unchanged (FR-001, FR-003).
  - `RenameWorktree` falls through to `_ => PolicyDecision::Proceed`, as it does for a worktree
    caller today: no dialog (FR-002, Clarifications Q2).
- **Alternatives considered**: a Default-only `Confirm` for rename (rejected: Clarifications Q2,
  out of scope); a parent-based restriction for a Default caller (rejected: FR-016,
  Clarifications Q1); keeping the arm behind a setting (rejected: the constitution amendment is
  the switch, and a setting adds a state nobody asked for).

## R2: Guards that must keep holding (FR-004, FR-005)

- **Decision**: No change to the guards; they are not in the removed arm.
- **Rationale**, by guard, from `tools.rs`:
  - `default` target: both handlers reject `WorktreeRef::Default` with `invalid_input` before
    scope and policy.
  - Empty name: `parse_call` trims and rejects an empty `display_name`; `ops::rename_worktree`
    maps `RenameFailure::Invalid` to `invalid_input`.
  - Not found / other project: `scope_of(..).worktree(..)` and the `project.worktrees` lookup run
    before policy; a Default caller's scope is the whole project (`Scope`, spec 1945 FR-001), so
    another project's worktree stays `not_found`.
  - Live sessions: `delete_worktree` checks `worktree_live_sessions` after policy and before
    `ask_user`, so the conflict is returned without a dialog (FR-005).
  - Self-deletion: `policy::is_self_targeted` matches only `SessionLocation::Worktree(mine)`, so
    it is `false` for a Default caller; the deferred "session ends" path never runs for it.
- **Alternatives considered**: none; the order of checks is the contract (034
  `contracts/mcp-tools.md`, *Order of checks*) and stays as is.

## R3: The confirmation dialog for a Default caller

- **Decision**: No change. `ask_user` builds `ConfirmRequest` with `caller` (the session id) and
  `caller_label` (the session's display title) and the worktree loss summary; a window places the
  caller by its catalog entry, where a Default session has no worktree, so it reads as the project
  folder (`default`). `self_targeted` is `false` (R2).
- **Rationale**: The dialog already handles a Default caller for `stop_session`,
  `delete_session` and `interrupt_session` (test `a_default_session_stops_itself_and_touches_no_worktree`).
  The spec's edge case needs no new wire field.
- **Alternatives considered**: adding a caller-location field to `ServerMsg::ConfirmationRequested`
  (rejected: a protocol change with a schema-hash bump for information the window already has).

## R4: Audit log (FR-008)

- **Decision**: No change. `tools.rs` writes one audit line per mutating tool call, whatever its
  outcome (FR-018 of feature 034), from the caller and `Operation::audit_target`; the caller's
  location does not gate it. One integration test in `crates/micold-daemon/tests/mcp_audit_log.rs`
  (its `fixture(caller)` and `audit_lines(caller)` helpers) asserts the audit line of a Default
  caller's allowed delete and of its rename.
- **Alternatives considered**: none.

## R5: Tests that encode the old rule (FR-015)

- **Decision**: Rewrite or replace these, so none expects a Default caller to be refused:
  - `crates/micold-core/tests/mcp_policy.rs`: module doc (lines 4–10), U106
    `a_default_caller_is_refused_rename_worktree_and_a_worktree_caller_may_rename`, U107
    `a_default_caller_is_refused_delete_worktree_before_any_confirmation`,
    `the_default_refusal_names_rename_and_delete_and_not_create` (line 117), and the FR-015a
    comments at lines 150, 269, 527.
  - `crates/micold-core/tests/mcp_tools_catalog.rs`:
    `only_rename_and_delete_worktree_say_a_default_session_is_refused` (line 95), which asserts the
    catalog descriptions in `crates/micold-core/src/mcp/tools.rs` (lines 824, 842) say a Default
    session is refused. Both descriptions lose that clause (plan D1b); the test is replaced by one
    asserting no description says so.
  - `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs`: `a_default_session_is_refused_rename_worktree`,
    A18 `a_default_session_is_refused_delete_worktree`, and the module doc's `FR-015a`.
  - `crates/micold-daemon/tests/mcp/mcp_create_worktree.rs`:
    `a_default_session_is_still_refused_rename_after_creating` (and U219's doc at line 396 if it
    restates the ban).
- **Rationale**: FR-015, and Principle I: the new unit and integration tests are written first and
  fail against the current `decide`.

## R6: Integration test home (FR-014)

- **Decision**: Add the Default-caller integration tests to
  `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs`. Its `Fixture` already has worktrees
  `b`, `c`, `d`, a Default caller `ROOT`, live sessions in `b`, `answering_window` and
  `fake_window` / `next_prompt`, and the two-callers test
  `of_two_agents_deleting_one_worktree_the_second_is_not_found` to mirror with two Default
  callers. The fixture already holds two Default sessions, `ROOT` (1, Claude Code) and
  `DEFAULT_SHELL` (31, idle shell), so the two-Default-callers test needs no fixture change.
- **Rationale**: These tests run the real tool server over TCP with a real git repository
  (Principle I e2e clause: the real daemon path, no stub for the component under test), which is
  what the isolation & lifecycle gate asks.
- **Alternatives considered**: a new test file (rejected: duplicates the fixture, which
  `mise run duplication` budgets).

## R7: Constitution, history, templates, guide (FR-009 to FR-013)

- **Decision**:
  - `.specify/memory/constitution.md`: rewrite Principle III's exception bullet to cover create,
    rename and delete through the tool server only; keep "MUST NOT ... by any other means" and
    "MUST NOT modify a worktree in any other way"; replace the rationale sentence "Renaming and
    removing stay forbidden ..." with the new rationale; extend the Isolation & lifecycle gate to
    name the tool-server rename and delete; version `3.0.0` → `3.1.0`, Last Amended `2026-12-10`
    (the date the change lands).
  - `.specify/memory/constitution-history.md`: add a `## 3.1.0 (<date>)` entry in the format of
    the latest one (`## 3.0.0 (2026-12-09)`, placed after it at the end of the file, as 3.0.0
    was), listing the amended principle, the gate and every dependent file checked.
  - `.specify/templates/plan-template.md` line 48: the Principle III check does not restate the
    Default exception; checked, no edit needed unless the gate wording requires it. Other
    templates: none restate it.
  - `docs/user-guide/agent-tools.md` lines 146–151: replace "It cannot rename or delete a
    worktree ... refused with that reason" with: it can rename and delete worktrees, delete
    asks you first, as for any worktree deletion.
- **Rationale**: SC-004. Historic spec artifacts (`specs/034-*`, `specs/010-root-dir-session/*`)
  record past decisions and are not edited; this feature's `contracts/` states the new rule.
- **Alternatives considered**: MAJOR bump (rejected: Governance calls a material expansion of
  existing guidance MINOR; the 1.7.0 create exception set the precedent).
