# Implementation Plan: Kubernetes deployment of the orchestrator

**Branch**: `feat/1740_triage-kubernetes-deployment` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md)

**Input**: `specs/1740-kubernetes-deployment/spec.md` (clarified; D1-D4 in the ledger, D5 added by this plan). Parent design: `specs/1722-rn-client-k8s/` (FR-027R, FR-038, FR-039). Chart value contract it extends: `specs/1981-kube-e2e/contracts/chart-values.md`.

## Summary

Almost all the work is in `deploy/helm/micold`, `.github/workflows/release.yml`, CI scripts, examples
and docs; the orchestrator already has the flags and config tables the chart needs (`--enroll-listen`,
`--public-url`, `--api-addr`, `[link_listener]`, `signing_key_file`, `bootstrap_code_file`). Release
builds, signs and publishes the orchestrator and web images and keeps `appVersion` in step
(research R1, R2). The chart gains: a link listener with its TLS files, Services for API, link and
enrollment, `HTTPRoute`/`Ingress`/`TLSRoute`, two optional `Certificate`s, NetworkPolicies, a
`ServiceMonitor`, a CloudNativePG `Cluster`, secrets as files with the CA seeded by an init container,
and a config checksum (R3 to R11). A kind job with Envoy Gateway and CloudNativePG proves it (R12);
examples and docs finish it (R13).

Two facts shape the plan. The orchestrator does not yet drain on SIGTERM and has no `/metrics`: both
belong to open issue #1742, which #1740 lists under "Depends on". The CA directory must be writable,
so a Secret cannot be mounted over it (R4).

## Technical Context

**Language/Version**: Helm v3 templates and JSON schema, bash, GitHub Actions YAML; Rust only for the e2e suite (`crates/micold-e2e`, workspace edition) and a possible small orchestrator fix found by a Verify step.

**Primary Dependencies**: existing `helm`, `kubeconform`, `kind`, `kubectl` pins in `scripts/install-kube-tools.sh`; new pinned: `cosign` (release job), Envoy Gateway, CloudNativePG, Gateway API CRDs, Calico (policy job), each with a sha256. No new Rust crate.

**Storage**: unchanged. `state.mode=file` keeps its PVC; `state.mode=postgres` has no orchestrator volume needed except the CA, which comes from a Secret or the PVC (R4).

**Testing**: `helm template` shell tests (new, in `scripts/tests/`, run by `mise run gate`); `micold-e2e` suites on kind (CI); `release_publishes_complete_sets.rs` for the release workflow.

**Target Platform**: Kubernetes >= 1.31 with Gateway API v1 (HTTPRoute), amd64 and arm64.

**Project Type**: deployment packaging (Helm chart, CI, docs).

**Performance Goals**: clients and daemon reconnect within 30 s of an orchestrator pod delete (SC-002).

**Constraints**: no secret value in values, env or logs (FR-009); defaults render the same as today plus the checksum annotation (SC-006); ops port in no route.

**Scale/Scope**: one orchestrator replica; scale-out stays possible (FR-046, no change here).

## Constitution Check

| Principle | Result |
|---|---|
| I. Test-First | PASS. Each template starts with a failing render test in `scripts/tests/chart-*.test.sh`; the release workflow with a failing `appVersion` conformance test and a workflow-structure test asserting `publish` needs the new manifest job (`release_publishes_complete_sets` stays valid, run unchanged); the kind suite is written before the chart wiring it needs. Tasks order tests before templates. |
| II. Multi-Session | PASS. No session state added; the orchestrator stays at one replica and holds none (FR-046). |
| III. Worktree Integration | N/A. No worktree or VCS operation. |
| IV. Local-First Storage | PASS. Everything is opt-in network deployment: every new object renders only when its flag is set; local mode and the default chart are unchanged (SC-006, ledger D5 keeps the link LoadBalancer off by default). |
| V. TS + RN client, Rust core | PASS. No UI; no orchestrator behaviour change planned. A Rust fix is allowed only where a Verify step finds the orchestrator unable to start (R3), and then test-first; the one planned exception is the optional `--link-url` flag of `micold-daemon enroll` (R7), also test-first. |
| VI. Linux Daemons, Web Client Reach | PASS. Linux images for both arches; the web UI is served unchanged; WebSocket upgrade through the route is tested in the kind suite. Browser engines unaffected (no client change). |
| VII. Documentation | PASS. `docs/user-guide/kubernetes-install.md`, backup and upgrade sections, OAuth app setup, in `docs/SUMMARY.md`, link-checked by the existing docs CI step (created in M2, extended per milestone and completed in M6; each milestone that adds a value documents it in the chart README in the same PR). |
| VIII. Reusable UI | N/A. No UI. |

Re-checked after design: unchanged. No violations; Complexity Tracking is empty.

## Project Structure

### Documentation (this feature)

```text
specs/1740-kubernetes-deployment/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/chart-values.md
├── checklists/requirements.md
└── tasks.md                  # next unit
```

### Source Code (repository root)

```text
.github/workflows/release.yml            # orchestrator-image, web-image, manifest + cosign; publish needs
.github/workflows/ci.yml                 # kube-prod-e2e, kube-policy jobs; compose job
release-please-config.json               # extra-files: Chart.yaml appVersion
deploy/helm/micold/
├── Chart.yaml                           # appVersion annotated
├── values.yaml, values.schema.json      # new keys, rules (FR-014)
├── ci/prod.yaml, ci/exposure.yaml, ci/policy.yaml, ci/secrets.yaml   # new values files
├── templates/
│   ├── deployment.yaml                  # ports, checksum, ca-seed init, mounts, grace period
│   ├── orchestrator-config.yaml         # [link_listener], signing_key_file, helper
│   ├── service-link.yaml, service-api.yaml, service-enroll.yaml
│   ├── httproute.yaml, ingress.yaml, tlsroute.yaml, backendtrafficpolicy.yaml
│   ├── certificate.yaml                 # gateway and link + link CA Issuer
│   ├── networkpolicy.yaml, servicemonitor.yaml, cnpg-cluster.yaml
│   └── _helpers.tpl                     # gate (FR-016), database secret, capability checks
└── README.md
deploy/kind/prod.yaml, deploy/kind/policy.yaml
deploy/examples/daemon-statefulset.yaml (M5), deploy/examples/compose/{compose.yaml,.env.example}
scripts/e2e-kind-prod.sh, scripts/e2e-kind-policy.sh, scripts/install-kube-tools.sh (pins)
scripts/tests/chart-{exposure,secrets,policy,defaults}.test.sh, chart-conformance.test.sh (appVersion)
crates/micold-e2e/tests/{gateway,policy}/main.rs (+ [[test]] entries)
docs/user-guide/kubernetes-install.md, orchestrator-storage.md (backup), docs/SUMMARY.md
```

**Structure Decision**: extend the existing chart and harness in place; no new crate. Render tests
are shell, matching `scripts/tests/chart-check.test.sh`; cluster tests are Rust suites in
`micold-e2e` driven by a script, matching `e2e-kind.sh`.

## Requirement map

| FR | Where |
|---|---|
| FR-001 | R1; `release.yml` jobs; M1 |
| FR-002 | R2; `release-please-config.json`, conformance test; M1 |
| FR-003 | R6, R3; `service-link.yaml`, `service-api.yaml`; M2 |
| FR-004 | R8; `httproute.yaml`, `ingress.yaml`; M3 |
| FR-005 | R8; `tlsroute.yaml`, `certificate.yaml`; M3 |
| FR-006 | R9; `networkpolicy.yaml`; M4 |
| FR-007 | R10; `servicemonitor.yaml`, `cnpg-cluster.yaml`; M4 |
| FR-008 | R4, R5; deployment mounts, `ca-seed`, config; M2 |
| FR-009 | R5; schema, `chart-secrets.test.sh`, kind secret scan; M2, M5 |
| FR-010 | R11; `checksum/config`; M2 (render test), M5 (rollout observed) |
| FR-011 | R11; grace period value; M2 (value), M5 (behaviour, needs #1742) |
| FR-012 | R7, R13; enroll Service, example StatefulSet; M2, M5, M6 |
| FR-013 | R13; compose example, docs; M6 |
| FR-014 | `values.schema.json` in every milestone; `chart-check.sh` over each new `ci/*.yaml` |
| FR-015 | R12; `kube-prod-e2e`; M5 |
| FR-016 | `_helpers.tpl` gate + schema `if/then`; M2 |

## Milestones

| M | Delivers | Depends on |
|---|---|---|
| M1 | Release images and signing, `appVersion` sync (US1) | none |
| M2 | Link listener config and TLS files, API/link/enroll Services, FR-016 gate, secret files, CA seed, checksum, `orchestrator.podAnnotations`, link certificate duration/renewBefore, grace period (US2 partial, US3) | none |
| M3 | `HTTPRoute`, `Ingress`, `TLSRoute`, `BackendTrafficPolicy`, two `Certificate`s and the link CA `Issuer` (US2) | M2 |
| M4 | NetworkPolicies, `ServiceMonitor`, CloudNativePG `Cluster` (US4 render) | M2 |
| M5 | kind prod job and suites, daemon StatefulSet example (the suite applies it), policy enforcement job, secret scan (US4 behaviour, US5) | M2, M3, M4; #1742 for the pod-delete and metrics checks |
| M6 | Compose example and its CI step, docs: install, backup, upgrade, `daemonExample.caSha256` and renewal restart notes (US6) | M2, M5 for verified steps |

M1 is independent of the chart; M2 to M4 touch `deployment.yaml`, `values.yaml`, the schema and
`_helpers.tpl` in common, so they merge in order.

## Test strategy

| Requirement | Layer |
|---|---|
| FR-001, FR-002, US1, SC-005 | `release_publishes_complete_sets.rs`; conformance shell test for `appVersion`; real release run (quickstart B), `chart-check.sh --image` for the orchestrator image |
| FR-003 to FR-007, FR-014, FR-016, SC-003, SC-006 | `scripts/tests/chart-*.test.sh` (`helm template` assertions incl. failing renders), `helm lint` and kubeconform over `ci/*.yaml`, CRDs from the public schema catalogue |
| FR-008, FR-009, SC-004 | `chart-secrets.test.sh` (no secret in render, schema rejects plain values); kind secret scan of values, env, logs |
| FR-010 | render test (annotation changes with config); kind rollout check |
| FR-011, FR-012, FR-015, SC-001, SC-002 | `micold-e2e` `gateway` suite on kind (Envoy Gateway, CNPG, fake IdP, example daemon; render test greps the daemon example for `ca.key`) |
| US4-1, US4-2 | `micold-e2e` `policy` suite on a Calico kind cluster (R9) |
| FR-013, US6 | kind applies the daemon example; compose `up` + `/readyz` in CI; docs link check |

There is no client geometry or visual pass: no UI changes.

## Risks and dependencies

1. **#1742 (open)**: SIGTERM drain and `/metrics`. M5's pod-delete (SC-002) and metrics checks need
   it. If it has not merged when M5 starts, the milestone brief escalates (category: scope) rather than
   implementing the drain here (R11). M1 to M4 and M6 do not need it.
2. **Link certificate must chain to the orchestrator CA** (R3): cert-manager CA `Issuer` over the CA
   Secret; handshake checked in M5.
3. **Enrollment reply carries no link URL** (R7): the daemon example sets it; a `--link-url` flag is
   the test-first fallback in M2.
4. **kind LoadBalancer**: no controller; the e2e job dials the link through NodePort (R12).
5. **TLSRoute API version**: `v1alpha2` is a value because the standard channel moved it; the CRD
   check names the version it looked for.

## Complexity Tracking

None.
