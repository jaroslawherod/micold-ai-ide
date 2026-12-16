# Plan drift, M3

| Path | Reason |
|---|---|
| `crates/micold-core/tests/protocol_roundtrip.rs`, `crates/micold-core/tests/schema_hash.rs` | T028: `PROTOCOL_VERSION` 112 to 113 pins in both tests. |
| `crates/micold-daemon/src/held_trackers.rs`, `crates/micold-daemon/src/lib.rs` | T029/T030: the daemon's in-memory held trackers (module and its unit tests); `lib.rs` declares it. |
| `crates/micold-daemon/src/state.rs` | T030: `DaemonState::held_trackers()` and `github_issues_for()`; a task's end (`end_task`, `end_vacant_locations`) drops its tracker. |
| `crates/micold-daemon/src/orchestrator/projects.rs`, `crates/micold-daemon/src/orchestrator/ws.rs` | T029: `RegistryProject.tracker_lagging` is filled in the registry reply from `LinkDirectory::follows_issue_tracker`. |
| `crates/micold-daemon/src/orchestrator_link/mod.rs` | T030: announce `issue-tracker/1`. |
| `crates/micold-daemon/tests/orchestrator/ws_support.rs` | T025: `daemon_with_lacking`, a daemon without one capability and with state set up. |
| `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts` | `mise run api-types` for the new `trackerLagging` field. |
| `contracts/work-order.md` (MISSING) | T026 cites it for the refusal text; read, not changed. |
| `ws_projects.rs` (MISSING) | T025's `trackerLagging` test lives in `ws_work_orders.rs` (`a_project_lists_the_daemons_that_cannot_follow_its_tracker`), beside the daemon fixtures it needs. |
| Held tracker scope | Only session orders, orders with a token or upstreams, and location orders on a git project hold the tracker (review B r1 F3, review A r1 F4). A tracker-only worktree order holds no task, so nothing would end its tracker; the daemon follows its own switch for it, and a worktree create reads no issues. |
