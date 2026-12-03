# Tasks: Web client: check a repository's git changes

**Input**: `specs/2098-web-changes-view/` (spec.md, plan.md, research.md, data-model.md, contracts/changes-ws.md, quickstart.md)

**Tests**: mandatory (Constitution I). Each test task precedes the implementation it covers and must be seen failing first.

**Documentation**: the daemon request note (T012) ships with the requests in M1a; user-guide tasks T032 (list and diff, M2) and T037 (Refresh and offline, M3) ship with the behaviour they describe (Constitution VII).

**Format**: `[ID] [P?] [Story] Description` with exact file paths. `[P]` = different files, no dependency on an unfinished task.

## Phase 1: Core git reads and daemon wire types (M1a)

- [x] T001 [P] Test: `GitCli::ahead_behind` on fixture repos (ahead only, behind only, both, equal) in `crates/micold-core/src/review/git.rs` tests
- [x] T002 Test: no-commit fixture repo, `change_list` returns untracked plus staged files against the empty tree with base `head`, `file_diff` of a staged and of an untracked file uses the empty tree as old side, and the size lookup (`classify_all`) does not fail (R2b), in `crates/micold-core/src/review/git.rs` tests (after T001, same file)
- [x] T003 Add `GitCli::ahead_behind` (`git rev-list --left-right --count <default>...HEAD` via `run_read`), move `review_base` merge-base onto `run_read`, and handle an unborn HEAD (`rev-parse --verify HEAD`; empty-tree old side in `change_list`, `file_diff`, `classify_all`) in `crates/micold-core/src/review/git.rs` (makes T001, T002 pass)
- [x] T004 [P] Test: postcard round trip of `ClientMsg::{ChangeList, ChangeDiff}` and `OperationResult::{ChangeList, ChangeDiff}` with every `Base` and `FileDiff` kind, new variants appended last, protocol version 91, in `crates/micold-core/tests/protocol_roundtrip.rs`
- [x] T005 Add the wire types (ChangeList, ChangedFile, Base, FileDiff, Hunk, Line; data-model.md) and the four variants to `crates/micold-core/src/protocol/messages.rs`; bump `crates/micold-core/src/protocol/version.rs` 90 to 91 (makes T004 pass)

---

## Phase 2: User Story 1 - the change list, daemon side (P1, M1a)

- [x] T006 [US1] Test `change_reads::list_changes` on fixture repos in `crates/micold-daemon/src/change_reads.rs` tests: pure mapping (Added, Modified, Deleted, Renamed one to one, `ModeOnly` to `mode_only`, `Untracked` to `added`+`untracked:true`, sort by path, cap 1000 with `total`/`omitted`, base kinds); fixture with committed edit, uncommitted edit, untracked, renamed, deleted, binary: per-row counts equal `git diff --numstat <base>` (SC-003; renames compared from T047); project root; no commits; unknown base; paths with spaces and non-ASCII, a symlink and a submodule; a 500-changed-file fixture answered within 3 s (SC-001); refusals `not_a_repository`, `worktree_dir_gone`
- [x] T007 [US1] Implement `change_reads::list_changes` (worktree resolved from the daemon catalog by dir name, root when `None`; branch from catalog or `symbolic-ref`; both toggles on; one call for header and list; refusals `not_a_repository`, `git_failed`, `worktree_dir_gone`; `spawn_blocking`) in `crates/micold-daemon/src/change_reads.rs`; register the module in the daemon crate root (makes T006 pass)

---

## Phase 3: User Story 2 - one file's diff, daemon side (P1, M1a)

- [x] T008 [US2] Test `change_reads::file_diff` in `crates/micold-daemon/src/change_reads.rs` tests: mapping to `text`, `binary`, `not_utf8`, `mode_only`, `too_large{added,removed}`; `force_large` sends a large diff (SC-002: text diff under 2 s); rename diffs against `from`; modified, untracked, no-commit, space/non-ASCII path, symlink and submodule files; a path outside the change set gives `text` with no hunks; absolute and `..` paths refused `invalid_path`; SC-005: hash of the fixture's tree and `.git` equal before and after `list_changes` and `file_diff`
- [x] T009 [US2] Implement `change_reads::file_diff` over `GitCli::file_diff` in `crates/micold-daemon/src/change_reads.rs` (makes T008 pass)
- [x] T010 [P] Test: `ClientMsg::ChangeList` and `ChangeDiff` sent to the daemon server answer `OperationResult::ChangeList`/`ChangeDiff` and `Refused` errors carry the reason code as `detail`, in `crates/micold-daemon/tests/change_reads.rs` (socket-level, wired in `crates/micold-daemon/Cargo.toml`; see drift-M1a.md)
- [x] T011 Dispatch `ClientMsg::ChangeList` and `ClientMsg::ChangeDiff` beside `ReviewStatus` in `crates/micold-daemon/src/server.rs` (makes T010 pass)
- [x] T012 [P] Document the two requests and the 1000-file cap in `docs/daemon.md`

---

## Phase 4: Client API, relay and protocol package (M1b)

- [x] T013 [P] [US1] Test: client-API request/answer JSON for `list_changes` and `file_diff`, both classified Read, in `crates/micold-core/src/client_api/classify.rs` and `messages.rs` tests
- [x] T014 [US1] Add `RequestBody::{ListChanges, FileDiff}`, `ServerBody::{Changes, FileDiff}` to `crates/micold-core/src/client_api/messages.rs` and the `KINDS`/`READ` entries to `crates/micold-core/src/client_api/classify.rs` (makes T013 pass)
- [x] T015 [US1] Test over a real socket in `crates/micold-daemon/tests/orchestrator/ws_changes.rs` (new; register in `crates/micold-daemon/tests/orchestrator/main.rs`): `list_changes` and `file_diff` through the orchestrator on a fixture repo return the rows, header and hunks; location id split (`project#dir`, empty = root); refusals offline daemon (`daemon_unreachable`), unknown location (`not_found`), non-repo, removed worktree dir, `invalid_path` (non-repo added in the close unit); a project the user cannot read is not tested at the relay: the WS harness has a single user, as for `review_status`; the client's refusal text is tested in `ChangesViewRefresh.test.tsx`
- [x] T016 [US1] Relay `list_changes` and `file_diff` in `crates/micold-daemon/src/orchestrator/directory.rs` and `ws.rs`, mirroring `review_status`: split the location id, check it against the catalog, map offline/unknown/timeout to `daemon_unreachable`/`not_found`/`timeout` (makes T015 pass)
- [x] T017 Regenerate the client-API schema and types with `scripts/api-types.sh` into `packages/protocol/src/generated/client-api.ts`; `scripts/api-types.sh --check` clean
- [x] T018 [P] [US1] Test: `listChanges` and `fileDiff` on the mock API (fixture rows, root, text, binary, too_large then forced, refusals) and on `RealOrchestratorApi` (request shape, answer decoding, typed refusals) in `packages/protocol/tests/mockProjects.test.ts`, `packages/protocol/tests/api.test.ts` and `packages/protocol/tests/real/`
- [x] T019 [US1] Add `listChanges`, `fileDiff` and the `ChangeList`, `ChangedFile`, `ChangeBase`, `FileDiff`, `Hunk`, `DiffLine` types to `packages/protocol/src/api.ts`, `types.ts`, `mock/index.ts`, `mock/fixture.ts`, `real/RealOrchestratorApi.ts` (makes T018 pass)

---

## Phase 5: User Story 1 UI - header and file list (P1, M2)

- [x] T020 [P] [US1] Test: `ChangedFileList` renders status, +/- counts, untracked mark, renamed old and new path, binary/large mark; keyboard selection (arrow keys, Enter); selected row; omitted-count footer; in `apps/client/tests/changes/ChangedFileList.test.tsx`
- [x] T021 [P] [US1] Test: `useChanges` list state machine (loading, ready, empty, generic failure), header for worktree, root (no base, no ahead/behind) and unknown base (no commits is the daemon's `base: head`, tested in `change_reads.rs`); PR/CI badge via `useReviewStatus` incl. "PR status off" and refusal state; in `apps/client/tests/changes/ChangesView.test.tsx`
- [x] T022 [P] [US1] Add the list and diff `changes.*` keys (title, header labels, statuses, empty, loading, generic error, omitted note, diff notes) to `apps/client/src/i18n/en.json` and `pl.json` (the catalog key-parity test covers SC-004)
- [x] T023 [US1] Implement `apps/client/src/components/ChangedFileList.tsx` (typed props, themed) (makes T020 pass)
- [x] T024 [US1] Implement `apps/client/src/features/changes/useChanges.ts` (list state machine, request token) and the header and list parts of `apps/client/src/features/changes/ChangesView.tsx`, reusing `ReviewBadges` and `useReviewStatus` (makes T021 pass)
- [x] T025 [US1] Test: a "Changes" action on worktree rows and the root row opens the view in the right pane, in `apps/client/tests/changes/ChangesView.test.tsx`
- [x] T026 [US1] Add the action to `apps/client/src/components/LocationRow.tsx` and switch the pane in `apps/client/app/(app)/index.tsx` (makes T025 pass)

---

## Phase 6: User Story 2 UI - the diff (P1, M2)

- [x] T027 [P] [US2] Test: `DiffView` renders hunk headers, context/added/removed lines with old and new numbers, no-newline markers, binary and non-UTF-8 notes, too-large with a "show anyway" action (long lines wrap by style, not tested in jest); in `apps/client/tests/changes/DiffView.test.tsx`
- [x] T028 [P] [US2] Test: selecting a file loads its diff, a late answer for a deselected file is dropped, "show anyway" re-requests with `force_large`, a diff failure shows a message; in `apps/client/tests/changes/ChangesView.test.tsx`
- [x] T029 [US2] Implement `apps/client/src/components/DiffView.tsx` (typed props, themed) (makes T027 pass)
- [x] T030 [US2] Add selection and diff state to `apps/client/src/features/changes/useChanges.ts` and the diff pane to `ChangesView.tsx` (makes T028 pass)
- [x] T031 [P] [US1] Stack e2e `apps/client/e2e/stack/changes.spec.ts`: fixture worktree with committed, uncommitted, untracked, renamed, deleted and binary files; open Changes from the row; header, rows and the diff of a text, binary and untracked file; locale pl; keyboard only; narrow viewport; list within 3 s and diff within 2 s; Chromium, Firefox, WebKit
- [x] T032 [P] [US1] Write the user-guide section "Checking a repository's changes" (open from a location row, header, list, diff) in `docs/user-guide/web-client.md`

---

## Phase 7: User Story 3 - Refresh and failures (P2, M3)

- [x] T033 [P] [US3] Test: Refresh re-reads list, header and open diff; a selected file no longer changed is deselected with a note; `daemon_unreachable` keeps the last list marked stale with an offline message; `not_found`, `not_a_repository`, `worktree_dir_gone`, `git_failed`, `timeout` each show their own message; a user without project access sees the standard refusal; in `apps/client/tests/changes/ChangesViewRefresh.test.tsx`
- [x] T034 [P] [US3] Add the Refresh, stale, offline and one-per-refusal-reason `changes.*` keys to `apps/client/src/i18n/en.json` and `pl.json`
- [x] T035 [US3] Implement Refresh, stale list and failure messages in `apps/client/src/features/changes/useChanges.ts` and `ChangesView.tsx`, keying offline on code `daemon_unreachable` as `features/session/errors.ts` does (makes T033 pass)
- [x] T036 [US3] Extend `apps/client/e2e/stack/changes.spec.ts`: edit a file and Refresh, stop the daemon for the offline and stale state
- [x] T037 [P] [US3] Add Refresh and offline behaviour to the user-guide section in `docs/user-guide/web-client.md`

---

## Dependencies and order

- T003 before T007 and T009; T005 before T007, T009, T011; T014 before T016; T016 and T017 before T019; T019 before Phase 5.
- M1a = Phases 1 to 3, M1b = Phase 4, M2 = Phases 5 and 6, M3 = Phase 7. Each milestone needs the earlier ones merged.
- Within a phase a test task precedes the task it names; `[P]` tasks touch disjoint files.
- T036 follows T031 (same file); T037 follows T032 (same file).
- The quickstart §A and §B run and the web diff-coverage (80 percent) check are left to the close unit.

## Implementation Strategy

US1 and US2 are both P1; the backend ships first (M1a core and daemon, M1b relay and protocol package), then the view with list and diff (M2), then Refresh and failure handling (M3, P2).

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1a — Daemon answers change reads 🎯 MVP

- **Tasks**: T001–T012
- **Deliverable**: a daemon answers `ChangeList` and `ChangeDiff` requests (branch, base, ahead/behind, rows, hunks or typed markers) for a worktree or the project root, read-only, over protocol version 91.
- **Satisfies**: US1 acceptance scenarios 1–4 and US2 acceptance scenarios 1–5 (daemon side); FR-001 to FR-005, FR-004a; SC-001 to SC-003, SC-005
- **Verify**: `scripts/build-lock.sh cargo test -p micold-core --all-targets` and `scripts/build-lock.sh cargo test -p micold-daemon --lib change_reads` and `scripts/build-lock.sh cargo test -p micold-daemon --lib server` and `scripts/build-lock.sh cargo test -p micold-daemon --test change_reads` (quickstart §A steps 1 to 2)
- **Depends on**: —
- **Tier**: full

### M1b — Orchestrator relay and protocol package

- **Tasks**: T013–T019
- **Deliverable**: a signed-in client can send `list_changes` and `file_diff` to the orchestrator and get the owning daemon's answer or a typed refusal; `packages/protocol` exposes `listChanges` and `fileDiff` on the mock and real APIs.
- **Satisfies**: FR-006; SC-003
- **Verify**: `scripts/build-lock.sh cargo test -p micold-core --all-targets`; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_changes`; `pnpm --filter @micold/protocol test`; `scripts/api-types.sh --check` (quickstart §A steps 3 to 4)
- **Depends on**: M1a
- **Tier**: full

### M2 — Changes view: header, list and diff

- **Tasks**: T020–T032
- **Deliverable**: each worktree and project-root row has a Changes action that opens a view with header and PR/CI badge, file list and per-file diff, with loading, empty and error states, in English and Polish, keyboard operable.
- **Satisfies**: US1 acceptance scenarios 1–4, US2 acceptance scenarios 1–5; FR-007, FR-009; SC-001, SC-002, SC-004
- **Verify**: `pnpm --filter @micold/client test`; `mise run client-e2e-stack` (`changes.spec.ts`); quickstart §B steps 1 to 2
- **Depends on**: M1b
- **Tier**: full

### M3 — Refresh, offline and failure states

- **Tasks**: T033–T037
- **Deliverable**: a Refresh action re-reads list, header and open diff; an offline daemon keeps the last list marked stale; each refusal reason shows its own message, in English and Polish.
- **Satisfies**: US3 acceptance scenarios 1–4; FR-008, FR-009; SC-004
- **Verify**: `pnpm --filter @micold/client test`; `mise run client-e2e-stack` (`changes.spec.ts`); quickstart §B step 3
- **Depends on**: M2
- **Tier**: full

---

## Phase 8: TDD remediation (from `tdd/verification.md`, verdict FAIL)

The feature is not done until the HIGH items (T038 to T044) are cleared and `/speckit.tdd.verify` is re-run. Each task is test-first: write the test, run it, and see it fail against the unfixed code (for a missing test, against a one-line mutant of the source, restored afterwards) before it counts. Record each red in `tdd/cycle-log.md`.

- [ ] T038 [US1] F2: assert `aria-selected` on the selected and unselected rows in `apps/client/tests/changes/ChangedFileList.test.tsx` (next to `:46`); red by deleting `aria-selected={selected}` at `apps/client/src/components/ChangedFileList.tsx:43`. Done when `cd apps/client && pnpm exec jest tests/changes/ChangedFileList.test.tsx` passes and fails with the line removed.
- [x] T039 [US3] F3 (M2): in `apps/client/tests/changes/ChangesViewRefresh.test.tsx`, a test where a first list read resolves after a second (Refresh) one and the older answer is dropped; red by deleting the `listToken` check at `apps/client/src/features/changes/useChanges.ts:97`. Done when `pnpm exec jest tests/changes/ChangesViewRefresh.test.tsx` passes.
- [x] T040 [US3] F3 (M5, M6): a test that rerenders `ChangesView` with a different `location` while a diff and a list read are pending and a file is selected: the old answers are dropped and the selection, diff and note are cleared; red by removing the cleanup at `useChanges.ts:134-135` and the resets at `:129-131`, one at a time. Done when `pnpm exec jest tests/changes` passes.
- [x] T041 [US2] F3 (M4): a test that forces a large diff, selects another file, reselects the first, presses Refresh, and sees `forceLarge` not sent (FR-005); red by deleting `forced.current = undefined` at `useChanges.ts:142`. Done when `pnpm exec jest tests/changes/ChangesViewRefresh.test.tsx` passes.
- [x] T042 [US2] F4: in `crates/micold-daemon/src/change_reads.rs` tests, pin the wire budget: a forced diff weighing just over `DIFF_WIRE_BUDGET` is refused `diff_too_large`, one just under is answered, and the answer postcard-encodes within `MAX_FRAME_LENGTH`; red by doubling `DIFF_WIRE_BUDGET` at `:231`. Done when `scripts/build-lock.sh cargo test -p micold-daemon --lib change_reads` passes.
- [x] T043 [US3] F5, F7: in `crates/micold-daemon/tests/orchestrator/ws_changes.rs`, add `not_a_repository`, `git_failed` and `timeout` refusals and a `list_changes` and `file_diff` request from a user without access to the project (refused like `review_status`, US3 AC4). Done when `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_changes` passes.
- [x] T044 [US1] F5: either add the tests T021 and T027 and T006 claim (a "no commits" header in `ChangesView.test.tsx`, a long-line wrap case in `DiffView.test.tsx`, SC-003 against `git status --porcelain=v1` in `change_reads.rs`) or reword those tasks and T015 and T018 to what exists (`mockProjects.test.ts`, not `mock.test.ts`). Done when every test named in `tasks.md` T006, T015, T018, T021, T027 resolves with `grep -n` to a test that runs.
- [ ] T045 F1, F6: write `tdd/test-list.md` for the 33 behaviors in `tdd/verification.md`; add the missing M1b section and the two unlogged M2 fixes to `tdd/cycle-log.md`; for each TEST_AFTER behavior record a red by reverting its source hunk (not the test), the command, and the failing output. Done when `grep -c 'TEST_AFTER\|not recorded' tdd/cycle-log.md` is 0 and the list has a state for every behavior.
- [ ] T046 [US1] F7: extend `apps/client/e2e/stack/changes.spec.ts` with a worktree location that has a committed edit (branch, base and ahead/behind in the header, the rename's diff opened). Done when `mise run client-e2e-stack` passes for `changes.spec.ts`.
- [ ] T047 [US1] F8: compare the renamed row's counts with `git diff --numstat -M <base>` instead of `continue` at `change_reads.rs:605-607`. Done when `scripts/build-lock.sh cargo test -p micold-daemon --lib change_reads` passes and fails with the rename's `added` altered.
- [ ] T048 [US1] F10: assert the refusal reason text in the header's `review-failed` and that it matches the sidebar's wording, in `ChangesView.test.tsx:59-69`, split from the PR-off case. Done when `pnpm exec jest tests/changes/ChangesView.test.tsx` passes.
- [ ] T049 F11: a test that a forced diff of a file over `DIFF_WIRE_BUDGET` is refused without reading it (for instance a path whose read would fail), covering `change_reads.rs:249`. Done when the single test fails with the guard disabled.
- [ ] T050 F9, F12, F13, F14 (cleanup, after T038-T049): drop or narrow the mock-fixture assertions in `packages/protocol/tests/mockProjects.test.ts`; replace the polling sleep at `ws_changes.rs:189-203` with a wait on the condition; extract one git fixture helper shared by `change_reads.rs` and `review/git.rs` tests; fix the name at `DiffView.test.tsx:70` and the noise at `change_reads.rs:958,989`. Done when `mise run gate` and `mise run duplication` pass.
- [ ] T051 [US3] F5, F7 (residue of T043, found on re-audit): add orchestrator-level tests in `crates/micold-daemon/tests/orchestrator/ws_changes.rs` for `list_changes` and `file_diff` from a user without access to the project (refused like `review_status`, US3 AC4), and for `git_failed` and `timeout` (needs a fault hook or a daemon double). Done when `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_changes` passes and fails with the access check removed in `directory.rs`.

Close unit (2026-12-03): T039 (location-change test covers the superseded list answer: Refresh is disabled while a read is pending, so only a location change supersedes one), T040, T041 and T042 done test-first against the named mutants (see `tdd/cycle-log.md`, Close). T038 declined: React Native folds `aria-selected` into `accessibilityState`, so the jest renderer cannot tell the prop apart and the row's `accessibilityState.selected` is already asserted. T043 done in review round 1 of the close PR: `not_a_repository` at the relay, red by mapping it to `git_failed`; `git_failed` and `timeout` cannot be provoked at the relay without a fault hook, and a no-access user needs a multi-user harness, so those stay with the client tests. T044 done by rewording T006, T015, T018, T021 and T027 to the tests that exist. T045 to T050 are follow-ups in the ledger.
