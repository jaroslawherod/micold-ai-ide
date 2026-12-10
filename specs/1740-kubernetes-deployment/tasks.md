# Tasks: Kubernetes deployment of the orchestrator

**Input**: `specs/1740-kubernetes-deployment/` (spec.md, plan.md, research.md R1-R13, data-model.md, contracts/chart-values.md, quickstart.md)

**Tests**: Constitution I: every template or workflow change has its failing test first. Render tests are shell (`scripts/tests/chart-*.test.sh`, run by `mise run gate`, skipped without `helm`); cluster tests are `crates/micold-e2e` suites run by CI. Iterate with `scripts/tests/<name>.test.sh`, not `mise run test`.

**Documentation**: Constitution VII: every value a milestone adds is documented in `deploy/helm/micold/README.md` in that milestone; the user-guide pages come in M6 (no path is declared `micold-user-facing` in `.gitattributes`, so CI's user-guide gate does not fire).

**Platform**: Linux images for amd64 and arm64; no client change.

## Format: `[ID] [P?] [Story] Description`

## Phase 1: Setup

- [x] T001 Verify the release workflow's shape: read `.github/workflows/release.yml` (the sandbox `image` / `image-manifest` pair, `publish` `needs`), the last stage of `Dockerfile.orchestrator` and `Dockerfile.web`, and run `scripts/build-lock.sh cargo test -p micold-core --test main -- release_publishes_complete_sets` for a green baseline. Record in the ledger what the new jobs copy (R1).

## Phase 2: User Story 1 - Release images and signing (P1) 🎯 MVP

**Goal**: both images and their signatures exist for every release, and the chart's `appVersion` follows the release version.

- [x] T002 [US1] Test first: extend `scripts/tests/chart-conformance.test.sh` so it fails when `deploy/helm/micold/Chart.yaml` `appVersion` differs from `.release-please-manifest.json`'s `.` version (FR-002, US1-3).
- [x] T003 [US1] Test first: a workflow-structure test `crates/micold-core/tests/release_chart_images.rs` (beside `release_publishes_complete_sets.rs`, registered with `mod release_chart_images;` in `crates/micold-core/tests/main.rs`) asserting `release.yml` has `orchestrator-image`, `web-image` and `chart-images-manifest` jobs, that `publish` lists the manifest job in `needs`, and that none of them runs `gh release upload` (FR-001, US1-4).
- [x] T004 [US1] Add `extra-files` (generic updater) for `deploy/helm/micold/Chart.yaml` to `release-please-config.json` and the `# x-release-please-version` annotation on `appVersion` (R2); T002 goes green.
- [x] T005 [US1] `.github/workflows/release.yml`: `orchestrator-image` job, matrix amd64 (`ubuntu-latest`) and arm64 (`ubuntu-24.04-arm`), builds `Dockerfile.orchestrator` last stage, smoke-runs it with the checks of `scripts/chart-check.sh --image` (UID 65532, read-only root), pushes `ghcr.io/<owner>/micold-orchestrator:<version>-<arch>` (R1).
- [x] T006 [US1] `.github/workflows/release.yml`: `web-image` job, same shape, `Dockerfile.web`, `micold-web:<version>-<arch>`.
- [x] T007 [US1] `.github/workflows/release.yml`: `chart-images-manifest` job composing `:<version>` for both images with `docker buildx imagetools create`, keyless `cosign sign --yes` by digest (`id-token: write`, cosign installer pinned by commit and checksum), and `publish` gains it in `needs`; T003 goes green.
- [x] T008 [US1] Document the images, the `cosign verify` command with the workflow identity, and the `appVersion` rule in `deploy/helm/micold/README.md`; run T002, T003 and `release_publishes_complete_sets`.

**Checkpoint**: `mise run gate` green; quickstart section B is the post-release check.

## Phase 3: Chart link, secrets and checksum (US3 P1, US2 partial) 

**Goal**: the orchestrator listens on the link port with TLS files, secrets are mounted as files, and the Services exist.

- [X] T009 [US3] Verify the facts R3, R4, R5, R7 and R11 rely on in code (`link_listener.rs` eager load, `LinkListenerSettings` fields, `signing_key_file`, `ca_files.rs`, `enroll.rs` `--link-url` need, drain time constant or its absence); record the result and the `--link-url` decision (T020) in the ledger.
- [X] T010 [P] [US3] Test first: `scripts/tests/chart-secrets.test.sh` asserts `signing_key_file` and `bootstrap_code_file` render before `orchestrator.auth.config` (the subtable ordering), the `ca-seed` init container (65532, `ca.key`/`ca.crt` modes, deletes `server.crt`/`server.key`), read-only Secret mounts, no secret value in any render, and that the schema rejects a plain secret value, `link.enabled` without `ca.secret`, `orchestrator.enroll.enabled` without `ca.secret` or persistence, and `bootstrapCodeFile` under `/etc/micold/auth/` without `auth.secret` (FR-008, FR-009, US3-1, US3-4).
- [X] T011 [P] [US2] Test first: `scripts/tests/chart-exposure.test.sh` (Services part): link Service (`LoadBalancer` default type, annotations, `loadBalancerClass`, `externalTrafficPolicy`) only with `link.enabled`; API Service 8080 to `orchestrator.api.port` and enroll Service 8444 only under their conditions; named container ports; `gateway.enabled`/`ingress.enabled` without API, `bindAll` and an auth provider fail with the missing value named; the API Service's condition is the API rule alone, independent of `link.enabled` (FR-003, FR-016, US2-3).
- [X] T012 [P] [US3] Test first: `scripts/tests/chart-defaults.test.sh`: FIRST commit a golden copy `scripts/tests/fixtures/chart-default.golden.yaml` of `helm template` over `ci/default.yaml` taken before any template change (contract, default-values invariant), then assert defaults equal it except the `checksum/config` annotation; the annotation changes when the config changes; `terminationGracePeriodSeconds` and `orchestrator.podAnnotations` render from values (FR-010, FR-011, SC-006).
- [X] T013 [US2] `deploy/helm/micold/values.yaml`, `values.schema.json` and `specs/1740-kubernetes-deployment/contracts/chart-values.md`: `link.*`, `orchestrator.signingKey.secret`, `orchestrator.ca.secret`, `orchestrator.enroll.*`, API Service values, `orchestrator.podAnnotations`, `orchestrator.terminationGracePeriodSeconds`, `certManager.link.duration` and `renewBefore` values, and the schema rules T010 and T011 name; a `TLSRoute` is allowed with `link.service.type=ClusterIP` (the README says to set it to avoid a cloud address) (FR-014, FR-016).
- [X] T014 [US2] `deploy/helm/micold/templates/_helpers.tpl`: the FR-016 gate, the `[link_listener]` and `signing_key_file` rendering in `micold.orchestratorConfig` (R3, R5).
- [X] T015 [US3] `deploy/helm/micold/templates/orchestrator-config.yaml`: render the config with the helper; T010 config assertions go green.
- [X] T016 [US3] `deploy/helm/micold/templates/deployment.yaml`: ports `api`, `link`, `enroll`; the enroll flags `--enroll-listen` and `--public-url`; `ca-seed` init container (digest-pinned busybox the chart already pins); signing, link-TLS and auth mounts; `checksum/config`; grace period; `podAnnotations` (R4, R5, R11).
- [X] T017 [P] [US2] `deploy/helm/micold/templates/service-link.yaml`, `service-api.yaml`, `service-enroll.yaml` (R6); T011 goes green.
- [X] T018 [US2] `deploy/helm/micold/ci/secrets.yaml` (link, CA, signing key and auth Secrets by name, enroll enabled) so `scripts/chart-check.sh` lints and kubeconforms it; confirm `scripts/chart-check.sh` and `chart-defaults` pass.
- [X] T019 [US3] Document each new value, the secret file paths, the CA seed and the link certificate renewal restart in `deploy/helm/micold/README.md`.
- [X] T020 [US2] Only if T009 decided so: test-first `--link-url` flag on `micold-daemon enroll` (`crates/micold-daemon/src/enroll.rs`, R7); otherwise record in the ledger that the daemon example sets `[orchestrator] url` itself and tick this task. A flag that is added is documented in `docs/user-guide/kubernetes-install.md` (T055).
- [X] T055 [US3] Create `docs/user-guide/kubernetes-install.md` (install, Secrets as files, the CA seed, the link listener, link certificate renewal restart, `--link-url` if T020 added it) and link it in `docs/SUMMARY.md`.

**Checkpoint**: `mise run gate` green; `helm template` of `ci/secrets.yaml` shows the link listener, init container and Services.

## Phase 4: Routes and certificates (US2 P1)

**Goal**: the web UI and API are reachable through an `HTTPRoute` or an `Ingress`, the link through a `TLSRoute`, with certificates.

- [X] T021 [US2] Verify the public API paths (R8): `/api/ws` and `/auth/*` in `ws.rs` and sign-in, and any other path the web client calls on the API origin; record them in the ledger.
- [X] T022 [P] [US2] Test first: extend `scripts/tests/chart-exposure.test.sh` (routes): `HTTPRoute` host, `/api/` and `/auth/` to the API Service, `/` to web; `Ingress` equivalent and not both unless both are enabled; `TLSRoute` in Passthrough mode to the link Service; `9090` and the ops Service name appear in no route; Gateway API CRDs absent with `gateway.enabled` fails with a clear message; `web.enabled` required for the `/` rule (FR-004, FR-005, US2-1, US2-2, US2-4).
- [X] T023 [US2] Test first: the same file (certificates): `certManager.gateway` `Certificate` named by the route or ingress TLS; `certManager.link` `Certificate` with both `dnsNames`, `duration` 8760h and `renewBefore` 720h, and a CA `Issuer` over `certManager.link.caSecret` (US2-5, R3).
- [X] T024 [US2] `values.yaml`, `values.schema.json`, `contracts/chart-values.md`: `gateway.*`, `ingress.*`, `link.tlsRoute.*` (`apiVersion` defaulting to `v1alpha2`), `gateway.backendTrafficPolicy`, `certManager.*`, with the capability checks in `_helpers.tpl`.
- [X] T025 [P] [US2] `deploy/helm/micold/templates/httproute.yaml` and `ingress.yaml` (R8); T022 route assertions go green.
- [X] T026 [P] [US2] `deploy/helm/micold/templates/tlsroute.yaml` and `backendtrafficpolicy.yaml` (R8).
- [X] T027 [US2] `deploy/helm/micold/templates/certificate.yaml` (both `Certificate`s and the link CA `Issuer`); T023 goes green.
- [X] T028 [US2] `deploy/helm/micold/ci/exposure.yaml`; teach `scripts/chart-check.sh` to pass the public CRD schema catalogue to kubeconform and to name the CRD version it looked for (risk 5).
- [X] T029 [US2] Document the exposure values, the WebSocket timeout note and the gateway/ingress choice in `deploy/helm/micold/README.md`.
- [X] T056 [US2] Add the exposure section (gateway, ingress, TLSRoute, certificates, WebSocket timeouts) to `docs/user-guide/kubernetes-install.md`.

**Checkpoint**: `mise run gate` green; kubeconform passes `ci/exposure.yaml`.

## Phase 5: Network policy, monitoring, production database (US4 P2, render)

**Goal**: policies, a `ServiceMonitor` and a CloudNativePG `Cluster` render and validate.

- [ ] T030 [P] [US4] Test first: `scripts/tests/chart-policy.test.sh` (policy part): orchestrator and web policies with the egress and ingress rules of R9, the ops port allowed only from `networkPolicy.monitoring.namespaceSelector`, `clusterCIDRs` as the 443 `except`, and nothing rendered when `networkPolicy.enabled` is false (FR-006, US4-1, US4-2).
- [ ] T031 [US4] Test first: same file (monitoring and database): `ServiceMonitor` selects the ops Service endpoint `ops` path `/metrics` and fails with the CRD named when `monitoring.coreos.com/v1` is absent; the CNPG `Cluster` renders, `database` volume projects key `uri` as `url`, `state.mode=postgres` needs exactly one of `postgres.enabled`, `database.existingSecret`, `cloudnativepg.enabled` (FR-007, US4-3, US4-4).
- [ ] T032 [US4] `values.yaml`, `values.schema.json`, `contracts/chart-values.md`: `networkPolicy.*`, `serviceMonitor.*`, `cloudnativepg.*`, the exactly-one database rule.
- [ ] T033 [P] [US4] `deploy/helm/micold/templates/networkpolicy.yaml` (R9).
- [ ] T034 [P] [US4] `deploy/helm/micold/templates/servicemonitor.yaml` with the capability `fail` (R10).
- [ ] T035 [US4] `deploy/helm/micold/templates/cnpg-cluster.yaml`, the `micold.databaseSecret` helper change and the `database` volume projection in `deployment.yaml`; T031 goes green.
- [ ] T036 [US4] `deploy/helm/micold/ci/policy.yaml` (policies, CNPG, ServiceMonitor) for `chart-check.sh`.
- [ ] T037 [US4] Document the policy, ServiceMonitor and CloudNativePG values and the `clusterCIDRs` caveat in `deploy/helm/micold/README.md`.
- [ ] T057 [US4] Add the network policy, monitoring and CloudNativePG sections to `docs/user-guide/kubernetes-install.md`.

**Checkpoint**: `mise run gate` green.

## Phase 6: Verified end to end on kind (US5 P1, US4 behaviour)

**Goal**: CI proves install, sign-in, daemon link, a structured session, pod delete and policy enforcement.

- [ ] T038 [US5] Check #1742 (`gh issue view 1742 --json state`): if open, escalate (category: scope) before T042 and T048, as the plan's Risks say; record the answer in the ledger. Do not implement the drain here (R11).
- [ ] T039 [US5] `scripts/install-kube-tools.sh`: pinned, sha256-checked Envoy Gateway, CloudNativePG, Gateway API CRDs and Calico manifests (R12, R9).
- [ ] T040 [US5] `deploy/kind/prod.yaml` (NodePorts published) and `deploy/helm/micold/ci/prod.yaml` (host, CNPG, two OAuth Secrets, `link.service.type=NodePort`, enroll Service).
- [ ] T041 [P] [US5] Test first, then the example: a render test in `scripts/tests/chart-secrets.test.sh` that greps `deploy/examples/daemon-statefulset.yaml` for `ca.key`, then `deploy/examples/daemon-statefulset.yaml` (enrollment token from a Secret, `--ca-sha256` from a ConfigMap key `daemonExample.caSha256`, `[orchestrator] url` set to the in-cluster link Service, image `ghcr.io/jaroslawherod/micold-daemon` at a value-set tag, never mounts `ca.key`) (FR-012, US6-1). This task checks the sandbox image runs `micold-daemon enroll` and links; if not, name the image the e2e daemon pod uses and record in the ledger that a released daemon-target image is out of scope.
- [ ] T042 [US5] Test first: `crates/micold-e2e/tests/gateway/main.rs` with a `[[test]] name = "gateway"` entry in `crates/micold-e2e/Cargo.toml` (`autotests = false`): sign-in through the fake IdP, daemon enrolled and linked through the in-cluster Services (including the link handshake against the orchestrator CA), a structured session over `/api/ws` through the gateway, delete the orchestrator pod, assert no user, invite, enrollment or audit entry lost and clients connected again within 30 s (FR-011, FR-012, FR-015, SC-001, SC-002).
- [ ] T043 [US5] `scripts/e2e-kind-prod.sh`: create the kind cluster, install operators and chart, random OAuth and enrollment Secrets, run the suite, and the secret scan of `helm get values`, `kubectl exec ... env` and pod logs for each random value (FR-009, SC-004); config checksum rollout check and a Secret-rotation check (change an OAuth Secret, roll out, the pod reads the new file) (FR-010, US3-3).
- [ ] T044 [US5] `.github/workflows/ci.yml`: `kube-prod-e2e` job beside `kube-e2e`, gated on the same `micold-kube` paths.
- [ ] T045 [US4] `deploy/kind/policy.yaml` (`disableDefaultCNI`, Calico) and `scripts/e2e-kind-policy.sh`.
- [ ] T046 [US4] Test first: `crates/micold-e2e/tests/policy/main.rs` with a `[[test]] name = "policy"` entry in `crates/micold-e2e/Cargo.toml`: a probe pod reaches the database, DNS and an external 443 stand-in and nothing else; only the gateway namespace reaches API and web, the ops port only the monitoring namespace (US4-1, US4-2).
- [ ] T047 [US4] `.github/workflows/ci.yml`: `kube-policy` job running T045 and T046.
- [ ] T048 [US5] Once #1742 has merged: the `/metrics` scrape check through the `ServiceMonitor` target or the ops Service in the gateway suite; update `docs/development/kube-e2e.md` with both jobs.
- [ ] T058 [US6] Add the in-cluster daemon section (StatefulSet example, enrollment token Secret, `daemonExample.caSha256` computation) to `docs/user-guide/kubernetes-install.md`.

**Checkpoint**: the two CI jobs are green on the milestone PR.

## Phase 7: Examples and docs (US6 P3)

**Goal**: an operator can install, back up and upgrade from the docs, and run the compose example.

- [ ] T049 [US6] Test first: `scripts/e2e-compose.sh` runs `docker compose config`, `up`, polls `/readyz` and tears down (US6-2).
- [ ] T050 [US6] `deploy/examples/compose/compose.yaml` and `.env.example` (orchestrator and Postgres 18, secrets as files in `./secrets`, `/readyz` healthcheck); T049 goes green.
- [ ] T051 [US6] `.github/workflows/ci.yml`: compose job running `scripts/e2e-compose.sh`.
- [ ] T052 [P] [US6] Complete `docs/user-guide/kubernetes-install.md`: OAuth app setup and upgrade with the one-replica `Recreate` behaviour, checked against the sections of T055-T058 (FR-013, US6-3).
- [ ] T053 [P] [US6] Backup section (database and CA key, noting the CA copy on the data volume) in `docs/user-guide/orchestrator-storage.md`; `docs/SUMMARY.md` links both pages.
- [ ] T054 [US6] Run the docs link check and `quickstart.md` section A on a kind cluster, including a restore of the database dump and the CA key from the backup section; fix what fails.

## Dependencies

T001 first; Phase 2 independent of the chart. Phases 3 to 5 touch `deployment.yaml`, `values.yaml`, the schema and `_helpers.tpl` in common and merge in order. Phase 6 needs Phases 3 to 5 and #1742 for T042 pod delete and T048. Phase 7 needs Phase 3 and Phase 6 for the verified steps.

## Implementation Strategy

MVP is M1 (images and signing). Each milestone merges alone through one PR; the test tasks come first inside each.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Signed release images 🎯 MVP

- **Tasks**: T001–T008
- **Deliverable**: a release builds and cosign-signs `micold-orchestrator` and `micold-web` for amd64 and arm64, does not publish when either fails, and the chart's `appVersion` follows the release version.
- **Satisfies**: US1 acceptance scenarios 1–4; FR-001, FR-002; SC-005
- **Verify**: `scripts/tests/chart-conformance.test.sh`, `cargo test -p micold-core --test main -- release_chart_images release_publishes_complete_sets`; quickstart §B on the first release
- **Depends on**: —
- **Tier**: full

### M2 — Link listener, secret files, Services

- **Tasks**: T009–T020, T055
- **Deliverable**: `helm template` with `ci/secrets.yaml` renders the `[link_listener]` config, the CA seed init container, secret-file mounts, the link, API and enroll Services, the config checksum and the grace period, and the defaults render as before; the user guide page `kubernetes-install.md` exists and is linked in `docs/SUMMARY.md`.
- **Satisfies**: US2 acceptance scenario 3; US3 acceptance scenarios 1–4; FR-003, FR-008, FR-009 (render), FR-010 (render), FR-011 (value), FR-014, FR-016; SC-003, SC-006
- **Verify**: `scripts/tests/chart-secrets.test.sh`, `chart-exposure.test.sh`, `chart-defaults.test.sh`, `scripts/chart-check.sh`
- **Depends on**: —
- **Tier**: full

### M3 — Routes and certificates

- **Tasks**: T021–T029, T056
- **Deliverable**: with `gateway.enabled`, `ingress.enabled` or `link.tlsRoute.enabled` the chart renders an `HTTPRoute`, `Ingress` or `TLSRoute` and optional `Certificate`s, never routing the ops port.
- **Satisfies**: US2 acceptance scenarios 1, 2, 4, 5; FR-004, FR-005, FR-014; SC-003
- **Verify**: `scripts/tests/chart-exposure.test.sh`, `scripts/chart-check.sh` over `ci/exposure.yaml`
- **Depends on**: M2
- **Tier**: full

### M4 — Network policy, ServiceMonitor, CloudNativePG

- **Tasks**: T030–T037, T057
- **Deliverable**: with their flags set the chart renders NetworkPolicies, a `ServiceMonitor` and a CloudNativePG `Cluster` that feeds the database URL, and fails clearly when a CRD is missing.
- **Satisfies**: US4 acceptance scenarios 1–4 (render); FR-006, FR-007, FR-014; SC-003
- **Verify**: `scripts/tests/chart-policy.test.sh`, `scripts/chart-check.sh` over `ci/policy.yaml`
- **Depends on**: M2
- **Tier**: full

### M5 — Verified end to end on kind

- **Tasks**: T038–T048, T058
- **Deliverable**: CI jobs `kube-prod-e2e` and `kube-policy` pass: install, sign-in through Envoy Gateway, a daemon pod linked, a structured session, an orchestrator pod delete with clients back in 30 s, secret scan clean, and policy enforced on Calico; the daemon StatefulSet example exists.
- **Satisfies**: US5 acceptance scenarios 1–3; US4 acceptance scenarios 1–2 (behaviour); US6 acceptance scenario 1; FR-009, FR-010, FR-011, FR-012, FR-015; SC-001, SC-002, SC-004
- **Verify**: `scripts/e2e-kind-prod.sh` and `scripts/e2e-kind-policy.sh` as the CI jobs run them; `scripts/tests/chart-secrets.test.sh`
- **Depends on**: M2, M3, M4; #1742 for T042 pod delete and T048 (T038 escalates if still open)
- **Tier**: full

### M6 — Compose example and docs

- **Tasks**: T049–T054
- **Deliverable**: the compose example starts the orchestrator and Postgres with `/readyz` ready in CI, and the user guide documents install, OAuth setup, backup and upgrade.
- **Satisfies**: US6 acceptance scenarios 2–3; FR-013
- **Verify**: `scripts/e2e-compose.sh`; the docs link check; quickstart §A
- **Depends on**: M2, M5
- **Tier**: full
