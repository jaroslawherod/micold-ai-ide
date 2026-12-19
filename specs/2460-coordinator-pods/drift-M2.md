# Plan drift, M2 (#2460)

Where the M2 code differs from plan.md and tasks.md, and why each is accepted.

- **T020's test is in `crates/micold-daemon/tests/provisioning_client_api.rs`, not
  `crates/micold-daemon/tests/orchestrator/coordinator_provisioning.rs`.**
  That suite's rig already serves the provisioning requests over `/api/ws` with a fake provisioner and an owner
  lookup can be installed on it; the new file would have duplicated the rig
  (`a_coordinators_daemon_is_refused_to_the_owner_and_shows_its_coordinator`).
- **T018 runs over `FakeProvisioner` and the real stores, not `FakeInstances` and a fake clock.** No harness ran
  tokens, provisioning and the coordinator hooks together, so the test gets one:
  `orchestrator::run_configured_with_provisioning` (the provisioning service built over the orchestrator's own
  store) behind `ws_support::Api::start_provisioning_in`, and `ApiOptions::pod_poll` to shorten the 2 s poll. The
  never-enrolling image is a provisioner whose starts fail `LinkTimeout`, which the coordinator counts as
  `coordinator.pod.not_enrolled` with no clock. `FakeInstances` with the `crd` provisioner and the enrol clock stay
  covered by `crd_provisioner`'s lib tests, and the series rules with a fake clock by core's `coordinator_pod` tests.
- **The wire cause is the key** (`coordinator.pod.not_enrolled`, data-model.md), not the bare cause; the client maps
  it to its camelCase i18n id (`coordinator.pod.notEnrolled`), as the catalog test requires camelCase ids.
- **A refused session start is a failed attempt** (`coordinator.pod.failed`, the refusal in `cause_detail`, the
  instance removed). The plan's `step` had no arm for it; without one a daemon refusing the session was retried on
  every tick with no bound (FR-005).
- **No `scripts/e2e-inventory.txt` rows for C4 to C6**, as for C1 to C3 (drift-M1.md): the registry covers the
  `kube-prod-e2e` matrix only, and the `coordinator` shard is in `kube-e2e`.
- **`ci/coordinator.yaml` sets only the enrol bound (30 s) and `maxInstances: 4`.** The relink bound
  (`coordinators.relinkSeconds`, 150 s, R11) belongs to milestone 3's loss detection and is added there; the
  chart's schema refuses an unknown key. `maxInstances: 4` (ci/listener.yaml has 2) leaves room for c2's daemon
  beside c3's next instance while the failed one is deleted, so C6 never sees `TemplateFull`.
- **C5 starts its session in a repository made on the daemon's volume, not in P.** P is added by URL (C4 checks
  it is listed on c2's daemon), but its clone from github.com needs the cluster's egress; the unit's attribution
  depends on the daemon, not the project. The unit row is read from the release's Postgres (`units`), as the
  client API lists no units.
- **C6 accepts `coordinator.pod.failed` beside `coordinator.pod.not_enrolled`.** With an image tag that does not
  exist the listener may fail the instance `ImagePull` (after its four pull retries) before the 30 s enrol bound
  ends the attempt; both are counted attempts, and the step checks the bound itself: exactly three instances,
  attempts 3, none left.

- **Review round 1 fixes beyond the plan's port shapes.** `PodPorts::save` answers whether the row was still
  `starting` (a conditional write, `SqlCoordinatorRuntimeStore::put_if`), `insert_instance` fails
  `InsertFailure::Transient` (no attempt) or `Refused` (an attempt), and `tick` answers `Ticked` (`Stored`,
  `Unsaved`, `Ended`): a removal under a start is never written over, an instance that cannot be recorded is
  removed unstarted, and a record not stored is stored before the next tick. `start_coordinator` gains the refusal
  `pods_unavailable` (contracts/coordinator-api.md) when the orchestrator has no coordinator hooks (no template, or
  no cluster client at boot), so a failed row is never left `starting` with nothing to drive it, and its write is
  conditional on `failed`, so of two concurrent starts one wins. `dedicated_on` skips a `removing` or `removed`
  coordinator: its pod is the owner's to stop or remove until milestone 3 releases it on removal (T029, T030); the
  refusal message, `coordinator.pod.owned` and docs/user-guide/provisioned-daemons.md say so.
- **Left to milestone 3.** A start interrupted after the daemon took the session but before the row was stored
  (an orchestrator restart, or a store down until the end) starts the session again on take-over and is answered
  `occupied`; treating `occupied` on the coordinator's own area as its session needs the session id the daemon's
  refusal carries in `detail`, which the directory drops today. That belongs to the boot recovery of `starting`
  rows (T028). A coordinator removed after its instance was recorded keeps that pod until T030.

## Files the plan does not name

- T021's client view (FR-015, US1): `apps/client/src/features/settings/ProvisionedDaemons.tsx` shows the coordinator
  on its daemon's row and hides the owner's actions; `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json`
  hold `coordinator.pod.*` and `coordinator.state.*`; `apps/client/tests/settings/provisionedDaemons.test.tsx`
  tests it. `packages/protocol/schema/client-api.schema.json` and `packages/protocol/src/generated/client-api.ts`
  are regenerated by `scripts/api-types.sh` for `ProvisionedSummary.coordinator` and `start_coordinator`.
- `crates/micold-daemon/tests/orchestrator/coordinator_runtime_store.rs` (named by M1's T005) gains
  `a_removed_coordinator_owns_no_daemon`: the state filter on `dedicated_on` (FR-015, T020/T021 server
  side, round 1 Review A F5) is a store query, so its test sits beside the other store tests.
- The `start_coordinator` request and `ProvisionedCoordinator`: `crates/micold-core/src/client_api/messages.rs`,
  `crates/micold-core/src/client_api/classify.rs` (a user-only write, no daemon) and
  `crates/micold-core/src/client_api/diff.rs` (the summary's new field in its fixture).
- `crates/micold-daemon/src/orchestrator/coordinator_runtime.rs`: `start_in_area`, `write_mirror` and `restart`,
  the M1 start split so the dedicated pod's session and the user's start share it (T019).
- `crates/micold-daemon/src/orchestrator/db/coordinator_runtime.rs`: `dedicated_on`, the owner lookup FR-015 and
  R8 read; `crates/micold-daemon/src/orchestrator/db/units.rs`: `start_unit` writes the coordinator of
  `NewUnit::for_coordinator` (R8).
- `crates/micold-daemon/src/orchestrator/provisioning/fake_instances.rs` (`FakeTemplates`, T017) and
  `crates/micold-daemon/src/orchestrator/provisioning/mod.rs` (re-exports `CoordinatorOwners`,
  `CoordinatorTemplate`); `crates/micold-daemon/tests/crd_provisioner.rs` holds T017's `TemplateApi` tests beside the
  `crd` provisioner's.
- The enrol bound knob of R11: `deploy/helm/micold/templates/deployment.yaml` sets `MICOLD_PROVISION_CRD_ENROL_SECS`
  from `provisioner.crd.enrolSeconds`, which `deploy/helm/micold/values.schema.json` admits.
- T018's rig: `crates/micold-daemon/tests/orchestrator/ws_support.rs` (`Api::start_provisioning_in`, the shared
  `api_listener`) and `crates/micold-daemon/tests/orchestrator/main.rs` (the new module).
