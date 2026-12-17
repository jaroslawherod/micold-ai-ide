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

## Cycle 7: A7 (T006, T009) `restart_session` begins the task of an untasked location

- test: `crates/micold-daemon/tests/orchestrator/ws_session_token.rs`
  `restart_session_begins_the_task_of_an_untasked_location_and_binds_its_upstream` (a never-started
  structured session from `daemon_holding`, the upstream mapped after, no task held)
- red: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator restart_session_begins`
  -> `panicked at ws_session_token.rs:762:5` `{"code":"refused","id":5,"message":"this request is not served here","reason":"unsupported","type":"error"}`
- green (T009): `InProcess::restart` in `orchestrator/directory.rs`: `find_session` (else
  `not_found`); unless `TaskBook::work_order_at` finds a work order at the worktree dir,
  `hold_location` with `Hold::Change` when `held_of(identity)` lists the location task on that
  daemon, else `Hold::Begin` (a refusal fails the request first); `SessionStop` when
  `summary_is_hosted`; `SessionRestart { allow_additional_session: true }`; Ping/Pong as
  `dismiss_oom`. `restart_session` impl delegates to it. `1 passed`.
- refactor: none.

## Cycle 8: A8, A9 restart of a live session; unmap then restart

- tests: `restart_session_resumes_a_live_session_with_the_newly_mapped_upstream` (org token books
  the task at create, mapping after, restart -> `starts == 2`, `--resume` in `argv-record`,
  `micold-metrics` in the binding file), `restart_session_after_an_unmapping_drops_the_entry_and_its_token_is_refused`
- first run: `test result: ok. 3 passed` (T009 already in)
- red (deliberate mutants, `/tmp/t2630/mut.sh`, reverted):
  - A8: `if false && summary_is_hosted(..)` (no `SessionStop`) -> `panicked at support.rs:46:29`
    `the CLI starts again: nothing within 20s`
  - A9: `SessionRestart` replaced by `SessionStop` -> `the CLI starts again: nothing within 20s`
  - note: skipping the hold of a booked location keeps A8 green: `map_project_upstreams` already
    re-orders booked location tasks (research R2), so `Hold::Change` in the restart only matters
    when that re-order was missed.
- green: no code change. refactor: none.

## Cycle 9: A10 restart in a work order's folder keeps one entry per upstream

- test: `restart_session_in_a_work_orders_folder_keeps_one_entry_per_upstream` (a work-order
  `TaskRow` seeded in the orchestrator's book through `SqlTaskBookStore::put`, the order held on
  the daemon with `begin_session_task`, the session created and started daemon-side)
- first run: `ok. 1 passed`
- red (mutant `if true {` for the `work_order_at` skip) -> `panicked at ws_session_token.rs:961:5`
  `{"code":"refused","id":5,"message":"could not hold the task's token: a task is already running in /tmp/.tmpYygYju","reason":"refused","type":"error"}`
- green: no code change. refactor: none.

## Cycle 10: A11, A14 unknown session; refused hold leaves the session running

- tests: `restart_session_of_an_unknown_daemon_or_session_is_not_found`,
  `a_refused_hold_fails_restart_session_and_leaves_the_session_running` (`daemon_lacking`
  `mcp-relay/1`, live structured session, upstream mapped after: `upstream_unsupported`,
  `is_hosted` still, `starts == 1`)
- first run: unknown daemon answered `{"code":"refused",...,"reason":"not_permitted"}`: the access
  check runs before the directory, as for `end_session`; the test pins `not_permitted` for an
  unknown daemon (contracts/client-api.md says `not_found`: open). Then `ok`.
- red (mutants): `no_session(session)` -> `ApiError::refused("x","y")` -> `ws_session_token.rs:994:5`
  `left: String("refused") right: "not_found"`; the hold skipped (`if false {`) ->
  `ws_session_token.rs:1023:5` `{"id":6,"type":"ok"}` `left: Null right: "upstream_unsupported"`.
  A failed hold (the daemon refusing the order) is Cycle 9's mutant red.
- green: no code change. refactor: none.

## Cycle 11: A12, A13 tool server toggled after start; crash respawn

- tests: `restart_session_binds_a_session_started_with_the_tool_server_off`,
  `a_crash_respawn_keeps_a_session_started_unbound_unbound` (PTY Claude session from the client,
  `structured: false`; `live_session(id).kill()` then `supervise_exited_sessions`)
- first run: `2 passed` (daemon unchanged, ledger D7)
- red (mutants in `src/state.rs` `tool_server_binding`, reverted):
  - A12: `if respawn && !server.is_bound(id)` -> `if !server.is_bound(id)` ->
    `the session's binding file is written: nothing within 20s`
  - A13: the same line -> `if false {` -> `ws_session_token.rs:1099:5`
    `a session started unbound stays unbound across a crash`
- green: no code change. refactor: none.

## Cycle 12: A15 a daemon-side start asks the orchestrator nothing

- test: `a_daemon_side_start_asks_the_orchestrator_nothing` (mapped project, daemon-side create and
  start at an untasked location: binding `["micold"]`, no location entries, `held()` empty, audit
  row count unchanged, no `UPSTREAM_KEY` under the binding directory)
- first run: `ok. 1 passed`
- red: no mutant: the daemon has no orchestrator request path to mutate (FR-013 is an absence);
  the test pins it as a characterization.
- final: `cargo fmt --all`, `cargo clippy -p micold-core -p micold-daemon --all-targets -- -D warnings`
  clean; `--test orchestrator ws_session_token` 20 passed, `ws_upstreams` 10, `ws_viewer` 8;
  `--lib task_book` 15.

## Cycle 13: E1 E2E restart and refresh configuration (T012)

- tests: `crates/micold-e2e/tests/tokens/restart_refresh.rs` (kind: real Claude Code session started
  unmapped, seeded conversation, upstream added and mapped, `restart_session`: binding file names
  `micold-<name>` with relay path and token and no secret, session still listed, history file kept) and
  `apps/client/e2e/session-restart-refresh.spec.ts` (mock build, chromium/firefox/webkit: earlier
  message, upstream mapped in Settings, Tokens, menu item `restart-session-action` fully in viewport,
  click, no failure alert, history kept). The mock's `restartSession` is a no-op, so the MCP config
  half lives in the kind test. The spec sits beside its neighbours in `apps/client/e2e/`, not in
  `e2e/ui/` (a placeholder directory nothing runs).
- red: test-after, written after T011; red not observable here (no kind cluster; pnpm is not on this
  host's PATH, so Playwright did not run). Observed: `cargo clippy -p micold-e2e --all-targets
  -- -D warnings` clean, `cargo fmt --all`, `npx tsc --noEmit` and eslint of the spec clean.
- left to CI: the kind `tokens` suite and the client-e2e job run both.

## Cycle 14: review A F1, a mapping change on a daemon without relay support keeps the git token

- test: `ws_upstreams::a_mapping_on_a_daemon_without_the_relay_keeps_the_git_token` (daemon lacking
  `mcp-relay/1`, session running with the org token, an upstream mapped to its project).
- red: `assertion left == right failed: the git token was revoked; left: None, right:
  Some("fake-good-org-token-for-max-speed")`: the refused re-order sent `TokenRevoke`.
- green: `MapProjectUpstreams` calls the new `project_upstreams_changed`; `rehold_project` keeps the
  token (warn log) when only upstreams changed and the refusal is `upstream_unsupported`, since the
  held token is still the one the project maps; other refusals still revoke. `ws_upstreams` 11/11 pass.

## Cycle 15 (M2): A16 relay-unavailable notice in the client's session row (outer)

- test: `ws_upstreams::a_session_without_a_relay_shows_the_relay_unavailable_notice_with_names_only`
  (tool server, no relay, `metrics` mapped, session created; `list_sessions` row).
- red: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_upstreams::a_session_without_a_relay_shows_the_relay_unavailable_notice_with_names_only -- --exact`:
  `left: Null right: Object {"kind": String("relay_unavailable"), "upstreams": Array [String("metrics")]}`.
- green: after T018 (the notice map in `state.rs`, filled into the summary; `with_relay_servers`
  returns the reason): `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_`: 301 passed
  (ws_upstreams 12). A16 needed an AI-CLI session: a terminal session's CLI is killed and removed,
  which drops its notice, as intended.

## Cycle 16 (M2): U3 BindingNotice from every SkipReason

- test: `mcp::binding::relay_tests::every_skip_reason_has_a_notice_naming_only_names_and_files`.
- red (stub mapping every reason to `Disabled`): `cargo test -p micold-core --lib every_skip_reason_has_a_notice`:
  `left: Object {"kind": String("disabled")} right: Object {"kind": String("unsupported"), "reason": String("Pi has no MCP support")}`.
- green: the `From` match; `mcp::binding` 4/4. Refactor: D11 split (postcard cannot decode an
  internally tagged enum): wire `BindingNotice` externally tagged, client `ClientBindingNotice`
  tagged by `kind`; the test now checks postcard round trip and the client JSON.

## Cycle 17 (M2): U4 SessionSummary.binding_notice, absent reads as none

- test: `protocol_roundtrip::the_binding_notice_rides_the_summary_and_is_none_when_absent`.
- red: first run `postcard decode: WontImplement` (the internally tagged enum), which led to D11.
- green: after D11, `cargo test -p micold-core --test main -- protocol_roundtrip schema_hash client_api_vectors`: 85 passed.
  Protocol 113 -> 114 (version.rs note, schema_hash.rs constant, roundtrip version assertion).

## Cycle 18 (M2): U5-U7 daemon notice per skip reason, cleared by a bound start, unbound_at_start on respawn (T015)

- tests: `mcp_binding_spawn` (the skip-reason tests now also assert `state.binding_notice(id)`;
  `a_bound_start_clears_the_notice_an_unbound_one_left`; the U222 respawn asserts `unbound_at_start`).
- red: written before T018 against the `binding_notice` accessor; the red output was not recorded
  in the part that wrote them (session ended before the log entry).
- green: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_binding_spawn`: 19 passed.

## Cycle 19 (M2): T019 the client renders each notice kind

- test: `apps/client/tests/session/SessionContent.test.tsx` *binding notice* (`it.each` over every
  kind, nothing when fully bound; review A F4 added an unknown kind).
- red: written before T020's `bindingNoticeText`; the red output was not recorded.
- green: `pnpm --filter @micold/client test -- tests/session/SessionContent.test.tsx`: 16 passed.

## Cycle 20 (M2): T022 delete leaves no binding file, notice or usable token (US4)

- tests: `ws_session_token` delete clean-up tests (two sessions, delete one then the last; the work
  order's folder).
- no red: they pin the existing delete path (research R5); no leak was found, so `state.rs` needed
  no fix. The notice entry is dropped where `env_received`'s is.
- green: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_session_token`: 19 passed.
