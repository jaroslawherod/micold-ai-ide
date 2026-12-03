# TDD cycle log — #2098 M1a

Cloud session: no mise, cargo-nextest missing; tests run with `scripts/build-lock.sh cargo test`.
M1a's tests and code went in one commit (d9aa6373c); no failing run was captured per behaviour, so
the rows for T001–T012 record that honestly. The review round 1 fixes were test-first and their
red runs were observed.

| Behaviour | Tasks | Red | Green | Notes |
|---|---|---|---|---|
| `ahead_behind` ahead, behind, both, equal | T001, T003 | not recorded: written with the code | `cargo test -p micold-core --all-targets` green | |
| No-commit repository lists staged and untracked files against the empty tree; diffs use it as old side | T002, T003 | not recorded | same run green | |
| Postcard round trip of the four new messages, protocol 91 | T004, T005 | not recorded | `protocol_roundtrip`, `schema_hash` green | |
| `list_changes` mapping, sort, 1000 cap, base kinds, fixtures against `git status` | T006, T007 | not recorded | `--lib change_reads` green | |
| `file_diff` kinds, force_large, rename, odd paths, symlink, submodule, outside change set | T008, T009 | not recorded | `--lib change_reads` green | |
| Daemon answers `ChangeList`/`ChangeDiff`; refusals carry the code as `detail` | T010, T011 | not recorded | `--test change_reads` 3 ok | test is in `tests/change_reads.rs`, see drift-M1a.md |
| Docs note | T012 | n/a | n/a | |
| A forced diff over the frame budget is refused `diff_too_large`, not sent (review A F1) | round 1 | `a_forced_diff_over_the_frame_budget_is_refused_not_sent` failed with the budget stubbed to 0 and no check in `file_diff_at` (the oversized diff was answered) | passes with the cap | real red |
| An ignored FIFO and a large ignored file are answered without being read (review A F2) | round 1 | `an_ignored_fifo_or_large_ignored_file_is_answered_without_reading_it` failed: `an ignored FIFO does not block the read: Timeout` | passes with `GitCli::diff_only` and the regular-file guard in `worktree_bytes` | real red |
| Symlink diff is the link target as an added line; submodule diff is its commit line (review A F4) | round 1 | n/a: stronger assertions on existing behaviour, passed at once | green | |
