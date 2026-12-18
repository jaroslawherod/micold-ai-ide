---

description: "Task list for the daemon registry facts (M17 cut)"
---

# Tasks: Daemon registry facts, minimal (#2452)

**Input**: `specs/2452-daemon-registry-facts/` (plan.md, spec.md, data-model.md, contracts/daemon-facts.md, research.md, quickstart.md)

**Tests**: test tasks come before the code they cover (Constitution I). Each Red task first adds a stub (empty or `todo!()`-free default body) so Red is a failing assertion, not a compile error; a stub stores or sends nothing, and records the failing run (command, failing test names, reason) in the ledger.

**Documentation**: no user-facing change; no user-guide task (use the `docs-not-needed` label). T020 checks whether the link protocol doc lists capabilities.

**Constraint**: open PR #2713 rewrites `start_gate.rs`, `mcp/tools.rs` (`check_start_gate`, `affinity_cores`) and `state.rs` (`live_session_counts`). `start_gate.rs` changes only additively; `tools.rs` and `state.rs` are NOT edited.

**Format**: `[ID] [P?] [Story] Description`. `[P]` = different files, no dependency.

## Phase 1: Core (render-free)

- [x] T001 [US1] Write failing core tests in the `crates/micold-core/src/orchestrator/facts.rs` test module, with compile-level stubs added first: `DaemonFacts`, `MemoryFigures`, the constants and `from_readings`/`structural_key`/`weighted_thirds`/`capacity_thirds` with default bodies, `pub mod facts` in `orchestrator/mod.rs`, and the wire stubs the later tasks need (`ClientMsg::DaemonFacts { facts }` in `protocol/messages.rs`, `CAP_DAEMON_FACTS` in `work_order.rs`, `takes_daemon_facts()` returning `false`; `ORCHESTRATOR_CAPABILITIES` and `PROTOCOL_VERSION` unchanged; checked: no test pins `SCHEMA_HASH` or `PROTOCOL_VERSION` against a literal, and `client_api_schema.rs` / `client_api_vectors.rs` derive from `client_api` types, not link `ClientMsg`, so the stub variant turns none of them red). Tests: `from_readings` for 2 workers + 1 coordinator on 6 GiB with the default gate (counts, `worker_cap`, limit, available, floor, load limit, `weighted_thirds == 2*3+1`), no cgroup files gives `memory`, `worker_cap`, `memory_floor_mib` and `capacity_thirds` all `None` while counts, load limit, load, cores are kept (US1.4, US1.5), `available` clamped to `limit`, non-finite load dropped, `structural_key` equal when only `available_mib`/`load1` differ and different when a count, cap, floor, load limit or memory presence differs, serde round trip. Red = failing assertions against the default bodies
- [x] T002 [US1] Write failing `start_gate.rs` tests (appended at the end of its test module) for `memory_floor_mib` and `load_limit`, and the drift test: over a table of readings, `decide` refuses on memory or load exactly when the facts' own comparison does; add stub pub fns between `decide` and `mod tests`
- [x] T003 [P] [US2] Write failing `Registry::link_live` tests beside the `ended` tests in `crates/micold-core/src/orchestrator/registry.rs` (confirmed and live true; transport ended false; unconfirmed false; unknown id false), with a stub
- [x] T004 [US1] Write failing wire tests: in `crates/micold-core/src/work_order.rs` tests, `takes_daemon_facts()` is true for a set containing `daemon-facts/1` and false otherwise, and `ORCHESTRATOR_CAPABILITIES` contains `daemon-facts/1`; in `protocol/messages.rs` tests, `ClientMsg::DaemonFacts` encodes and decodes (it may already pass on the T001 variant stub: record that). `protocol/version.rs` has no test that pins the version number, so no bump test is added
- [x] T005 [US1] Implement `DaemonFacts`, `MemoryFigures`, `FACTS_MIN_INTERVAL` 1 s, `FACTS_INTERVAL` 10 s, `FACTS_STALE` 30 s, `from_readings`, `structural_key`, `weighted_thirds`, `capacity_thirds -> Option<u64>` (using `WORKER_THIRDS`/`COORDINATOR_THIRDS`) in `crates/micold-core/src/orchestrator/facts.rs` (green for T001)
- [x] T006 [US1] Implement `start_gate::memory_floor_mib` and `load_limit` (additive, between `decide` and `mod tests`; `decide` untouched; green for T002)
- [x] T007 [P] [US2] Implement `Registry::link_live` over `Slot.ended` (green for T003)
- [x] T008 [US1] Implement the capability: `CAP_DAEMON_FACTS = "daemon-facts/1"` in `ORCHESTRATOR_CAPABILITIES`, `takes_daemon_facts()`, the `ClientMsg::DaemonFacts` doc, `PROTOCOL_VERSION` 116 to 117 in `protocol/version.rs` with its doc line (green for T004)

## Phase 2: Red first for the daemon crate (stubs and the end-to-end tests)

Every stub here compiles and stores or sends nothing, so each test below is red on an assertion, never on a compile error, except guards (T012) and cases that already pass on the stubs; the red-run record says which.

- [x] T009 [US1] Write failing `FactsBook` unit tests in `crates/micold-daemon/src/orchestrator/facts.rs` with a manual `Instant`: store replaces facts and time, clear, `views` placeable table (health, `link_live`, announced, stored link equals confirmed link, age at and past `FACTS_STALE`), unannounced daemon reads unknown, facts for an unknown daemon ignored. Add compile-level stubs: `FactsBook` (store and clear do nothing, `views` empty), `FactsView`, `FactsProbe` (`views()` empty), `pub mod facts` in `orchestrator/mod.rs`, and the `FactsProbe` field on `ApiOptions` (`orchestrator/ws.rs:78`, default none; precedent `metrics`)
- [x] T010 [US1] Add the test-support and daemon stubs the e2e needs, so it compiles: `FactsTiming` (type only) in `crates/micold-daemon/src/orchestrator_link/facts.rs`, `#[doc(hidden)] spawn_timed` that ignores the timing and calls the current spawn, `LinkedDaemon::link_timed` in `tests/support/linked_daemon.rs`, an `Api` helper returning the probe in `tests/orchestrator/ws_support.rs`, and `older_daemon_with` removing `CAP_DAEMON_FACTS` (`ws_support.rs:~194-211`)
- [x] T011 [US1] Write `crates/micold-daemon/tests/orchestrator/ws_facts.rs` (and `mod ws_facts` in `tests/orchestrator/main.rs`), per plan.md Test strategy; after T001, T009 and T010, red because the stubs store nothing (record which cases were red and which already green, e.g. the no-capability, forget and transport-end cases that assert absence): (1) REAL daemon (`Api::daemon_and_state`) facts readable right after `listed_online`, stored `live_workers` rises after a session starts on it (US1.3, 1.6); (2) fake daemon (`FakeDaemon`, raw `ClientMsg::DaemonFacts`) with different figures, stored apart, replaced by a later report (US1.1, 1.2); (3) end one transport: not placeable at once, health `Online` until `LIVENESS_DEADLINE`, other placeable (US2.1); (4) stale: advance `TestClock` in steps below `PING_INTERVAL`, `FakeDaemon` answering each `LinkPing`, assert health `Online`, link up, age above `FACTS_STALE`, `placeable == false` (US2.2); (5) `older_daemon_with` (a real daemon without the capability): unknown, link stays (US2.3); (6) forget clears (US2.4); (7) relink clears then first report restores (US2.5). Record the red run (command, failing test names, reason); it goes green with T013 to T018
- [x] T012 [US2] Write the US2.6 test in `crates/micold-daemon/tests/orchestrator_dial/facts.rs` (and `mod facts` in `tests/orchestrator_dial/main.rs`) against the scripted orchestrator (`Incoming::accepted()` sends empty capabilities): no `DaemonFacts` within the shortened interval (via `link_timed`) and the link stays up. It is a guard that is green on the stubs; record that run, and after T018 prove its strength by bypassing the capability gate for one run, recording the red result, then restoring the gate

## Phase 3: Orchestrator side (keep and read)

- [x] T013 [US1] Implement `FactsBook`, `StoredFacts`, `FactsView` (no serde), `FactsProbe` (`Weak<Shared>`, `views()`) replacing the T009 stubs; `Shared` owns `Arc<FactsBook>`; the probe is filled when the orchestrator starts and carried in `ApiOptions` (green for T009)
- [x] T014 [US1] Write failing link tests (daemon crate `orchestrator/link.rs` test module), with stubs (`Inbound::Facts` variant, `facts_cap` field, store and clear calls that do nothing): `inbound()` returns `Inbound::Facts` only with `facts_cap`, else `Handled`; `steady()` stores it after the `Stale` return; the `Ok` branch after `registry.confirm` clears the daemon's facts; forget (`directory.rs`, `Forgotten::Removed`) clears
- [x] T015 [US1] Implement the T014 behaviours (`facts_cap` computed like `peer`, `link.rs:~626-628`; store, clear at confirm, clear at forget); green for T014

## Phase 4: Daemon side (report)

- [x] T016 [US1] Write failing readings and reporter tests, with stubs: `crates/micold-daemon/src/facts_readings.rs` (new, plus `pub mod facts_readings` in `crates/micold-daemon/src/lib.rs`) where the readings equal the gate's for the same sessions (memory hub snapshot, `/proc/loadavg`, `live_session_counts`, cores via `sched_getaffinity` as #2713's `affinity_cores`); in `orchestrator_link/facts.rs` the send rule (sends at confirm; a role-count change sends after `min_interval` and not before; a change of `available_mib` or `load1` alone does not send; sends after `interval`), with a manual clock
- [x] T017 [US1] Implement `facts_readings.rs` (new readings function; `check_start_gate` NOT touched) and the reporter plus the `FactsTiming` fields in `orchestrator_link/facts.rs`; green for T016
- [x] T018 [US1] Announce `daemon-facts/1` in the daemon's `CAPABILITIES`; add `attempt_caps` in `dial.rs` returning the verdict set (`attempt_peer` maps it to its bool); add the report `select!` arm in `steady_peer`; make `spawn_timed` pass `FactsTiming` through `spawn_link`, `run`, `Link`. T011 goes green here, and T012's strength check runs

## Phase 5: Polish (the close unit does these when no code changes)

- [ ] T019 Run quickstart steps 1 to 4 and record results in `specs/2452-daemon-registry-facts/quickstart.md`
- [ ] T020 `grep -rn "migration/1" docs`; if a link protocol doc lists capabilities add `daemon-facts/1`
- [ ] T021 Follow-up note in the ledger: after #2713 merges, `start_gate::decide` calls `memory_floor_mib`/`load_limit` and `check_start_gate` calls the `facts_readings` function (one `affinity_cores`)

## Dependencies

T001 -> T005; T002 -> T006; T003 -> T007; T004 after T001 -> T008 (after T005); T009 after T005, T007, T008 -> T013; T010 after T009 (adds `pub mod facts` in `orchestrator_link/mod.rs`); T011 after T001, T009, T010 (written before T013); T012 after T010; T014 after T013 -> T015; T016 after T005, T006, T010 -> T017; T018 after T008, T010, T015, T017 (T011 green, T012 strength check); T019 to T021 last.

## Implementation Strategy

One milestone: tests first in each phase on compile-level stubs, each Red run recorded in the ledger, the e2e (T011) red before the orchestrator and daemon code lands and green at T018.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Daemon facts pushed, kept and read 🎯 MVP

- **Tasks**: T001–T018
- **Deliverable**: a real daemon pushes its `DaemonFacts` over its orchestrator link (when the verdict lists `daemon-facts/1`), and the orchestrator keeps them per daemon with a freshness time and reads a `placeable` view that turns false on a dropped transport, a stale report, a missing capability, a relink or a forgotten daemon.
- **Satisfies**: US1 acceptance scenarios 1–6; US2 acceptance scenarios 1–6; FR-001 to FR-009
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_facts`; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator_dial`; `scripts/build-lock.sh cargo test -p micold-core orchestrator::facts`, then `... -p micold-core work_order`, then `... -p micold-core protocol::messages`, then `... -p micold-daemon --lib orchestrator::facts`, then `... -p micold-daemon --lib orchestrator::link`, then `... -p micold-daemon --lib facts_readings`, then `... -p micold-daemon --lib orchestrator_link::facts`, then `... -p micold-core start_gate`, then `... -p micold-core registry` (one filter per run), or `mise run test-core`
- **Depends on**: —
- **Tier**: full

The Polish tasks T019–T021 change no code and go to the close unit.
