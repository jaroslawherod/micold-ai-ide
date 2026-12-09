# Research: state survives a restart or a deleted pod (2309)

## D1. Kind of a discovered conversation

**Decision**: `discover_external_sessions` builds each found session with `Session::restored_of_kind`
using `catalog::new_session_kind(which, None)`: Claude Code gives structured and Auto, every other
CLI gives terminal and Default. `auto_unavailable` follows the existing `follow_reported_mode` path
on the first `init`.
**Rationale**: the same function decides a new session's kind (#2225), so a recovered session is
the kind a new one is (spec US1). It already fails for a CLI that cannot run structured.
**Rejected**: a second kind table in discovery (drifts from `new_session_kind`); reading the kind
from the transcript (the transcript does not say).

## D2. Kind of a Restart session

**Decision**: `restart_task_of` passes the provider's default `NewSessionKind` (structured for Claude
Code) instead of `NewSessionKind::Terminal`; the task token stays held by the idle session, no turn
starts (clarification of 2026-12-09).
**Rejected**: keep terminal (the #2309 defect); start the agent with the last prompt (an agent nobody
asked for, 2126's open item).

## D3. Fencing a terminating process (FR-015)

**Decision**: an exclusive `std::fs::File::lock` on `<data_dir>/orchestrator.lock` (and, slice 2,
`<data_dir>/daemon.lock` for an orchestrated daemon), taken before the SQL store is opened or any
record is read, held for the process lifetime. A replacement waits for the terminating process to
exit (bounded by a wait a little above the pod's termination grace period), then loads; a start that
never gets the lock exits with an error and the kubelet restarts it. The kernel releases the lock when
the process dies, including SIGKILL. The lock file sits on the data volume, not on `/run/micold`
(an `emptyDir`, new per pod, which is why `singleton.rs` cannot do this).
**Rationale**: because the replacement reads state only after the old process is gone, no late write
can overtake it; a timer or "stop writing at SIGTERM" guard leaves a window and needs every write path
to check a flag.
**Limits**: advisory locks need one node (RWO volume, hostPath), which is the chart's deployment
(one replica, `Recreate`); documented. Local mode keeps `singleton.rs` and takes no data lock.
**Rejected**: writes stop at SIGTERM (window, many write paths); compare-and-swap rows with a
generation number (the SQL store is shared only through the lock-holder anyway; the daemon files are
not SQL); delay the replacement with `preStop` (does not bind a process that is slow to exit).

## D4. Where a session record lives (daemon)

**Decision**: one JSON file per session, `<data_dir>/sessions/<session-id>.json`, holding the project
path and `micold_core::store`'s `StoredSession` (id, location, label, mode, provider, kind, model,
effort, permission mode, main, unread, conversation id). Written with `owner_only::replace_with`
(temp file, rename, 0600).
**Rationale**: `StoredSession` already has every field the spec lists and is the type
`projects.json` round-trips, so there is no second schema to drift; a file per session satisfies
"one session's write never blocks another's prompt" and a bad file loses one session.
**Rejected**: SQL on the daemon (a second database engine on a daemon); one `sessions.json` (a bad
file loses all, every write rewrites all); keeping `projects.json` (the amended FR-023 keeps projects
and settings off the daemon, and the orchestrator is their only owner).

## D5. Hook point and restore order

**Decision**: `Catalog::persist` and `Catalog::pending_write` already run on every session change in
local mode. A stateless catalog gets a `SessionRecords` handle in place of the `projects.json` store:
`persist` writes the records that differ from the last written set and removes those of sessions that
are gone (closed, or their project removed). Restore at start and at relist: records first, then
`discover_external_sessions` for conversations with no record (`known_session_ids` already stops a
second adoption). `stateless::retire` keeps its file list; `sessions/` is not in it.
**Rationale**: one choke point, so no mutation path can forget to write. A record whose project path
is missing is skipped and kept (spec edge case).
**Rejected**: writing in each setter (`set_model`, `set_permission_mode`, `set_main`, ...: a missed
setter is a lost field).

## D6. Task book and handover notes: SQL tables, not a JSON file

**Decision**: tables in the orchestrator SQL store, one store struct per table following
`db/env_notices.rs` (tenant column, `StoreHandle::run`). `task_book_rows` and `daemon_boots`
(migration `0013`); `handover_notes` (migration `0014`). `TaskBook` and `Handovers` keep their
in-memory maps and write through on each mutation; the store is attached at start and loaded
(`OnceLock`, the `env_notice_store` pattern). Removal with the task, and with the daemon where
`SqlSetupStore::forget_daemon` is called. Clone hand-overs (`record_until_clone_ends`, 30-minute
lifetime, end not reported) are not persisted: they expire by themselves. Clarification of
2026-12-09 (rows kept until `forget_daemon`, no timer) holds.
**Rationale**: the SQL store is already on the volume, migrated, tenant-scoped, backed up with the
rest, and (sqlite or Postgres) transactional, so there is no file format, atomic-write or backup code
to write; `forget_daemon` is one more `DELETE`. Postgres works the same.
**Unreadable data**: a row whose JSON column cannot be decoded is skipped, logged, and left in place
(the "bad file kept as backup" of the spec for a SQL row); a missing table or empty database is an
empty book. A write error is logged and does not stop the orchestrator; the next change to that row
writes it again.
**Rejected**: `task-book.json` under `data_dir` (BUG-2309 first idea: needs atomic write, backup,
and its own lock story, and `data_dir` is a second place to look); keeping `data_dir` JSON with serde
derives on `TaskRow` (same).

## D7. First-seen boot id (overlap with PR #2300)

**Decision**: `observe_restart` returns `restarted = true` when no earlier boot id is saved, and
`link.rs` relists the placements. This is #2300's rule (`knows_boot`, `first_seen`), made on the
persisted boot ids, so it fires only on a fresh volume or a new daemon.
**Merge**: PR #2300 is another thread's draft and is not touched. The edits in `link.rs` are kept
textually the same where possible; whichever merges second merges the other in (main merged into
this branch before the milestone PR opens).

## D8. The e2e and what it cannot prove

**Decision**: `pod_recovery` deletes the orchestrator pod with `kubectl delete pod`, then restarts
the orchestrator container alone and one daemon container alone, waiting Ready each time, and checks
the inventory. The late-write assertion hands a task to a daemon as soon as the replacement is Ready
and checks it after the old pod object is gone. That shows the lock holds on a real volume; the
deterministic proof of "a terminating process cannot overwrite" is the `data_lock.rs` unit test,
which is what counts in CI's diff coverage.
**Rejected**: injecting a late write from the old pod (needs a test hook in production code).

## D9. Dependencies

None added. The workspace already has `sqlx`, `serde_json`, `tempfile`; `std::fs::File::lock` is in
std since Rust 1.89 and `singleton.rs` already calls it.
