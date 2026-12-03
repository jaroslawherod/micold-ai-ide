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

## M2 (web Changes view)

Cloud session, no mise. Tests run with `npm test` in `apps/client`. M2's tests and code went in one
commit (bdfdbd44b): no failing run was captured per behaviour, recorded as such below. Review fixes
were test-first where noted.

| Behaviour | Tasks | Red | Green | Notes |
|---|---|---|---|---|
| File rows: status, counts, marks, rename, omitted footer, keyboard | T020, T023 | not recorded: written with the code | `tests/changes/ChangedFileList.test.tsx` green | |
| List state machine, header, PR badges | T021, T024 | not recorded | `tests/changes/ChangesView.test.tsx` green | |
| Entry action on rows | T025, T026 | not recorded | `ChangesView.test.tsx` green | |
| Diff rendering, too-large hold-back | T027, T029 | not recorded | `tests/changes/DiffView.test.tsx` green | |
| Select loads diff, late answer dropped, show anyway, failure | T028, T030 | not recorded | `ChangesView.test.tsx` green | |
| en+pl keys, plural `changes.omitted` | T022 | not recorded | catalog parity test green | review A6 |
| Stack e2e | T031 | n/a | never run locally; CI `client-e2e-stack` | |
| Switcher (any route to a session) closes the Changes view (review A3) | fix | `closes the Changes view when the switcher opens a session` failed with the clearing effect removed (1 failed, 4 passed in `tests/navigation/home.test.tsx`) | passes with the effect | real red |
| Listbox/option roles and one roving tab stop (review A2) | fix | not recorded: test added with the change | `has one tab stop and is a listbox of options` green | |

## M3 (Refresh, stale and offline, per-reason failures)

Cloud session, no mise. Jest via `pnpm exec jest` in `apps/client`. The first M3 commit (6039b54b7)
wrote tests with the code; review-round fixes were test-first with red runs observed.

| Behaviour | Tasks | Red | Green | Notes |
|---|---|---|---|---|
| Refresh re-reads list, header, open diff; dropped file deselected with a note | T033, T035 | not recorded: written with the code | `ChangesViewRefresh.test.tsx` green | |
| Offline keeps last list stale; offline with no list; per-reason messages; standard refusal | T033, T035 | not recorded | same file green | |
| en+pl keys | T034 | not recorded | Polish test green | |
| Refresh keeps Show anyway (review A F1) | fix | failed: calls `[false, true, false]` | passes with the `forced` ref | real red |
| Refresh re-reads the PR/CI badge (review A F2) | fix | failed: review reads unchanged | passes with `generation` | real red |
| A timed-out Refresh keeps the last list beside the reason (review A F3) | fix | failed: list replaced by the failure | passes | real red |
| Open diff marked stale while offline (review A F4) | fix | failed: no `changes-diff-stale` | passes | real red |
| Stack writes `daemon.pid`; optional daemon keeps the stack up; default ends it (review B F2) | fix | against the pre-M3 script: `FAIL no daemon.pid` (both cases) | `scripts/tests/local-stack.test.sh` 0 FAIL | real red |
| Stack e2e US3 | T036 | n/a | CI `client-e2e-stack` only | |

## Close (TDD remediation, 2026-12-03)

| Task | Test | Red (mutant) | Green |
|---|---|---|---|
| T039, T040 | `ChangesViewRefresh.test.tsx` "drops a superseded list and diff answer and clears the selection when the location changes" | deleting `useChanges.ts:97` (list token check), `:130` (diff reset) or `:135` (diff token bump): 1 failed. `:134` alone is equivalent (the new load bumps the token); `:129` alone is not observable. | `pnpm exec jest tests/changes` 45/45 |
| T041 | "forgets Show anyway once another file was selected" | deleting `useChanges.ts:142`: 1 failed | 45/45 |
| T042 | `change_reads.rs` `a_forced_diff_is_refused_just_over_the_wire_budget_and_answered_just_under` | `DIFF_WIRE_BUDGET = MAX_FRAME_LENGTH` (doubling the budget): failed. The test computes the boundary from `MAX_FRAME_LENGTH`, not `DIFF_WIRE_BUDGET`, so the mutant is seen; the under-budget answer also postcard-encodes within `MAX_FRAME_LENGTH` | `cargo test -p micold-daemon --lib change_reads` 28/28 |
| T043 | `ws_changes.rs` `each_way_a_read_cannot_be_answered...` root with `.git` moved away refused `not_a_repository` | `change_reads.rs:62,115` mapped to `git_failed`: failed | `cargo test -p micold-daemon --test orchestrator ws_changes` 2/2 |
