# Orchestrator handover, #2903 (2026-12-29)

Branch `task-a7a32059`. Task details and unit state: `autopilot.yml` in this directory.

## Done
- Spec, clarify, plan and tasks, reviewed.
- M1 T001-T022 implemented and pushed; review fixes (`bd2875996`) and drift note (`b534cfdb1`) committed.
- Unit "Milestone M1 2903 part 7" (reviews) was still wrapping up when this was written.

## Left
1. Part 7 returns (check the ledger's `handover` and reviews).
2. Close unit: tasks `close.md`, `review.md`, `review-rounds.md`, `gate.md`, `pr.md` (`speckit-tdd-verify`); it opens the ONE pull request.
3. `report_pr`, then wait for CI. Never merge without the user's approval.
4. After a merge: handoff (issue close, `Tokens:` line, follow-ups), `report_done`.

## Constraints
- The user allowed all further subagents up to the open PR.
- No worktrees; `CARGO_BUILD_JOBS=4`; do not edit `capacity_changed`, `board_tick`, `emit_capacity_free`.
- Scoped gate: 5 core/daemon tests outside the diff fail in this pod (`terminal_history_store` mode 2700, `oom_tests`, `history_damaged` a24, `structured_session` forwards_subagent_text, `worktree_processes`), not compared with main; `client-test` passed 3523 tests but Jest did not exit. CI is the gate.
- Not done: quickstart part B (by hand on kind); Postgres run of the new `board_store.rs` query (CI).
- Print a status line at least every 10 minutes while waiting.
