# Tasks: Coordinator pods (#2460, with the state area of #2453)

**Input**: `specs/2460-coordinator-pods/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)
**Prerequisite for every implementation task**: M12a (#2451) is on origin/main (plan, *Merge order after M12a*); each
milestone unit checks it after `branch-start.sh` and returns `blocked` if not.
**Tests**: test-first (Constitution I): in each phase the test tasks come before the code they cover, and are run red
first. **Documentation**: the user-guide tasks sit in the milestone that ships the behaviour (Constitution VII).
**Format**: `[ID] [P?] [Story] Description` with the file path. `[P]` = disjoint files.

## Phase 1: Setup and foundation (M1)

- [x] T001 [US5] Test: round-trip serde of `CoordinatorSessionStart`, `CoordinatorLedgerWrite`, `CoordinatorAreaRemove` and their answers, and the one `PROTOCOL_VERSION` bump, in `crates/micold-core/tests/schema_hash.rs` and `crates/micold-core/src/protocol/messages.rs` tests (contracts/link-protocol.md)
- [x] T002 [US5] Add the three link messages and answers to `crates/micold-core/src/protocol/messages.rs`; bump `PROTOCOL_VERSION` once in `crates/micold-core/src/protocol/version.rs`; add `CAP_COORDINATOR_AREA = "coordinator-area/1"` to `crates/micold-core/src/work_order.rs`; `Project::area: Option<CoordinatorAreaTag>` in `crates/micold-core/src/project.rs`
- [x] T003 [P] [US5] Test: `crates/micold-core/src/orchestrator/briefing.rs` unit tests: first briefing names the coordinator and its projects, "no projects" sentence for an empty selection, never a daemon id (FR-011, FR-021, SC-006)
- [x] T004 [US5] `crates/micold-core/src/orchestrator/briefing.rs` (`Briefing::first`, `render`) and the `pub mod` and re-export in `crates/micold-core/src/orchestrator/mod.rs`
- [x] T005 [US5] Test (red first): `SqlCoordinatorRuntimeStore` round-trips both tables (`coordinator_areas`, `coordinator_runtime`) on SQLite and PostgreSQL, record survives a reopen, in `crates/micold-daemon/tests/orchestrator/coordinator_runtime_store.rs`
- [x] T006 [US5] Migration `0019_coordinator_runtime.sql` (sqlite and postgres; next free number after M12a) in `crates/micold-daemon/migrations/{sqlite,postgres}/`, fixtures `crates/micold-daemon/tests/fixtures/orchestrator/{sqlite,postgres}/v0019.sql`, `crates/micold-daemon/src/orchestrator/db/mod.rs` and `crates/micold-daemon/src/orchestrator/db/coordinator_runtime.rs`

## Phase 2: User Story 5 - state area (P1, M1) 🎯

- [x] T007 [US5] Test (red first): `crates/micold-daemon/tests/state_area.rs` (real git in a temp data dir; wire it in `every_test_file_is_wired`): layout (FR-017), reuse on second start (`area_created: false`), one commit per settled change within 2 s, ledger write committed, remove leaves no directory, area survives a reopen of the data dir (FR-019, FR-020, SC-007)
- [x] T008 [US5] `crates/micold-daemon/src/state_area.rs`: create (`git init`, layout, initial commit, `.git/info/exclude`, worktree `state`), `notify` commit watcher, ledger write, remove; watcher restarted on boot
- [x] T009 [US5] Test: second session in the area is refused (`Occupied`); resume and `/clear` keep the binding; role `coordinator` depth 0 in `neighbourhood`; tagged project absent from `project_identities`, the registry sync and user `ProjectAdd/Remove/Rename` (FR-018), extending the `one_session_per_worktree.rs` and `cleared_session_restart.rs` fixtures in `crates/micold-daemon/tests/`
- [x] T010 [US5] Tagged project and coordinator-role session creation in `crates/micold-daemon/src/state.rs`, `crates/micold-daemon/src/catalog.rs`; the three `ClientMsg` arms in `crates/micold-daemon/src/server.rs`; announce `coordinator-area/1` and skip tagged projects in `crates/micold-daemon/src/orchestrator_link/mod.rs`, `orchestrator/list.rs`, `orchestrator/watch.rs`
- [x] T011 [US5] Test: `crates/micold-daemon/tests/orchestrator/ws_coordinator_runtime.rs`: `start_coordinator_session` refuses `implicit`, `removed`, a dedicated pod, an offline or too old daemon; empty selection accepted and not stopped by an emptied selection; `remove_coordinator` removes areas online at once and offline as `remove_pending`, sent and deleted on the daemon's next `linked` (FR-020 orchestrator side, FR-021)
- [x] T012 [US5] `crates/micold-daemon/src/orchestrator/coordinator_runtime.rs` (service), the `directory.rs` conversations for the three link messages, the pending-removal send once per link (`directory.rs` `on_each_link`), and the request arms in `ws.rs` and `crates/micold-core/src/client_api/{messages.rs,classify.rs}` (`start_coordinator_session`, `get_coordinator_runtime`, `CoordinatorRuntimeView`; area part of `remove_coordinator`); wiring in `orchestrator/mod.rs`; regenerate `packages/protocol/{schema/client-api.schema.json,src/generated/client-api.ts}`
- [x] T013 [US5] Kind e2e C1 to C3: `scripts/e2e-kind-coordinator-area.sh`, sourced by `scripts/e2e-kind.sh` in the `provisioner` shard (no `scripts/e2e-inventory.txt` rows: that registry covers only the `kube-prod-e2e` shards, and its test refuses a shard outside them; see drift-M1.md)
- [x] T014 [US5] User guide `docs/user-guide/coordinators.md` (state area, what survives a daemon restart), entry in `docs/SUMMARY.md`

**Checkpoint M1**: C1 to C3 pass; `scripts/build-lock.sh cargo test -p micold-daemon --test main state_area`.

## Phase 3: User Stories 1 and 2 - dedicated pod and bounded replacement (P1, M2)

- [x] T015 [P] [US1][US2] Test: core unit tests in `crates/micold-core/src/orchestrator/coordinator_pod.rs`: `step` for start, `starting` to `running` only after link plus session, 3 failed attempts end `failed`, listener-not-running uncounted, an interrupted start uncounted, series window 600 s, `start_coordinator` resets (FR-004, FR-005)
- [x] T016 [US1][US2] `crates/micold-core/src/orchestrator/coordinator_pod.rs`: `PodState`, `PodRecord`, `Observation`, `Effect`, `step()`, `Bounds::default()` (data-model.md)
- [x] T017 [US1] Test: `TemplateApi` reads the template's coordinator entry (resources, retention) with a fake; `keep` gives `coordinator.pod.retention_keep` and no attempt (FR-003); then `TemplateApi` and `KubeTemplates::get` in `crates/micold-daemon/src/orchestrator/provisioning/crd.rs`, the enrol bound from `MICOLD_PROVISION_CRD_ENROL_SECS` in `config.rs`, the chart value and env in `deploy/helm/micold/values.yaml` and `templates/`
- [x] T018 [US1][US2] Test (red first): `crates/micold-daemon/tests/orchestrator/coordinator_pods.rs` with `FakeInstances` and a fake clock: one instance per create, `running` only after link plus session, projects added by URL, record survives a store reopen (FR-001, FR-002, FR-004, FR-006); never-enrolling image ends `failed` after exactly 3 instances (FR-005, SC-002); provisioner off or backend `pod` gives no dedicated pod (US1.4); units started on the dedicated daemon attributed to it
- [x] T019 [US1] `crates/micold-daemon/src/orchestrator/coordinator_pods.rs` (reconcile task per coordinator, effects through `Supervisor::start`/`remove`, one row per attempt), `coordinator_hooks.rs` (adapter), the one `CoordinatorHooks` call after `create_coordinator` commits in `tokens.rs`, `start_coordinator` in `ws.rs` and `client_api/`, `record_unit` attribution in `directory.rs`, `NewUnit::for_coordinator` in `orchestrator/unit.rs` and `UnitStore::start_unit` in `orchestrator/store.rs` (+ `MemoryUnitStore`), wiring in `orchestrator/mod.rs`
- [x] T020 [P] [US1] Test: in `crates/micold-daemon/tests/orchestrator/coordinator_provisioning.rs`, the provisioning service refuses `Stop`, `Remove`, `Replace`, `Edit`, `Start` of a coordinator-owned row with `coordinator_owned`; `summary_of` carries `coordinator {id, name, state, cause}` (FR-015); client test `apps/client/tests/settings/provisionedDaemons.test.tsx`
- [x] T021 [US1] `crates/micold-daemon/src/orchestrator/provisioning/service.rs` (refusal, `summary.coordinator`), `apps/client/src/features/settings/ProvisionedDaemons.tsx`, i18n keys `coordinator.*` in `apps/client/src/i18n/{en,pl}.json`, regenerated protocol schema
- [x] T022 [US2] Kind e2e C4 to C6: new `coordinator` shard `scripts/e2e-kind-coordinator.sh`, `deploy/helm/micold/ci/coordinator.yaml` (enrol 30 s, relink 150 s), the shard row in `.github/workflows/ci.yml`, `scripts/e2e-kind.sh`, `scripts/e2e-inventory.txt`, `scripts/tests/e2e-images.test.sh` (FR-016)
- [ ] T023 [US1] User guide: `docs/user-guide/coordinators.md` (dedicated pod, states and causes, bounds), `docs/user-guide/provisioned-daemons.md`, `docs/user-guide/daemon-templates.md` (coordinator entry, retention)

**Checkpoint M2**: C4 to C6 pass in the `coordinator` shard; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator coordinator_`.

## Phase 4: User Stories 3 and 4 - loss, recovery and removal (P1/P2, M3)

- [ ] T024 [P] [US3] Test: core unit tests in `crates/micold-core/src/orchestrator/coordinator_pod.rs` for loss: relink at 179 s keeps and 181 s loses; session listed sends nothing; session missing sends one `require_existing_area` start; `area_missing` is one loss, `Started` one session end, `Occupied` kept and nothing counted; a loss within 600 s counts; a fresh volume counts once (FR-008, FR-009, SC-003)
- [ ] T025 [US3] Extend `crates/micold-core/src/orchestrator/coordinator_pod.rs`: observations (instance absent or `Failed`, link down past `relink`, session gone), `recovering`, `Briefing::after_loss` and `after_session_end` in `briefing.rs`
- [ ] T026 [US3] Test (red first) in `crates/micold-daemon/tests/orchestrator/coordinator_pods.rs`: old row removed, old id revoked, running units `stopped` with the daemon kept, new row; the briefing built from store reads only (unreachable fake old daemon), names projects and the interrupted unit, no daemon id (FR-010, FR-011, FR-012, SC-006)
- [ ] T027 [US3] Test in `crates/micold-daemon/tests/orchestrator/coordinator_pods.rs`: restart the in-process orchestrator mid-start, mid-recovery and mid-removal on one store: never two instances, the interrupted start's instance taken over on the same row, series count unchanged (FR-013, FR-014, SC-004)
- [ ] T028 [US3] Recovery in `crates/micold-daemon/src/orchestrator/coordinator_pods.rs` (retire via `Supervisor::remove` and `revoke_daemon`, units stopped, recovery briefings), take-over of a `Failed {interrupted}` row through crd `ensure` in `provisioning/crd.rs` and `Failed -> Starting` in `check_transition`, restore on start in `orchestrator/mod.rs` after `Supervisor::restore`, wake on `linked` in `link.rs`, `MICOLD_COORDINATOR_RELINK_SECS` in `config.rs` and the chart
- [ ] T029 [US4] Test in `crates/micold-daemon/tests/orchestrator/coordinator_pods.rs`: removal of a dedicated coordinator: `Supervisor::cancel` of a start in flight leaves no instance and never `running`; removal during recovery creates no new instance after `removing`; two removals give one effect; area rows deleted, `removed` (FR-007, SC-005)
- [ ] T030 [US4] Removal path in `coordinator_pods.rs` and `remove_coordinator` in `ws.rs`/`coordinator_runtime.rs` (`removing` wins over any recovery effect, cancel, end session, `Supervisor::remove`, delete area rows)
- [ ] T031 [US3] Kind e2e C7 to C9 in `scripts/e2e-kind-coordinator.sh` (pod and claim deleted, orchestrator restart with instance count sampled every 2 s, removal leaves nothing within 60 s) and `scripts/e2e-inventory.txt`
- [ ] T032 [US3] User guide `docs/user-guide/coordinators.md` (recovery, what is lost with a pod, removal)

**Checkpoint M3**: C7 to C9 pass; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator coordinator_`.

## Dependencies and order

Phase 1 then 2 are M1; Phase 3 needs M1 (the area and runtime service); Phase 4 needs M2 (the reconcile task). Within a
phase, tests precede their code. Milestone sizes and why none is split: ledger decision D12. Everything needs M12a (#2451) on main.

## Implementation Strategy

MVP is M1 (state area, no pod). M2 adds the pod start, M3 the recovery and removal. No other order is valid.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). All three belong to #2460 (M1 also `Refs #2453`).

### M1 — State area 🎯 MVP

- **Tasks**: T001–T014
- **Deliverable**: a coordinator's session runs in its own git-backed state area on a chosen daemon, committed on change, surviving a daemon restart and removed with the coordinator (observable through `start_coordinator_session` and `get_coordinator_runtime`)
- **Satisfies**: US5 acceptance scenarios 1–5; FR-011 (first start), FR-017 to FR-021; SC-007 (first half)
- **Verify**: kind e2e C1 to C3 (`scripts/e2e-kind-coordinator-area.sh`, label `run-e2e`); `scripts/build-lock.sh cargo test -p micold-daemon --test main state_area`
- **Depends on**: M12a (#2451)
- **Tier**: full

### M2 — Dedicated pod start

- **Tasks**: T015–T023
- **Deliverable**: creating a coordinator starts its own daemon pod from the template's coordinator entry, `running` only after enrolment, link and session; a pod that never enrols is replaced up to 3 times then `failed` with a cause; the owner cannot stop or remove it
- **Satisfies**: US1 acceptance scenarios 1–4; US2 acceptance scenarios 1–5; FR-001 to FR-007 (not removal), FR-013 (start), FR-015, FR-016; SC-001, SC-002
- **Verify**: kind e2e C4 to C6 in the `coordinator` shard (`scripts/e2e-kind-coordinator.sh`, label `run-e2e`); `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator coordinator_`
- **Depends on**: M1
- **Tier**: full

### M3 — Loss, recovery and removal

- **Tasks**: T024–T032
- **Deliverable**: a deleted pod and claim is replaced by a new one with a recovery briefing from orchestrator state only; an orchestrator restart never duplicates instances; removing a coordinator releases pod, Secret and claim
- **Satisfies**: US3 acceptance scenarios 1–5; US4 acceptance scenarios 1–4; FR-007 (removal), FR-008 to FR-014; SC-003 to SC-007
- **Verify**: kind e2e C7 to C9 (`scripts/e2e-kind-coordinator.sh`, label `run-e2e`); orchestrator test `coordinator_`
- **Depends on**: M2
- **Tier**: full
