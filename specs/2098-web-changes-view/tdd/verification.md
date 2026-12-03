---
feature: 2098-web-changes-view
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against (no preset or override present)
verified_at: 6a2455664 # first audit at 67b759531 (PRs #2103, #2109, #2110, #2116); re-audit of T038-T044 on 6a2455664 plus the uncommitted close-unit working tree
test_list: absent # tdd/test-list.md was never written; behaviors derived from cycle-log.md rows plus unlogged fix commits
behaviors: 33
proven: 3
likely: 5
test_after: 22
no_test: 1
not_applicable: 2
high_smells: 0 # catalogue HIGH smells; the HIGH findings below come from the rubric's FAIL conditions
high_findings: 2 # open after re-audit: F1, F2 (was 5; F3, F4, F5 cleared)
criteria_total: 13 # the 13 acceptance scenarios of US1-US3
criteria_covered: 13 # each has at least one test
criteria_end_to_end: 8 # 5 are covered only by unit or mock-API tests, or by CI-only e2e
mutation_score: "first audit: 6 of 12 deliberate mutants caught (50%), hand-picked sample, NOT a tool score. Re-audit: mutants not re-run (skipped by request); the 5 survivors targeted by T039-T042 are claimed caught by the cycle log, unverified here"
mutants_survived: 1 # R3 (F11) still open; 5 closed on the cycle log's word, plus 1 residual unobservable (useChanges.ts:129)
suite: "re-audit: client jest tests/changes 45 passed; daemon lib change_reads 28 passed; orchestrator ws_changes 2 passed; no failures. First audit, targeted, not workspace: daemon lib change_reads 27 passed; daemon test change_reads 3 passed; orchestrator ws_changes 2 passed; core review::git 6 passed; client jest 586 passed; protocol jest 159 passed (about 4 s); no failure attributable to the feature"
---

# TDD Verification: Web client: check a repository's git changes (#2098)

**Verdict: FAIL (unchanged after re-audit).** Still decisive: F1, 22 of 33 behaviors have no recorded red, and T045 is open. The close unit cleared F3, F4 and F5 and left F2 declined; see "Re-audit" below. Original text follows. 22 of 33 behaviors have no recorded red (tests written with the code, which the cycle log admits), against a `tasks.md` header that makes "each test task precedes the implementation and must be seen failing first" mandatory. Four more FAIL conditions stand on their own: an untested source change, surviving mutants in behaviors marked done, tasks that claim tests that do not exist, and acceptance criteria whose only end-to-end test is CI-only and root-only.

Not independent in one respect: nothing here was written by this session; the audit read every cited file cold. Findings from Phase 4 were produced by running mutants myself, not delegated.

BLOCKED was considered and rejected: the rubric lists "no test list" as BLOCKED, but `cycle-log.md` carries per-behavior red evidence for three of four milestones and the suite runs, so grading was possible. The missing list is itself finding F6.

## Test-first evidence

No `test-list.md` exists, so behavior ids are the cycle-log rows (M1a rows 1-10, M2 rows 14-22, M3 rows 25-33) plus three behaviors with no row (M1b 11-13, and two unlogged M2 fixes 23-24). History is squashed for M1b and M3 (branch commits are not in the repository), so ordering is checkable only for M1a and M2.

| # | Behavior | Class | Evidence |
|---|---|---|---|
| 1 | `ahead_behind` ahead/behind/both/equal | TEST_AFTER | log "not recorded: written with the code"; `d9aa6373c` adds `review/git.rs` source and tests together |
| 2 | No-commit repo vs empty tree | TEST_AFTER | same commit, no red |
| 3 | Postcard round trip, protocol 91 | TEST_AFTER | same commit, no red |
| 4 | `list_changes` mapping, sort, cap, base kinds, SC-003 | TEST_AFTER | `change_reads.rs` +902 lines, source and tests in `d9aa6373c`, no red |
| 5 | `file_diff` kinds, force_large, rename, odd paths | TEST_AFTER | same |
| 6 | Daemon dispatch of `ChangeList`/`ChangeDiff` | TEST_AFTER | `tests/change_reads.rs` and `server.rs` in `d9aa6373c`, no red |
| 7 | Docs note | NOT_APPLICABLE | docs only |
| 8 | Forced diff over frame budget refused (review A F1) | PROVEN | red recorded (budget stubbed to 0); test and source both in `dd7425ec1`. The red is a stub, not absent code |
| 9 | Ignored FIFO / large ignored file not read (review A F2) | PROVEN | red recorded (`Timeout`); test and source both in `dd7425ec1` |
| 10 | Symlink/submodule diff stronger assertions (review A F4) | NOT_APPLICABLE | characterization; `dd7425ec1` replaced `is_ok()` with content assertions, a strengthening |
| 11 | Client-API request/answer JSON, classification (T013) | TEST_AFTER | no cycle-log section for M1b at all; `82fe5b354` is a squash |
| 12 | Orchestrator relay over a real socket (T015) | TEST_AFTER | same |
| 13 | `packages/protocol` mock and real API (T018) | TEST_AFTER | same |
| 14 | File rows, counts, marks, keyboard | TEST_AFTER | `bdfdbd44b` tests and code together, "not recorded" |
| 15 | List state machine, header, PR badges | TEST_AFTER | same |
| 16 | Changes action on location rows | TEST_AFTER | same |
| 17 | Diff rendering, too-large hold-back | TEST_AFTER | same |
| 18 | Select loads diff, late answer dropped, show anyway | TEST_AFTER | same |
| 19 | en+pl keys, plural `changes.omitted` | TEST_AFTER | same |
| 20 | Stack e2e (T031) | TEST_AFTER | "never run locally; CI only"; no red possible |
| 21 | Switcher closes Changes view (review A3) | PROVEN | red recorded (1 failed, 4 passed); test and fix both in `134fc2bd1` |
| 22 | Listbox/option roles, one tab stop (review A2) | TEST_AFTER | log "not recorded: test added with the change" |
| 23 | Enter/Space picks the focused row | TEST_AFTER | `b6064b6cf` test and fix together; no cycle-log row at all |
| 24 | `aria-selected` on rows | NO_TEST | `e72d48efa` is a one-line source change in `ChangedFileList.tsx:43` with no test; nothing under `apps/client/tests` mentions `aria-selected`. Only the CI-only e2e reads it |
| 25 | Refresh re-reads list, header, diff; dropped file | TEST_AFTER | `ChangesViewRefresh.test.tsx` written with code in `6039b54b7`, which is not in this repository |
| 26 | Offline stale, per-reason messages, standard refusal | TEST_AFTER | same |
| 27 | M3 en+pl keys | TEST_AFTER | same |
| 28 | Refresh keeps Show anyway (A F1) | LIKELY | red recorded (`[false, true, false]`); squash `67b759531` cannot show order |
| 29 | Refresh re-reads PR/CI badge (A F2) | LIKELY | same |
| 30 | Timed-out Refresh keeps last list (A F3) | LIKELY | same |
| 31 | Open diff marked stale offline (A F4) | LIKELY | same |
| 32 | Stack writes `daemon.pid`; optional daemon (B F2) | LIKELY | red recorded against the pre-M3 script; squashed |
| 33 | Stack e2e US3 (T036) | TEST_AFTER | CI only |

Cycle log versus history: no contradiction found for M1a and M2 (the log says tests and code shared a commit, and they did). The M3 section cites `6039b54b7`, which does not exist here, so its ordering claims cannot be verified. M1b is absent from the log.

Existing tests changed by the feature: no weakening. Removed assertions over `d9aa6373c`..`67b759531` for the feature's files are (a) `dd7425ec1` replacing `assert!(file_diff_at(..).is_ok())` at two sites with content assertions (stronger); (b) `67b759531` changing two expected strings in `ChangesView.test.tsx` (`:78`, `:125`) when per-reason messages replaced the generic ones (a real behavior change, same specificity); (c) protocol-version constants 90 to 91 in `protocol_roundtrip.rs` and `schema_hash.rs` (the bump itself). No `#[ignore]`, `.skip`, `xit`, `it.todo`, config exclusion, or lowered threshold was added in any #2098 commit.

`tasks.md` against evidence: all 37 tasks are ticked `[X]`. No list exists to compare behavior states against, so completion claims for T015, T018, T021 and T027 are checked in F5 instead; T031 and T036 are ticked although the e2e has never run locally.

## Re-audit of T038-T044 (working tree on 6a2455664, close unit)

Read cold; the client and daemon sets above were re-run and are green. Mutants were not re-run, so "red" below is the cycle log's claim (`tdd/cycle-log.md` "Close") checked against what the test asserts today.

| Task | Finding | Result | Basis |
|---|---|---|---|
| T038 | F2 | Open, declined. Rationale is plausible, not a fix | `ChangedFileList.test.tsx` runs under the native `jest-expo` project (`jest.config.js:44-48`, tsx), where `Pressable` folds `aria-selected` into `accessibilityState`; the test asserts that (`:46`) and cannot see the prop. Deleting `ChangedFileList.tsx:43` still passes every unit test. Only CI-only e2e (`changes.spec.ts:104,106`) reads the DOM attribute. Not independently verified that the fold happens |
| T039 | F3 (M2) | Closed | `ChangesViewRefresh.test.tsx:173-203` resolves an older list answer (`lists[0]`) after the location changed and asserts it is not shown (`stale.ts` absent, `x.ts`/`y.ts` shown). Note: the task text said "after a Refresh"; the test supersedes via location change because Refresh is disabled while reading. The Refresh-supersedes-list path itself is untested, which is acceptable since it is unreachable from the UI |
| T040 | F3 (M5, M6) | Closed, with a residue | Same test asserts the late diff answer is dropped, selection and diff note cleared. Log: `:97`, `:130`, `:135` deletions fail it; `:134` judged equivalent (the next `load` bumps `listToken`), `:129` unobservable (selection state is not asserted after the rerender). One test carries three behaviors (list drop, diff drop, reset), a MED-level smell, not HIGH |
| T041 | F3 (M4) | Closed | `:205-224` asserts the exact `fileDiff` call sequence `[big,false],[big,true],[b,false],[big,false],[big,false]`; with `useChanges.ts:142` removed the last entry would be `true`. Assertion pins values, not truthiness |
| T042 | F4 | Closed | `change_reads.rs:923-936` derives over/under from `MAX_FRAME_LENGTH / 2` and the per-line wire weight, not from `DIFF_WIRE_BUDGET`, so a doubled or halved budget fails on one side; the under-budget answer is postcard-encoded and bounded by `MAX_FRAME_LENGTH` (new dev-dependency `postcard`, `Cargo.toml:76`). The old test `:907-920` remains, redundant but harmless |
| T043 | F5, F7 | Partial, marked `[x]` | Delivered: `not_a_repository` at the relay (`ws_changes.rs:187-197`, red claimed by mapping to `git_failed`). Not delivered: `git_failed`, `timeout`, and the no-access user (US3 AC4). The close note explains why (no fault hook, single-user harness) but no open task carries the residue, so T051 was appended. The `ws_changes.rs` change also renumbers the offline loop ids (`8..108`), no assertion loosened |
| T044 | F5 | Closed by rewording | T006, T015, T018, T021, T027 now name tests that resolve: `a_repository_with_no_commit...` (`change_reads.rs:714`), `a_symlink_and_a_submodule_are_listed` (`:754`), `a_directory_that_is_not_a_repository_is_refused` (`:1040`), `mockProjects.test.ts`, `ChangesView.test.tsx:43,50` (root, unknown base), `DiffView.test.tsx:50,60-61`. SC-003 now says renames are compared from T047, matching `change_reads.rs:601`. Rewording is allowed by T044 but it lowers the claim rather than adding coverage |

Existing-test weakening in the close diff: none. The one changed assertion (`change_reads.rs:933-935`) replaces `is_ok()` with `unwrap()` plus a frame-size bound (stronger). No skip, exclusion or threshold change. Tasks versus evidence: T038 unticked and declined (consistent); T039-T044 ticked, with T043 over-claimed as noted.

## Findings

Ordered by severity. IDs are the remediation references used in `tasks.md` Phase 8.

| # | Sev | Finding | Evidence |
|---|---|---|---|
| F1 | HIGH | 22 of 33 behaviors are TEST_AFTER. The feature's own `tasks.md` says tests "must be seen failing first"; the log records the opposite for every first-pass commit (`d9aa6373c`, `bdfdbd44b`, the M1b and M3 squashes). Review-round fixes were red-first, the first implementation never was | `tdd/cycle-log.md` rows 1-6, 14-20, 22, 25-27; `tasks.md:5` |
| F2 | HIGH (open, T038 declined) | NO_TEST: `aria-selected` was added after the fact with no test. A regression removing it passes the whole suite | `apps/client/src/components/ChangedFileList.tsx:43`, commit `e72d48efa`; `tests/changes/ChangedFileList.test.tsx` asserts only `accessibilityState.selected` (`:46`) |
| F3 | ~~HIGH~~ CLOSED by T039-T041 on re-audit (residue: `useChanges.ts:129`, `:134` judged unobservable/equivalent) | Four surviving mutants in `useChanges`, the state machine behind rows 15, 18, 25-31 (see Mutation results): a late list answer for a replaced read is not dropped (M2, `:97`); the forced flag is not reset on reselect, so a later Refresh sends `force_large` without the user asking, against FR-005 (M4, `:142`); the unmount/location-change token invalidation (M5, `:134-135`) and the reset of selection and diff on location change (M6, `:125-131`) are untested, although the spec's Concurrency edge case says two locations "read independently" | `apps/client/src/features/changes/useChanges.ts`; no test renders `ChangesView` with a changed `location` prop or resolves a superseded list read |
| F4 | ~~HIGH~~ CLOSED by T042 on re-audit | Surviving mutant in behavior 8 (marked done): `DIFF_WIRE_BUDGET` doubled to a full frame still passes. The test oversizes by 4.5x and 9x, so it pins "refuses something huge", not the budget. A diff just under a full frame, whose real encoding exceeds `MAX_FRAME_LENGTH` once overhead is counted, would drop the connection, which review A F1 was written to prevent | `crates/micold-daemon/src/change_reads.rs:231,265`; test at `:907-920` |
| F5 | ~~HIGH~~ CLOSED by T044 (rewording); the `git_failed`, `timeout` and no-access gap stays under F7 and T051 | `tasks.md` claims tests that do not exist (rubric: the list overstates coverage). T015 names "non-repo" and "a project the user cannot read is refused like other reads" in `ws_changes.rs`: neither is there (the file has these refusals: unknown location, foreign location, unknown project, `invalid_path`, `worktree_dir_gone`, plus offline); the M1b review's MINOR gap for `not_a_repository`/`git_failed`/timeout was left open. T021 claims a "no commits" header test: absent. T027 claims "long-line wrap": absent. T018 names `packages/protocol/tests/mock.test.ts`: the file is `mockProjects.test.ts`. T006 claims SC-003 equals `git status --porcelain=v1`: the test uses `git diff --name-only` plus `ls-files` | `tasks.md` T006, T015, T018, T021, T027; `crates/micold-daemon/tests/orchestrator/ws_changes.rs:127-205`; `apps/client/tests/changes/*` |
| F6 | MED | Evidence is incomplete: no `tdd/test-list.md`; no cycle-log section for M1b (T013-T019, 1845 lines changed); M3 cites commit `6039b54b7` that cannot be found; two M2 fix commits (`b6064b6cf`, `e72d48efa`) have no log row | `specs/2098-web-changes-view/tdd/` holds only `cycle-log.md` |
| F7 | MED | End-to-end gaps. The only browser-to-daemon test (`changes.spec.ts`) opens the project root, never a worktree, so worktree header, ahead/behind and the committed-change case from US1's independent test are not run through the UI. It is CI-only (`client-e2e-stack`), never run locally, and its CI result was not checkable here (GraphQL blocked). US3 AC4 (user without access refused) has only the classification test (`classify.rs`, both requests `Read`) and a mock-API UI string; no orchestrator test sends an unauthorised `list_changes`/`file_diff` | `apps/client/e2e/stack/changes.spec.ts:42-56`; traceability below |
| F8 | MED | SC-003 check skips renames and branches inside the test: the numstat loop `continue`s for the rename row, so a wrong added/removed count on a renamed file is never compared with git. The loop is guarded by a preceding unconditional path-set equality, so it cannot assert nothing, hence MED not HIGH | `crates/micold-daemon/src/change_reads.rs:593-617` |
| F9 | MED | The `packages/protocol` mock tests assert the mock's own fixture (`ahead: 2, behind: 1`, `lib/old.ts`, `90000` lines): a double returning what it was built to return. They have some value as a contract pin for the UI tests, but they would pass with a wrong feature | `packages/protocol/tests/mockProjects.test.ts` "mock changes (#2098)" block |
| F10 | MED | Refusal state of the header is asserted only as `getAllByTestId("review-failed").length > 0`; the reason text and the "exactly as the project view shows it" requirement (US1 AC2) are not checked. The same test also carries two behaviors | `apps/client/tests/changes/ChangesView.test.tsx:59-69` ("says PR status is off and shows a refused status read") |
| F11 | MED | Survivor R3: the pre-read size guard `exceeds_budget` can be disabled and every test still passes, because `wire_weight` refuses the same files after they are read into memory. The guard's purpose (not reading a huge file) is untested | `change_reads.rs:249,277-281` |
| F12 | MED | Real-clock assertions: SC-001 (`< 3 s`, `:789`) and SC-002 (`< 2 s`, `:898`) in unit tests, and a 50 ms polling sleep loop of up to 100 iterations in `ws_changes.rs:189-203`. They passed here (3.5 s total for the daemon lib set) but can flake on a loaded CI runner | `change_reads.rs:787-790,885-898`; `ws_changes.rs:190` |
| F13 | MED | Duplicated fixtures: `init`, `commit`, `write`, `git` are hand-rolled in `change_reads.rs:378-415`, again in `review/git.rs:1062-1078` (the `init` body is identical), while `crates/micold-daemon/tests/support/mcp.rs` already has `git`, `init_repo`, `add_worktree`. Unit tests in `src/` cannot import `tests/support`, so the fix is a shared helper, not a copy | `mise run duplication` budget |
| F14 | LOW | Unclear or misleading names and small noise: "holds back a too-large diff until asked, in Polish too" asserts no Polish (`DiffView.test.tsx:70`); `a_path_outside_the_change_set...` writes `fresh.txt` it never uses (`change_reads.rs:989`); `super::tests::hunks` self-path at `:958`; `tests/change_reads.rs` has its own `[[test]]` target while the profile says most daemon integration tests are modules of one `main` target (reason given in `drift-M1a.md`) | as cited |

Suite properties: isolation is good (tempdir fixtures, no shared state; the Rust daemon set runs in 3.5 s). Specificity is good in the Rust tests (message strings in assertions), weaker in the UI tests that match on `testID` and long literal strings. Refactor-insensitivity: the UI tests assert rendered text and `testID`, not hook internals, except `changesErrorKey` which is asserted directly (`ChangesViewRefresh.test.tsx:117`, acceptable, it is exported for that). Two non-feature observations from the suite runs: the first full client jest run had 1 failure under heavy machine load (a Rust build was compiling alongside; the test was not recorded and the next three runs passed), and a later run failed `tests/sidebar/latency.test.tsx` ("within 100 ms"), a timing test outside this feature. A third failure of `ChangesView.test.tsx` "drops a late answer" occurred only while my mutant M1 was applied by an overlapping run, so it says nothing about flakiness.

## Mutation results

Re-audit: not re-run. The table is the first audit's. Per the cycle log, M2, M4, M5 (`:135`), M6 (`:130`) and R4 are now caught; R3 is untouched (T049).

Tool: none. `cargo-mutants` and `cargo-llvm-cov` are not installed and `mise` is absent, so `mise run mutants-diff` and `mise run coverage-diff` did not run. Method: deliberate mutants, one at a time, each restored with `git checkout` and re-verified (suite green after: client jest 586/586, daemon lib `change_reads` 27/27, core `review::git` 6/6; `git status` clean). Sample: 12 mutants over 4 high-risk behaviors (header counts, binary/large classification, wire budget, client Refresh and diff state). This is a hand-picked sample and not exhaustive.

| Mutant | Behavior | Survived | Judgment |
|---|---|---|---|
| `useChanges.ts:82` late diff answer always applied | 18 | No | Caught by "drops a late answer for a deselected file" |
| `useChanges.ts:97` list answer applied even when superseded (M2) | 15, 25 | **Yes** | Real gap: nothing resolves an older list read after a newer one. Part of F3 |
| `useChanges.ts:118` offline keeps list but `stale: false` (M3) | 26 | No | 3 tests failed |
| `useChanges.ts:142` `forced` flag not reset in `select` (M4) | 18, 28 | **Yes** | Real: a Refresh after reselecting forces a large diff nobody asked for (FR-005). F3 |
| `useChanges.ts:134-135` effect cleanup no longer invalidates tokens (M5) | 15, 18 | **Yes** | Real: an answer from a left location can land in the new one. F3 |
| `useChanges.ts:129-131` effect no longer resets selection, diff, dropped on location change (M6) | 15 | **Yes** | Real: spec Concurrency edge case, no test changes `location`. F3 |
| `change_reads.rs:187-188` ahead and behind swapped | 4 | No | Caught by `a_worktree_lists_committed...` (1 ahead, 0 behind) |
| `change_reads.rs:326` `binary` inverted | 4 | No | 2 tests failed |
| `change_reads.rs:249` pre-read guard disabled (R3) | 8 | **Yes** | Wire result identical, only memory use differs. F11, not equivalent but unobservable |
| `change_reads.rs:265` wire budget doubled (R4) | 8 | **Yes** | Budget value unpinned. F4 |
| `change_reads.rs:136` no-commit repo treated as worktree (R5) | 2, 4 | No | Caught by the no-commit test |
| `review/git.rs:584` `ahead_behind` returns `(behind, ahead)` | 1 | No | Caught by `ahead_behind_counts_commits_on_each_side...` |

Score on this sample: 6 caught, 6 survived. None of the survivors is an equivalent mutant, apart from R3, which is unobservable on the wire. Strongest area: the daemon's mapping and counting (every Rust mutant on list contents was caught). Weakest: the client's concurrency and Show-anyway state.

## Traceability

"End to end" means a test through the orchestrator or browser into a real daemon on a real fixture repository, not mocks at every boundary.

| Criterion | Tests | End to end |
|---|---|---|
| US1-1 rows, status, counts, untracked | `change_reads.rs::a_worktree_lists_committed...`; `ws_changes::a_worktrees_and_the_roots_changes...`; `ChangedFileList.test.tsx`; e2e root | Yes (daemon and orchestrator); UI via mock plus e2e root |
| US1-2 header, PR/CI badge, PR off, refusal | `ws_changes` (branch, base); `ChangesView.test.tsx:32-69` | Partial: badge and refusal are mock-API UI tests only (F10) |
| US1-3 project root vs HEAD | `change_reads.rs::the_project_root_lists...`; `ws_changes`; e2e `changes.spec.ts:80-82` | Yes |
| US1-4 no changes says so | `change_reads.rs::a_clean_worktree_has_no_rows`; `ChangesView.test.tsx` "No changes." | Partial: no e2e |
| US2-1 modified file diff, numbered hunks | `change_reads.rs::a_modified_file_maps...`; `DiffView.test.tsx`; `ws_changes`; e2e | Yes |
| US2-2 untracked file all added | `change_reads.rs::an_untracked_file...`; e2e notes.txt | Yes |
| US2-3 binary / non-UTF-8 marked | `change_reads.rs::binary_not_utf8...`; e2e logo.bin | Yes (binary); non-UTF-8 unit only |
| US2-4 too-large not rendered until asked | `change_reads.rs::a_too_large_diff_is_sent_only_when_forced`; `DiffView`/`ChangesView` tests | Partial: no e2e |
| US2-5 renamed file, both paths | `change_reads.rs::a_rename_diffs_against_the_old_path`; `ChangesView.test.tsx:97`; e2e row `old.ts → renamed.ts` | Partial: rename diff never opened in e2e |
| US3-1 Refresh re-reads, deselect note | `ChangesViewRefresh.test.tsx`; e2e `changes.spec.ts:123-126` | Yes for re-read; deselect note unit only |
| US3-2 offline, last list stale | `ChangesViewRefresh.test.tsx`; `ws_changes` (`daemon_unreachable`); e2e `:128-133` | Yes |
| US3-3 specific message per case | `ws_changes` (`worktree_dir_gone`, `invalid_path`, not_found); `tests/change_reads.rs`; `ChangesViewRefresh.test.tsx` per-reason | Partial: `not_a_repository`, `git_failed`, `timeout` not through the orchestrator (F5) |
| US3-4 user without access refused | `classify.rs` (both requests `Read`); `ChangesViewRefresh.test.tsx` mock `not_authorized` | **No orchestrator-level test** (F5, F7) |

Functional requirements and success criteria: FR-004a cap is covered by a unit test only (`more_than_the_cap...`); SC-001 and SC-002 are asserted in unit tests and in e2e (CI only); SC-004 by `tests/i18n/catalog.test.ts` parity; SC-005 by `reading_changes_leaves_the_tree_and_git_dir_byte_for_byte_unchanged`, which hashes the working tree and `.git`; SC-003 see F8.

Untested criteria: none outright, but US3-4 has no real-entry-point test and five criteria are partial. Tests tracing to nothing: none found (`home.test.tsx` switcher test traces to review finding A3, an undocumented requirement worth a spec line; the `change_ids` tests in `change_reads.rs` belong to #2061 M5e3 and were not graded).

## What was not audited

- Re-audit scope: only T038-T044 were re-read; F1, F6-F14, the traceability table and the other behaviors were not re-audited and carry the first audit's state. No mutants were run in the re-audit, and the cycle log's reds were not reproduced.
- Mutation was a 12-mutant hand-picked sample, not a tool run; no `cargo-mutants`, `mise run mutants-diff`, or Stryker equivalent for the TypeScript. `ChangedFileList.tsx`, `DiffView.tsx`, `LocationRow.tsx`, the protocol package, `directory.rs` and `ws.rs` received no mutants.
- Coverage: not run (`mise` and `cargo-llvm-cov` absent).
- The workspace suite (`mise run gate`, about 343 s per the profile) was not run; only the targeted sets listed in the frontmatter. The 35-target client architecture gates and clippy/fmt were not run.
- The stack e2e (`apps/client/e2e/stack/changes.spec.ts`) was not run: it needs the kind stack, a browser matrix and the orchestrator image. Its CI result, and the CI status of the four PRs, could not be read (the GitHub GraphQL route is blocked in this session).
- Quickstart sections A and B and the web diff-coverage 80 percent check, which `tasks.md` leaves to the close unit.
- Browser differences (Chromium, Firefox, Safari), keyboard use in real browsers and the narrow-viewport layout beyond what the e2e source says.
- The per-commit history of M1b and M3 (squashed; branch commits absent), so ordering there is unverified.
- Other `change_reads.rs` code from #2061 (`change_ids`), the `review_status` it reuses, and the `scripts/local-stack.sh` change beyond reading its test name.
- Performance and load behavior beyond the SC-001/SC-002 assertions already in the tests.
- No secret was found in any file read.
