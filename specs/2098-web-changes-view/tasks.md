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

- [x] T006 [US1] Test `change_reads::list_changes` on fixture repos in `crates/micold-daemon/src/change_reads.rs` tests: pure mapping (Added, Modified, Deleted, Renamed one to one, `ModeOnly` to `mode_only`, `Untracked` to `added`+`untracked:true`, sort by path, cap 1000 with `total`/`omitted`, base kinds); fixture with committed edit, uncommitted edit, untracked, renamed, deleted, binary equals `git status --porcelain=v1` and `git diff --numstat <base>` (SC-003); project root; no commits; unknown base; paths with spaces and non-ASCII, a symlink and a submodule; a 500-changed-file fixture answered within 3 s (SC-001); refusals `not_a_repository`, `worktree_dir_gone`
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

- [ ] T013 [P] [US1] Test: client-API request/answer JSON for `list_changes` and `file_diff`, both classified Read, in `crates/micold-core/src/client_api/classify.rs` and `messages.rs` tests
- [ ] T014 [US1] Add `RequestBody::{ListChanges, FileDiff}`, `ServerBody::{Changes, FileDiff}` to `crates/micold-core/src/client_api/messages.rs` and the `KINDS`/`READ` entries to `crates/micold-core/src/client_api/classify.rs` (makes T013 pass)
- [ ] T015 [US1] Test over a real socket in `crates/micold-daemon/tests/orchestrator/ws_changes.rs` (new; register in `crates/micold-daemon/tests/orchestrator/main.rs`): `list_changes` and `file_diff` through the orchestrator on a fixture repo return the rows, header and hunks; location id split (`project#dir`, empty = root); refusals offline daemon (`daemon_unreachable`), unknown location (`not_found`), non-repo, removed worktree dir, `invalid_path`; a project the user cannot read is refused like other reads
- [ ] T016 [US1] Relay `list_changes` and `file_diff` in `crates/micold-daemon/src/orchestrator/directory.rs` and `ws.rs`, mirroring `review_status`: split the location id, check it against the catalog, map offline/unknown/timeout to `daemon_unreachable`/`not_found`/`timeout` (makes T015 pass)
- [ ] T017 Regenerate the client-API schema and types with `scripts/api-types.sh` into `packages/protocol/src/generated/client-api.ts`; `scripts/api-types.sh --check` clean
- [ ] T018 [P] [US1] Test: `listChanges` and `fileDiff` on the mock API (fixture rows, root, text, binary, too_large then forced, refusals) and on `RealOrchestratorApi` (request shape, answer decoding, typed refusals) in `packages/protocol/tests/mock.test.ts` and `packages/protocol/tests/real/`
- [ ] T019 [US1] Add `listChanges`, `fileDiff` and the `ChangeList`, `ChangedFile`, `ChangeBase`, `FileDiff`, `Hunk`, `DiffLine` types to `packages/protocol/src/api.ts`, `types.ts`, `mock/index.ts`, `mock/fixture.ts`, `real/RealOrchestratorApi.ts` (makes T018 pass)

---

## Phase 5: User Story 1 UI - header and file list (P1, M2)

- [ ] T020 [P] [US1] Test: `ChangedFileList` renders status, +/- counts, untracked mark, renamed old and new path, binary/large mark; keyboard selection (arrow keys, Enter); selected row; omitted-count footer; in `apps/client/tests/changes/ChangedFileList.test.tsx`
- [ ] T021 [P] [US1] Test: `useChanges` list state machine (loading, ready, empty, generic failure), header for worktree, root (no base, no ahead/behind), unknown base and no commits; PR/CI badge via `useReviewStatus` incl. "PR status off" and refusal state; in `apps/client/tests/changes/useChanges.test.ts` and `ChangesView.test.tsx`
- [ ] T022 [P] [US1] Add the list and diff `changes.*` keys (title, header labels, statuses, empty, loading, generic error, omitted note, diff notes) to `apps/client/src/i18n/en.json` and `pl.json` (the catalog key-parity test covers SC-004)
- [ ] T023 [US1] Implement `apps/client/src/components/ChangedFileList.tsx` (typed props, themed) (makes T020 pass)
- [ ] T024 [US1] Implement `apps/client/src/features/changes/useChanges.ts` (list state machine, request token) and the header and list parts of `apps/client/src/features/changes/ChangesView.tsx`, reusing `ReviewBadges` and `useReviewStatus` (makes T021 pass)
- [ ] T025 [US1] Test: a "Changes" action on worktree rows and the root row opens the view in the right pane, in `apps/client/tests/changes/entry.test.tsx`
- [ ] T026 [US1] Add the action to `apps/client/src/components/LocationRow.tsx` and switch the pane in `apps/client/app/(app)/index.tsx` (makes T025 pass)

---

## Phase 6: User Story 2 UI - the diff (P1, M2)

- [ ] T027 [P] [US2] Test: `DiffView` renders hunk headers, context/added/removed lines with old and new numbers, no-newline markers, binary and non-UTF-8 notes, too-large with a "show anyway" action, long-line wrap; in `apps/client/tests/changes/DiffView.test.tsx`
- [ ] T028 [P] [US2] Test: selecting a file loads its diff, a late answer for a deselected file is dropped, "show anyway" re-requests with `force_large`, a diff failure shows a message; in `apps/client/tests/changes/ChangesViewDiff.test.tsx`
- [ ] T029 [US2] Implement `apps/client/src/components/DiffView.tsx` (typed props, themed) (makes T027 pass)
- [ ] T030 [US2] Add selection and diff state to `apps/client/src/features/changes/useChanges.ts` and the diff pane to `ChangesView.tsx` (makes T028 pass)
- [ ] T031 [P] [US1] Stack e2e `apps/client/e2e/stack/changes.spec.ts`: fixture worktree with committed, uncommitted, untracked, renamed, deleted and binary files; open Changes from the row; header, rows and the diff of a text, binary and untracked file; locale pl; keyboard only; narrow viewport; list within 3 s and diff within 2 s; Chromium, Firefox, WebKit
- [ ] T032 [P] [US1] Write the user-guide section "Checking a repository's changes" (open from a location row, header, list, diff) in `docs/user-guide/web-client.md`

---

## Phase 7: User Story 3 - Refresh and failures (P2, M3)

- [ ] T033 [P] [US3] Test: Refresh re-reads list, header and open diff; a selected file no longer changed is deselected with a note; `daemon_unreachable` keeps the last list marked stale with an offline message; `not_found`, `not_a_repository`, `worktree_dir_gone`, `git_failed`, `timeout` each show their own message; a user without project access sees the standard refusal; in `apps/client/tests/changes/ChangesViewRefresh.test.tsx`
- [ ] T034 [P] [US3] Add the Refresh, stale, offline and one-per-refusal-reason `changes.*` keys to `apps/client/src/i18n/en.json` and `pl.json`
- [ ] T035 [US3] Implement Refresh, stale list and failure messages in `apps/client/src/features/changes/useChanges.ts` and `ChangesView.tsx`, keying offline on code `daemon_unreachable` as `features/session/errors.ts` does (makes T033 pass)
- [ ] T036 [US3] Extend `apps/client/e2e/stack/changes.spec.ts`: edit a file and Refresh, stop the daemon for the offline and stale state
- [ ] T037 [P] [US3] Add Refresh and offline behaviour to the user-guide section in `docs/user-guide/web-client.md`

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
