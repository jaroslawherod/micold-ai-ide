# Tasks: Web client: check a repository's git changes

**Input**: `specs/2098-web-changes-view/` (spec.md, plan.md, research.md, data-model.md, contracts/changes-ws.md, quickstart.md)

**Tests**: mandatory (Constitution I). Each test task precedes the implementation it covers and must be seen failing first.

**Documentation**: user-guide task T036 ships with the Changes view in M2 (Constitution VII); the daemon request note (T022) ships with the requests in M1.

**Format**: `[ID] [P?] [Story] Description` with exact file paths. `[P]` = different files, no dependency on an unfinished task.

## Phase 1: Foundational (core git reads and wire types)

- [ ] T001 [P] Test: `GitCli::ahead_behind` on fixture repos (ahead only, behind only, both, equal) in `crates/micold-core/src/review/git.rs` tests
- [ ] T002 [P] Test: no-commit fixture repo, `change_list` returns untracked plus staged files against the empty tree with base `head`, `file_diff` of a staged and of an untracked file uses the empty tree as old side, and the size lookup (`classify_all`) does not fail (R2b), in `crates/micold-core/src/review/git.rs` tests
- [ ] T003 Add `GitCli::ahead_behind` (`git rev-list --left-right --count <default>...HEAD` via `run_read`), move `review_base` merge-base onto `run_read`, and handle an unborn HEAD (`rev-parse --verify HEAD`; empty-tree old side in `change_list`, `file_diff`, `classify_all`) in `crates/micold-core/src/review/git.rs` (makes T001, T002 pass)
- [ ] T004 [P] Test: postcard round trip of `ClientMsg::{ChangeList, ChangeDiff}` and `OperationResult::{ChangeList, ChangeDiff}` with every `Base` and `FileDiff` kind, new variants appended last, protocol version 91, in `crates/micold-core/tests/protocol_roundtrip.rs`
- [ ] T005 [P] Test: client-API request/answer JSON for `list_changes` and `file_diff`, both classified Read, in `crates/micold-core/src/client_api/classify.rs` and `messages.rs` tests
- [ ] T006 Add the wire types (ChangeList, ChangedFile, Base, FileDiff, Hunk, Line; data-model.md) and the four variants to `crates/micold-core/src/protocol/messages.rs`; bump `crates/micold-core/src/protocol/version.rs` 90 to 91 (makes T004 pass)
- [ ] T007 Add `RequestBody::{ListChanges, FileDiff}`, `ServerBody::{Changes, FileDiff}` to `crates/micold-core/src/client_api/messages.rs` and the `KINDS`/`READ` entries to `crates/micold-core/src/client_api/classify.rs` (makes T005 pass)

---

## Phase 2: User Story 1 - the change list (P1, M1 backend)

**Goal**: `list_changes` answers header and rows from the owning daemon.

- [ ] T008 [P] [US1] Test: pure mapping core `ChangedFile`/`Base` to wire rows: Added, Modified, Deleted, Renamed one to one, `ModeOnly` to `mode_only`, `Untracked` to `added`+`untracked:true`, sort by path, cap 1000 with `total`/`omitted`, base kinds, in `crates/micold-daemon/src/change_reads.rs` tests
- [ ] T009 [US1] Implement `change_reads::list_changes` (worktree resolved from the daemon catalog by dir name, root when `None`; branch from catalog or `symbolic-ref`; both toggles on; one handler call for header and list; refusals `not_a_repository`, `git_failed`, `worktree_dir_gone`; runs on `spawn_blocking`) in `crates/micold-daemon/src/change_reads.rs`, register the module in `crates/micold-daemon/src/lib.rs` or `main.rs` as the crate requires (makes T008 pass)
- [ ] T010 [US1] Dispatch `ClientMsg::ChangeList` beside `ReviewStatus` in `crates/micold-daemon/src/server.rs`
- [ ] T011 [US1] Test over a real socket on a fixture repo (committed edit, uncommitted edit, untracked, renamed, deleted, binary): rows and header equal `git status --porcelain=v1` and `git diff --numstat <base>` (SC-003); project root; no commits; unknown base; over 1000 files; refusals non-repo, removed worktree dir, unknown location, offline daemon; stable under a concurrent write; in `crates/micold-daemon/tests/orchestrator/ws_changes.rs` (new; register in `crates/micold-daemon/tests/orchestrator/main.rs`)
- [ ] T012 [US1] Relay `list_changes` in `crates/micold-daemon/src/orchestrator/directory.rs` and `ws.rs`, mirroring `review_status`: split the location id, check it against the catalog, map offline/unknown/timeout to `daemon_unreachable`/`not_found`/`timeout` (makes T011 pass)
- [ ] T013 [US1] Regenerate the client-API schema and types: `scripts/api-types.sh` writes `packages/protocol/src/generated/client-api.ts`; `scripts/api-types.sh --check` clean
- [ ] T014 [P] [US1] Test: `listChanges` on the mock API (fixture rows, root, stale/offline refusal) and on `RealOrchestratorApi` (request shape, answer decoding, typed refusals) in `packages/protocol/tests/mock.test.ts` and `packages/protocol/tests/real/`
- [ ] T015 [US1] Add `listChanges` and the `ChangeList`, `ChangedFile`, `ChangeBase` types to `packages/protocol/src/api.ts`, `types.ts`, `mock/index.ts`, `mock/fixture.ts`, `real/RealOrchestratorApi.ts` (makes T014 pass)

---

## Phase 3: User Story 2 - one file's diff (P1, M1 backend)

**Goal**: `file_diff` answers hunks or a typed marker, only forcing large diffs on request.

- [ ] T016 [P] [US2] Test: mapping core `FileDiff` to wire kinds `text`, `binary`, `not_utf8`, `mode_only`, `too_large{added,removed}`; `force_large` sends a large diff; rename diffs against `from`; path outside the change set gives `text` with no hunks; `RelPath::from_native` refusal of absolute and `..` paths as `invalid_path`; in `crates/micold-daemon/src/change_reads.rs` tests
- [ ] T017 [US2] Implement `change_reads::file_diff` over `GitCli::file_diff` in `crates/micold-daemon/src/change_reads.rs` (makes T016 pass); dispatch `ClientMsg::ChangeDiff` in `crates/micold-daemon/src/server.rs`
- [ ] T018 [US2] Test in `crates/micold-daemon/tests/orchestrator/ws_changes.rs`: diff of modified, untracked, renamed, binary, non-UTF-8, too-large (with and without `force_large`) and no-commit files; `invalid_path`; SC-005: hash of the fixture's tree and `.git` equal before and after `list_changes` and `file_diff`
- [ ] T019 [US2] Relay `file_diff` in `crates/micold-daemon/src/orchestrator/directory.rs` and `ws.rs` (makes T018 pass); regenerate with `scripts/api-types.sh` (T013 command) and confirm `--check` clean
- [ ] T020 [P] [US2] Test: `fileDiff` on the mock API (text, binary, too_large then forced) and `RealOrchestratorApi` in `packages/protocol/tests/mock.test.ts` and `packages/protocol/tests/real/`
- [ ] T021 [US2] Add `fileDiff` and the `FileDiff`, `Hunk`, `DiffLine` types to `packages/protocol/src/api.ts`, `types.ts`, `mock/index.ts`, `mock/fixture.ts`, `real/RealOrchestratorApi.ts` (makes T020 pass)
- [ ] T022 [P] Document the two requests and the 1000-file cap in `docs/daemon.md`

---

## Phase 4: User Story 1 UI - header and file list (P1, M2)

- [ ] T023 [P] [US1] Test: `ChangedFileList` renders status, +/- counts, untracked mark, renamed old and new path, binary/large mark; keyboard selection (arrow keys, Enter); selected row; omitted-count footer; in `apps/client/tests/changes/ChangedFileList.test.tsx`
- [ ] T024 [P] [US1] Test: `useChanges` state machine (loading, ready, empty, failed), header model for worktree, root (no base, no ahead/behind), unknown base and no commits; PR/CI badge via `useReviewStatus` incl. "PR status off" and refusal state; in `apps/client/tests/changes/useChanges.test.ts` and `ChangesView.test.tsx`
- [ ] T025 [P] [US1] Add the `changes.*` keys (title, header labels, statuses, empty state, one key per refusal reason and code, stale note, omitted note, Refresh) to `apps/client/src/i18n/en.json` and `pl.json` (the catalog key-parity test covers SC-004)
- [ ] T026 [US1] Implement `apps/client/src/components/ChangedFileList.tsx` (typed props, themed) (makes T023 pass)
- [ ] T027 [US1] Implement `apps/client/src/features/changes/useChanges.ts` (list state machine, request token) and the header and list parts of `apps/client/src/features/changes/ChangesView.tsx`, reusing `ReviewBadges` and `useReviewStatus` (makes T024 pass)
- [ ] T028 [US1] Add the "Changes" action on `apps/client/src/components/LocationRow.tsx` (worktrees and the root row) and switch the right pane in `apps/client/app/(app)/index.tsx`; test in `apps/client/tests/changes/entry.test.tsx` written first

---

## Phase 5: User Story 2 UI - the diff (P1, M2)

- [ ] T029 [P] [US2] Test: `DiffView` renders hunk headers, context/added/removed lines with old and new numbers, no-newline markers, binary and non-UTF-8 notes, too-large with a "show anyway" action, long-line wrap; in `apps/client/tests/changes/DiffView.test.tsx`
- [ ] T030 [P] [US2] Test: selecting a file loads its diff, a late answer for a deselected file is dropped, "show anyway" re-requests with `force_large`, diff failure shows its reason; in `apps/client/tests/changes/ChangesViewDiff.test.tsx`
- [ ] T031 [US2] Implement `apps/client/src/components/DiffView.tsx` (typed props, themed) (makes T029 pass)
- [ ] T032 [US2] Add selection and diff state to `apps/client/src/features/changes/useChanges.ts` and the diff pane to `ChangesView.tsx` (makes T030 pass)

---

## Phase 6: User Story 3 - Refresh and failures (P2, M2)

- [ ] T033 [P] [US3] Test: Refresh re-reads list, header and open diff; a selected file no longer changed is deselected with a note; `daemon_unreachable` keeps the last list marked stale with an offline message; `not_found`, `not_a_repository`, `worktree_dir_gone`, `git_failed`, `timeout` each show their own message; a user without project access sees the standard refusal; in `apps/client/tests/changes/ChangesViewRefresh.test.tsx`
- [ ] T034 [US3] Implement Refresh, stale list and failure messages in `apps/client/src/features/changes/useChanges.ts` and `ChangesView.tsx`, keying offline on code `daemon_unreachable` as `features/session/errors.ts` does (makes T033 pass)

---

## Phase 7: M2 end to end and docs

- [ ] T035 [P] Stack e2e `apps/client/e2e/stack/changes.spec.ts`: fixture worktree with committed, uncommitted, untracked, renamed, deleted and binary files; open Changes from the row; header, rows, diff of text, binary and untracked; edit and Refresh; stop the daemon for the offline state; locale pl; keyboard only; narrow viewport; list within 3 s (SC-001) and diff within 2 s (SC-002); Chromium, Firefox, WebKit
- [ ] T036 [P] [US1] Write the user-guide section "Checking a repository's changes" (open from a location row, header, list, diff, Refresh, offline) in `docs/user-guide/web-client.md`
- [ ] T037 Run quickstart.md §A and §B and record results in the ledger; run `pnpm --filter client test` with the web diff-coverage check (80 percent) and fix gaps

---

## Dependencies and order

- Phase 1 first; T003 before T009 and T017; T006 and T007 before T009, T012, T013.
- Phase 2 and 3 are M1; Phase 4 to 7 are M2 and need M1 merged (generated types, `packages/protocol`).
- Within a phase, a test task precedes the task it names. `[P]` tasks touch disjoint files.
- T036 depends on T028 and T034 (the behaviour it describes); T035 needs all of Phases 4 to 6.

## Implementation Strategy

MVP is M1 then M2 (US1 and US2 are both P1 and only usable together with the UI). M1 is checkable over a socket and with the mock API; M2 completes the reachable view. US3 refresh and failure handling lands last in M2.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Changes reads: core, daemon, relay, protocol package 🎯 MVP

- **Tasks**: T001–T022
- **Deliverable**: a signed-in client can ask the orchestrator for a location's change list (branch, base, ahead/behind, rows) and one file's diff, relayed to the owning daemon, read-only, with typed refusals; `packages/protocol` exposes `listChanges` and `fileDiff` on the mock and real APIs; protocol version 91.
- **Satisfies**: US1 acceptance scenarios 1–4 and US2 acceptance scenarios 1–5 (data side); FR-001 to FR-006, FR-004a; SC-003, SC-005
- **Verify**: `scripts/build-lock.sh cargo test -p micold-core review::` and `cargo test -p micold-daemon --test orchestrator ws_changes`; `pnpm --filter @micold/protocol test`; `scripts/api-types.sh --check` (quickstart §A)
- **Depends on**: —
- **Tier**: full

### M2 — Changes view in the web client

- **Tasks**: T023–T037
- **Deliverable**: each worktree and project-root row has a Changes action that opens a view with header and PR/CI badge, file list, per-file diff, Refresh, and loading, empty, offline and error states, in English and Polish, keyboard operable.
- **Satisfies**: US1 acceptance scenarios 1–4, US2 acceptance scenarios 1–5, US3 acceptance scenarios 1–4 (UI side); FR-007 to FR-009; SC-001, SC-002, SC-004
- **Verify**: `pnpm --filter client test`; `mise run client-e2e` (or the stack e2e `changes.spec.ts`); quickstart §B
- **Depends on**: M1
- **Tier**: full
