# Tasks: Hide Daemons from Settings and Forget Stale Ones

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/client-api.md](contracts/client-api.md), [contracts/ui.md](contracts/ui.md), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). Each test task comes before the code it covers and fails first; a task that
names a new module or method adds the empty stub its test needs to compile.

**Paths**: from the root of the repository.
A new file under `crates/micold-orchestrator/tests/` is wired into that directory's `main.rs` (`every_test_file_is_wired.rs`).

## Phase 1: Setup

None: no new crate, dependency or configuration file.

## Phase 2: Foundational (the pure rules)

- [X] T001 Write failing step-table tests in `crates/micold-core/tests/fleet_upkeep.rs` over `micold_core::fleet::upkeep` (new), one per row of data-model.md *Terms the step computes* and *Rules*: make (none, barred only, self-run expired but not stale, coordinator's only), start (cause `cancelled`, `stop_failed`, stopped and added, stopped with `attempt` 0 made by the orchestrator, several failed: last seen then last created, one up: none), pauses 15 s doubled to 15 min and reset, nothing tried-before in the first minute, forget at 30 days and not at 29, future last-seen, nothing in the first hour, linked and `owned` never, `owned` unknown forgets none
- [X] T002 Give `Backoff` a constructor with its first delay and cap (test first in the same file) in `crates/micold-core/src/fleet/backoff.rs`, keeping today's callers unchanged
- [X] T003 Implement `Upkeep::step(&mut self, &Seen) -> Vec<Effect>` (`Make`, `Start { id }`, `Forget { id }`) and the lost ids, with no clock and no I/O, at most one of `Make` and `Start` per step, in `crates/micold-core/src/fleet/upkeep.rs` and `crates/micold-core/src/fleet/mod.rs`, until T001 passes
- [X] T004 Write a failing test in `crates/micold-core/tests/daemons_registry.rs`: `Registry::seen` sets the last-seen time of an unlinked record and changes nothing else; then implement it in `crates/micold-core/src/fleet/registry.rs`
- [X] T005 Write failing tests for `ProvisionedSummary.lost: bool`, left out when `false`, in `crates/micold-core/tests/client_api_schema.rs` and `crates/micold-core/tests/client_api_vectors.rs`; then add it in `crates/micold-core/src/platform/client_api/messages.rs` and regenerate `packages/protocol/schema/client-api.schema.json` and `packages/protocol/src/generated/`

## Phase 3: User Story 1, the orchestrator makes the user's daemon (P1)

**Goal**: on a fresh install a daemon is made, started and retried with nobody doing anything.

**Independent test**: T009.

- [X] T006 [US1] Write failing tests in `crates/micold-orchestrator/tests/provisioning_supervisor.rs` (with `crates/micold-orchestrator/tests/crd_provisioner.rs` for the instance) for `start_by_itself`: an enrolled daemon's volume stays after timeout, failure, cancel and a restart's cut-off, with `volumesPersist` on and off; a never-enrolled one is removed (not when the listener is not running); enrolled and cancelled by a person is stopped; the failure stays on the row while the next try runs and `desired` stays `running`; a person's start clears it as today; and in `crates/micold-orchestrator/tests/provisioning_minter.rs` for `EnrollmentMinter::enrolled`: yes for an enrolled daemon, no for one that never enrolled, yes when the store fails
- [X] T007 [US1] Write failing tests in `crates/micold-orchestrator/tests/provisioning_supervisor.rs`: a failed stop records `stop_failed`; a start that fails after a cancel records `cancelled`; a daemon that links turns a `failed` user's row `running` (not when `cancelled`, not a coordinator's or worker's row), also when it links just before the next try and while the failed start is closed; a failed start that finds `volume_replaced` leaves it
- [X] T008 [US1] Write failing tests in `crates/micold-orchestrator/tests/crd_provisioner.rs` (a start by itself waits 15 minutes while no reason is named; a named reason ends it at today's bound with the listener's message) and `crates/micold-orchestrator/tests/provisioning_pod.rs` (a pod left by a cut-off start is replaced, not `NameClash`; a start by itself deletes no volume of an enrolled daemon)
- [X] T009 [US1] Write the failing end-to-end test `crates/micold-orchestrator/tests/orchestrator/user_daemon_e2e.rs` on the rig of `worker_tuning_e2e.rs`: empty storage, an instance API that runs a real daemon per instance; it links, a project is added, a session starts, no daemon request sent; a second case loses the first start after the enrollment (story 1, scenario 15); T013 turns it green
- [X] T010 [US1] Implement `start_by_itself` (`StartRun.by_itself`, no rollback in the backends, `EnrollmentMinter::enrolled` answering yes when it cannot tell, then remove, stop or nothing as plan section 3 orders), the kept failure and the `stop_failed` and `cancelled` causes in `crates/micold-orchestrator/src/fleet/provisioning/{supervisor,crd,pod,mod}.rs` and the minter in `crates/micold-orchestrator/src/fleet/provisioning/` and its implementations, until T006 passes
- [X] T011 [US1] Implement the late link (`LinkOutcomeSink` keeps an early link after a failed start, new `take_early`, `Supervisor::linked` from `failed`), the `volume_replaced` guard, the slow-start wait and the pod name-clash replace in `crates/micold-orchestrator/src/fleet/provisioning/{link_outcome,supervisor,crd,pod}.rs`, until T007 and T008 pass
- [X] T012 [US1] Write failing tests in `crates/micold-orchestrator/tests/orchestrator/upkeep.rs` (real orchestrator, fake instances): one row made with the install's settings, name `daemon-<4 hex>`, `created_by` `orchestrator`, started in the same look; a restart in creation gives one row and the same daemon is started; a later try takes a changed image on the pod backend; one audit entry per cause over `MemoryAuditStore`; a revoked and an emptied daemon are `lost` in the snapshot and another is made; a store that does not answer does nothing; nothing without `set_user_daemon`; a person's add at the same time gives at most one automatic daemon and is neither refused nor renamed; a taken name gets another id
- [X] T013 [US1] Implement the loop (read, `step`, `set_lost`, then the effects) in `crates/micold-orchestrator/src/fleet/upkeep.rs`, spawned in `serve_all` in `crates/micold-orchestrator/src/platform/runtime.rs` for every orchestrator that serves the client API; `ProvisioningService::{set_user_daemon,set_lost}` and `lost` in `rows()` in `crates/micold-orchestrator/src/fleet/provisioning/service.rs`; `SqlProvisionedStore::set_settings` in `crates/micold-orchestrator/src/fleet/provisioned_store.rs` (test in `crates/micold-orchestrator/tests/provisioned_store.rs`); the audit details of contracts/client-api.md in `crates/micold-orchestrator/src/fleet/provisioning/audit.rs`, until T012 and T009 pass
- [X] T014 [US1] Write failing tests for `MICOLD_PROVISION_POD_IMAGE` (beside the file key `pod_image`) in `crates/micold-orchestrator/tests/config_check.rs` and for a chart render that sets it to the default template's image for the pod backend only in `scripts/tests/chart-provisioner.test.sh`; then implement in `crates/micold-orchestrator/src/platform/config.rs` and `deploy/helm/micold/templates/deployment.yaml`, with a pod start without an image failing with a cause that names the setting
- [X] T015 [US1] Add `MICOLD_E2E_NO_USER_DAEMON` (read only by an `auth-test-control` build, as `MICOLD_E2E_SHARED_COORDINATORS`; test first beside that one) in `crates/micold-orchestrator/src/platform/runtime.rs`, set it for the kind suites that count daemons or places in `deploy/environments/e2e/` and `scripts/e2e/`, and make `scripts/e2e/e2e-kind-local.sh` part a use the daemon that was made
- [X] T016 [P] [US1] Document for operators: a daemon is made by itself, tries and how to end them, a stopped one stays stopped, how to have none, what a removal does, Replace and stop-then-start of a gone pod on the pod backend, in `docs/user-guide/provisioned-daemons.md`; one place taken and the pod backend's image in `docs/user-guide/kubernetes-install.md` and the chart's `deploy/helm/micold/README.md`

**Checkpoint**: a fresh install has a working daemon; the client still shows the section.

## Phase 4: User Story 3, stale daemons are forgotten (P2)

**Goal**: a daemon unseen for 30 days leaves the list; one that dials in again is listed again.

**Independent test**: T018 with a test clock.

- [X] T017 [US3] Write failing tests in `crates/micold-orchestrator/tests/orchestrator/version_mismatch.rs` and `crates/micold-orchestrator/tests/orchestrator/upkeep.rs`: a dial refused for its version sets last-seen; an invalid, expired or revoked certificate does not; at the first start after the upgrade a record without last-seen gets that start's time, saved
- [X] T018 [US3] Write failing tests in `crates/micold-orchestrator/tests/orchestrator/upkeep.rs` with `TestClock`: forgotten at 30 days with its projects and sessions, `info` line with id, name, last-seen; kept at 29; none in the first hour; a coordinator's and its worker's daemon kept while the coordinator exists, forgotten after; kept when the coordinators' read fails; the provisioned row and certificate untouched; forgotten, certificate expired, started, listed within 10 s of its link with its projects and sessions under the same id; an edge is never listed for upkeep
- [X] T019 [US3] Call `Registry::seen` under the refusal's lock at both version refusals in `crates/micold-orchestrator/src/fleet/link.rs` and stamp unseen records before `Registry::restore` in `crates/micold-orchestrator/src/platform/runtime.rs`, until T017 passes
- [X] T020 [US3] Carry out `Forget` (`InProcess::forget_daemon`, log line) and read `owned` from `coordinator_runtime.live()` only when a record is stale in `crates/micold-orchestrator/src/fleet/upkeep.rs`, until T018 passes
- [X] T021 [P] [US3] Document 30 days and that a self-run daemon away longer than its certificate lasts is enrolled again and is a new daemon in `docs/user-guide/enrolling-daemons.md`

**Checkpoint**: M1 complete.

## Phase 5: User Story 1, what the client says without a daemon (P1)

**Goal**: preparing, failed and none, per contracts/ui.md.

**Independent test**: T022 and T023.

- [X] T022 [US1] Write failing Jest tests in `apps/client/tests/features/fleet/noDaemon.test.tsx`: one case per state and the three lost-row cases of contracts/ui.md; `null` before the first snapshot, while the connection is lost and while unsettled; texts in `en` and `pl`; still icon with reduced motion
- [X] T023 [P] [US1] Write failing Playwright tests in `apps/client/e2e/no-daemon.spec.ts` with mock states in `packages/protocol/src/mock/`: every place of contracts/ui.md shows its element, one `role=alert`, the state changes without a reload, New session with a daemon and no project says a project is needed
- [ ] T024 [US2] Write the failing real-path end-to-end check (Constitution I) to `scripts/e2e/e2e-desk-browser.mjs` (row L26 of `scripts/e2e/e2e-kind-local.sh`, real web client, orchestrator and daemon): the desk shows no daemon message while the daemon is linked, Settings has no Daemons section, and `/settings?section=daemons` opens Account; T029 turns it green
- [X] T025 [US1] Implement `useNoDaemon()` in `apps/client/src/features/fleet/noDaemon.ts` and `NoDaemonNotice.tsx` in `apps/client/src/features/fleet/` from `EmptyState` and `AppBanner` (tokens only; R-STATE-1..3, R-BANNER-1, R-MOTION-3), with the i18n keys in `apps/client/src/i18n/{en,pl}.json`, until T022 passes
- [X] T026 [US1] Show it above the desk (`apps/client/src/features/coordination/desk/Desk.tsx`), on the Overview (`apps/client/src/features/platform/overview/`), in the sidebar (`apps/client/src/features/platform/sidebar/`, plain title), `apps/client/src/features/workspaces/AddProjectDialog.tsx`, `apps/client/src/features/sessions/NewSessionDialog.tsx`, Settings > Integrations (`apps/client/src/features/platform/settings/SettingsPage.tsx`), the New session button's disabled reason and the Alt+N toast (`apps/client/src/features/platform/shell/`), replacing the "Start one" texts, until T023 passes

## Phase 6: User Story 2, Settings without daemons (P1)

**Goal**: no Daemons section and nothing that sends the user to it.

**Independent test**: T027, T028 and T024.

- [ ] T027 [US2] Write failing tests: `apps/client/tests/features/platform/settings/` (no section or control of the list for owner, operator, viewer; `sectionOf("daemons")` gives `account`) and `apps/client/tests/i18n/catalog.test.ts` (no text in either language names the section or tells a user to add, start, enroll or configure a daemon); rewrite the case of `apps/client/tests/features/fleet/daemonSettingsProvider.test.tsx` that asserts the `daemons` switches, which T029 removes
- [ ] T028 [P] [US2] Extend `apps/client/e2e/settings.spec.ts`: replace the assertions of the Daemons section with: no such section, and `/settings?section=daemons` opens Account, on Chromium, Firefox and WebKit
- [ ] T029 [US2] Remove the section and everything only it used (plan section 5 list; a file goes only when `git grep` shows no other user) from `apps/client/src/features/{platform/settings,fleet,sessions,workspaces,access}/`, their tests in `apps/client/tests/features/`, and the unused keys in `apps/client/src/i18n/{en,pl}.json`; keep `Integrations`, `Tokens`, `MemoryBanner`, `NoticeBanner` and the `refusal.*` texts; prune lint suppressions; until T027, T028 and T024 pass and `settings*.spec.ts` and `daemonSettingsProvider.test.tsx` stay green
- [ ] T030 [US2] Delete `apps/client/e2e/{daemons,provisioned-daemons,enrollment}.spec.ts` where they only test the section (move any other coverage) and update the specs that name it (`geometry`, `pseudo`, `rtl`, `settings-layout`, `settings-shortcuts`, `shortcuts`, `smoke`, `coordinator-workers`, `desk-bottom`, `rate-limit`, `visual/screens.ts`) and their screenshot baselines
- [ ] T031 [P] [US2] Replace every mention of Settings > Daemons with the way that remains (client API request, configuration, message in the session) in `docs/user-guide/{web-client,provisioned-daemons,enrolling-daemons,kubernetes-daemons,kubernetes-install,daemon-configuration,orchestrator-mode}.md`, `docs/daemon.md`, `docs/development/client.md` and `deploy/examples/daemon-statefulset.yaml`; put contracts/client-api.md's table and the complete `create_enrollment_token` example into `docs/user-guide/enrolling-daemons.md`

**Checkpoint**: M2 complete.

## Phase 7: Polish

No separate tasks. quickstart.md §B (the visual pass with its screenshots) is M2's **Verify**.

## Dependencies & Execution Order

- Phase 2 before everything. Phase 3 before Phase 4 (one loop). Phases 5 and 6 need M1 on `main`; Phase 5 before
  Phase 6, so that no build lacks both the section and the message.
- Parallel within a phase: the tasks marked `[P]` (other files than their neighbours, no unmet dependency).

## Implementation Strategy

M1 ships the behaviour while Settings still shows the section, so nothing is lost if M2 waits. M2 removes it.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). Two, not one per story: the
forgetting of US3 is one more effect of US1's loop, and the split that matters is that the client must not lose the
section before a daemon is made without it.

### M1 — The orchestrator looks after the daemons 🎯 MVP

- **Tasks**: T001–T021
- **Deliverable**: a fresh install has a linked daemon with nobody adding one, a failed start is tried again, and a daemon unseen for 30 days leaves the list.
- **Satisfies**: US1 acceptance scenarios 1, 2, 5, 6, 8–15; US3 scenarios 1–10; FR-007–FR-014, FR-016–FR-022, FR-027
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-orchestrator user_daemon` and `… upkeep`
- **Depends on**: —
- **Tier**: full

### M2 — Settings without daemons

- **Tasks**: T022–T031
- **Deliverable**: Settings has no Daemons section, and a client with no online daemon says whether one is waited for, failed or none is connected.
- **Satisfies**: US1 acceptance scenarios 3, 4, 7; US2 scenarios 1–6; FR-001–FR-006, FR-015, FR-023–FR-026
- **Verify**: `pnpm --filter @micold/client exec playwright test settings.spec.ts no-daemon.spec.ts`; `! rg -nU 'Settings\s*(>|→|›)\s*\**Daemons' docs deploy README.md`; quickstart §B
- **Depends on**: M1
- **Tier**: full
