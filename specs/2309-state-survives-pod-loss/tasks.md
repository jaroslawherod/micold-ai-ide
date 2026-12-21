# Tasks: Orchestrator and daemon state survives a restart or a deleted pod

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/state-files.md](contracts/state-files.md),
[quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). Each test task comes before the code it covers and must fail
first (red, for the right reason). Daemon and core: `scripts/build-lock.sh cargo test -p <crate>
<name>`; the in-process orchestrator suites live in `crates/micold-daemon/tests/orchestrator/`
(register a new file in `tests/orchestrator/main.rs`); a new top-level test file must be wired as
`tests/every_test_file_is_wired.rs` requires. The kind e2e (`crates/micold-e2e/tests/restart/`) runs
only in CI and does not count toward diff coverage, so every behavior it guards also has a cargo test.

**Documentation**: mandatory (Constitution VII), in the same milestone as the code it describes.

**Delivery**: two slices (FR-014). M1 is the reported bug (FR-001 to FR-006, FR-011 guards, FR-015
for the task book); M2 is the new daemon session store; M3 the persisted handover notes. Every
milestone extends the `pod_recovery` e2e with the assertions that would have caught what it fixes.

## Phase 1: Setup (M1)

- [x] T001 Move `specs/2309-state-survives-pod-loss/repro_2309.rs.txt` to `crates/micold-daemon/tests/discover_claude_structured.rs` (`git mv`, rename the test `discovered_claude_conversation_is_structured_auto`, drop the `eprintln!`), wire it as `every_test_file_is_wired.rs` requires; confirm it is RED on main (`left: Terminal, right: Structured`) and keep that output in the ledger (BUG-2309, FR-001, SC-005)
- [x] T017 [US5] Tests in new `crates/micold-e2e/tests/restart/pod_recovery.rs` (register in `restart/main.rs`; helpers `Cluster::delete_orchestrator_pod`, `wait_ready`): stack with a project, a worktree, a structured Claude session with earlier messages, a project setting, a Claude sign-in and a task handed to a daemon; after `kubectl delete pod` of the orchestrator, after an orchestrator-container restart alone and after a daemon-container restart alone, assert all are back, the session is structured Auto with its messages and answers a prompt as a continuation, the task is running or interrupted, a task-book entry made after the replacement's start survives the old process's late write; the daemon killed mid-turn: the session is back idle and its next prompt continues the conversation; written first and red (it sits here, ahead of the code it covers); its assertions are enabled as T009, T011, T014 and T016 land (FR-013, FR-014, FR-015, SC-001 to SC-005); token values do not appear in the data directories (`secret_scan.rs`, SC-006)

## Phase 2: Foundational (M1: store tables and the data lock, block US2 and US5)

- [x] T002 [P] Test in `crates/micold-daemon/tests/orchestrator/store_migrations.rs` and new fixtures `crates/micold-daemon/tests/fixtures/orchestrator/{sqlite,postgres}/v0013.sql`: migration `0013` applies on top of `v0012`, both backends, and is additive (contracts/state-files.md)
- [x] T003 Add `crates/micold-daemon/migrations/{sqlite,postgres}/0013_task_book.sql` with `task_book_rows` and `daemon_boots` exactly as in contracts/state-files.md, so T002 passes
- [x] T004 [P] Tests in new `crates/micold-daemon/src/orchestrator/db/task_book.rs` (`#[cfg(test)]`, sqlite temp dir, as `db/env_notices.rs`): rows and boot ids survive a reopen; an undecodable row is skipped, logged and kept in place; an empty database is an empty book; a write error is logged and does not panic (FR-004, FR-006)
- [x] T005 Add `SqlTaskBookStore` in new `crates/micold-daemon/src/orchestrator/db/task_book.rs` (tenant column, `StoreHandle::run`, pattern of `db/env_notices.rs`; load all rows, upsert, delete, `forget_daemon` cascade in `db/setup.rs`) and register it in `db/mod.rs`, so T004 passes
- [x] T006 [P] Tests in new `crates/micold-daemon/src/data_lock.rs` (`#[cfg(test)]`): a second holder of `<data_dir>/orchestrator.lock` blocks until the first drops it and then sees what the first wrote; the lock file is empty and owner-only; Postgres mode (`#[ignore]`-gated on the database URL like the other Postgres tests) blocks on `pg_advisory_lock` until the first connection drops (FR-015, research D3)
- [x] T007 Add `crates/micold-daemon/src/data_lock.rs`: exclusive `std::fs::File::lock` on a named lock file (as `singleton.rs` does) plus `pg_advisory_lock` on a dedicated connection in Postgres mode; declare it in `lib.rs`, so T006 passes

## Phase 3: User Story 1 - A recovered Claude conversation is a working session (P1) 🎯 MVP (M1)

**Independent test**: T001's test; quickstart §A.

- [x] T008 [US1] Tests in `crates/micold-daemon/tests/discover_claude_structured.rs` beyond T001: a Copilot (non-structured CLI) conversation stays terminal (AS2); a catalogued session of any kind is not changed or duplicated on a second discovery (AS3, FR-002); a recovered Claude session resumes its conversation on its first prompt; the earlier conversation messages are shown on the recovered session (AS1, FR-008); the Auto-unavailable notice appears where the CLI lacks Auto (FR-001); the daemon killed while a turn is being generated restarts with the session listed idle and its next prompt continues the conversation (spec edge case)
- [x] T009 [US1] In `crates/micold-daemon/src/state.rs` `discover_external_sessions`: take kind and mode from `catalog::new_session_kind(which, None)` instead of terminal, so T001 and T008 pass (research D1)
- [x] T010 [US1] Test in `crates/micold-daemon/tests/orchestrator/restart.rs`: Restart of an interrupted Claude task creates a structured Auto session, the daemon receives a `WorkOrder` carrying the project's current token for the location's task and the handover note names that task again; `welcomed()` of `None` still opens a structured session (default provider) with a warning; a non-Claude location keeps terminal; Restart of a generated-id worktree-order task ends with one live location task holding the token, no Pending row and the old note forgotten; the same when `hold_location` returns `Ok(None)` (row gone, session starts with no order, note forgotten); a failed Restart puts the Interrupted row back (FR-003, US1 AS4, research D2 and D6)
- [x] T011 [US1] In `crates/micold-daemon/src/orchestrator/directory.rs` `restart_task_of`: provider from the `welcomed()` settings (`provider_id(AiCli::default())` with a warning on `None`, never terminal); end the restarted row right after `TaskBook::restart`, restore it with `begin` + `interrupted_again` when the restart fails, and forget a generated-id row's note after a successful `create` (research D6), so T010 passes

## Phase 4: User Story 2 - The orchestrator's task book survives a restart (P1) (M1)

**Independent test**: quickstart §A (`task_book`), §B steps 2 to 3.

- [x] T012 [US2] Tests in `crates/micold-daemon/src/orchestrator/task_book.rs` (`#[cfg(test)]`): a mutation writes through to the store; load at start restores rows; a first-seen boot id returns restarted and a same id does not; a changed id interrupts running rows; a serialised row set holds no token value when one is in scope (FR-004, FR-005, FR-012)
- [x] T013 [US2] Tests in `crates/micold-daemon/tests/orchestrator/restart.rs` (or a new `task_book_persist.rs` registered in `main.rs`): an orchestrator restarted over the same store lists a running task as running, or interrupted when its daemon also restarted; with no saved book a first connecting daemon is listed once; an unreadable row is skipped and the orchestrator starts (US2 AS1 to AS4, FR-006); `ws_registry_sync.rs`: both processes restart, placements relisted once
- [x] T014 [US2] Make `TaskBook` write through to `SqlTaskBookStore` (store attached at start by the `OnceLock` pattern of `env_notice_store`, loaded in `crates/micold-daemon/src/orchestrator/mod.rs`), and treat a boot id with no previous one as a restart (same rule as PR #2300), so T012 and T013 pass. Check the overlap with draft PR #2300 (same edits in `link.rs`, `task_book.rs`, `ws_registry_sync.rs`): the second to merge merges the other in.
- [x] T015 [US2] Test in `crates/micold-daemon/tests/orchestrator/restart.rs`: while an orchestrator start waits for `<data_dir>/orchestrator.lock`, `/healthz` answers, `/readyz` does not, nothing is loaded, and a write of the first process made before it drops is seen by the second (FR-015)
- [x] T016 [US2] Call `data_lock` at orchestrator start in `crates/micold-daemon/src/orchestrator/mod.rs` (where `/healthz` and `/readyz` are served; check `ops.rs` and `config.rs` for the lock path): after `/healthz` is served and before any state is read, hold `<data_dir>/orchestrator.lock` for the process lifetime, so T015 passes (FR-015)

## Phase 5: User Story 5 - The pod drop is proven end to end (P1), slice 1 assertions (M1; T017 sits in Phase 1 so it is written first)

**Independent test**: quickstart §B steps 1 to 3 and 5, §C.

- [x] T018 [US5] Test in `scripts/tests/chart-check.test.sh`: in a render with persistence on (and with `hostData.path`) the only `emptyDir` volumes are `run`, `tmp` and `tmp-daemon-*`; the no-persistence render (`ci/no-persistence.yaml`) is the documented exception (FR-011)
- [x] T019 [US5] Edit `scripts/chart-check.sh` to assert the `emptyDir` rule of T018; `scripts/chart-check.sh` passes
- [x] T020 [P] [US2] Docs in `docs/user-guide/orchestrator-storage.md` and `docs/user-guide/kubernetes-daemons.md`: the state inventory from BUG-2309 (every row "Yes" except by nature), the task book and boot ids on the volume, the orchestrator data lock, `helm uninstall` of a non-local install may delete the claim (FR-011, Constitution VII)

**Checkpoint (M1)**: T001 green, quickstart §A and §C pass, `pod_recovery` slice-1 assertions pass in CI.

## Phase 6: User Story 3 - A session comes back with its settings, even if never prompted (P2) (M2)

**Independent test**: quickstart §A (`session_records`), §B step 4.

- [x] T021 [US3] Tests in `crates/micold-core/src/store.rs` (`#[cfg(test)]`): the public `StoredSession` conversion pair round-trips every field, including `id`, `worktree_dir`, label, provider, kind, permission mode, `auto_unavailable`, model, effort, `main`, `unread` and `conversation` (FR-007, research D4)
- [x] T022 [US3] Make the `StoredSession` record type and its conversion public in `crates/micold-core/src/store.rs`, so T021 passes
- [x] T023 [P] [US3] Tests in new `crates/micold-daemon/src/session_records.rs` (`#[cfg(test)]`): round trip of every field; atomic replace (a concurrent reader never sees a partial file); mode 0600; an unreadable file is moved to `<name>.bad`, logged, the others used; a record whose project path is missing is kept; no token value in the file when one is in scope; an older record with fewer fields reads (FR-007, FR-012, US3 AS7)
- [x] T024 [US3] Add `crates/micold-daemon/src/session_records.rs`: one `<data_dir>/sessions/<session-id>.json` per session (`schema_version` 1, `project`, `session`), written by temp file and rename via `micold_core::owner_only`, removed on close, delete or project removal; declare in `lib.rs`, so T023 passes (research D4, D5)
- [x] T025 [US3] Tests in new `crates/micold-daemon/tests/session_records_restore.rs` (wired as `every_test_file_is_wired.rs` requires): a session keeps its model, effort, mode, main flag and unread mark across a daemon restart (AS1); a never-prompted session is listed (AS2, FR-009); a record wins over its conversation record and the conversation is not adopted twice (AS3); a conversation with no record is adopted as structured Auto (AS4); a closed or deleted session is not restored (AS5); the write happens after the state lock is released and one session's write never delays another's prompt (Principle II); a record is removed when its project is removed (FR-007); a session with a record whose daemon is killed mid-turn is listed idle and its next prompt continues the conversation; a record whose conversation record is gone is listed and its first prompt starts a new conversation under the same id; a record whose project path no longer exists is not listed and its file is kept; an empty volume starts empty
- [x] T026 [US3] Hook `Catalog::persist` and `pending_write` in `crates/micold-daemon/src/catalog.rs` to write the record diff when the catalog is stateless (`stateless.rs`), and restore records before discovery at start and at relist in `crates/micold-daemon/src/state.rs`, so T025 passes (FR-007, FR-008)
- [x] T027 [US3] Tests in `crates/micold-daemon/src/data_lock.rs` and `tests/` for an orchestrated daemon: a second holder of `<data_dir>/daemon.lock` blocks until the first drops it; a late write of the terminating daemon does not overwrite a record made after the replacement's start (FR-015)
- [x] T028 [US3] Take `<data_dir>/daemon.lock` at start of an orchestrated daemon in `crates/micold-daemon/src/server.rs`, so T027 passes

## Phase 7: User Story 4 - The orchestrator's handover notes survive a restart (P2) (M3)

**Independent test**: quickstart §A (`handover`), §B step 4.

- [x] T029 [P] [US4] Test in `crates/micold-daemon/tests/orchestrator/store_migrations.rs` with fixtures `tests/fixtures/orchestrator/{sqlite,postgres}/v0014.sql`: migration `0014` applies on top of `v0013`, both backends
- [x] T030 [US4] Add `crates/micold-daemon/migrations/{sqlite,postgres}/0014_handover_notes.sql` (`handover_notes` per data-model.md), so T029 passes
- [x] T031 [US4] Tests in new `crates/micold-daemon/src/orchestrator/db/handovers.rs` and `orchestrator/handovers.rs` (`#[cfg(test)]`): a note survives reopen; it is removed at task end and by `forget_daemon`; a daemon restart (`observe_restart` interrupting the row) keeps the note and its upstreams entry so `holders` still names the task; the table holds ids and names only (FR-010, FR-012)
- [x] T032 [US4] Test in `crates/micold-daemon/tests/orchestrator/task_book_persist.rs`: a running task holds token T, the orchestrator alone restarts, T is then replaced; the new token reaches the daemon; an ended task's note is not restored (US4 AS1, AS2)
- [x] T033 [US4] Add `SqlHandoverStore` in new `crates/micold-daemon/src/orchestrator/db/handovers.rs`, write-through and load in `orchestrator/handovers.rs`, delete in `forget_task` and where `SqlSetupStore::forget_daemon` is called, and remove the `forget_task` loop at `orchestrator/link.rs:502-504`, so T031 passes (research D6)

## Phase 8: Slice 2 proof and docs (M2 and M3)

- [x] T034 [US5] Extend `crates/micold-e2e/tests/restart/pod_recovery.rs` (M2): sessions with a non-default model, effort and mode and one never prompted are back with the same id and settings after the three restarts; a late write of the terminating daemon loses no session record made after the replacement's start; the secret scan covers `sessions/` (FR-013, SC-002, SC-003, SC-006, US5 AS4, AS6)
- [x] T035 [P] [US3] Docs in `docs/user-guide/orchestrator-storage.md` and `docs/user-guide/kubernetes-daemons.md` (M2): session records and `daemon.lock`; note the 2126 FR-023 amendment (a daemon outside local mode writes session record files) in `docs/user-guide/` and the `specs/2126-orchestrator-github-tokens` spec (Complexity Tracking, Constitution VII)
- [x] T036 [US4] Extend `crates/micold-e2e/tests/restart/pod_recovery.rs` (M3): a token replaced after an orchestrator-only restart reaches the running task; the secret scan covers the `handover_notes` table and a late write of the terminating orchestrator loses no note made after the replacement's start (FR-013, FR-010, FR-015, SC-006, US5 AS5, AS6)
- [x] T037 [P] [US4] Docs in `docs/user-guide/orchestrator-storage.md` (M3): handover notes persist, removed at task end and with the daemon, inventory row updated (FR-010, Constitution VII)

**Checkpoint (M2)**: session-record cargo tests green, `pod_recovery` settings and never-prompted assertions pass in CI. **Checkpoint (M3)**: notes tests green, `pod_recovery` token assertion passes.

## Dependencies

- T001 first (red). T002 to T007 foundational; T003 before T005; T007 before T015, T016 and T028; T013 and T015 (tests) before T014 and T016.
- US1 (T008 to T011) needs only T001. US2 (T012 to T015) needs T005 and T007. T017 is written right after T001 (red) and enabled as T009, T011, T014 and T016 land; T018 and T020 are independent.
- M2 needs M1; M3 needs M1 (not M2). T022 before T024; T024 before T026; T030 before T033; T034 after T026 and T028; T036 after T033. M2 and M3 both edit `pod_recovery.rs` and `orchestrator-storage.md`: the second to merge merges `main` in.

## Implementation Strategy

Slice 1 first: T001 red, then fix discovery (T009) and Restart (T011), then the task book and lock
(T005 to T015), then prove it (T017) and document (T020). Slice 2 follows on `main`: M2 (session records), M3 (handover notes), split along user story so each has a deliverable. MVP = M1.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — The reported bug: recovered Claude conversations are structured, the task book survives a pod drop 🎯 MVP

- **Tasks**: T001–T020
- **Deliverable**: A Claude Code conversation recovered on a daemon is a structured Auto session that resumes, Restart of an interrupted task opens a structured session holding the token, the orchestrator's task book and boot ids live in its SQL store and survive a deleted pod, a data lock fences the terminating process, and the `pod_recovery` e2e proves it after `kubectl delete pod`.
- **Satisfies**: US1 acceptance scenarios 1–4; US2 acceptance scenarios 1–4; US5 acceptance scenarios 1–3, 5 (task listing), 6 (task book, orchestrator side) (slice-1 assertions); FR-001 to FR-006, FR-011, FR-012, FR-013, FR-014, FR-015 (task book); SC-001, SC-004, SC-005, SC-006 (task book, orchestrator side)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test discover_claude_structured` and `scripts/build-lock.sh cargo test -p micold-daemon -- task_book restart data_lock` (T001's test red on main, green here); `scripts/chart-check.sh`; CI `restart` suite `pod_recovery`; quickstart §A, §B steps 1–3 and 5, §C
- **Depends on**: —
- **Tier**: full
- **Note**: kept whole although it exceeds 10 tasks: FR-014 fixes slice 1 as the unit that ships the reported bug, and its tasks share one acceptance path (discover, restart, persist, prove); no scenario splits it into two observable halves.

### M2 — Sessions on the volume: settings and never-prompted sessions survive

- **Tasks**: T021–T028, T034–T035
- **Deliverable**: Each orchestrated daemon keeps one record file per session (settings, never-prompted sessions), restores it before discovery and holds its own data lock; the `pod_recovery` e2e asserts non-default settings and a never-prompted session after the three restarts.
- **Satisfies**: US3 acceptance scenarios 1–7; US5 acceptance scenarios 4, 6 (daemon); FR-007 to FR-009, FR-012, FR-013, FR-015 (daemon); SC-002, SC-003, SC-006
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test session_records_restore`, `scripts/build-lock.sh cargo test -p micold-daemon -- session_records data_lock` and `scripts/build-lock.sh cargo test -p micold-core store`; CI `restart` suite `pod_recovery`; quickstart §B step 4 (settings, never-prompted)
- **Depends on**: M1
- **Tier**: full

### M3 — Handover notes on the volume: a replaced token reaches the task after an orchestrator restart

- **Tasks**: T029–T033, T036–T037
- **Deliverable**: The orchestrator's handover notes of running tasks persist in its store (migration 0014), survive a daemon restart and an orchestrator restart, and are removed with the task or daemon; the `pod_recovery` e2e asserts a replaced token reaches the task after an orchestrator-only restart.
- **Satisfies**: US4 acceptance scenarios 1–3; US5 acceptance scenarios 5 (note half), 6 (notes); FR-010, FR-012, FR-013, FR-015 (notes); SC-006
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon -- handover store_migrations restart`; CI `restart` suite `pod_recovery`; quickstart §B step 4 (replaced token)
- **Depends on**: M1
- **Tier**: full
