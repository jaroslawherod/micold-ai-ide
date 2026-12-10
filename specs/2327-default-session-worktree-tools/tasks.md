# Tasks: Default session renames and deletes worktrees through the tool server

**Input**: Design documents from `specs/2327-default-session-worktree-tools/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/default-worktree-tools.md,
quickstart.md

**Tests**: MANDATORY (Constitution Principle I). Every test task below is written first and must
fail against today's `decide` before the implementation task that makes it pass.

**Organization**: by user story. The single production change, removing the Default arm of
`policy::decide`, is split by tool so each story goes red then green on its own: US1 removes
`DeleteWorktree` from the arm, US2 removes the rest of the arm and the `PRINCIPLE_III` constant.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1, US2, US3 from spec.md

## Path Conventions

Rust workspace: `crates/micold-core/` (policy, tool catalog), `crates/micold-daemon/` (tool-server
handlers and integration tests), `.specify/memory/` (constitution), `docs/user-guide/`.

Test commands (plan.md *Technical Context*):

- core: `mise run test-core`
- tool server: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp <filter>`
- audit: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_audit_log`

---

## Phase 1: Setup

**Purpose**: confirm the baseline the tests replace.

- [X] T001 Run `mise run test-core` and `scripts/build-lock.sh cargo test -p micold-daemon --test mcp a_default_session` and confirm they pass today, including `a_default_session_is_refused_rename_worktree` and `a_default_session_is_refused_delete_worktree` in `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs` (the tests this feature replaces)

---

## Phase 2: Foundational

No foundational tasks: the feature adds no type, wire field, stored record or fixture (data-model.md).
The integration `Fixture` in `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs` already has
worktrees `b`, `c`, `d` (parent `b`), with session records only: a test that needs a live session starts one with `f.start(..)` under `#[cfg(unix)]`, as `delete_worktree_with_live_sessions_and_no_stop_sessions_is_a_conflict_naming_them` does with `IN_C`. The fixture also has two Default sessions, `ROOT` and `DEFAULT_SHELL`.

---

## Phase 3: User Story 1 - An orchestrator in the Default session cleans up finished worktrees (Priority: P1) 🎯 MVP

**Goal**: a Default session's `delete_worktree` goes through the same checks, the same delete dialog
and the same removal as a worktree caller's (FR-001, FR-003, FR-004, FR-005, FR-008, FR-016).

**Independent Test**: from `ROOT`, `delete_worktree` on `d` with the window allowing removes it; with
the window declining or absent, `d` is untouched.

### Tests for User Story 1 (MANDATORY — Constitution Principle I) ⚠️

- [X] T002 [US1] In `crates/micold-core/tests/mcp_policy.rs`, replace U107 (a Default caller's `delete_worktree` is refused) with U107′: for a Default caller and each of the four `stop_sessions`/`delete_branch` combinations, `decide(.., Operation::DeleteWorktree { .. }, ..)` is `PolicyDecision::Confirm(ConfirmedOp::DeleteWorktree { stop_sessions, delete_branch })` with both flags carried, equal to a `Worktree(_)` caller's decision, and no `Refuse` message contains "Principle III". In `the_default_refusal_names_rename_and_delete_and_not_create`, drop the delete assertion only (the rename half stays until T013)
- [X] T003 [US1] In `crates/micold-core/tests/mcp_policy.rs`, extend the U108-style check (the loop near line 150 asserting "every other operation stays available to a Default session") so that for every operation other than `RenameWorktree` and `DeleteWorktree`, a Default caller's decision equals a `Worktree(_)` caller's for the session operations and is `Proceed` for `create_worktree` (FR-007). This passes today and must keep passing
- [X] T004 [US1] In `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs`, replace `a_default_session_is_refused_delete_worktree` with `a_default_session_deletes_a_worktree_the_user_allows`: `ROOT` calls `delete_worktree` for `d`, the window allows → success, `d`'s folder is gone, `d` is gone from the worktree catalog every window sees, its branch is deleted, exactly one prompt was shown (US1 s1, FR-001). Extract the body into a helper taking the target worktree, so T005 reuses it. Reword the comments that cite FR-015a's ban on delete (the one above the replaced test, near line 1012)
- [X] T005 [US1] In `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs`, add `a_default_session_deletes_a_worktree_with_no_recorded_parent`: the test adds a worktree with `add_worktree` and calls no `record_worktree_parent` for it, then runs T004's helper against it → the same dialog and removal on allow (US1 s5, FR-016)
- [X] T006 [US1] In `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs`, add `a_default_sessions_delete_declined_or_unanswered_leaves_the_worktree`: `ROOT` deletes `d` with the window declining → `refused_by_policy` (declined by the user), `d`'s folder, catalog entry and branch untouched; with no window → `needs_confirmation`, `d` untouched (US1 s2, FR-003)
- [X] T007 [US1] In `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs`, add `a_default_session_is_held_by_the_live_session_guard` under `#[cfg(unix)]`: the test starts `IN_C` with `f.start(IN_C)` (as `delete_worktree_with_live_sessions_and_no_stop_sessions_is_a_conflict_naming_them` does), then `ROOT` deletes `c` without `stop_sessions` → `conflict` naming `IN_C`, no prompt counted, `c` untouched; with `stop_sessions: true` and the window allowing → `IN_C` is stopped, then `c` is removed, as for a worktree caller (US1 s3, FR-004, FR-005)
- [X] T008 [US1] In `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs`, add `a_default_session_cannot_delete_default`: `ROOT` deletes `default` → `invalid_input` ("cannot be deleted"), no prompt counted, nothing changes (US1 s4, FR-004)
- [X] T009 [US1] In `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs`, add `two_default_sessions_deleting_one_worktree_remove_it_once`: `ROOT` and `DEFAULT_SHELL` both call `delete_worktree` for `d`; the first answer allows → one removal, the other request fails with `not_found` and its pending dialog is withdrawn; no other worktree is removed (spec edge case, FR-014)
- [X] T010 [P] [US1] In `crates/micold-daemon/tests/mcp_audit_log.rs`, add a test that a Default caller (`default`'s session, `sibling(caller, ROOT)`) writes exactly one audit line for an allowed `delete_worktree` and one for a declined one, each naming the caller and the target worktree, as for a worktree caller (FR-008)
- [X] T011 [US1] Run `mise run test-core` and `scripts/build-lock.sh cargo test -p micold-daemon --test mcp default` and `--test mcp_audit_log`: confirm T002 and T004–T010's allow/decline paths fail with the Principle III `refused_by_policy` (T007 fails too: in the daemon's `delete_worktree`, `policy_for` runs before the live-session check. Only T003 and T008 may already pass: the `default` guard comes before policy)

### Implementation for User Story 1

- [X] T012 [US1] In `crates/micold-core/src/mcp/policy.rs`, narrow the Default arm of `decide` (near line 146) from `Operation::RenameWorktree { .. } | Operation::DeleteWorktree { .. } if caller.is_default()` to `Operation::RenameWorktree { .. } if caller.is_default()`, so a Default caller's delete reaches the existing `Confirm(DeleteWorktree{..})` arm; no other arm and no arm order changes. In `crates/micold-daemon/src/mcp/tools.rs`, drop "Principle III for a Default caller, FR-015a;" from the `delete_worktree` doc comment (near line 1035). Re-run T011's commands: all US1 tests pass

**Checkpoint**: a Default session deletes worktrees through the tool server with the dialog; rename is still refused.

---

## Phase 4: User Story 2 - The Default session renames a worktree (Priority: P2)

**Goal**: a Default session's `rename_worktree` proceeds without a dialog under the same checks as a
worktree caller's, and nothing in the code or the tool catalog says a Default session is refused
(FR-002, FR-004, FR-006, FR-015).

**Independent Test**: from `ROOT`, `rename_worktree` on `b` succeeds, no prompt is shown, the display
name changes and the folder and branch do not.

### Tests for User Story 2 (MANDATORY — Constitution Principle I) ⚠️

- [X] T013 [US2] In `crates/micold-core/tests/mcp_policy.rs`, replace U106 (a Default caller's `rename_worktree` is refused) with U106′: a Default caller's `decide(.., Operation::RenameWorktree { .. }, ..)` is `PolicyDecision::Proceed`, equal to a `Worktree(_)` caller's; delete what is left of `the_default_refusal_names_rename_and_delete_and_not_create` (folded into U106′/U107′: a Default caller gets no refusal for create, rename or delete); reword the comments that cite FR-015a's ban (module doc line 6, lines 150, 269 and 527) to say a Default caller is restricted by no worktree operation of the tool server
- [X] T014 [P] [US2] In `crates/micold-core/tests/mcp_tools_catalog.rs`, replace `only_rename_and_delete_worktree_say_a_default_session_is_refused` with `no_tool_description_says_a_default_session_is_refused`: no description in the `tools/list` catalog contains "(Default) is refused" (FR-006)
- [X] T015 [P] [US2] In `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs`, replace `a_default_session_is_refused_rename_worktree` with `a_default_session_renames_a_worktree_without_a_dialog`: `ROOT` renames `b` → success, no prompt counted, the catalog every window sees shows the new display name, `b`'s folder and branch unchanged; then `ROOT` renames `default`, and `b` with an empty and a whitespace-only `display_name` → `invalid_input` each, no prompt, nothing changes (US2 s1–s2, FR-002, FR-004). Reword the comment above the replaced test (near line 410) and the module doc's FR-015a reference (line 1) so neither says a Default caller may not rename or delete
- [X] T016 [P] [US2] In `crates/micold-daemon/tests/mcp/mcp_create_worktree.rs`, replace `a_default_session_is_still_refused_rename_after_creating` with `a_default_session_renames_the_worktree_it_created`: the Default session creates a worktree, then renames it → success, new display name, folder and branch unchanged. Reword the comments that say a Default session may only create (near lines 396–397 and 440–441)
- [X] T017 [US2] In `crates/micold-daemon/tests/mcp_audit_log.rs`, add a test that a Default caller writes exactly one audit line for a successful `rename_worktree`, naming the caller and the target worktree (FR-008)
- [X] T018 [US2] Run `mise run test-core`, `scripts/build-lock.sh cargo test -p micold-daemon --test mcp default` and `--test mcp_audit_log`: confirm T013, T015, T016 and T017 fail with the Principle III `refused_by_policy` and T014 fails on the `rename_worktree` and `delete_worktree` descriptions

### Implementation for User Story 2

- [X] T019 [US2] In `crates/micold-core/src/mcp/policy.rs`, delete the remaining Default arm of `decide` and the `PRINCIPLE_III` constant with its doc comment (near line 104); reword the doc comments that state the old ban: the module doc (line 1, FR-015a), `Caller::location` (line 23, "`Default` ... is what FR-015a restricts") and `decide` (near line 131, "(FR-015a), then ..."), so none says a Default caller is refused a worktree operation
- [X] T020 [P] [US2] In `crates/micold-core/src/mcp/tools.rs`, drop "A session running in the project root (Default) is refused." from the `rename_worktree` description (near line 824) and "; a session running in the project root (Default) is refused" from the `delete_worktree` description (near line 842); the rest of each description and both input schemas stay unchanged
- [X] T021 [P] [US2] In `crates/micold-daemon/src/mcp/tools.rs`, change "then policy (FR-015a)" to "then policy" in the `rename_worktree` doc comment (near line 1780) and the `create_worktree` literal-branch doc comment (near line 1500), and make no code change in that file
- [X] T022 [US2] Re-run T018's commands: all pass. Then `grep -rn "(Default) is refused" crates` returns nothing, `grep -rn "Principle III" crates/micold-core/src/mcp crates/micold-daemon/src/mcp` finds no refusal message, and `grep -rn "is_refused_rename\|is_refused_delete\|still_refused_rename" crates` finds no test, and `grep -rn "FR-015a" crates` finds no comment saying a Default caller may not rename or delete (FR-015)

**Checkpoint**: both tools work for a Default caller; no test expects the old refusal.

---

## Phase 5: User Story 3 - The rules say what the tools do (Priority: P3)

**Goal**: the constitution, its history, the gate, the templates and the user guide state the rule
the tool server now applies (FR-009 to FR-013).

**Independent Test**: quickstart.md *Text checks* return the expected hits and no-hits.

### Tests for User Story 3 (MANDATORY — Constitution Principle I) ⚠️

- [ ] T023 [US3] Run the four commands of quickstart.md *Text checks* and confirm they fail today: no `3.1.0` in `.specify/memory/constitution.md` or `.specify/memory/constitution-history.md`; hits for "the tool server included" / "Renaming and removing stay forbidden" in the constitution, for "(Default) is refused" in `crates` (none after T022), and for "refused with that reason" in `docs/user-guide/agent-tools.md`

### Implementation for User Story 3

- [ ] T024 [US3] In `.specify/memory/constitution.md`: reconcile the base rule (lines 60–61, "A Default session MUST NOT create, modify, or remove any git worktree") with the exception so it defers to it (e.g. "except as the next bullet allows"); rewrite Principle III's Default exception bullet (lines 62–69) to the text of plan.md *D4* (a Default session MAY create, rename and delete a worktree through `create_worktree`, `rename_worktree`, `delete_worktree`; MUST NOT create, rename or remove one by any other means, naming a `git worktree` command, a script, a file operation; MUST NOT modify a worktree in any other way); replace the rationale sentence "Renaming and removing stay forbidden ..." near line 84 with plan.md *D4*'s rationale (the tool server keeps the lifecycle inside the application, where the deletion dialog lets the user approve each removal); extend the Isolation & lifecycle gate to name "the project-root (Default) session exception, including creating, renaming and deleting worktrees through the tool server" as covered by integration tests; set the version line to `3.1.0` and Last Amended to `2026-12-10` (FR-009, FR-010, FR-011)
- [ ] T025 [US3] Check `.specify/templates/plan-template.md` (line 48, the Principle III check) and `grep -rn -i "default" .specify/templates/` for any restatement of Principle III's Default exception; edit only a restatement that contradicts the amended text, and note the result for T026's entry (FR-012)
- [ ] T026 [US3] In `.specify/memory/constitution-history.md`, append a `## 3.1.0 (2026-12-10)` Sync Impact Report after the `## 3.0.0 (2026-12-09)` entry, in its format: version change 3.0.0 → 3.1.0 (MINOR, material expansion of existing guidance), the amended Principle III and Isolation & lifecycle gate, and every dependent file checked with its result (`.specify/templates/plan-template.md`, the other `.specify/templates/*` files, `docs/user-guide/agent-tools.md`, `crates/micold-core/src/mcp/policy.rs`, `crates/micold-core/src/mcp/tools.rs`) (FR-010)
- [ ] T027 [P] [US3] In `docs/user-guide/agent-tools.md` (lines 145–150), replace "It cannot rename or delete a worktree: ... refused with that reason." with: a session in the project folder can also rename and delete worktrees; a rename takes effect at once, and a deletion asks you first in the app, as any worktree deletion does, and is refused while the worktree has running sessions unless the assistant asks to stop them. Keep "It can still list everything and create, start, stop and delete sessions" (FR-013)
- [ ] T028 [US3] Re-run quickstart.md *Text checks*: `3.1.0` is found in both constitution files and the other three commands return no hits (SC-004)

**Checkpoint**: code, constitution and guide agree.

---

## Phase 6: Polish & Cross-Cutting Concerns

These tasks change no code; the close unit does them in the close PR.

- [ ] T029 Run quickstart.md *Automated* in full and record the result in `specs/2327-default-session-worktree-tools/quickstart.md` or the close PR

---

## Dependencies & Execution Order

### Phase Dependencies

- Setup (T001) → US1 → US2 → US3 → Polish.
- US2 depends on US1: both edit the same arm of `decide` and the same test files.
- US3 depends on US2 only for T023/T028's `crates` grep; T024–T027 could start after Setup.

### User Story Dependencies

- **US1 (P1)**: none beyond Setup.
- **US2 (P2)**: after US1 (T012 narrows the arm US2 deletes).
- **US3 (P3)**: independent text, checked after US2.

### Within Each User Story

- Tests first, confirmed failing (T011, T018, T023), then implementation, then green.
- Tasks in the same file run in order (T002 → T003; T004 → T009).

### Parallel Opportunities

- T010 (audit test) beside T004–T009 (lifecycle tests).
- T014, T015, T016 in different files; T020 and T021 in different files.
- T027 beside T024–T026.

---

## Parallel Example: User Story 2

```bash
# Tests in three files at once:
Task: "T014 replace the catalog test in crates/micold-core/tests/mcp_tools_catalog.rs"
Task: "T015 Default rename integration test in crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs"
Task: "T016 rename-after-create test in crates/micold-daemon/tests/mcp/mcp_create_worktree.rs"
# Then the two description and doc-comment edits at once:
Task: "T020 tool descriptions in crates/micold-core/src/mcp/tools.rs"
Task: "T021 doc comment in crates/micold-daemon/src/mcp/tools.rs"
```

---

## Implementation Strategy

### MVP First

US1 alone already delivers the issue's goal (a supervisor cleans up its worktrees). The plan ships
all three stories in one milestone so no merged commit has code and constitution disagreeing
(plan.md *Milestone shape*).

### Incremental Delivery

Inside the milestone: US1 red → green, US2 red → green, US3 text, then `mise run gate`.

---

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Default session renames and deletes worktrees through the tool server 🎯 MVP

- **Tasks**: T001–T028
- **Deliverable**: on `main`, a session in the project root can rename a worktree with `rename_worktree` and delete one with `delete_worktree` after the user approves the dialog, and the constitution (3.1.0) and user guide say so
- **Satisfies**: US1 acceptance scenarios 1–5; US2 acceptance scenarios 1–2; US3 acceptance scenarios 1–3; FR-001 to FR-016
- **Verify**: quickstart.md *Automated* (`mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon --test mcp default`; `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_audit_log`) and *Text checks*
- **Depends on**: —
- **Tier**: full

Polish (T029) changes no code and is left to the close unit.

---

## Notes

- Constitution and code change land in the same PR (plan.md *Milestone shape*).
- No input schema, protocol message, storage or client change: a diff touching one is out of scope.
- Historic spec artifacts (`specs/034-*`, `specs/010-root-dir-session/*`) are not edited (research R7).
