# Tasks: Daemon provisioning in the orchestrator (Kubernetes pod only)

**Input**: `specs/1957-daemon-provisioning/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)

**Amended 2026-12-13**: trimmed to the Kubernetes pod path (owner decision; #2492 removes the other runtimes). Tasks were renumbered; the ledger section "Dropped by the Kubernetes-only decision" maps every dropped task. `[x]` marks only tasks whose code stays on the branch (trimmed to the pod path).

**Tests**: mandatory (Constitution I). Every implementation task is preceded by its failing-test task.

**Format**: `- [ ] T### [P] [US#] description with path`. `[P]` = different files, no dependency on an incomplete task. Paths: `core` = `crates/micold-core/src`, `daemon` = `crates/micold-daemon/src/orchestrator`. No task may import `micold_core::{sandbox,ssh,provision,kube}` (FR-026).

## Phase 1: Setup

- [x] T001 `[provisioning]` table (`advertise_url`, `pod_namespace`, `pod_image`, enable switch) with a failing parse test first, in `daemon/config.rs` and `core/daemon_config/mod.rs`
- [x] T002 [P] Module skeletons `core/orchestrator/provisioning/mod.rs` and `daemon/provisioning/mod.rs`, registered in the two parent `mod.rs` files
- [x] T003 [P] Migration `provisioned_daemons` (next free number; 0016 on the branch) for SQLite and PostgreSQL: tables `provisioned_daemons`, `provision_attempts` per data-model.md, `tenant_id`, `COLLATE "C"` as in `0009_upstream_credentials.sql`; fixtures `v0016.sql`

## Phase 2: Foundational (blocks all stories)

- [x] T004 [P] Failing tests for `ProvisionKind` (one variant), `KubernetesSettings` and `validate` returning every `FieldError { field, reason }` (data-model.md), in `core/orchestrator/provisioning/settings.rs`
- [x] T005 Implement `settings.rs` and `kind.rs` to pass T004; namespace is never a field
- [x] T006 [P] Failing tests for `ProvisionState` and the allowed transitions incl. "already starting", in `core/orchestrator/provisioning/state.rs`
- [x] T007 Implement `state.rs` to pass T006
- [x] T008 [P] Failing tests for the version rule (FR-007a: mismatch means `VersionMismatch`, `Replace` only with no sessions) in `core/orchestrator/provisioning/rules.rs`
- [x] T009 Implement `rules.rs` to pass T008
- [x] T010 [P] Failing tests that failure texts and the new request bodies are redacted (FR-023), then extend `core/orchestrator/redact.rs`
- [x] T011 [P] Neutral failure types: failing tests, then `core/orchestrator/provisioning/failure.rs` (`Step`, `FailureCause`, `ProvisionFailure`, `LinkRefusedReason`, `ProvisionEvent`, a local `CancelToken`) and move `state.rs`, `redact.rs`, `client_api/messages.rs` and the daemon provisioning module off `micold_core::provision` and `micold_core::ssh` (FR-026)
- [x] T012 Wire types in `core/client_api/messages.rs`: the nine requests and replies of contracts/client-api.md, `ProvisionedSummary`, `Snapshot.provisioned`; `Access::Write` in `classify.rs`; diff in `diff.rs`; tests first; regenerate `packages/protocol/src/generated/` with `scripts/api-types.sh`

Orchestrator side.

- [x] T013 Failing store round-trip test on SQLite and PostgreSQL (incl. `tenant_id`, name unique per tenant, latest 5 attempts kept) in `crates/micold-daemon/tests/provisioned_store.rs`
- [x] T014 Implement `daemon/db/provisioned.rs` to pass T013 (CAS on `attempt`, persisted `AttemptLedger`)
- [x] T015 [P] Failing tests for `authz::may_provision(role)` (owner only) and one audit entry per request (actions `provision.add|edit|start|stop|remove|replace`, SC-002), then implement in `daemon/authz.rs` and `daemon/provisioning/audit.rs`
- [x] T016 Failing tests for the `Provisioner` contract and `Supervisor`: one task per daemon, CAS to `Starting`, concurrent starts give one run (FR-010), failure isolation (FR-011), `restore` (FR-022), cancel and rollback from the ledger; against `FakeProvisioner` in `crates/micold-daemon/tests/provisioning_supervisor.rs`
- [x] T017 Implement `Provisioner`, `Availability`, `StartRun`, `EventSink`, `Supervisor`, `FakeProvisioner` in `daemon/provisioning/{mod,supervisor,fake}.rs` to pass T016
- [x] T018 [P] `LinkOutcomeSink` and `EnrollmentMinter` (token single use, bound to the daemon id; `AwaitLink` waits up to `StepBounds.start`), `daemon/provisioning/link_outcome.rs`, hooked into `enroll_api.rs`/`tokens.rs`/`link.rs`; test first
- [x] T019 Failing integration test for the secret scan over replies, logs, progress and audit (pattern of `enroll_secret_scan.rs`), then make it pass (FR-023)
- [x] T020 Failing integration tests for `ListProvisioners` (offered or refused with reason, none offered behaves as before, FR-024), dispatch of the requests and snapshot rows (second connection sees one change, FR-008), then wire dispatch in `daemon/ws.rs`, `daemon/provisioning/service.rs`, `directory.rs`

## Phase 3: User Story 1 - Add and start a pod daemon (P1) 🎯 MVP, first slice

- [x] T021 [US1] `micold-e2e` test: client API against a real orchestrator and a fake provisioner, two connections see one change, add then start reaches Running, in `crates/micold-e2e/tests/provisioning_api.rs`
- [x] T022 [US1] `docs/user-guide/provisioned-daemons.md` (pod kind, API-level add/start, off by default) linked from `docs/SUMMARY.md` (Constitution VII)

## Phase 4: Chart RBAC (US1 s6, s7)

- [x] T023 [P] [US1] Failing chart tests: default render has zero provisioning ServiceAccount/Role/RoleBinding (SC-004); `ci/provisioner.yaml` renders one namespaced Role listing exactly pods, persistentvolumeclaims, secrets with `create,get,list,delete` (+`update` on secrets only), no ClusterRole; `provisioner.enabled` with `state.mode=file` fails with a message; the example StatefulSet gets no ServiceAccount or token mount (FR-019); extend `scripts/chart-check.sh` and `scripts/tests/chart-conformance.test.sh`
- [x] T024 [US1] `deploy/helm/micold/templates/provisioner-rbac.yaml`, `ci/provisioner.yaml`, values and `values.schema.json` keys `provisioner.{enabled,namespace,advertiseUrl}`, env `MICOLD_PROVISION_POD_NAMESPACE`/`MICOLD_PROVISION_ADVERTISE_URL` (FR-017..FR-019)
- [x] T025 [US1] Document the values and the Role in `deploy/helm/micold/README.md` and `docs/user-guide/kubernetes-daemons.md`

## Phase 5: Pod start (US1 s1, s2)

- [x] T026 [P] [US1] Failing core unit tests for the pod manifest builder: non-root, read-only root, labels `app.kubernetes.io/managed-by=micold` and per-daemon, one namespace, config and token in Secrets, a `seed` init container that writes `daemon.toml` from the config Secret and creates the data, home and clone-root directories on the PVC (writable; asserted), `enroll` and optional `clone` init containers, allowed secrets mounted only when allowed and none otherwise (FR-014, FR-016, FR-016a), in `core/orchestrator/provisioning/pod.rs`
- [x] T027 [US1] Implement the manifest builder to pass T026
- [x] T028 [P] [US1] Failing tests for the REST adapter with a stub HTTP server: ServiceAccount token read at call time, namespace pinned, RBAC/quota/storage-class denial named (US1 s2), UID precondition on delete; `crates/micold-daemon/tests/provisioning_cluster_rest.rs`
- [x] T029 [US1] Implement `daemon/provisioning/cluster_rest.rs` (`Cluster` port over `ureq`, `spawn_blocking`, D6)
- [x] T030 [P] [US1] Failing `FakeCluster` tests for `pod.rs` start: steps `CreateSecrets`, `CreateVolume`, `CreatePod`, `AwaitPod`, `AwaitLink`, `VersionCheck`; ledger entries; name clash never adopted; unavailable when provisioner off, no ServiceAccount token or no SQL store; `crates/micold-daemon/tests/provisioning_pod.rs`
- [x] T031 [US1] Implement `daemon/provisioning/pod.rs` start and register the provisioner in `orchestrator/mod.rs` when available (advertise URL = chart's in-cluster URL, FR-015); stop and remove return the typed "not yet supported" failure until M4
- [x] T032 [US1] Update `docs/user-guide/kubernetes-daemons.md` and `provisioned-daemons.md` with the pod start and its failure causes

## Phase 6: Failures, version, edit, stop and remove (US1 s2-s4, US2)

- [x] T033 [US1] Failing test first, then implementation: a running daemon with a version different from the orchestrator's shows `VersionMismatch` with both versions and `ReplaceProvisionedDaemon` works only with no sessions (FR-007a), in `crates/micold-daemon/tests/provisioning_version.rs`
- [x] T034 [US1] Failing test then implementation: a new session on a `VersionMismatch` daemon is refused naming both versions (FR-007a), on the session-start path in `daemon/`
- [x] T035 [US1] Failing 100-repeat failure injection over every step of the fake and pod paths leaving nothing behind (SC-003, FR-009), step-timeout injection (FR-007) and the isolation probe: median of at least 20 operations on daemon B with and without A starting differs at most 10% (SC-005), in `crates/micold-daemon/tests/provisioning_failure.rs`
- [x] T036 [US1] Add the dedicated edit test file and the Replace interplay (the `not_stopped` refusal, edit allowed only when `Stopped` or `Failed`, ships in M1); failing test first in `crates/micold-daemon/tests/provisioning_edit.rs`
- [x] T037 [P] [US2] Failing daemon integration tests: stop with active sessions answers `confirmation_required { sessions }` first (FR-006); stop keeps the volume (FR-020); remove always confirms (`will_delete` names), removes the registry row even when the cluster is unreachable and reports `Removed { leftovers }` (FR-021); `crates/micold-daemon/tests/provisioning_stop_remove.rs`
- [x] T038 [US2] Implement Supervisor stop/remove flows, confirmations, `Leftovers` and audit with `leftovers` in `daemon/provisioning/{mod,supervisor,service}.rs`
- [x] T039 [US2] Failing `FakeCluster` tests then pod `stop` (delete pod, keep PVC) and `remove` (pod, PVC, Secrets by label, UID precondition) in `daemon/provisioning/pod.rs`
- [x] T040 [US1] `mise run e2e-kind`: enabled chart pod daemon online, stop, remove; cross-namespace refusal with the provisioner token (`kube-system` pods refused, US1 s7); extend `scripts/e2e-kind.sh` (or its test driver)
- [x] T041 [US2] Update `docs/user-guide/provisioned-daemons.md`: failed starts, version mismatch and Replace, editing, stop, remove, leftovers

## Phase 7: Web client (US1, US2)

**Independent test**: `pnpm --filter client e2e` provisioned-daemons spec on three browsers and 600 px.

- [x] T042 [P] [US1] `OrchestratorApi` methods per request in `packages/protocol/src/api.ts`/`wire.ts`, the mock (timer-driven steps, a failure switch) in `packages/protocol/src/mock/`, a failing contract test of mock vs real shape first; real implementation in `packages/protocol/src/real/`
- [x] T043 [P] [US1] Failing unit test then `apps/client/src/components/StepProgress.tsx` (typed props, built for reuse, D9)
- [x] T044 [US1] Failing Playwright spec `apps/client/e2e/provisioned-daemons.spec.ts` (add form, progress from snapshot, reload keeps progress, failure shows step and cause, second browser sees the add, 600 px, pod kind hidden when not offered, role hiding FR-005, stop and remove confirmations)
- [x] T045 [US1] Implement `apps/client/src/features/settings/ProvisionedDaemons.tsx` and `AddDaemonDialog.tsx` from `AppDialog`, `ChoiceGroup`, `OverflowMenu`, `StateIndicator`, `IconAction`; standing daemons keep forget/revoke and get no lifecycle actions (US3 s1)
- [x] T046 [US1] Update `docs/user-guide/web-client.md` and `provisioned-daemons.md` with the add dialog and screens

## Phase 8: Restart, gate script, parity (US3, FR-025)

- [ ] T047 [P] [US3] Failing `micold-e2e` restart test: running provisioned daemons re-link within 60 s with no re-provision (FR-022, SC-007), in `crates/micold-e2e/tests/provisioning_restart.rs`; make it pass
- [ ] T048 [P] [US3] Failing `scripts/tests/no-client-provisioning.test.sh`: `apps/client` and `packages/protocol` reference no cluster client, `kubectl` or `kubeconfig`; only orchestrator crates use `micold_core::orchestrator::provisioning`; no leftover container, SSH, upload, host-key or `public_key` names in the provisioning code and `packages/protocol`; nothing under it imports `micold_core::{sandbox,ssh,provision,kube}` (FR-025, FR-026, D16); then make it pass, wired into `mise run gate`
- [ ] T049 [US3] Parity rows: each row of the parity matrix's "daemon provisioning" entry gets a named e2e spec (SC-006); update the matrix doc and `docs/SUMMARY.md` links

## Phase 9: Polish (close unit, no code)

- [ ] T050 Run quickstart.md §A to §D and record results in the PR
- [ ] T051 Tick all tasks, set the spec status to implemented, and update `docs/SUMMARY.md` if any new doc is unlinked

## Dependencies

Setup -> Foundational -> Phase 3 -> Chart RBAC -> Pod start -> Failures/stop/remove -> Web client -> Restart/parity. A test task precedes its implementation task.

## Implementation Strategy

MVP = M1: foundations behind the client API with the fake provisioner. Then the chart RBAC (off by default), the pod start, failures with stop and remove (kind e2e), the web client, restart and parity. Each its own PR.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). M1 cannot be split: Setup and Foundational alone have nothing to observe (milestones rule 1). The already-written code (T001-T022) ships in the design-amendment PR; M1 is then complete and later milestones start at M2.

### M1 — Provisioning core behind the client API 🎯 MVP

- **Tasks**: T001–T022
- **Deliverable**: through the client API an owner lists provisioners, adds, edits (only when stopped or failed) and starts a daemon against a fake provisioner with progress in the snapshot; stop and remove are refused as not yet supported until M4; every request from a non-owner is refused and audited; nothing is offered in production until M3 registers the pod provisioner; user guide page exists.
- **Satisfies**: US1 acceptance scenario 5; FR-001..FR-004, FR-007 (fake), FR-008, FR-010, FR-011, FR-023, FR-024, FR-026; SC-002
- **Verify**: `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon --test main provision`; `scripts/build-lock.sh cargo test -p micold-daemon --test provisioning_supervisor --test provisioning_client_api --test provisioning_secret_scan`; `scripts/build-lock.sh cargo test -p micold-e2e --test provisioning_api`
- **Depends on**: —
- **Tier**: full

### M2 — Helm chart provisioner RBAC

- **Tasks**: T023–T025
- **Deliverable**: with `provisioner.enabled=true` the chart renders a namespaced ServiceAccount, Role and RoleBinding limited to pods, PVCs and secrets; with default values it renders none; values are documented.
- **Satisfies**: US1 acceptance scenarios 6, 7 (render level); FR-017..FR-019; SC-004
- **Verify**: `mise run chart-check`; quickstart §C2
- **Depends on**: M1
- **Tier**: full

### M3 — Pod start

- **Tasks**: T026–T032
- **Deliverable**: an owner adds and starts a pod daemon through the client API on a cluster with the provisioner on; it links in-cluster and shows online; cluster denials are named; the kind is offered only when available.
- **Satisfies**: US1 acceptance scenarios 1, 2; FR-007, FR-009 (start path), FR-014..FR-016a
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test provisioning_cluster_rest --test provisioning_pod`; `mise run test-core`; quickstart §C1 (start, via the client API)
- **Depends on**: M2
- **Tier**: full

### M4 — Failures, version, edit, stop and remove

- **Tasks**: T033–T041
- **Deliverable**: a failed start leaves nothing behind; a version mismatch is shown, blocks new sessions and is replaceable; a stopped daemon can be edited; the owner stops (confirming sessions) and removes pod daemons, even with the cluster unreachable, with leftovers named; kind e2e proves it.
- **Satisfies**: US1 acceptance scenarios 3, 4, 7; US2 scenarios 1-3; FR-006, FR-007a, FR-009, FR-020, FR-021; SC-003, SC-005
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test provisioning_failure --test provisioning_version --test provisioning_edit --test provisioning_stop_remove`; `mise run e2e-kind`
- **Depends on**: M3
- **Tier**: full

### M5 — Web client for provisioned daemons

- **Tasks**: T042–T046
- **Deliverable**: the owner adds, starts, stops and removes pod daemons in Settings > Daemons with live step progress; members and viewers see no controls.
- **Satisfies**: US1 and US2 scenarios in the UI; US3 acceptance scenario 1; FR-005, FR-008; SC-001
- **Verify**: `pnpm --filter client e2e` (provisioned-daemons spec), quickstart §B and §C1 through the web client (SC-001)
- **Depends on**: M4
- **Tier**: full

### M6 — Restart re-link, no client provisioning, parity

- **Tasks**: T047–T049
- **Deliverable**: provisioned daemons re-link after an orchestrator restart, the gate fails if a client build contains provisioning or the pod path imports a removed module, and each parity row has an e2e test.
- **Satisfies**: US3 acceptance scenario 2; FR-022, FR-025, FR-026; SC-006, SC-007
- **Verify**: `scripts/tests/no-client-provisioning.test.sh`; `scripts/build-lock.sh cargo test -p micold-e2e --test provisioning_restart`; quickstart §D
- **Depends on**: M5
- **Tier**: full
