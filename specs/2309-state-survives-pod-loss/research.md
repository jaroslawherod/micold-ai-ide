# Research: state survives a restart or a deleted pod (2309)

## D1. Kind of a discovered conversation

**Decision**: `discover_external_sessions` builds each found session with a new `Session::restored_of_kind(id, kind, mode, ...)` (extends `restored_stub`, state.rs:7154, which has no kind)
using `catalog::new_session_kind(which, None)`: Claude Code gives structured and Auto, every other
CLI gives terminal and Default. `auto_unavailable` follows the existing `follow_reported_mode` path
on the first `init`.
**Rationale**: the same function decides a new session's kind (#2225), so a recovered session is
the kind a new one is (spec US1). It already fails for a CLI that cannot run structured.
**Rejected**: a second kind table in discovery (drifts from `new_session_kind`); reading the kind
from the transcript (the transcript does not say).

## D2. Kind of a Restart session

**Decision**: `restart_task_of` passes `NewSessionKind::Provider(<name>)` instead of `NewSessionKind::Terminal`, where the name is the
daemon's own default provider: `restart_task_of` keeps the `Conversation` that `welcome` returns, reads
its `welcomed()` settings (`DaemonSettings.default_ai_cli`) and passes `provider_id(settings.default_ai_cli)`, as `web_settings`
(`directory.rs:4241`) does, so Restart honours the setting of that daemon (the daemon
then resolves kind and mode with `new_session_kind(provider, None)`: structured Auto for
Claude Code, terminal for the rest); the task token is handed by the order `create` sends through `hold_location` and stays held by the idle session, no turn
starts (clarification of 2026-12-09). `welcome` sets `welcomed()` (`directory.rs:1151-1155`), so `None` is unreachable here; the code still maps it to `NewSessionKind::Provider(provider_id(AiCli::default()))` with a warning, never to `Terminal`: a Restart is structured-only (#2309).
**Rejected**: `CatalogSnapshot` (`messages.rs:2781`), which has no provider field; `provider_id(AiCli::default())` as the main path, which ignores the daemon's setting (kept only for the unreachable `None`); a terminal fallback (the #2309 defect); keep terminal (the #2309 defect); start the agent with the last prompt (an agent nobody
asked for, 2126's open item).

## D3. Fencing a terminating process (FR-015)

**Decision**: the process takes two fences before it reads any state, and holds them for its life.
1. An exclusive `std::fs::File::lock` on `<data_dir>/orchestrator.lock` (slice 2: `<data_dir>/daemon.lock`
   for an orchestrated daemon).
2. In `state.mode=postgres` only, a session-level `pg_advisory_lock(<fixed key>)` on a dedicated
   connection that is kept open (never returned to the pool), taken after the file lock. Postgres
   state lives on its own volume, while `<data_dir>` is an `emptyDir` when
   `state.persistence.enabled=false` (deployment.yaml:227-235), so the old and new pod would lock
   separate files; the advisory lock is the same fence on the shared state. The server drops it when
   the connection dies, so a SIGKILLed holder releases it.

Order at start: bind the ops port and serve `/healthz` (and `/readyz` = not ready) first, then wait
for the fences, then open the store and load. The startup probe (60 s) passes on `/healthz`, so the
kubelet does not restart a replacement that is only waiting for the old pod; readiness turns true
only once the fences are held and state is loaded. The wait has no timeout of its own (the old
process ends by SIGKILL after the grace period at most), logs every 10 s, and so
`MICOLD_DATA_LOCK_WAIT` does not exist. The kernel releases the file lock when the process dies. The
lock file sits on the data volume, not on `/run/micold` (an `emptyDir`, new per pod, which is why
`singleton.rs` cannot do this).
**Rationale**: because the replacement reads state only after the old process is gone, no late write
can overtake it; a timer or "stop writing at SIGTERM" guard leaves a window and needs every write path
to check a flag.
**Limits**: advisory file locks need one node (RWO volume, hostPath), which is the chart's deployment
(one replica, `Recreate`); documented. Local mode keeps `singleton.rs` and takes no data lock.
**Rejected**: writes stop at SIGTERM (window, many write paths); compare-and-swap rows with a
generation number (the SQL store is shared only through the lock-holder anyway; the daemon files are
not SQL); delay the replacement with `preStop` (does not bind a process that is slow to exit); make
the chart refuse `postgres` with persistence off (the advisory lock closes it without a new rule);
a lock wait that exits after a timeout (the kubelet would restart-loop the replacement).

## D4. Where a session record lives (daemon)

**Decision**: one JSON file per session, `<data_dir>/sessions/<session-id>.json`, holding the project
path and `micold_core::store`'s `StoredSession` (id, location, label, mode, provider, kind, model,
effort, permission mode, main, unread, conversation id). Written with `owner_only::replace_with`
(temp file, rename, 0600).
**Core change**: `StoredSession`, `StoredAiCli` and `StoredTerminalMode` are private to
`micold_core::store` (store.rs:268, :389, :426), as is the conversion from a catalog session. M2 makes
the record type `pub` with a `pub fn` pair (catalog session to record JSON and back) in store.rs, and
`projects.json` keeps using the same code.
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
(`OnceLock`, the `env_notice_store` pattern). Removal with the task (`end`, `forget_task`), and with the daemon where
`SqlSetupStore::forget_daemon` is called. A daemon restart does not remove a note: `link.rs:502-504`
today calls `handovers().forget_task` for every row `observe_restart` interrupts, and M2 deletes that
loop, so the note of the interrupted task survives. Restart does not read the note: `TaskBook::restart` only sets Pending and `restart_task_of` calls `send_setup` then `create`, and `create` calls `hold_location` (`directory.rs:1250`, `:1396`), which asks the token store for the project's current token (`location_order`), sends a `WorkOrder` for the location's task (`TaskId::for_location`) and `Handovers::record`s it, replacing the surviving note. That path alone is not enough for every row. `restart_task_of` restarts `TaskId::new(task)` (`directory.rs:2329`) but `hold_location` begins `TaskId::for_location("{project}#{dir}")` (`:1432`), and a worktree-order row has a generated id (`TaskId::generate()`, `:3256`, `:3265`), so the row flipped to Pending would stay an orphan beside the new location task. **Restart design** (simplest of re-keying, ending the old row, or reusing the row's id in `hold_location`, which would change an existing signature used by `create` for every session): `restart_task_of` ends the restarted row (`tasks().end`) right after `TaskBook::restart` returned it, before `send_setup`/`create`, and `hold_location` then begins the one live row for the location task (for a location-id row it simply replaces it, `TaskBook::begin` inserts by key). When the restart fails, `restart_task_of` puts the row back with `begin` + `interrupted_again`, so the user can retry; a location row `hold_location` had already begun is ended by `create`'s own failure path or by the daemon ending an empty location task. After a successful `create` of a generated-id row, `restart_task_of` also calls `handovers().forget_task(daemon, &id)` so the old id keeps no note. Accepted: when the location still has another session, a generated-id Restart that fails after `hold_location` succeeded leaves the location row Running (held by the other session) and the restored row Interrupted; the user can retry. Result: every task kind ends with exactly one live task holding the token and no Pending orphan. When `hold_location` returns `Ok(None)` (tokens not configured, `takes_task_tokens(daemon)` false, or an order with no token, no upstreams and no git author: `:1405-1411`, `:1431`) there is no token to hold, no order and no `begin`: the row is gone after Restart and the session simply starts. That existing path keeps the restarted task's token held (FR-003, US1 AS4). The note matters between the daemon's restart and Restart: `holders` and `upstream_holders` still name the task, so a token change in that window is sent to the daemon as a `TokenUpdate`/`TokenRevoke` (a daemon that lost the task ignores it) and the order at Restart carries the value current then. `forget_task` also clears the `upstreams` entries, so removing the loop keeps those too. A note for a task the new daemon process does not run is inert until Restart or
end. Clone hand-overs (`record_until_clone_ends`, 30-minute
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
**Rejected**: keep first-seen as no restart and relist on orchestrator start only (a fresh volume or a
new daemon would then keep an empty catalog until the next boot id change).
**Test**: the `repro_2309` test is not in the tree; its source is copied to
`specs/2309-state-survives-pod-loss/repro_2309.rs.txt` and the first M1 task moves it into
`crates/micold-daemon/tests/` before the fix.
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

None added. The workspace already has `sqlx`, `serde_json`, `tempfile`; `pg_advisory_lock` is plain SQL through `sqlx`; `std::fs::File::lock` is in
std since Rust 1.89 and `singleton.rs` already calls it.
