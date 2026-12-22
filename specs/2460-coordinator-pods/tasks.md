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
- [x] T023 [US1] User guide: `docs/user-guide/coordinators.md` (dedicated pod, states and causes, bounds), `docs/user-guide/provisioned-daemons.md`, `docs/user-guide/daemon-templates.md` (coordinator entry, retention)

**Checkpoint M2**: C4 to C6 pass in the `coordinator` shard; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator coordinator_`.

## Phase 4: User Stories 3 and 4 - loss, recovery and removal (P1/P2, M3)

- [x] T024 [P] [US3] Test: core unit tests in `crates/micold-core/src/orchestrator/coordinator_pod.rs` for loss: relink at 179 s keeps and 181 s loses; session listed sends nothing; session missing sends one `require_existing_area` start; `area_missing` is one loss, `Started` one session end, `Occupied` kept and nothing counted; a loss within 600 s counts; a fresh volume counts once (FR-008, FR-009, SC-003)
- [x] T025 [US3] Extend `crates/micold-core/src/orchestrator/coordinator_pod.rs`: observations (instance absent or `Failed`, link down past `relink`, session gone), `recovering`, `Briefing::after_loss` and `after_session_end` in `briefing.rs`
- [x] T026 [US3] Test (red first) in `crates/micold-daemon/tests/orchestrator/coordinator_pods.rs`: old row removed, old id revoked, running units `stopped` with the daemon kept, new row; the briefing built from store reads only (unreachable fake old daemon), names projects and the interrupted unit, no daemon id (FR-010, FR-011, FR-012, SC-006)
- [x] T027 [US3] Test in `crates/micold-daemon/tests/orchestrator/coordinator_pods.rs`: restart the in-process orchestrator mid-start, mid-recovery and mid-removal on one store: never two instances, the interrupted start's instance taken over on the same row, series count unchanged (FR-013, FR-014, SC-004)
- [x] T028 [US3] Recovery in `crates/micold-daemon/src/orchestrator/coordinator_pods.rs` (retire via `Supervisor::remove` and `revoke_daemon`, units stopped, recovery briefings), take-over of a `Failed {interrupted}` row through crd `ensure` in `provisioning/crd.rs` and `Failed -> Starting` in `check_transition`, restore on start in `orchestrator/mod.rs` after `Supervisor::restore`, wake on `linked` in `link.rs`, `MICOLD_COORDINATOR_RELINK_SECS` in `config.rs` and the chart
- [x] T029 [US4] Test in `crates/micold-daemon/tests/orchestrator/coordinator_pods.rs`: removal of a dedicated coordinator: `Supervisor::cancel` of a start in flight leaves no instance and never `running`; removal during recovery creates no new instance after `removing`; two removals give one effect; area rows deleted, `removed` (FR-007, SC-005)
- [x] T030 [US4] Removal path in `coordinator_pods.rs` and `remove_coordinator` in `ws.rs`/`coordinator_runtime.rs` (`removing` wins over any recovery effect, cancel, end session, `Supervisor::remove`, delete area rows)
- [x] T031 [US3] Kind e2e C7 to C9 in `scripts/e2e-kind-coordinator.sh` (pod and claim deleted, orchestrator restart with instance count sampled every 2 s, removal leaves nothing within 60 s) and `scripts/e2e-inventory.txt`
- [x] T032 [US3] User guide `docs/user-guide/coordinators.md` (recovery, what is lost with a pod, removal)

**Checkpoint M3**: C7 to C9 pass; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator coordinator_`.

## Phase 5: User Story 6 - area backup (P1, M4; amendment 2026-12-19, decisions D15, D17)

- [x] T033 [P] [US6] Test (red first): round-trip serde of `ClientMsg::CoordinatorAreaBundle` (bytes form, and the over-cap form with `bundle` absent from the JSON and read back as `None`) and the one `PROTOCOL_VERSION` bump, in `crates/micold-core/src/protocol/messages.rs` tests and `crates/micold-core/tests/schema_hash.rs`; a unit test of `picture_bytes::option` in `crates/micold-core/src/structured/attachment.rs` (`Some` and `None`) (FR-022, contracts/link-protocol.md *Milestone 4*)
- [x] T034 [US6] Core: `ClientMsg::CoordinatorAreaBundle` in `crates/micold-core/src/protocol/messages.rs`, its `bundle` field through a new `picture_bytes::option` submodule beside the existing helper in `structured/attachment.rs` (calls the existing two functions, `#[serde(default, with = ...)]`; no copy); one bump in `protocol/version.rs`; `CAP_COORDINATOR_AREA_BACKUP = "coordinator-area-backup/1"` in `crates/micold-core/src/work_order.rs` and in `ORCHESTRATOR_CAPABILITIES`; `CoordinatorRuntimeView.backup` in `client_api/messages.rs`; regenerate `packages/protocol/{schema/client-api.schema.json,src/generated/client-api.ts}`
- [x] T035 [US6] Test (red first): `crates/micold-daemon/tests/state_area.rs`: `bundle()` of a real area holds `main` and `state` and returns the `state` head; over a test-only cap it returns the size and no bytes; a watcher commit marks the area dirty. Unit tests in `crates/micold-daemon/src/orchestrator_link/area_backup.rs` with a manual clock: due 5 s after the last mark, never later than 30 s after the first unsent, every area due once after a link confirmation, nothing sent when the verdict lacks the capability, an over-cap area sends the notice (`bundle: None`, head, size); a daemon answers `CoordinatorAreaBundle` with `Refused` (FR-022, US6.1, US6.3)
- [x] T036 [US6] Daemon: `bundle()` in `crates/micold-daemon/src/state_area.rs` (blocking thread, one at a time); the dirty mark in `crates/micold-daemon/src/state.rs`; NEW `crates/micold-daemon/src/orchestrator_link/area_backup.rs` (rule and sender, as `facts.rs`); the send beside the facts `Reporter` in `orchestrator_link/dial.rs`; announce `coordinator-area-backup/1` in `orchestrator_link/mod.rs`; the refusal of `CoordinatorAreaBundle` in `crates/micold-daemon/src/server.rs`
- [x] T037 [US6] Test (red first): store round-trip of `coordinator_area_backups` on SQLite and PostgreSQL (upsert, over-cap cause kept with the old bytes, delete, survives a reopen) in `crates/micold-daemon/tests/orchestrator/coordinator_runtime_store.rs`; NEW `crates/micold-daemon/tests/orchestrator/coordinator_area_backup.rs` (wired in the orchestrator test main): a bundle from the current instance's daemon is stored and one from any other daemon is not; ordering: two bundles of one coordinator arriving while the writer is held (a store that blocks until released) leave the second one stored, never the first; `get_coordinator_runtime` shows head, size, time and cause and no bytes; an over-cap notice (`bundle: None`) keeps the bytes and sets `coordinator.backup.over_cap`, a later bundle clears it; a backup stored before an orchestrator restart is still shown after it; `remove_coordinator` deletes the backup (FR-023, US6.1, US6.3, US6.5, US6.6)
- [x] T038 [US6] Orchestrator: migration `0020_coordinator_area_backups.sql` in `crates/micold-daemon/migrations/{sqlite,postgres}/`, fixtures `tests/fixtures/orchestrator/{sqlite,postgres}/v0020.sql`, the backups table in `orchestrator/db/coordinator_runtime.rs`; `Inbound::AreaBundle` in `orchestrator/link.rs`; NEW `orchestrator/area_backups.rs` (accept only from the current dedicated instance's daemon; one pending slot per coordinator and one writer task, plan Design 8 *storing*); the backup in the runtime view (`coordinator_runtime.rs`, `ws.rs`); removal deletes the row
- [x] T039 [US6] Kind e2e in `scripts/e2e-kind-coordinator.sh`: C4 waits until `get_coordinator_runtime.backup.head` equals the area's `git rev-parse state` (within 30 s of the `notes/old.md` commit) (FR-022, FR-023); quickstart C4 row as amended
- [x] T040 [US6] User guide `docs/user-guide/coordinators.md`: the area backup (when it is sent, the 4 MiB cap and the over-cap cause, where `get_coordinator_runtime` shows it); restore not yet described

**Checkpoint M4**: C4 passes with the backup wait in the `coordinator` shard; `scripts/build-lock.sh cargo test -p micold-daemon --test main state_area` and `--test orchestrator coordinator_`.

## Phase 6: User Story 6 - area restore (P1, M5; decisions D15, D17)

- [x] T041 [P] [US6] Test (red first): round-trip serde of `ClientMsg::CoordinatorAreaRestore` and its answer `CoordinatorAreaRestored`, and the second `PROTOCOL_VERSION` bump, in `crates/micold-core/src/protocol/messages.rs` tests and `crates/micold-core/tests/schema_hash.rs`; `briefing.rs` unit tests for the area sentence, `AreaFate::Restored {head}` and `AreaFate::Gone`, on an after-loss and on a first briefing, never a daemon id (FR-011, contracts/link-protocol.md *Milestone 5*)
- [x] T042 [US6] Core: `CoordinatorAreaRestore` and its answer in `crates/micold-core/src/protocol/messages.rs` (`bundle` through the existing `picture_bytes`); one bump in `protocol/version.rs`; `CAP_COORDINATOR_AREA_RESTORE = "coordinator-area-restore/1"` in `work_order.rs` (daemon-announced only); `CoordinatorAreaRestore` in `protocol/routing.rs` `ORCHESTRATOR_ONLY`; `AreaFate` in `orchestrator/briefing.rs`; regenerate the protocol package if its schema changes
- [x] T043 [US6] Test (red first): `crates/micold-daemon/tests/state_area.rs`: `restore()` into an empty data dir gives the same `state` head, files and `git log`, the worktree `.claude/worktrees/state`, `.claude/` excluded (`git status` of `main` shows nothing untracked), and a coordinator session started next is bound to it; a truncated bundle answers `bundle_invalid` and leaves no directory; an existing area is left untouched (`restored: false` with its `state` head); a session start issued while a restore runs waits for it and answers `area_created: false` (FR-024)
- [x] T044 [US6] Daemon: `restore()` in `crates/micold-daemon/src/state_area.rs` (blocking thread, holding `SHAPING` once for the whole restore); announce `coordinator-area-restore/1` in `orchestrator_link/mod.rs`; the `CoordinatorAreaRestore` arm in `crates/micold-daemon/src/server.rs`
- [x] T045 [US6] Test (red first) in `crates/micold-daemon/tests/orchestrator/coordinator_pods.rs` (its loss harness) and the unit tests of `crates/micold-daemon/src/orchestrator/coordinator_hooks.rs`: after a loss with a backup the new daemon gets `CoordinatorAreaRestore` with those bytes before `CoordinatorSessionStart` and the briefing says restored; a user start of a `failed` coordinator with a backup restores and its first briefing carries the area sentence; no backup: no restore sent, briefing says gone; `bundle_invalid` or a daemon without the restore capability: a new area, backup cause `coordinator.backup.restore_failed`, attempts and pod state unchanged, the new area's next bundle replaces the stored one and the cause stays; a restore with no answer before its deadline (a fake directory that never answers it): the session start still goes out, `area_created: false` gives the restored sentence with the backup's head and `area_created: true` gives gone, neither sets a cause; an over-cap notice followed by a loss restores the kept bytes; a restore answered `restored: false` with the backup's head gives the restored sentence, with another head none; a backup stored before an orchestrator restart is restored after it (FR-011, FR-024, US6.2, US6.3, US6.4; SC-007 second half: no restore sent, the new area made by M1's `ensure`)
- [x] T046 [US6] Orchestrator: the restore conversation in `orchestrator/directory.rs`; in `orchestrator/coordinator_hooks.rs`, `Ports::session` (the `PodPorts::start_session` implementation) restores before the session start, picks the `AreaFate` (including the no-answer rule of plan Design 8), appends the sentence to the prepared after-loss text of `retire_lost` (unchanged) and renders the first briefing itself with the sentence when a restore was tried (passed to `coordinator_runtime::start_in_area` as `Some`, so `coordinator_runtime.rs` is unchanged); `restore_failed` on the backup row
- [x] T047 [US6] Kind e2e in `scripts/e2e-kind-coordinator.sh`: C7 deletes the pod and its claim together and replaces its fresh-layout check with the restore check: `notes/old.md` present in the new instance's area, its C4 commit in `git log`, briefing says restored (FR-016, FR-025, SC-008); quickstart C7 row as amended
- [x] T048 [US6] User guide `docs/user-guide/coordinators.md`: what a recovery restores and what may be missing, the `restore_failed` cause, and that the coordinator's volume holds nothing recovery needs

**Checkpoint M5**: C7 passes with the restore check in the `coordinator` shard; `scripts/build-lock.sh cargo test -p micold-daemon --test main state_area` and `--test orchestrator coordinator_`.

## Phase 7: BUG-2829 - state across a local-stack restart

- [x] T049 (BUG-2829) Failing tests: core `running()` past the bound under `keep` keeps the instance and stays `running`, under `replace` is lost; the exit watch under `keep` ends no unit of a daemon offline over `AWAY_SECS`
- [x] T050 (BUG-2829) D1: `Bounds` policy, env in `config.rs`, `CoordinatorTemplate`, exit watch, `deployment.yaml`, `values.yaml`, `values.schema.json`, `ci/overlays/local.yaml`
- [x] T051 (BUG-2829) Failing test, then D2: `ProvisionSupervisor::restore` makes the missing instance of a `Running` row again under the same id, retries an API that does not answer, leaves a present one untouched
- [x] T052 (BUG-2829) Failing test in `ws_stateless_restart.rs`, then D3: a daemon that already lists a coordinator's state area gets its placed projects listed and its worker session restored
- [x] T053 (BUG-2829) D4: StorageClass in `hostdata-volumes.yaml`, overlay `className`, node link and `instance-pvc` directory in `local-stack-kind.sh`; `chart-local.test.sh`, `local-stack-kind.test.sh`
- [x] T054 (BUG-2829) D5: `down` carries claims of another class; stub-tool test, also for a failed copy
- [x] T055 (BUG-2829) Kind e2e in the new shards `local-c` (rerun, pod unlinked past a small `relinkSeconds`) and `local-d` (node restart, `down` and up, an older claim): login file, conversation and worker session record on the volume, same daemon id, coordinator `running`; a resumed worker only in process (no signed-in CLI in CI)
- [x] T056 (BUG-2829) Docs: `coordinators.md`, `daemon-templates.md`, chart README, the header of `local-stack-kind.sh`
- [x] T057 (BUG-2829) Failing tests, then: under `keep` a session ended by its daemon's restart is no failed attempt (core `running()`, a tick test of three restarts)

## Dependencies and order

Phase 1 then 2 are M1; Phase 3 needs M1 (the area and runtime service); Phase 4 needs M2 (the reconcile task); Phase 5
(M4) needs M3 (the dedicated instance whose bundles it keeps); Phase 6 (M5) needs M4 (the stored backup) and M3 (the
recovery path it restores in). Within a phase, tests precede their code. Milestone sizes and why none is split further:
ledger decisions D12 (M1 to M3) and D17 (M4, M5). Everything needs M12a (#2451) on main.

## Implementation Strategy

MVP is M1 (state area, no pod). M2 adds the pod start, M3 the recovery and removal, M4 the area backup, M5 its
restore on recovery. No other order is valid.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). All five belong to #2460 (M1 also `Refs #2453`).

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

### M4 — Area backup (amendment 2026-12-19, D15; split D17)

- **Tasks**: T033–T040
- **Deliverable**: a dedicated coordinator's state area is backed up to the orchestrator after each commit (debounced, 4 MiB cap), kept as the latest per coordinator, shown by `get_coordinator_runtime.backup` and deleted with the coordinator
- **Satisfies**: US6 acceptance scenarios 1, 3 (kept bytes and cause), 5, 6; FR-019 (amended), FR-022, FR-023; SC-008 (backup half)
- **Verify**: kind e2e C4 (backup head) in the `coordinator` shard (`scripts/e2e-kind-coordinator.sh`, label `run-e2e`); `scripts/build-lock.sh cargo test -p micold-daemon --test main state_area`; `--test orchestrator coordinator_`
- **Depends on**: M3
- **Tier**: full

### M5 — Area restore (D15; split D17)

- **Tasks**: T041–T048
- **Deliverable**: after a coordinator's pod and volume are lost, the new pod's area is restored from the orchestrator's backup with its history and the briefing says so, so the coordinator's notes survive the pod
- **Satisfies**: US6 acceptance scenarios 2, 3 (restore of the kept bytes), 4; US5 acceptance scenario 4 (amended); FR-011 (area sentence), FR-016 (C7 restore), FR-020, FR-024, FR-025; SC-007 (second half, in-process), SC-008
- **Verify**: kind e2e C7 (coordinator pod and claim deleted, area content restored) in the `coordinator` shard (`scripts/e2e-kind-coordinator.sh`, label `run-e2e`); `scripts/build-lock.sh cargo test -p micold-daemon --test main state_area`; `--test orchestrator coordinator_`
- **Depends on**: M4
- **Tier**: full
