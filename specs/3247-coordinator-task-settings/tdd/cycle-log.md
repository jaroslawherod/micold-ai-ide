# Cycle log: 3247

`T` below is `scripts/dev/build-lock.sh cargo test -p micold-core --test main coordination_settings`.

## 1. Resolver and coordinator settings (T001, T002)

- Red: `T` -> `error[E0432]: unresolved import micold_core::coordination::settings` (and `no method named own found for enum AutoFix`).
- Green: `T` -> `test result: ok. 7 passed; 0 failed`.

## 2. Approval per task and preview (T001 `mod approval`, T007)

- Red: `T` -> `error[E0432]: unresolved import micold_core::coordination::settings::approval`.
- Green: `T` -> `test result: ok. 16 passed; 0 failed`.

## 3. API (T008)

- Red: `T` -> `error[E0432]: unresolved imports ...messages::ApprovalChange, ...CoordinatorSettingChange, ...` and `no variant named SetCoordinatorSetting`.
- Green: `T` -> `test result: ok. 23 passed; 0 failed`.
- `mise run api-types` -> schema, TypeScript and vectors written.
- `mise run check` -> failed in `micold-orchestrator` (two matches over `RequestBody`). Both fixed; **not re-run**: free disk fell under 3 GB.

## 4. Client API of the approval (T011, T012)

- `npx jest packages/protocol` (in apps/client) with the mock filling settings -> 10 failed (board contract rows, coordinators save shape); tests adapted to the new save result and to mock-only `settings` -> `535 passed`.

## 5. Coordinator settings view (T011, T012)

- Red: `npx jest tests/features/coordination/settings.test` -> every case failed, `Unable to find an element with testID: coordinator-approval-default` / `desk-open-settings`.
- Green: same command -> `Tests: 14 passed, 14 total`; `npm run typecheck` clean.

## T012 follow-up: tests of the old place
- Red: 9 tests in coordinatorChoices, coordinatorModels and desk/autoFix looked for the worker line and switch in the details panel.
- Green: they open the settings view (31/31). e2e specs moved too (not run).

## T012: project added to a coordinator that merges without approval
- Red: 2 tests, no `approval-confirm` on the edit dialog's save.
- Green: owner gets the server's preview, confirms, and `confirmation_outdated` asks again; an operator reads `owner_only`.

## T011: the project's approval is the fallback
- Red: the switch-off dialog did not ask `previewApproval`; no fallback note or names of coordinators with their own.
- Green: the dialog shows the server's preview (13/13); `update_project` has no confirmation field, so the save is unchanged.

## T013: board, card and Needs-you follow the task's value in force
- Red: 3 tests; Approve and Withdraw followed the project's value, the board said nothing for a coordinator's own value.
- Green: `approvalFor`/`mergesUnapproved` in board.ts; board mark with source, card mark where a task differs (95/95 in the three files).

## T003/T004: the settings rows, `Loaded.settings` and the links of a task
- Red: `tests/orchestrator/settings.rs` did not compile (no `coordination::settings_store`, no `Loaded.settings`).
- Green: migration 0052, `settings_store.rs`, fixtures `v0052.sql`; `settings::`, `store_migrations::`, `auto_fix::`, `pr_monitors::` 103 passed, 1 ignored (SQLite; no PostgreSQL server here).

## T005, T006, T009, T010: the setting, its guard and its readers
- Red: `tests/orchestrator/settings*.rs` committed first (0ac5f13d8); they compiled and failed before T009 and T010.
- Green: 45 orchestrator settings tests passed at T009 (d59535a39). Per-behaviour red output was not kept (pod restarts).

## T014: end to end
- No red run observed: the Rust case (18f87f546) and `coordinator-settings.spec.ts` were written after the behaviour.
- Green: the 7 Chromium specs pass; they found Space not choosing a radio of `ChoiceGroup`, fixed in 69682dbd3.

## T016/T017: linked tasks, task overrides and the lift
- Red: `cargo test -p micold-core --test main coordination_settings` with stubs -> `25 passed; 19 failed`, all assertion panics. One batch, not one cycle per behavior.
- Green: same command -> `44 passed; 0 failed`; no refactor step. Clippy on `micold-core`, `mise run check`, fmt and the platform import check clean.

## T018-T020: the task's override in the orchestrator store
- Red: `cargo test -p micold-orchestrator --test orchestrator -- settings::overrides` with the `set_task_setting` stub -> `1 passed; 10 failed` (`not implemented: T020`; the 10,000-task budget passed). Run after the green step, by reverting `src`; one batch.
- Green: `-- settings::` 43 passed; `merge_gate`, `board::`, `store_migrations::`, `ws_board_contract` 191 passed, 1 ignored. Whole crate: 2 timing failures (`sc005_a_view_of_a_large_history_is_shown_in_time`, `what_happens_to_workers_on_one_daemon_...`), both passed when run alone.

## T021: the API of a task's setting
- No red run when written: a node restart cut the unit between the code and its tests (57698c124).
- Red, made afterwards with T021's source reverted (`git apply -R` of 57698c124's `src`): `-- settings::requests` -> `3 passed; 2 failed`, the two task-setting tests (`only_an_owner_chooses_the_approval_of_a_task`, `a_lift_is_confirmed_with_its_tasks_and_linked_rows_reach_a_subscriber`).  Both failed on `unknown_type`: "no request type 'set_task_setting'".
- Green: `-- settings::` 45 passed; `ws_board_contract` in the 274 targeted tests.

## T022/T023: the task's settings dialog
- Red: the 8 new tests of `settings.test.tsx` failed first (no Settings button, no `setTaskSetting`, no auto-fix mark).
- Green: `jest features/coordination tests/i18n` 48 suites, 818 passed; the review fix (dialog held by the board) has its own test.

## T024: end to end
- No red run observed: `settings_e2e.rs` and `coordinator-settings.spec.ts` were written after the behaviour.
- Green: `hold_and_first -- settings_e2e` 3 passed; the three Chromium specs 31 passed, 1 skipped; they found the lost focus of the auto-fix switch in the dialog, fixed.

## T026/T028: the pace per coordinator (core)
- Red: with stubs (`PaceInForce`, `parse`, the new fields unread, `is_due` capped at 24 hours), `cargo test -p micold-core --test main -- coordination_settings` -> `45 passed; 7 failed`; `--lib -- coordination::` -> `563 passed; 2 failed` (`auto_start_is_per_candidate`, `the_plan_wait_is_counted_...`). All assertion panics, one batch.
- Green: `cargo test -p micold-core --lib --test main -- coordination:: coordination_settings capacity_look` -> `566 passed` and `62 passed`; then `cargo test -p micold-core --all-targets` and clippy `-D warnings` clean. The orchestrator does not compile until T029.

## T027: the pace per coordinator (orchestrator)
- Red: against the stubs of bb58dae38, `cargo test -p micold-orchestrator --test orchestrator settings::` -> `45 passed; 12 failed`, all of `settings::pace`, each an assertion (no automatic start, `bounce_limit` at the project's 3, no reminder at 4 hours, rows without the four values, `set_coordinator_setting` answering `malformed` for `max_ci_bounces`). The limit, wait and reminder scenarios passed with the same values set project-wide, so their setup holds.

## T029: the pace per coordinator (orchestrator), green
- `cargo test -p micold-orchestrator --test orchestrator settings::` -> `57 passed`; `board:: ws_board_contract merge_gate store_migrations:: queue` -> `233 passed; 1 ignored`; `--test hold_and_first` -> `17 passed; 1 ignored`; core `--test main coordination_settings` -> `52 passed`; platform imports, `fmt --check` and `clippy --workspace --all-targets -D warnings` clean; protocol and client `typecheck` clean.
- Two test changes: `the_rows_carry_the_four_values_with_their_sources` waits for the feed, which can be one pass behind the last reply; core `the_rows_say_the_value_and_its_source` names the new fields.

## T030: the pace in the client
- Red: `jest features/coordination/settings.test.tsx projectKanbanGroup.test.tsx` -> `10 failed; 39 passed`, the 10 new tests, one batch.
- Green: the same -> `49 passed`; `jest features/coordination tests/i18n` 48 suites, 828 passed; `tsc --noEmit` (client and protocol) and `eslint` clean. `catalog.test.ts` rejected a second "Save" string, replaced by `settings.save`.
- End to end (mock export, Chromium): coordinator-settings, coordinator-auto-fix, coordinator-approval 35 passed, 1 skipped. The first run found the keyboard leaving a number's field on Enter (fixed: `keepFocusOnSubmit`), and the 390 px screenshots found the floating labels cut (fixed: the label wraps above the field).

## T031: the pace end to end, and the guide
- `cargo test -p micold-orchestrator --test hold_and_first settings_e2e` -> `4 passed` (auto-start for one of two coordinators; green on first run, T029 had the behaviour). `docs/user-guide/projects.md` is gone (#3288): the fallback note is in `coordinators.md`.
