# Implementation Plan: Orchestrator and daemon state survives a restart or a deleted pod

**Branch**: `claude/project-thread-nt4ivh` | **Date**: 2026-12-09 | **Spec**: [spec.md](spec.md)

**Input**: `specs/2309-state-survives-pod-loss/spec.md` (reviewed clean, clarified). Reproduction and
state inventory: `specs/2071-persistent-local-kind-stack/bugs/BUG-2309.md`.

## Summary

Two slices. **Slice 1 (M1)** is the reported bug: `discover_external_sessions` adopts a Claude Code
conversation as a structured Auto session (not terminal), Restart of an interrupted task opens a
structured Auto session, the orchestrator's task book and the daemons' last boot ids move from memory
to two tables of its SQL store (the store that already survives a pod deletion), a first-seen boot id
counts as a restart, an exclusive lock on the orchestrator's data directory (plus a Postgres advisory lock in
Postgres mode) fences a terminating process (FR-015), and a kind e2e deletes the pod and asserts the inventory. **Slice 2 (M2 and M3)** adds the
daemon's per-session record files (reverses FR-023's "no catalog file" for session records only),
restores them before discovery, persists the handover notes as a third table (M3), locks each orchestrated
daemon's data directory the same way, and extends the e2e. No new crate, no chart value, no wire
change (a recovered session uses the structured wire shape the client already renders).

## Technical Context

**Language/Version**: Rust 1.97 (workspace `rust-version`), edition of the workspace; Helm chart and
bash only for a check. No TypeScript change.

**Primary Dependencies**: none new. Existing: `sqlx 0.8` (sqlite and postgres, `migrate`), `serde_json`,
`tempfile` (tests), `std::fs::File::lock` (already used by `singleton.rs`), `micold_core::owner_only`
(atomic owner-only write). Latest versions were checked: nothing is added, so nothing to pin.

**Storage**: orchestrator SQL store (sqlite under `/var/lib/micold`, or Postgres on its own volume):
migrations `0013` (task book, slice 1) and `0014` (handover notes, slice 2). Daemon: one JSON file per
session under `<data_dir>/sessions/` (slice 2). The AI CLI's conversation records under `HOME` are
read, never written (apart from the existing archive marker).

**Testing**: `cargo test` in `micold-daemon` and `micold-core` (unit, store, in-process orchestrator
suites under `crates/micold-daemon/tests/orchestrator/`), `crates/micold-e2e` (kind, CI only), and
`scripts/chart-check.sh` for the volume check. No client change, so no jest, geometry or quickstart §B
visual pass.

**Target Platform**: Linux (orchestrator and daemons); local mode on any desktop is unchanged.

**Project Type**: Rust workspace (`micold-core`, `micold-daemon`, `micold-e2e`).

**Performance Goals**: none beyond: a session write never delays another session's prompt (one file
per session, written after the state lock is released as `PendingWrite` already does).

**Constraints**: no secret value in any file written (FR-012); orchestrator must still start with an
unreadable row or file (FR-004); local mode needs no external service (Principle IV).

**Scale/Scope**: tens of sessions per daemon, hundreds of task rows per orchestrator.

## Constitution Check

*GATE: re-checked after design; no violation.*

| Principle | Result |
|---|---|
| I. Test-First | PASS. Every task in each slice starts from a failing test; the red tests are listed in *Test strategy*. Slice 1 starts from the red `repro_2309` test (BUG-2309, `left: Terminal, right: Structured`), which the first M1 task moves from the plan directory into the tree. |
| II. Multi-Session | PASS. One record file per session, written without the state lock and never shared; a session's record is keyed by its id; a restart restores each session with its own mode, model and effort. |
| III. Worktree Integration | PASS. A record holds the worktree directory name or the Default location, the same `SessionLocation` the catalog uses; discovery already walks the project's worktrees. No new non-worktree location. |
| IV. Local-First Storage | PASS. Local mode (no orchestrator) is unchanged: it keeps `projects.json`. The orchestrator uses its existing sqlite default; Postgres stays opt-in. Nothing leaves the device. |
| V. TypeScript+RN client, Rust core | PASS. Rust only; invalid states stay unrepresentable: the record reuses `StoredSession`'s typed `SessionKind`, `PermissionMode`, `ModelChoice`, `EffortChoice`. No client change. |
| VI. Linux daemons, web reach | PASS. Linux; the web client renders the existing structured session wire shape; browser parity untouched. |
| VII. Documentation | PASS. `docs/user-guide/orchestrator-storage.md` and `kubernetes-daemons.md` carry the state inventory and the lock behaviour (tasks T018, T033, T035, same PR as the code). |
| VIII. Reusable UI | PASS, not applicable: no UI change. |

## Requirement map

| FR | Where |
|---|---|
| FR-001, FR-002 | `state.rs` `discover_external_sessions`: kind and mode from `catalog::new_session_kind(which, None)`; the `seen` set already skips known ids. See research D1. |
| FR-003 | `orchestrator/directory.rs` `restart_task_of`: `NewSessionKind::Provider(provider_id(settings.default_ai_cli))` from the `welcomed()` settings of the conversation instead of `Terminal` (`None`: `provider_id(AiCli::default())` with a warning, never terminal); the restarted row is ended before `create` and put back if it fails, so exactly one live task (the location's) holds the token and no Pending orphan stays; `Ok(None)` from `hold_location` means no token to hold. Research D2, D6. |
| FR-004, FR-006 | `orchestrator/db/task_book.rs` (new, `SqlTaskBookStore`), `orchestrator/task_book.rs` write-through, load at start in `orchestrator/mod.rs`. [data-model.md](data-model.md), [contracts/state-files.md](contracts/state-files.md). |
| FR-005 | `TaskBook::observe_restart`: a boot id with no previous one is a restart (same rule as PR #2300). |
| FR-007, FR-008, FR-009 | `micold-core` `store.rs` (edited: public session record type and conversion pair, research D4); `session_records.rs` (new, daemon): one file per session; `catalog.rs` `persist` and `pending_write` write the diff when the catalog is stateless; `state.rs` restores records, then discovery. Research D4, D5. |
| FR-010 | `orchestrator/db/handovers.rs` (new), `orchestrator/handovers.rs` write-through and load; removal in `forget_task` (task end) and where `forget_daemon` of `SqlSetupStore` is called; `link.rs:502-504` no longer forgets the note of an interrupted row. Research D6. |
| FR-011 | [data-model.md](data-model.md) inventory, user guide, `scripts/chart-check.sh` guard (only `run`, `tmp`, `tmp-daemon-*` are `emptyDir`). |
| FR-012 | Rows and files hold ids, names, paths, settings; a unit test serialises with a token present and greps. SC-006 e2e secret scan (`micold-e2e` `secret_scan.rs`). |
| FR-013 | `crates/micold-e2e/tests/restart/pod_recovery.rs` (new) beside `persistence.rs`; helpers `Cluster::delete_orchestrator_pod`, `wait_ready` exist. Cargo tests above carry diff coverage. |
| FR-014 | Slices M1, M2 and M3 below. |
| FR-015 | `data_lock.rs` (new, `micold-daemon`): exclusive `File::lock` on `<data_dir>/orchestrator.lock` (slice 1) and `<data_dir>/daemon.lock` (slice 2), plus `pg_advisory_lock` on a dedicated connection in Postgres mode, taken after `/healthz` is served and before any state is read. Research D3. |

## Milestones

| ID | Content | FRs |
|---|---|---|
| M1 | Structured Auto discovery, structured Restart, `0013` task book and boot tables, first-seen rule, orchestrator data lock, `pod_recovery` e2e (slice-1 assertions), chart `emptyDir` check, docs (inventory, lock). Overlaps draft PR #2300 in `link.rs`, `task_book.rs`, `ws_registry_sync.rs`: the same edits, the second to merge merges the other in. | FR-001 to FR-006, FR-011, FR-012, FR-013, FR-014, FR-015 |
| M2 | `session_records.rs`, catalog hook, restore order, daemon lock, e2e extension (settings, never-prompted session, late write of the daemon), 2126 FR-023 amendment note in docs. | FR-007 to FR-009, FR-012, FR-013, FR-015 |
| M3 | `0014` handover notes (`db/handovers.rs`, write-through, removal, `link.rs` loop deleted), e2e extension (replaced token after an orchestrator-only restart, note in the secret scan). | FR-010, FR-012, FR-013, FR-015 |

## Project Structure

### Documentation (this feature)

```text
specs/2309-state-survives-pod-loss/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/state-files.md
└── tasks.md          # tasks unit
```

### Source Code

```text
crates/micold-daemon/
├── migrations/{sqlite,postgres}/0013_task_book.sql          # new (M1)
├── migrations/{sqlite,postgres}/0014_handover_notes.sql     # new (M3)
├── src/data_lock.rs                                         # new (M1, used by M2): file lock + Postgres advisory lock
├── src/session_records.rs                                   # new (M2)
├── src/state.rs, src/catalog.rs, src/server.rs, src/stateless.rs   # edited
├── src/orchestrator/db/{task_book,handovers}.rs             # new
├── src/orchestrator/{task_book,handovers,directory,link,mod}.rs     # edited
└── tests/orchestrator/, tests/fixtures/orchestrator/{sqlite,postgres}/v0013.sql, v0014.sql
crates/micold-core/src/store.rs                              # edited (M2): pub session record type and conversion
crates/micold-e2e/tests/restart/pod_recovery.rs              # new (M1, extended in M2 and M3)
deploy/helm/micold/templates/deployment.yaml                 # unchanged; scripts/chart-check.sh edited
docs/user-guide/{orchestrator-storage,kubernetes-daemons}.md # edited
```

**Structure Decision**: extend the two existing crates in the modules that own the state today; one new
module per new durable thing. The orchestrator side reuses the SQL store pattern of `db/env_notices.rs`
(a store per table, `StoreHandle::run`, tenant column); the daemon side reuses `StoredSession`.

## Test strategy

| Requirement | Layer and test |
|---|---|
| FR-001, FR-002, SC-005 | core/daemon unit: existing `repro_2309` (red on main) becomes `crates/micold-daemon/tests/` discovery test: Claude conversation is structured Auto and resumes on its prompt; a Copilot one stays terminal; a catalogued session is untouched and not duplicated. |
| FR-003 | orchestrator in-process suite (`tests/orchestrator/`): restart of an interrupted Claude task creates a structured Auto session and the daemon receives a `WorkOrder` carrying the project's current token for the location's task (sent by `hold_location` inside `create`), and the handover note names that task again; a `welcomed()` of `None` still opens a structured session (default provider) and logs a warning; a non-Claude location keeps terminal; Restart of a generated-id worktree-order task ends with one live location task holding the token and no Pending row left, the old note forgotten; a failed Restart restores the Interrupted row; with tokens not configured (`hold_location` returns `None`) the row is removed and the session starts with no order; a generated-id row whose `hold_location` returns `Ok(None)` has its note forgotten too (the note is forgotten after every successful Restart). |
| FR-004, FR-006 | store unit (sqlite temp dir, as `env_notices.rs` tests): rows and boot ids survive a reopen; an undecodable row is skipped, logged and kept; an empty database is an empty book. In-process: orchestrator restart with a running task lists it running or interrupted. |
| FR-005 | `task_book.rs` unit: first-seen boot id returns restarted; same id does not; changed id interrupts running rows. `ws_registry_sync.rs`: both processes restart, placements relisted once. |
| FR-007 to FR-009 | `session_records.rs` unit: round trip of every field, atomic replace (no partial file seen by a concurrent reader), owner-only mode, bad file moved aside, record of a missing path kept. Core unit (`store.rs`): the public conversion round-trips every `StoredSession` field. Daemon state test: record wins over conversation; never-prompted session restored; closed session not restored. |
| FR-010 | handover store unit and `handovers.rs` unit: note survives reopen, removed at task end and `forget_daemon`; a daemon restart (`observe_restart` interrupting the row) keeps the note (and its upstreams entry), so `holders` still names that task after Restart (Restart reads no note: the order `create` sends re-hands the token and replaces the note); token replaced after an orchestrator-only restart reaches the daemon (in-process). |
| FR-012, SC-006 | unit: serialise a record and a row set with a token value in scope, assert absent; e2e secret scan over the data directory. |
| FR-015 | `data_lock.rs` unit: a second holder blocks until the first drops it and then sees what the first wrote; while a start waits for the lock `/healthz` answers and `/readyz` does not, and nothing is loaded; Postgres mode (`#[ignore]`-gated on a database URL as the other Postgres tests): a second connection blocks on the advisory lock until the first drops. |
| FR-011 | `scripts/chart-check.sh` assertion (helm template): in a render with persistence on (and with `hostData.path`), the only `emptyDir` volumes are `run`, `tmp`, `tmp-daemon-*`; the no-persistence render (`ci/no-persistence.yaml`) is the documented exception. |
| FR-013, SC-001 to SC-004 | kind e2e `pod_recovery` (CI only; does not count toward diff coverage). |

No client, geometry or visual layer is touched.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Amends 2126 FR-023 (a daemon outside local mode writes session record files) | The owner's decision in #2309: sessions with no conversation record, and per-session settings, exist nowhere else | Keeping the daemon stateless loses never-prompted sessions and model, effort and mode: rejected in research D4 |

No constitution principle is violated.
