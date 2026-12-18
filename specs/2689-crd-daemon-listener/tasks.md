# Tasks: Daemon instances from a template, created by a listener from a custom resource

**Input**: spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md in this directory
**Epic**: #1957 milestone M7 (Q2); #2460 depends on it. Design only in the PR that carries this file: nothing below is built yet.
**Tests**: every implementation task has its test in the same group (Constitution I); the kind shard is the milestone's end-to-end test (FR-018).
**Format**: `[ID] [P?] [Story] description with file path`. `[P]` = different files, no dependency.

## Phase 1: Setup

- [ ] T001 Check the generated client types and `failure.rs` for `FailureCause`; add `ListenerNotRunning` in `crates/micold-core/src/orchestrator/provisioning/failure.rs` with its test and regenerate any generated client types (plan, Risks)
- [ ] T002 [P] Create module skeletons `crates/micold-core/src/daemon_instance/{mod,spec,crd,reconcile,retry,names}.rs` and `crates/micold-daemon/src/listener/{mod,store,lease,token_client,executor}.rs`, wired into the crates' `lib.rs`/`main.rs` so `mise run check` passes

## Phase 2: Foundational (core types, CRDs, pure reconcile)

- [ ] T003 [P] Test then implement `DaemonTemplateSpec`, `DaemonInstanceSpec/Status`, phases and `Reason` set (closed set, no secret in any message) in `crates/micold-core/src/daemon_instance/spec.rs`, per data-model.md
- [ ] T004 [P] Test then implement names and labels (`micold.dev/instance`, `micold.dev/daemon`) in `crates/micold-core/src/daemon_instance/names.rs`
- [ ] T005 [P] Test then implement bounded retry backoff and the 5-attempt cap in `crates/micold-core/src/daemon_instance/retry.rs` (FR-017)
- [ ] T006 [P] Test then implement `template::settings_for(role)` mapping role resources to `KubernetesSettings` (FR-007) in `crates/micold-core/src/daemon_instance/spec.rs`
- [ ] T007 Generate and commit the CRDs `deploy/helm/micold/crds/{daemontemplates,daemoninstances}.yaml` from `crates/micold-core/src/daemon_instance/crd.rs`; structural schema, CEL immutability allowing only `suspended` to change, `daemontemplates/status`; contract fixtures and `crates/micold-core/tests/daemon_instance_crd.rs` (manifests equal the files; forbidden fields pruned or rejected; `suspended`-only patch allowed, any other patch refused) (FR-001, FR-002, FR-005)
- [ ] T008 Test then implement pure `reconcile::plan` in `crates/micold-core/src/daemon_instance/reconcile.rs`; table cases: every phase transition, repair after pod gone, suspend and resume (same volume claim), worker `Unsupported`, `maxInstances`/`TemplateFull`, template missing/invalid/changed (running pod untouched), delete path with retention `delete` and `keep`, Terminating beats Suspended, Failed with a suspended flip stays Failed (attempts not reset), retry cap to `Failed` (FR-003, FR-008, FR-010, FR-017)
- [ ] T009 [P] Test that every reason message and event string carries no token pattern (FR-012) in `crates/micold-core/tests/daemon_instance_crd.rs`

**Checkpoint**: `mise run test-core` green; no I/O code yet.

## Phase 3: User Story 1 and 2 - Coordinator pod from one resource, workers in it (P1) 🎯 MVP

**Independent test**: kind A3, A4 (quickstart §B).

- [ ] T010 [P] [US1] `InstanceStore` trait and in-memory impl, kube impl over `kube::Api` (list, patch status and finalizer, lease) in `crates/micold-daemon/src/listener/store.rs`
- [ ] T011 [P] [US1] Lease (one reconciler, FR-016) in `crates/micold-daemon/src/listener/lease.rs` with a two-listeners-one-pod test in `crates/micold-daemon/tests/listener_reconcile.rs`
- [ ] T012 [US1] Executor: apply `reconcile::plan` actions with `pod::build` (reused from `crates/micold-core/src/orchestrator/provisioning/pod.rs`, expose helpers `pub(crate)` only if needed), creating Secrets, PVC and Pod; 30 s resync plus watch wake-ups, in `crates/micold-daemon/src/listener/executor.rs`; tests in `listener_reconcile.rs` against `FakeCluster`: create, repair after pod delete, worker left alone (FR-003, FR-008)
- [ ] T013 [US1] Orchestrator enrol endpoint `/listener/v1` mounted only with `listener.enabled`, bearer-guarded, in `crates/micold-daemon/src/orchestrator/listener_api.rs`; `listener/token_client.rs`; `crates/micold-daemon/tests/listener_enrollment.rs` (token unavailable then available; 409 already enrolled builds no enrol Secret; token never in status, events, logs) (FR-006, FR-012)
- [ ] T014 [US1] `Mode::Listener` in `parse_mode`, `micold-daemon listener` dispatch in `crates/micold-daemon/src/main.rs` and `crates/micold-daemon/src/orchestrator/mod.rs`
- [ ] T015 [P] [US1] `InstanceApi` trait, kube impl and `FakeInstances` in `crates/micold-daemon/src/orchestrator/provisioning/{crd,fake_instances}.rs`
- [ ] T016 [US1] `CrdProvisioner` (add, start, stop through `suspended` patch, remove, list), status reason to `FailureCause`, `start` returns only after `run.links.wait`, 120 s `NotEnrolled` clock from first status, `ListenerNotRunning` after 30 s without status or stale lease, in `provisioning/crd.rs`; tests in `crates/micold-daemon/tests/crd_provisioner.rs` (FR-004, FR-009, FR-014, FR-019)
- [ ] T017 [US1] `provisioner_for(settings)` backend switch `crd|pod` (default `crd`, jaro 2026-12-18), one backend per deployment (FR-015) in `crates/micold-daemon/src/orchestrator/mod.rs`
- [ ] T018 [P] [US1] Chart: `values.yaml` (`provisioner.backend`, `listener.*`, `daemonTemplates.*`), `templates/{listener-deployment,listener-credential,daemontemplate}.yaml`; `provisioner.enabled: true`, `backend: crd` and `listener.enabled: true` by default, rendered with `provisioner.enabled` (FR-013, SC-004); CRDs ship in `crds/`
- [ ] T019 [P] [US1] Chart RBAC: `templates/{listener-rbac,provisioner-crd-rbac}.yaml` per contracts/chart-values.md (orchestrator: create get list watch delete, patch for `suspended`; no pods, PVCs or secrets; no ClusterRole), edits to `templates/{provisioner-rbac,networkpolicy}.yaml` (FR-011)
- [ ] T020 [US1] `scripts/chart-check.sh` cases and `scripts/tests/chart-listener.test.sh`: `provisioner.enabled=false` renders nothing new (SC-004), default values render the `crd` objects, the default backend is `crd`, `backend: pod` renders today's pod Role only, `backend: crd` with `listener.enabled=false` fails, Role verbs byte-for-byte, no ClusterRole, credential Secret mounted in both Deployments only

## Phase 4: User Story 3 - Delete releases everything (P1)

- [ ] T021 [US3] Finalizer and `Terminating` arm (list by label, delete, drop finalizer), `suspended` handling keeping the volume, retention `keep` in `crates/micold-daemon/src/listener/executor.rs`; `listener_reconcile.rs` cases: delete while listener down then resumed, retention `keep` leaves the PVC, suspend then resume reuses the PVC, token endpoint down (FR-010, US3.1 to US3.5)

## Phase 5: User Stories 4 and 5 - Repair, bounds and legibility (P2)

- [ ] T022 [US4] Orchestrator restart re-reads instances, no duplicate created, in `crd.rs`; test in `crd_provisioner.rs` (US4.2)
- [ ] T023 [US5] `kubectl get daemoninstances` printer columns (name, role, phase, reason) in the CRD generator `crd.rs`, regenerate T007 files; fixture test
- [ ] T024 [US5] `maxInstances` and forbidden-field cases confirmed in the fixture table and `reconcile::plan` table (US5.1, US5.2); add anything missing from T007/T008

## Phase 6: Kind end-to-end, docs

- [ ] T025 `deploy/helm/micold/ci/listener.yaml` (provisioner values plus `listener.replicas: 2`; `provisioner.enabled` and backend `crd` are the defaults, `daemonTemplates.default` `maxInstances: 2`, 1Gi, retention `delete`, coordinator 250m/268435456, and `daemonTemplates.keep` with retention `keep` and `maxInstances: 1`)
- [ ] T026 `listener` shard in `scripts/e2e-kind.sh` and `scripts/e2e-kind-common.sh` (apply `crds/` explicitly, `install_chart` with the listener values, `listener_fail`, dump `daemontemplates,daemoninstances` and the Lease on failure); `scripts/tests/e2e-kind-common.test.sh` cases
- [ ] T027 e2e steps A1 to A4 in `scripts/e2e-kind.sh` (listener up, RBAC `can-i`, add and start, session on the same pod) (SC-001, SC-003, SC-006)
- [ ] T028 e2e steps A5 to A7 (worker `Unsupported` and forbidden fields, `maxInstances`, pod delete repair and orchestrator restart) (SC-005)
- [ ] T029 e2e steps A8 and A8b (stop keeps PVC, remove with listener restart and listener down, `install_chart` with `provisioner.crd.template=keep` and rollout wait, retention `keep` leaves PVC, then restore `default` the same way) and the leak check (SC-002, FR-012)
- [ ] T030 e2e steps A9 and A10: A9 via `install_chart` with the same `-f`/`--set` plus bad `advertiseUrl` and rollout wait, restored the same way before A10 (or A10 first); A10 listener scaled to 0 (FR-009, FR-019)
- [ ] T031 `.github/workflows/ci.yml` `kube-e2e` listener shard
- [ ] T032 [P] User guide `docs/user-guide/daemon-templates.md` and `docs/user-guide/provisioned-daemons.md` (CRD apply step, backend values, retention, `crd` default, `backend: pod` opt-in and the upgrade note for pod installs); Constitution VII
- [ ] T033 Quickstart run: `quickstart.md` §A (unit and chart checks) and §B (kind) pass; record results in the PR
- [ ] T034 Existing pod-backend users: set `provisioner.backend: pod` explicitly in `deploy/helm/micold/ci/provisioner.yaml` (and any other values file with `provisioner.enabled: true`) so the #1957 `provisioner` kind shard (`MICOLD_E2E_PROVISIONER=1`) keeps covering the pod backend now that the default is `crd`; add a `scripts/chart-check.sh` case that `ci/provisioner.yaml` renders the pod Role; release-notes and user-guide upgrade note (pin `backend: pod` before upgrading, apply `crds/` first)
- [ ] T035 Provisioner on by default (jaro 2026-12-18): find every values file and kind shard that assumed it off (`grep -rn provisioner deploy/helm/micold/ci scripts/e2e-kind.sh .github/workflows/ci.yml`; every `kube-e2e` shard other than `provisioner` and `listener`, other `ci/*.yaml`) and set `provisioner.enabled=false` (values file or `--set`) where the shard must not have it, so they keep their old render and need no listener image; fix chart-check cases that compared against the old render; make the provisioner render guards in `provisioner-rbac.yaml` and the listener templates not hard-fail a defaulted `enabled` on sqlite or no-enroll installs (Q4, decided: guards fail only when `provisioner.enabled` is set explicitly; the default skips the provisioner objects and `NOTES.txt` warns); release-notes and user-guide note: existing installs get the provisioner on, opt out with `provisioner.enabled: false` (FR-013, SC-004)
- [ ] T036 Provisioner on the local stack (jaro 2026-12-18; FR-020, SC-007): `deploy/helm/micold/ci/local.yaml` enables `provisioner` with backend `crd`, the listener and a `daemonTemplates.default` on `micold-daemon:local`; `scripts/local-stack-kind.sh` loads the listener image (the daemon image, already `kind_load_image`d and checked on the node), runs `kubectl apply -f "$CHART/crds/"` before `helm upgrade --install` and waits for the listener Deployment; the `local-stack-kind` e2e (production-chart kind e2e per #2657) asserts the listener is Ready and that a daemon instance can be added and reaches `Ready`; `scripts/tests/local-stack*.test.sh` case for the CRD apply order; user-guide note

## Dependencies and order

Phase 1, 2 first; Phase 3 T010 to T017 in order where not `[P]`; T018 to T020 parallel with T010 to T017; T021 after T012; T022 to T024 after T016; Phase 6 needs everything. Suggested PR slices inside the one milestone (plan, Milestone): (a) T001 to T009, T018 chart CRDs and values; (b) T010 to T014, T019, T021; (c) T015 to T017, T020, T022 to T033. The kind shard lands with (c).

## Implementation Strategy

MVP is the P1 path (create instance, enrolled daemon, sessions, delete) proved by A1 to A4 and A8. Stories 4 and 5 add repair and bounds and are covered by A5 to A7. No story ships UI; the only client-visible change is the `ListenerNotRunning` cause (T001).

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M7 — crd backend, listener and kind e2e 🎯 MVP

- **Tasks**: T001–T034
- **Deliverable**: with the default `provisioner.backend: crd` (listener enabled by default), the orchestrator obtains a coordinator daemon by creating a `DaemonInstance`; the listener makes its pod, volume and secrets from a `DaemonTemplate`, repairs drift, and releases everything on delete, proved by the kind `listener` shard
- **Satisfies**: US1 to US5 acceptance scenarios; FR-001 to FR-019; SC-001 to SC-006
- **Verify**: `mise run test-core`, `scripts/chart-check.sh`, `scripts/tests/chart-listener.test.sh`, kind `listener` shard (quickstart §B, steps A1 to A10 and A8b)
- **Depends on**: #1957 M5 (#2667) merged; M6 not required (research R1 to R3)
- **Tier**: full
