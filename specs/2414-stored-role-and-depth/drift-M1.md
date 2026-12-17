# Plan drift, M1

| Path | Reason |
|---|---|
| `.specify/feature.json` | Points at this feature directory; committed with the spec (7e721fa90), not part of M1's code. |
| `crates/micold-core/src/workspace.rs` | `Workspace` carries the new `worktree_roles` map beside the sessions (T006's store round trip needs it); the constructor and test builders of the workspace changed with it. |
| `crates/micold-daemon/tests/**` (18 files: `connection/unread_state.rs`, `mcp_create_session.rs`, `mcp_session_parameters.rs`, `orchestrator/ws_{migration,session_token,upstreams}.rs`, `restore_keeps_kind.rs`, `session_records_restore.rs`, `session_start.rs`, `session_survival.rs`, `sessions/session_origin_removal.rs`, `settings/{catalog_adoption,settings_default_ai_cli}.rs`, `structured_{default,effort,model,permission_mode,resume,switch}.rs`) | One-line change each: `create_session*` takes a `Standing` (T010), so every existing caller in a test passes `Standing::worker(Depth(0))`. `mcp_create_session.rs` also gets the A3 test. |
| `crates/micold-e2e/tests/tokens/mcp_depth.rs` | T012 names `crates/micold-daemon/tests/tokens/mcp_depth.rs`; the `tokens` target is in `micold-e2e`, which is where the file lives. |
| `crates/micold-daemon/src/session_records.rs` (MISSING) | No change needed: the record is a `StoredSession` (`StoredSession::from_session`), so role and depth ride the core store (T006) and `catalog.rs` fills a missing one after load (T010). |
| `crates/micold-daemon/tests/tokens/mcp_depth.rs` (MISSING) | Same file as the `micold-e2e` row above. |
| `orchestrator/ws.rs` (MISSING) | The path is `crates/micold-daemon/src/orchestrator/ws.rs`; it creates sessions through the `directory` trait, not `Catalog::create_session*`, so no signature it calls changed (only the tests under `tests/orchestrator/` did). |
