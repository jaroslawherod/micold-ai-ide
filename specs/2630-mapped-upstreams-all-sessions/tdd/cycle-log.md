# Cycle Log: 2630-mapped-upstreams-all-sessions, M1 (#2630)

Append only. Newest last.

## Baseline

- suite: not run in full (autopilot unit rules: targeted tests only, CI runs the workspace suite;
  profile baseline green at cdc473ab). Each cycle runs its own targeted test file.

## Cycle 1: A1 (T001) client-created session binds and calls its mapped upstream

- test: `crates/micold-daemon/tests/orchestrator/ws_session_token.rs`
  `a_client_created_session_binds_and_calls_its_projects_mapped_upstream` (new helpers in the same
  file: `fake_upstream`, `serve_tools_and_relay`, `map_fake_upstream`, `binding_of`, `relay_get`)
- first run: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator a_client_created_session_binds`
  -> `test result: ok. 1 passed` (research R1 holds: the location task already carries the upstream)
- red (deliberate mutant): `state.rs` `with_relay_servers` `if entries.is_empty() || true {` ->
  `assertion \`left == right\` failed ... left: Null right: "http://127.0.0.1:36449/u/metrics"`
  (`test result: FAILED. 0 passed; 1 failed`); mutant reverted with `git checkout`.
- green: no code change (R1); `test result: ok. 1 passed`.
- refactor: none.

## Cycle 2: A2, A3 (T002, T003) a mapping change reaches running locations

- tests: `crates/micold-daemon/tests/orchestrator/ws_upstreams.rs`
  `a_mapping_after_create_reaches_the_sessions_location_task` (A2),
  `an_unmapped_upstreams_relay_token_is_refused` (A3); `ws_session_token.rs` helpers made `pub(crate)`
- red A2: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator a_mapping_after_create`
  -> `the location's task holds the new upstream: nothing within 20s` (`0 passed; 1 failed`)
- red A3: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator an_unmapped_upstreams`
  -> `assertion \`left == right\` failed: unmapped: the old token is refused ... left: 200 right: 403`
- green (T003): `UpstreamService::map` returns `(rows, changed)`; `RequestBody::MapProjectUpstreams`
  calls `self.directory.project_changed(&identity)` when the set changed. Both filters:
  `test result: ok. 1 passed; 0 failed`.
- refactor: none (the changed flag follows the `moved` pattern of the handler above it).

## Cycle 3: A4, A5 (T002) no upstream without a mapping; one entry per name in a work-order session

- tests: `crates/micold-daemon/tests/orchestrator/ws_upstreams.rs`
  `a_project_with_nothing_mapped_binds_no_upstream` (A4),
  `a_work_order_session_binds_one_entry_per_upstream` (A5; the work order's task is held with
  `begin_session_task` and its session started on the daemon, as `work_orders::accept` does: a
  client create in a folder a work order holds is refused `a task is already running`, today's
  behavior)
- first run: both `test result: ok. 1 passed` (regression guards, existing behavior)
- red (deliberate mutants, one build): `orchestrator/upstreams.rs` `grants_for`
  `if false && !mappings` -> A4 `assertion \`left == right\` failed left: ["micold", "micold-metrics"]
  right: ["micold"]`; `state.rs` `with_relay_servers` `token: String::from("mutant")` -> A5
  `the work order's own token ... left: String("Bearer mutant")`; both reverted with `git checkout`.
- green: no code change; `test result: ok. 1 passed` each.
- refactor: none.

## Cycle 4: A6 (T004) lease lapse on a location task

- test: `crates/micold-daemon/tests/orchestrator/ws_session_token.rs`
  `a_location_tasks_relay_call_fails_naming_the_lapse_and_recovers_with_the_link`. The lease is a
  fixed 60 s with no seam: after `drop_link` the test re-holds the location task's grant with a
  200 ms lease (same token kept), and stands in for the returned link with
  `task_tokens().renew()`, the call `orchestrator_link/dial.rs` makes on every frame.
- first run: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator a_location_tasks_relay_call_fails`
  -> `test result: ok. 1 passed` (research R6 holds)
- red (deliberate mutant): `mcp_relay.rs` `Some(_) if false && Instant::now() > held.lease_until` ->
  panicked at `ws_session_token.rs:662` `200 GET /mcp/echo` (the lapsed call reached the upstream);
  reverted with `git checkout`.
- green: no code change. Final: `cargo fmt --all`, `cargo clippy -p micold-daemon --all-targets -- -D warnings`
  clean; `--test orchestrator ws_session_token` 11 passed, `ws_upstreams` 10 passed.
- refactor: none.

## Cycle 5: U1 (T005, T007) `restart_session` request parses and classifies with `end_session`

- tests: `crates/micold-core/src/client_api/messages.rs` `the_restart_session_request_round_trips`,
  `client_api/classify.rs` `restart_session_takes_the_same_access_as_end_session`
- red: `scripts/build-lock.sh cargo test -p micold-core --lib restart_session` ->
  `unknown variant \`restart_session\`, expected one of \`ping\`, ...` and
  `panicked at crates/micold-core/src/client_api/classify.rs:492:9` (`0 passed; 2 failed`)
- green (T007): `RequestBody::RestartSession { daemon, session }` (with `daemon()`), in `KINDS`, the
  `end_session` role group and its sample body; `Directory::restart_session` default (`unsupported`)
  and the `ws.rs` handler so the daemon compiles (behavior lands in T009). `cargo test -p micold-core
  --lib client_api`: `92 passed; 0 failed`. `mise run api-types` regenerated
  `packages/protocol/schema/client-api.schema.json` and `packages/protocol/src/generated/client-api.ts`.
- refactor: none.

## Cycle 6: U2 (T008) `TaskBook::work_order_at` finds a worktree's work-order task

- test: `crates/micold-daemon/src/orchestrator/task_book.rs`
  `work_order_at_finds_the_work_order_task_of_a_worktree_dir`
- red (stub returning `None`): `scripts/build-lock.sh cargo test -p micold-daemon --lib work_order_at`
  -> `assertion \`left == right\` failed left: None right: Some(TaskId("order-1"))`
- green: filter the rows on `!is_location()`, daemon, identity and `dir`. `--lib task_book`:
  `15 passed; 0 failed`.
- refactor: none.

## Cycle: C1 (T010, T011) session menu *Restart and refresh configuration* sends `restart_session`

- test: `apps/client/tests/session/SessionContent.test.tsx`
  `restarts the session from its menu, sending restart_session with the daemon and session`,
  `has the restart string in English and Polish`
- red: `pnpm --filter @micold/client test tests/session/SessionContent.test.tsx` ->
  `Unable to find an element with text: Restart and refresh configuration` (`2 failed, 4 passed`)
- green: `orchestrator.restartSession` (api.ts, RealOrchestratorApi, mock), the `restart-session-action`
  menu item with an alert on failure, `session.restart.action` in en.json and pl.json. File:
  `6 passed`; `mise run client-test`: 2109 of 2110 passed, the one failure (`daemons.test.tsx`
  reconnect) is a flake that passes alone; typecheck and eslint clean.
- refactor: none.
