---

description: "Task list for the daemon registry facts (M17 cut)"
---

# Tasks: Daemon registry facts, minimal (#2452)

**Input**: `specs/2452-daemon-registry-facts/` (plan.md, spec.md, data-model.md, contracts/daemon-facts.md, research.md, quickstart.md)

**Tests**: test tasks come before the code they cover (Constitution I). Each Red task first adds a stub (empty or `todo!()`-free default body) so Red is a failing assertion, not a compile error, and records the failing run (command, failing test names, reason) in the ledger.

**Documentation**: no user-facing change; no user-guide task (use the `docs-not-needed` label). T020 checks whether the link protocol doc lists capabilities.

**Constraint**: open PR #2713 rewrites `start_gate.rs`, `mcp/tools.rs` (`check_start_gate`, `affinity_cores`) and `state.rs` (`live_session_counts`). `start_gate.rs` changes only additively; `tools.rs` and `state.rs` are NOT edited.

**Format**: `[ID] [P?] [Story] Description`. `[P]` = different files, no dependency.

## Phase 1: Core (render-free)

- [ ] T001 [US1] Write failing core tests (stub `DaemonFacts` and fns with default bodies) in `crates/micold-core/src/orchestrator/facts.rs` test module: `from_readings` for 2 workers + 1 coordinator on 6 GiB with the default gate (counts, `worker_cap`, limit, available, floor, load limit, `weighted_thirds == 2*3+1`), no cgroup files gives `memory`, `worker_cap`, `memory_floor_mib` and `capacity_thirds` all `None` while counts, load limit, load, cores are kept (US1.4, US1.5), `available` clamped to `limit`, non-finite load dropped, `structural_key` equal when only `available_mib`/`load1` differ and different when a count, cap, floor, load limit or memory presence differs, serde round trip, `ClientMsg::DaemonFacts` decode
- [ ] T002 [US1] Write failing `start_gate.rs` tests (appended at the end of its test module) for `memory_floor_mib` and `load_limit`, and the drift test: over a table of readings, `decide` refuses on memory or load exactly when the facts' own comparison does; add stub pub fns between `decide` and `mod tests`
- [ ] T003 [P] [US2] Write failing `Registry::link_live` tests beside the `ended` tests in `crates/micold-core/src/orchestrator/registry.rs` (confirmed and live true; transport ended false; unconfirmed false; unknown id false), with a stub
- [ ] T004 [US1] Add `crates/micold-core/src/orchestrator/facts.rs` (`DaemonFacts`, `MemoryFigures`, `FACTS_MIN_INTERVAL` 1 s, `FACTS_INTERVAL` 10 s, `FACTS_STALE` 30 s, `from_readings`, `structural_key`, `weighted_thirds`, `capacity_thirds -> Option<u64>` using `WORKER_THIRDS`/`COORDINATOR_THIRDS`) and `pub mod facts` in `orchestrator/mod.rs`
- [ ] T005 [US1] Implement `start_gate::memory_floor_mib` and `load_limit` (additive, between `decide` and `mod tests`; `decide` untouched)
- [ ] T006 [P] [US2] Implement `Registry::link_live` over `Slot.ended`
- [ ] T007 [US1] Add `CAP_DAEMON_FACTS = "daemon-facts/1"` to `work_order.rs` (`ORCHESTRATOR_CAPABILITIES`, `takes_daemon_facts()`), `ClientMsg::DaemonFacts { facts }` in `protocol/messages.rs`, `PROTOCOL_VERSION` 116 to 117 in `protocol/version.rs` with its doc line; core tests of the capability helpers

## Phase 2: Orchestrator side (keep and read)

- [ ] T008 [US1] Write failing `FactsBook` unit tests in `crates/micold-daemon/src/orchestrator/facts.rs` with a manual `Instant`: store replaces facts and time, clear, `views` placeable table (health, `link_live`, announced, stored link equals confirmed link, age at and past `FACTS_STALE`), unannounced daemon reads unknown, facts for an unknown daemon ignored; stub `FactsBook`/`FactsView`/`FactsProbe`
- [ ] T009 [US1] Implement `FactsBook`, `StoredFacts`, `FactsView` (no serde), `FactsProbe` (`Weak<Shared>`, `views()`); `Shared` owns `Arc<FactsBook>`; `ApiOptions` carries the probe (precedent `metrics`, `mod.rs`)
- [ ] T010 [US1] Write failing link tests (daemon crate `orchestrator/link.rs` test module): `inbound()` returns `Inbound::Facts` only with `facts_cap`, else `Handled`; `steady()` stores it after the `Stale` return; the `Ok` branch after `registry.confirm` clears the daemon's facts; forget (`directory.rs`, `Forgotten::Removed`) clears. Then implement them (`facts_cap` computed like `peer`, `link.rs:~626-628`)

## Phase 3: Daemon side (report)

- [ ] T011 [US1] Write failing readings and reporter tests: in `crates/micold-daemon/src/facts_readings.rs` the readings equal the gate's for the same sessions (memory hub snapshot, `/proc/loadavg`, `live_session_counts`, cores via `sched_getaffinity` as #2713's `affinity_cores`); in `orchestrator_link/facts.rs` the send rule (sends at confirm; a role-count change sends after `min_interval` and not before; a change of `available_mib` or `load1` alone does not send; sends after `interval`); stubs
- [ ] T012 [US1] Implement `src/facts_readings.rs` (new readings function; `check_start_gate` NOT touched) and `orchestrator_link/facts.rs` (`FactsTiming`, reporter)
- [ ] T013 [US1] Announce `daemon-facts/1` in the daemon's `CAPABILITIES`; add `attempt_caps` in `dial.rs` returning the verdict set (`attempt_peer` maps it to its bool); add the report `select!` arm in `steady_peer`; add `#[doc(hidden)] spawn_timed` passing `FactsTiming` through `spawn_link`, `run`, `Link`
- [ ] T014 [P] [US1] Test support: `LinkedDaemon::link_timed` in `tests/support/linked_daemon.rs`, an `Api` helper and the probe in `tests/orchestrator/ws_support.rs`; make `older_daemon_with` remove `CAP_DAEMON_FACTS` (`ws_support.rs:~194-211`)

## Phase 4: End to end (mandatory)

- [ ] T015 [US1] Write `crates/micold-daemon/tests/orchestrator/ws_facts.rs` FIRST (and `mod ws_facts` in `tests/orchestrator/main.rs`), red on the stubs, per plan.md Test strategy: (1) REAL daemon (`Api::daemon_and_state`) facts readable right after `listed_online`, stored `live_workers` rises after a session starts on it (US1.3, 1.6); (2) fake daemon (`FakeDaemon`, raw `ClientMsg::DaemonFacts`) with different figures, stored apart, replaced by a later report (US1.1, 1.2); (3) end one transport: not placeable at once, health `Online` until `LIVENESS_DEADLINE`, other placeable (US2.1); (4) stale: advance `TestClock` in steps below `PING_INTERVAL`, `FakeDaemon` answering each `LinkPing`, assert health `Online`, link up, age above `FACTS_STALE`, `placeable == false` (US2.2); (5) `older_daemon_with` without the capability: unknown, link stays (US2.3); (6) forget clears (US2.4); (7) relink clears then first report restores (US2.5). Record the red run, then it goes Green with T004 to T014
- [ ] T016 [US2] Write `crates/micold-daemon/tests/orchestrator_dial/` test for US2.6 against the scripted orchestrator (`Incoming::accepted()` sends empty capabilities): no `DaemonFacts` within the shortened interval and the link stays up; record its red run before T013

## Phase 5: Polish (done in the close PR if it changes no code)

- [ ] T017 Run quickstart steps 1 to 4 and record results in `specs/2452-daemon-registry-facts/quickstart.md`
- [ ] T018 `grep -rn "migration/1" docs`; if a link protocol doc lists capabilities add `daemon-facts/1`
- [ ] T019 Follow-up note in the ledger: after #2713 merges, `start_gate::decide` calls `memory_floor_mib`/`load_limit` and `check_start_gate` calls the `facts_readings` function (one `affinity_cores`)

## Dependencies

T001 -> T004; T002 -> T005; T003 -> T006; T007 after T004; T008 -> T009 (after T004, T006, T007); T010 after T009; T011 -> T012 (after T004, T005); T016 before T013; T013 after T012 and T007; T014 parallel with T012; T015 written before T009 and green after T014; T017 to T019 last.

## Implementation Strategy

One milestone: tests first in each phase, each Red run recorded in the ledger, the e2e (T015) red before the orchestrator and daemon code lands and green at the end.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Daemon facts pushed, kept and read 🎯 MVP

- **Tasks**: T001–T016
- **Deliverable**: a real daemon pushes its `DaemonFacts` over its orchestrator link (when the verdict lists `daemon-facts/1`), and the orchestrator keeps them per daemon with a freshness time and reads a `placeable` view that turns false on a dropped transport, a stale report, a missing capability, a relink or a forgotten daemon.
- **Satisfies**: US1 acceptance scenarios 1–6; US2 acceptance scenarios 1–6; FR-001 to FR-009
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_facts`; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator_dial`; `cargo test -p micold-core facts start_gate registry`
- **Depends on**: —
- **Tier**: full

The Polish tasks T017–T019 change no code and go to the close unit.
