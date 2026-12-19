# Plan drift, M2 (#2460)

Where the M2 code differs from plan.md and tasks.md, and why each is accepted.

- **T020's test is in `tests/provisioning_client_api.rs`, not `tests/orchestrator/coordinator_provisioning.rs`.**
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
