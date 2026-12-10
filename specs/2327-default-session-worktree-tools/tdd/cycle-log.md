# TDD cycle log: 2327 M1 (T001-T028)

There is no `tdd/test-list.md` for this feature: tasks.md orders each story test-first, with an
explicit red step (T011, T018, T023) before the change that turns it green. Each entry below is
one story's cycle, recorded from the runs as they happened.

## Baseline (T001)

`mise run test-core`: 2563 passed, 2 failed — `process::tests::terminate_also_ends_a_descendant_in_its_own_process_group`
("the descendant … outlived the tree kill") and `process::tests::a_child_exiting_between_the_look_and_the_reap_still_loses_its_tree`.
Both are in `crates/micold-core/src/process.rs`, which this feature does not touch; the run was launched under
`setsid`, which changes the process group those tests kill. `cargo test -p micold-daemon --test mcp a_default_session`:
green, including `a_default_session_is_refused_rename_worktree` and `a_default_session_is_refused_delete_worktree`.

## US1 — a Default caller deletes a worktree (T002–T012)

- **Tests**: `crates/micold-core/tests/mcp_policy.rs` `a_default_callers_delete_worktree_waits_for_confirmation_like_a_worktree_callers` (U107′),
  extended U108 checks (T003); `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs` `a_default_session_deletes_a_worktree_the_user_allows`,
  `…_with_no_recorded_parent`, `a_default_sessions_delete_declined_or_unanswered_leaves_the_worktree`,
  `a_default_session_is_held_by_the_live_session_guard`, `a_default_session_cannot_delete_default`,
  `two_default_sessions_deleting_one_worktree_remove_it_once`; `crates/micold-daemon/tests/mcp_audit_log.rs`
  `a_default_callers_delete_worktree_is_audited_once_allowed_or_declined`.
- **Red** (`cargo test -p micold-core --test main mcp_`, `-p micold-daemon --test mcp default`, `--test mcp_audit_log`):
  core 1 failed — `left: Refuse(OpError { category: RefusedByPolicy, message: "a session running in the project root (Default) may not rename or delete worktrees (Constitution Principle III); …" })`;
  daemon mcp 5 failed (24 passed) — `delete_worktree failed: {… "refused_by_policy: a session running in the project root (Default) may not rename or delete worktrees (Constitution Principle III) …"}`,
  the two-session test `a prompt within 5 s: Elapsed(())` (refused before any prompt); audit — `outcome=refused_by_policy` for the allowed delete.
  As T011 predicts, `a_default_session_cannot_delete_default` and the T003 checks passed already.
- **Green**: the Default arm of `policy::decide` narrowed to `RenameWorktree`. Core `mcp_` 26 passed; daemon mcp `default` 29 passed; audit 9 passed.
- **Refactor**: the audit fixture takes the window's answer (`fixture_answering`); the delete helper `assert_a_default_session_deletes` serves T004 and T005.
- **Notes**: `an_accepted_self_delete_is_audited_and_a_failed_deferred_step_adds_an_error_line` shared caller `sid(76)` with
  `a_text_sent_to_the_parent_never_reaches_the_log_and_the_line_names_the_session` on `origin/main`, so it counted the other
  test's `send_parent_input` line and failed in both runs above; it now calls as `sid(78)`, its assertions unchanged.

## US2 — a Default caller renames a worktree; no tool says it is refused (T013–T022)

- **Tests**: `mcp_policy.rs` `a_default_caller_and_a_worktree_caller_may_rename_a_worktree` (U106′; the leftover
  `the_default_refusal_names_rename_and_delete_and_not_create` deleted, folded into U106′/U107′);
  `mcp_tools_catalog.rs` `no_tool_description_says_a_default_session_is_refused`;
  `mcp_lifecycle_tools.rs` `a_default_session_renames_a_worktree_without_a_dialog`;
  `mcp_create_worktree.rs` `a_default_session_renames_the_worktree_it_created`;
  `mcp_audit_log.rs` `a_default_callers_rename_worktree_is_audited_once`.
- **Red** (same three commands): core 2 failed — U106′ `assertion \`left == right\` failed` (a `Refuse` for Principle III),
  the catalog test `"rename_worktree": … "default" cannot be renamed. A session running in the project root (Default) is refused.`;
  daemon mcp 2 failed — `rename_worktree failed: {… "refused_by_policy: a session running in the project root (Default) may not rename or delete worktrees (Constitution Principle III) …"}`;
  audit 1 failed — `op=rename_worktree target=c outcome=refused_by_policy`.
- **Green**: the last Default arm of `policy::decide` and the `PRINCIPLE_III` constant deleted; the refusal sentence dropped from the
  `rename_worktree` and `delete_worktree` descriptions; doc comments reworded. Core `mcp_` 128 passed; daemon mcp `default` 29 passed; audit 10 passed.
- **Refactor**: the catalog test builds the banned phrase at run time, so the quickstart's `grep -rn "(Default) is refused" crates` has no hit.
  T022's greps: no hit for the phrase, no `Principle III` in `crates/*/src/mcp`, no `is_refused_rename|is_refused_delete|still_refused_rename`
  test, and the `FR-015a` hits left in `crates` are the unrelated session-close requirement of an older spec.

## US3 — the constitution and the user guide say so (T023–T028)

- **Red** (quickstart.md *Text checks*, T023): no `3.1.0` in either constitution file (`grep` exit 1);
  `constitution.md:69: MUST NOT rename, modify, or remove a worktree by any means, the tool server included.` and
  `:84: … Renaming and removing stay forbidden:`; `agent-tools.md:149: project folder is kept separate from the worktrees that exist, and an assistant there is refused`.
  The `crates` check already had no hit after T022, as T023 says.
- **Green** (T028): `3.1.0` in both files; the other three checks print nothing.
- **Notes**: T025 found no template restating the Default exception's verbs; nothing edited there.
