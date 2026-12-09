# Tasks: Daemon provisioning in the orchestrator

**Input**: `specs/1957-daemon-provisioning/` (spec.md, plan.md, research.md D1-D16, data-model.md, contracts/, quickstart.md)

**Tests**: mandatory (Constitution I). Every implementation task is preceded by its failing-test task; write the test, see it fail for the right reason, then implement.

**Format**: `- [ ] T### [P] [US#] description with path`. `[P]` = different files, no dependency on an incomplete task. Paths: `core` = `crates/micold-core/src`, `daemon` = `crates/micold-daemon/src/orchestrator`.

## Phase 1: Setup

- [ ] T001 Add the `[provisioning]` table (`advertise_url`, `pod_namespace`, `max_archive_bytes` default 8 GiB, enable switch) with a failing parse test first, in `crates/micold-daemon/src/orchestrator/config.rs` (plan: config.rs; contracts/client-api.md upload)
- [ ] T002 [P] Create the module skeletons `core/orchestrator/provisioning/mod.rs` and `daemon/provisioning/mod.rs` and register them in the two parent `mod.rs` files (plan: Source Code)
- [ ] T003 [P] Write migration `crates/micold-daemon/migrations/sqlite/0012_provisioned_daemons.sql` and `.../postgres/0012_provisioned_daemons.sql`: tables `provisioned_daemons`, `ssh_trust`, `provision_attempts` exactly per data-model.md, both with `tenant_id`, `COLLATE "C"` text as in `0009_upstream_credentials.sql`

## Phase 2: Foundational (blocks all stories)

Pure rules (core), fast tests with `mise run test-core`.

- [ ] T004 [P] Failing tests for `ProvisionKind`, `KindSettings` (`Container`, `Ssh`, `Kubernetes` variants) and `validate` returning every `FieldError { field, reason }`: "non-empty name, known kind, non-empty image or host, resource values positive numbers, port 1 to 65535, storage size a Kubernetes quantity"; name "1 to 80 characters, no control characters"; nothing stored on any error, in `core/orchestrator/provisioning/settings.rs` (data-model.md)
- [ ] T005 Implement `settings.rs` and `kind.rs` to pass T004; the released daemon image is not an offered `ImageChoice`; namespace is never a field (data-model.md)
- [ ] T006 [P] Failing tests for `ProvisionState` (`Stopped|Starting{step,copy_percent,since}|Running|Stopping|Failed{failure}|VersionMismatch{daemon_version,supported}|Removing`) and the allowed transitions incl. "already starting" for a second start, in `core/orchestrator/provisioning/state.rs`
- [ ] T007 Implement `state.rs` to pass T006
- [ ] T008 [P] Failing tests for the version rule (FR-007a: mismatch means `VersionMismatch`, `Replace` allowed only with no sessions) and the host-key pin rule ("`pinned_fingerprint` is set only by `ConfirmHostKey` with a fingerprint equal to one of `pending_fingerprints`") in `core/orchestrator/provisioning/rules.rs`
- [ ] T009 Implement `rules.rs` to pass T008
- [ ] T010 [P] Failing tests that the failure texts and the new request bodies are redacted (no key, token or credential value, FR-023), then extend `core/orchestrator/redact.rs`
- [ ] T011 [P] Failing test that `provision::start_linked` writes `daemon.toml` and the token file only into the state directory, starts the daemon detached and records its pid (D1), then implement `start_linked` and split `Start` from the bridge handshake in `core/provision/mod.rs`; add causes `HostKeyNotConfirmed`, `LinkRefused(VersionMismatch)`, `LinkTimeout`, `NameClash`, `PlatformUnsupported`, `CloneFailed`, `RbacDenied`, `QuotaExceeded`, `StorageClassMissing` to `core/provision/failure.rs`
- [ ] T012 Add the wire types to `core/client_api/messages.rs`: the eleven requests and replies of contracts/client-api.md, `ProvisionedSummary`, `Snapshot.provisioned`; classify them `Access::Write` in `classify.rs`; diff the provisioned list in `diff.rs`; tests for classification and diff first; regenerate `packages/protocol/src/generated/` with `scripts/api-types.sh`

Orchestrator side.

- [ ] T013 Failing store round-trip test on SQLite and PostgreSQL (incl. `tenant_id`, name unique per tenant naming the existing daemon, only the latest 5 attempts kept) in `crates/micold-daemon/tests/provisioned_store.rs`
- [ ] T014 Implement `daemon/db/provisioned.rs` to pass T013 (CAS on `attempt`, persisted `AttemptLedger` as `created_resources`)
- [ ] T015 [P] Failing tests for `authz::may_provision(role)` (owner only; member and viewer refused) and one audit entry per request, allowed or refused (actions `provision.add|edit|start|stop|remove|replace|scan_host_key|confirm_host_key`, SC-002), then implement in `daemon/authz.rs` and the audit call helper
- [ ] T016 Failing tests for the `Provisioner` trait contract and `Supervisor` (contracts/provisioner.md): one task per daemon, CAS to `Starting`, concurrent starts give one run (FR-010), failure in one daemon touches no other row (FR-011), `restore` marks `Starting` rows `Failed{interrupted}` and leaves `Running` rows alone (FR-022), cancel and rollback from the ledger; run against a `FakeProvisioner` in `crates/micold-daemon/tests/provisioning_supervisor.rs`
- [ ] T017 Implement `Provisioner` trait, `Availability`, `StartRun`, `CancelToken`, `EventSink`, `Supervisor`, `FakeProvisioner` in `daemon/provisioning/mod.rs` to pass T016
- [ ] T018 [P] Failing test then implementation of `LinkOutcomeSink` and `EnrollmentMinter` (token minted at `StartLinked`, single use, bound to the daemon id; `AwaitLink` waits up to `StepBounds.start`), in `daemon/provisioning/link_outcome.rs` hooked into `enroll_api.rs`/`tokens.rs`
- [ ] T019 Failing integration test for the secret scan over replies, logs, progress and audit (pattern of `enroll_secret_scan.rs`), then add `daemon/provisioning/secrets.rs` (owner-only key and archive files via `micold_core::owner_only`) so it passes (FR-023, D3)
- [ ] T020 Failing integration tests for `ListProvisioners` (kind refused with reason, all three absent behaves as before, FR-024), dispatch of `ListProvisionedDaemons`, `AddProvisionedDaemon`, `EditProvisionedDaemon`, `StartProvisionedDaemon`, `GetStartAttempt` and snapshot rows (second connection sees one change, FR-008), then wire dispatch in `daemon/ws.rs`, rows in `directory.rs`/`feed.rs`

## Phase 3: User Story 1 - Add and start a container or SSH-host daemon (P1) 🎯 MVP

**Goal**: owner adds and starts a container daemon via the client API; it dials in itself and shows online. **Independent test**: `mise run test-sandbox` provisioning test plus daemon integration with fakes.

Container kind (US1 s1, s3, s4, s5, s6):

- [ ] T021 [P] [US1] Failing core unit tests for container image choices (basic image, supplied archive; no released image) and loopback SSH port/advertise mapping in `core/orchestrator/provisioning/container.rs`
- [ ] T022 [P] [US1] Failing daemon integration test of the upload endpoint: owner `PUT /api/provision/image-archive/<daemon-id>` streams to owner-only `image.tar`, size cap, reply `{bytes, sha256}`; non-owner gets 403 and an audit entry, in `crates/micold-daemon/tests/provisioning_upload.rs`
- [ ] T023 [US1] Implement `daemon/provisioning/upload.rs` and the HTTP route (T022) and the pure container rules (T021)
- [ ] T024 [P] [US1] Failing real-runtime test (`mise run test-sandbox`): add and start a container daemon, it links and is online; failure at each step leaves no container, volume, state dir or token (rollback); ignored by default as the other sandbox tests, in `crates/micold-daemon/tests/provisioning_container_sandbox.rs`
- [ ] T062 [US1] Failing tests for the container kind: AI CLI selection applied on start, "none allowed means none created or mounted" for credential shares (FR-016), and CPU, memory, process-count and storage limits applied on every start (FR-012), in `core/orchestrator/provisioning/container.rs` tests
- [ ] T025 [US1] Implement `daemon/provisioning/container.rs` over `sandbox::cli::CliRuntime` (start only; `stop`/`remove` return the typed "not yet supported" failure until M5), steps `Acquire`, `CreateContainer`, shared sequence, `AwaitLink`, `VersionCheck` (T024)
- [ ] T026 [US1] Failing test first (red observed), then implementation: a running daemon with a version different from the orchestrator's shows `VersionMismatch` with both versions and `ReplaceProvisionedDaemon` works only with no sessions (US1 s5, FR-007a), in `crates/micold-daemon/tests/provisioning_version.rs` and `daemon/provisioning/mod.rs`
- [ ] T027 [US1] Failing 100-repeat failure injection over every step of the fake and container paths leaving nothing behind (SC-003, FR-009), a step-timeout injection failing at the timed step with the bound named (FR-007), and the isolation probe: median of at least 20 operations on daemon B with and without A starting differs at most 10% (SC-005), in `crates/micold-daemon/tests/provisioning_failure.rs`
- [ ] T061 [US1] Failing test then implementation: a new session on a `VersionMismatch` daemon is refused naming both versions (FR-007a), on the session-start path in `daemon/` (find with `grep -n` for the session-start dispatch)
- [ ] T028 [US1] Edit refused unless `Stopped` or `Failed` (US1 s4, `not_stopped`); failing test first in `crates/micold-daemon/tests/provisioning_edit.rs`
- [ ] T029 [US1] `micold-e2e` test: client API against a real orchestrator and a fake target, two connections see one change, add then start reaches Running, in `crates/micold-e2e/tests/provisioning_api.rs`
- [ ] T030 [US1] Create `docs/user-guide/provisioned-daemons.md` (container kind, API-level add/start) and link it from `docs/SUMMARY.md` (Constitution VII; CI user-guide gate)
- [ ] T065 [US1] Update `docs/user-guide/provisioned-daemons.md`: failed starts and their causes, version mismatch and Replace, editing a stopped daemon (ships in M2 with the behaviour)

SSH-host kind (US1 s2):

- [ ] T031 [P] [US1] Failing tests for `host_key.rs`: scan stores `pending_fingerprints`, nothing pinned before confirm, `ConfirmHostKey` pins only an offered fingerprint, a changed key is refused, start refused `host_key_not_confirmed`; in `crates/micold-daemon/tests/provisioning_host_key.rs`
- [ ] T032 [US1] Implement `daemon/provisioning/host_key.rs` (key pair generation owner-only, `known_hosts`, public key returned at add, D8) and `ScanHostKey`/`ConfirmHostKey` dispatch (audited)
- [ ] T033 [P] [US1] Failing real-sshd test (`mise run test-ssh`): add SSH host daemon, confirm host key, start, online; nothing installed on host beyond the build and state (UserHost ownership), in `crates/micold-daemon/tests/provisioning_ssh_sandbox.rs`
- [ ] T034 [US1] Implement `daemon/provisioning/ssh_host.rs` over `ssh::system::SystemSsh` with `StepBounds::user_host`; `stop`/`remove` typed "not yet supported" until M5 (T033)
- [ ] T035 [US1] Update `docs/user-guide/remote-daemons.md` for the SSH-host kind and `docs/user-guide/provisioned-daemons.md` for host-key confirmation

## Phase 4: User Story 2 - Stop and remove (P1)

**Independent test**: stop with sessions asks for confirmation; remove succeeds with the target unreachable.

- [ ] T036 [P] [US2] Failing daemon integration tests: stop with active sessions answers `confirmation_required { sessions }` first and only stops after the repeat naming them (FR-006, US2 s1); stop keeps worktrees/volume (FR-020); remove always confirms (`will_delete` names), removes the registry row even when the target is unreachable and reports `Removed { leftovers }` (FR-021, US2 s2-s3); in `crates/micold-daemon/tests/provisioning_stop_remove.rs`
- [ ] T037 [US2] Implement Supervisor stop/remove flows, confirmations, `Leftovers` and audit with `leftovers` in `daemon/provisioning/mod.rs` and `ws.rs`
- [ ] T038 [US2] First extend T024's sandbox test with failing stop and remove checks (nothing left), then implement container `stop` (stop container, keep volume) and `remove` (container and volume) in `daemon/provisioning/container.rs`
- [ ] T039 [US2] Implement SSH `stop` (kill recorded pid) and `remove` (host-side: delete build and state dir only; the orchestrator installs no key; also delete the orchestrator-held key pair `id_ed25519` and pinned `known_hosts` entry, FR-020; T033 gets a failing check that both are gone after remove); first extend T033 with failing stop and remove checks, then implement with stop and remove, in `daemon/provisioning/ssh_host.rs`
- [ ] T063 [US2] Failing test then implementation: remove of an SSH host daemon returns the notice to revoke the public key on the host (FR-020), in `daemon/provisioning/ssh_host.rs` and `ws.rs`
- [ ] T040 [US2] Update `docs/user-guide/provisioned-daemons.md`: stop, remove, leftovers

## Phase 5: Web client for provisioned daemons (US1, US2, US4 UI)

**Independent test**: `pnpm --filter client e2e` provisioned-daemons spec on three browsers and 600 px.

- [ ] T041 [P] [US1] Add `OrchestratorApi` methods per request in `packages/protocol/src/api.ts`/`wire.ts`, the mock (timer-driven steps, a failure switch) in `packages/protocol/src/mock/`, a failing contract test of mock vs real shape first; real implementation in `packages/protocol/src/real/` incl. archive upload over `fetch`
- [ ] T042 [P] [US1] Failing unit test then `apps/client/src/components/StepProgress.tsx` (typed props, built for reuse, D9)
- [ ] T043 [US1] Failing Playwright spec `apps/client/e2e/provisioned-daemons.spec.ts` (add form per kind, progress from snapshot, reload keeps progress, failure shows step and cause, second browser sees the add, 600 px, kinds not offered are hidden, role hiding for member/viewer FR-005, stop and remove confirmations name sessions/what is deleted)
- [ ] T044 [US1] Implement `apps/client/src/features/settings/ProvisionedDaemons.tsx` and `AddDaemonDialog.tsx` from `AppDialog`, `ChoiceGroup`, `CopyField`, `OverflowMenu`, `StateIndicator`, `IconAction`; standing daemons keep forget/revoke and get no lifecycle actions (US4 s1)
- [ ] T045 [US1] Update `docs/user-guide/web-client.md` and `provisioned-daemons.md` with the add dialog and screens

## Phase 6: User Story 3 - Kubernetes pod daemon (P2)

**Independent test**: `mise run chart-check`, `mise run e2e-kind`.

- [ ] T046 [P] [US3] Failing chart tests: default render has zero provisioning ServiceAccount/Role/RoleBinding (SC-004); `ci/provisioner.yaml` renders one namespaced Role listing exactly pods, persistentvolumeclaims, secrets with `create,get,list,delete` (+`update` on secrets only) and no ClusterRole; `provisioner.enabled` with `state.mode=file` fails with a message; extend `scripts/chart-check.sh` and `scripts/tests/chart-conformance.test.sh`
- [ ] T047 [US3] Implement `deploy/helm/micold/templates/provisioner-rbac.yaml`, `ci/provisioner.yaml`, values and `values.schema.json` keys `provisioner.{enabled,namespace,advertiseUrl}`, env `MICOLD_PROVISION_POD_NAMESPACE`/`MICOLD_PROVISION_ADVERTISE_URL`; example StatefulSet unchanged (FR-017..FR-019; a render test asserts it gets no ServiceAccount or token mount, FR-019)
- [ ] T066 [US3] Document the chart values `provisioner.{enabled,namespace,advertiseUrl}` and the Role in `deploy/helm/micold/README.md` and `docs/user-guide/kubernetes-daemons.md`
- [ ] T048 [P] [US3] Failing core unit tests: manifest non-root, read-only root, labels `app.kubernetes.io/managed-by=micold`, one namespace, Secret for config (D7), Role scope, name clash never adopted; in `core/kube/manifest.rs` tests
- [ ] T049 [US3] Adapt `core/kube/{mod,start,lifecycle,manifest,classify}.rs` per D15 (trim `Cluster`, add `pod_ip`, Secret config) to pass T048
- [ ] T050 [P] [US3] Failing tests for the REST adapter with a stub HTTP server: ServiceAccount token read at call time, namespace pinned, RBAC/quota/storage-class denial named (US3 s3), UID precondition on delete; in `crates/micold-daemon/tests/provisioning_cluster_rest.rs`
- [ ] T051 [US3] Implement `daemon/provisioning/cluster_rest.rs` (`kube::Cluster` over `ureq`, `spawn_blocking`, D6) to pass T050
- [ ] T052 [P] [US3] Failing tests with `FakeCluster`: `Clone` step clones the project repo into the volume using a credential only from `allowed_secrets` (FR-016a, `CloneFailed`); none allowed means none created or mounted (FR-016); in `core/kube/clone.rs` tests
- [ ] T064 [P] [US3] Failing `FakeCluster` tests for `pod.rs`: creates Secrets, PVC and pod; stop deletes pod and keeps PVC; remove deletes pod, PVC, Secrets by label; unavailable when provisioner is off, no ServiceAccount token or no SQL store; in `crates/micold-daemon/tests/provisioning_pod.rs`
- [ ] T053 [US3] Implement `core/kube/clone.rs` and `daemon/provisioning/pod.rs` (create Secrets, PVC, pod; `pod_ip`; advertise URL = chart's in-cluster URL, FR-015; stop deletes pod keeps PVC; remove deletes pod, PVC, Secrets by label); kind unavailable when provisioner off, no ServiceAccount token or no SQL store
- [ ] T054 [US3] `mise run e2e-kind`: enabled chart pod daemon online, stop, remove; cross-namespace refusal with the provisioner token (`kube-system` pods refused, US3 s4); extend `scripts/e2e-kind.sh` (or its test driver)
- [ ] T055 [US3] Add the pod kind to the web add dialog and mock (`AddDaemonDialog.tsx`, mock), Playwright rows; update `docs/user-guide/kubernetes-daemons.md` and the chart README

## Phase 7: User Story 4 and parity (P3)

**Independent test**: restart e2e and the gate script.

- [ ] T056 [P] [US4] Failing `micold-e2e` restart test: orchestrator restart, running provisioned daemons re-link within 60 s with no re-provision (FR-022, SC-007, US4 s2), in `crates/micold-e2e/tests/provisioning_restart.rs`; make it pass (fix any gap)
- [ ] T057 [P] [US4] Failing `scripts/tests/no-client-provisioning.test.sh` asserting provisioning code (`micold_core::provision`/`kube`/`ssh` start paths) is referenced only from orchestrator crates and no client build includes it (FR-025, D16); then make it pass, wired into `mise run gate`
- [ ] T058 [US4] Parity rows: each row of the parity matrix's "daemon provisioning" entry gets a named e2e spec (SC-006); update the matrix doc and `docs/SUMMARY.md` links

## Phase 8: Polish (close unit, no code)

- [ ] T059 Run quickstart.md §A to §D and record results in the PR
- [ ] T060 Tick all tasks, set the spec status to implemented, and update `docs/SUMMARY.md` if any new doc is unlinked

## Dependencies

Setup -> Foundational -> US1 (container, then SSH) -> US2 -> Web client -> US3 -> US4/parity. US3 core pieces (T046-T053) only need Foundational but ship after the web client so the pod kind appears in the UI in one step. Within each phase a test task precedes its implementation task.

## Parallel examples

- Foundational: T004, T006, T008, T010, T011 touch different files.
- US1: T021, T022, T024 (tests) in parallel; T031 and T033 in parallel.
- US3: T046, T048, T050, T052 (tests) in parallel.

## Implementation Strategy

MVP = M1: foundations and the container kind end to end through the client API with real-runtime proof. Then failures and versions, SSH, stop/remove, web client, chart, pod kind, parity and gate script, each its own PR.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). M1 cannot be split: Setup and Foundational alone have nothing to observe (milestones rule 1), so M1 carries the foundations and the first container daemon. The rest of the P1 story is split along acceptance scenarios (M2 failures and versions, M3 SSH host).

### M1 — Provisioning core and container daemon 🎯 MVP

- **Tasks**: T001–T025, T062, T029, T030
- **Deliverable**: through the client API an owner lists provisioners, adds and starts a container daemon that dials the orchestrator itself and shows online, with progress in the snapshot; every provisioning request from a non-owner is refused and audited; user guide page exists.
- **Satisfies**: US1 acceptance scenarios 1, 6; FR-001..FR-004, FR-007, FR-008, FR-010..FR-012, FR-016 (container side), FR-023, FR-024; SC-002
- **Verify**: `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon --test provisioned_store --test provisioning_supervisor --test provisioning_upload`; `mise run test-sandbox`; quickstart §A1, A3 (container add/start only), A4
- **Depends on**: —
- **Tier**: full

### M2 — Failed starts, version mismatch, edit

- **Tasks**: T026–T028, T061, T065
- **Deliverable**: a failed start reports step, cause and elapsed time and leaves nothing behind; a version mismatch is shown, blocks new sessions and is replaceable; a stopped daemon can be edited; the user guide covers them.
- **Satisfies**: US1 acceptance scenarios 3, 4, 5; FR-007a, FR-009; SC-003, SC-005
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test provisioning_failure --test provisioning_version --test provisioning_edit`; quickstart §A2
- **Depends on**: M1
- **Tier**: full

### M3 — SSH-host daemon with host-key pinning

- **Tasks**: T031–T035
- **Deliverable**: an owner adds an SSH host daemon, confirms its host key fingerprint and starts it; it links and shows online.
- **Satisfies**: US1 acceptance scenario 2; FR-013
- **Verify**: `mise run test-ssh`; `scripts/build-lock.sh cargo test -p micold-daemon --test provisioning_host_key`; quickstart §A3 (SSH part)
- **Depends on**: M2
- **Tier**: full

### M4 — Stop and remove

- **Tasks**: T036–T039, T063, T040
- **Deliverable**: an owner stops (confirming active sessions) and removes container and SSH-host daemons, even when the target is unreachable, with leftovers named.
- **Satisfies**: US2 acceptance scenarios 1–3; FR-006, FR-020, FR-021
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test provisioning_stop_remove`; `mise run test-sandbox`; `mise run test-ssh`; quickstart §A3
- **Depends on**: M3
- **Tier**: full

### M5 — Web client for provisioned daemons

- **Tasks**: T041–T045
- **Deliverable**: the owner adds, starts, stops and removes container and SSH-host daemons in Settings > Daemons with live step progress; members and viewers see no controls.
- **Satisfies**: US1 and US2 scenarios in the UI; US4 acceptance scenario 1; FR-005, FR-008; SC-001
- **Verify**: `pnpm --filter client e2e` (provisioned-daemons spec), quickstart §B
- **Depends on**: M4
- **Tier**: full

### M6 — Helm chart provisioner RBAC

- **Tasks**: T046–T047, T066
- **Deliverable**: with `provisioner.enabled=true` the chart renders a namespaced ServiceAccount, Role and RoleBinding limited to pods, PVCs and secrets; with default values it renders none; values are documented.
- **Satisfies**: US3 acceptance scenarios 2, 4 (render level); FR-017..FR-019; SC-004
- **Verify**: `mise run chart-check`; quickstart §C2
- **Depends on**: M5
- **Tier**: full

### M7 — Kubernetes pod daemon

- **Tasks**: T048–T055, T064
- **Deliverable**: an owner adds a pod daemon in the web client; it links in-cluster, stops and removes; cluster denials are named.
- **Satisfies**: US3 acceptance scenarios 1, 3, 4; FR-014..FR-016a
- **Verify**: `mise run e2e-kind`; quickstart §C1, C3
- **Depends on**: M6
- **Tier**: full

### M8 — Restart re-link, no client provisioning, parity

- **Tasks**: T056–T058
- **Deliverable**: provisioned daemons re-link after an orchestrator restart, the gate fails if a client build contains provisioning, and each parity row has an e2e test.
- **Satisfies**: US4 acceptance scenario 2; FR-022, FR-025; SC-006, SC-007
- **Verify**: `scripts/tests/no-client-provisioning.test.sh`; `scripts/build-lock.sh cargo test -p micold-e2e --test provisioning_restart`; quickstart §C4, D
- **Depends on**: M7
- **Tier**: full
