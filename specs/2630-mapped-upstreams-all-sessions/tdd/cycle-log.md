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
