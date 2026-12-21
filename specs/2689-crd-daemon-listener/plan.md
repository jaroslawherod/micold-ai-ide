# Implementation Plan: Daemon instances from a template, created by a listener from a custom resource

**Branch**: `claude/project-thread-27y3xf` | **Date**: 2026-12-17 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/2689-crd-daemon-listener/spec.md` (issue #2689; Clarifications 2026-12-17: new milestone M7 of #1957, second backend, bare Pod; 2026-12-18: `crd` is the default backend; provisioner on the local stack; Q4 guard decided)

## Summary

Add a `crd` backend to #1957's `Provisioner` (`CrdProvisioner`, kind `kubernetes`, chosen by `provisioner.backend`), plus a **listener**: `micold-daemon listener`, a separate Deployment that watches the new `DaemonTemplate` and `DaemonInstance` CRs (group `micold.dev`, `v1alpha1`) in the sessions namespace and creates, repairs and deletes the instance's Pod, PVC and Secrets with the existing `pod::build`. The orchestrator creates, suspends and deletes `DaemonInstance`s only; it holds no right on pods, volumes or secrets for this path. The enrolment token is minted by the orchestrator and pulled by the listener through one authenticated endpoint ([contracts/listener-enrollment.md](./contracts/listener-enrollment.md)). Decisions with rejected alternatives: [research.md](./research.md) D1 to D13. Entities: [data-model.md](./data-model.md). Contracts: [daemon-crds](./contracts/daemon-crds.md), [listener-enrollment](./contracts/listener-enrollment.md), [chart-values](./contracts/chart-values.md). Validation: [quickstart.md](./quickstart.md).

Verified in this run (research R1 to R3): M5 of #1957 is open (#2667), M6 pending, M7 needs neither; `Cluster` has no watch; the Edge controller polls. Two gaps the spec did not see are fixed by an additive amendment (spec Clarifications, FR-002, FR-005): `spec.suspended` and the daemon id and display name on the instance (D8, D9).

## Technical Context

**Language/Version**: Rust (workspace toolchain), `micold-core` (pure rules, no Kubernetes client) and `micold-daemon` (`kube 5.3` with `client, rustls-tls, ring, runtime, derive`; `k8s-openapi 0.29` v1_36; `ureq` for the existing `RestCluster`).

**Primary Dependencies**: no new crate. `schemars` (already used by `micold_core::edge::crd`), `kube::runtime::watcher`, `k8s_openapi::api::coordination::v1::Lease`.

**Storage**: Kubernetes objects (CRs, Pod, PVC, Secrets, Lease) and the existing SQL tables `provisioned_daemons`, `provision_attempts` (#1957). No new table, no new migration.

**Testing**: `cargo test` in core (pure `reconcile::plan`, manifests, retry, names, schema fixtures), daemon integration tests against `FakeCluster` plus two in-memory APIs (`FakeInstances`, in-memory `InstanceStore`), `scripts/chart-check.sh`, the `listener` kind e2e shard.

**Target Platform**: Linux, Kubernetes (kind in CI); `micold.dev` CRDs applied by the operator.

**Project Type**: Rust workspace with a Helm chart; no web-client change (see Principle V/VI/VIII below).

**Performance Goals**: coordinator pod online within 120 s from instance creation on a warm image (SC-001, SC-005); cleanup within 60 s (SC-002); "listener not running" within 30 s (FR-019).

**Constraints**: namespaced Roles only, no ClusterRole; no secret value outside the Secret and memory (FR-012); `crd` is the default backend (jaro 2026-12-18) and `provisioner.enabled` defaults to true (jaro 2026-12-18) so a default install renders the listener, CRDs and instance Role, while `provisioner.enabled=false` renders zero new objects (SC-004); existing pod installs pin `provisioner.backend: pod` on upgrade, installs without the provisioner set `provisioner.enabled=false` to opt out.

**Scale/Scope**: a handful of instances per namespace (`maxInstances`, default 4); one reconciler at a time (lease).

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1 design.*

| Principle | Result | Note |
|---|---|---|
| I. Test-First | PASS | Every behaviour has a layer in *Test strategy*; the tasks unit orders a failing test before each code task; the kind e2e shard (FR-018) is the milestone's e2e through the real path (owner client API, orchestrator, listener, real daemon image, no stub daemon). |
| II. Multi-Session | PASS | State is per daemon and per instance; the orchestrator re-reads instances after a restart and derives the instance name from the daemon record (no duplicates); sessions stay on the orchestrator's durable state, daemons stay stateless. US2: sessions still run on the instance's daemon. |
| III. Worktree | PASS (n/a) | No file or VCS operation changes; the pod's clone init container and workspaces are `pod.rs` unchanged. |
| IV. Kubernetes runtime | PASS | Only pods; state in the cluster (CRs, PVC) and PostgreSQL (#1957 tables); the kind stack needs nothing outside it (kind runs listener, orchestrator, postgres in the release); nothing leaves the cluster. |
| V. TS client, Rust core | PASS | Rust only. No wire type changes: the client sees the same `provisioned` rows and failure causes (FR-014 reuses `FailureCause::LinkTimeout`, which is the spec's `NotEnrolled`, plus one new cause `ListenerNotRunning`: if the generated client types change the generator output is regenerated in the same task). |
| VI. Linux, browsers | PASS (n/a) | No web-client change in this milestone. |
| VII. Documentation | PASS | `docs/user-guide/provisioned-daemons.md` gains a *Listener backend* section; new `docs/user-guide/daemon-templates.md` (CRDs, template fields, CRD upgrade step, RBAC table); chart README values; docs-checked in CI. |
| VIII. Reusable UI | PASS (n/a) | No UI. |

## Requirement map

| Requirement | Where |
|---|---|
| FR-001 DaemonTemplate | `micold_core::daemon_instance::template` + `crds/daemontemplates.yaml`; data-model *DaemonTemplate* |
| FR-002 DaemonInstance, status | `daemon_instance::{instance,status}` + `crds/daemoninstances.yaml`; data-model *DaemonInstance*, phases |
| FR-003 reconcile | `daemon_instance::reconcile::plan` (pure) + `micold-daemon/src/listener/` executor (D1, D4) |
| FR-004 orchestrator by CR alone | `provisioning/crd.rs` `CrdProvisioner` over `InstanceApi`; Role `-orchestrator-instances` (chart-values) |
| FR-005 no pod fields | structural schema + CEL (daemon-crds); `reconcile` builds pods only from the template (`pod::build` inputs come from `DaemonTemplateSpec`); fixture table |
| FR-006 enrol token | contracts/listener-enrollment.md; `orchestrator/listener_api.rs`; `listener/token_client.rs` |
| FR-007 per-role resources | `template.roles.{coordinator,worker}` to `KubernetesSettings` cpu/memory (core `template::settings_for(role)`) |
| FR-008 coordinator one pod, worker Unsupported | `reconcile::plan` (role arm), e2e A4, A5 |
| FR-009 NotEnrolled by orchestrator | `CrdProvisioner::start` + `run.links.wait` (D11), e2e A9 |
| FR-010 cleanup incl. listener down | finalizer + `Terminating` arm (list by `micold.dev/instance` label, delete, then drop finalizer); e2e A8 |
| FR-011 Roles | `templates/listener-rbac.yaml`, `provisioner-crd-rbac.yaml`; chart-check, e2e A2 |
| FR-012 no secret in CR/status/events/logs | `Reason` messages built from a closed set; token only in `Secret`; core scan test; e2e grep for `mce_` |
| FR-013 crd default, listener and CRDs shipped enabled | chart `provisioner.backend=crd`, `listener.enabled=true`, rendered with `provisioner.enabled` (default true); chart-check default and `enabled=false` cases (SC-004) |
| FR-014 owner sees cause; online != Ready | `CrdProvisioner` maps status reason to `FailureCause`; `start` returns only after `run.links.wait` |
| FR-015 one backend | `provisioner.backend` chart value, `provisioner_for(settings)` in `orchestrator/mod.rs`, chart `fail` on mismatch |
| FR-016 one reconciler | `listener/lease.rs` (D5); test: two listeners over one in-memory store make one pod; e2e rolling restart in A8 |
| FR-017 bounded retry | `daemon_instance::retry::backoff`, `status.attempts` |
| FR-018 kind e2e | *kind e2e plan* below |
| FR-019 listener not running | `CrdProvisioner` poll: no status after 30 s or lease older than 30 s -> `ListenerNotRunning`, instance kept, 120 s clock starts at first status; e2e A10 |
| SC-001, SC-005 | e2e A3, A7 (120 s waits) |
| SC-002 | e2e A8 |
| SC-003 | e2e A2 (`auth can-i`, no ClusterRoleBinding) |
| SC-004 | chart-check default case |
| SC-006 | e2e A4 |
| US1..US5 | e2e A3; A4/A5; A8 (US3.4) and A8b (US3.5); A7; A5/A6 respectively, plus core and daemon tests below |

## Test strategy (layer per requirement)

| Layer | What | Where |
|---|---|---|
| Core unit | `reconcile::plan` table: every phase transition, repair, suspend, worker Unsupported, maxInstances, template missing/invalid/changed (running pod untouched), delete path with retention `delete` and `keep` (volume claim kept), Terminating beats Suspended, Failed with `suspended` stays Failed (no replacement, attempts not reset); retry backoff and the 5-attempt cap; names; reason strings carry no token pattern; CRD manifests equal the files | `crates/micold-core/src/daemon_instance/*` unit tests, `tests/daemon_instance_crd.rs` |
| Core contract | schema fixtures accepted/rejected/pruned (daemon-crds table) via a schema validator on the generated CRD | `crates/micold-core/tests/fixtures/daemon_instance/` |
| Daemon integration (no cluster) | listener executor vs `FakeCluster` + in-memory `InstanceStore`: create, repair after pod delete, delete while listener "down" then resumed, retention `keep` (delete leaves the PVC), suspend then resume reuses the PVC, two listeners, token endpoint unavailable then available, 409 already enrolled builds no enrol Secret | `crates/micold-daemon/tests/listener_reconcile.rs` |
| Daemon integration | `CrdProvisioner` vs `FakeInstances`: create/start/suspend/remove, `NotEnrolled` at 120 s (paused tokio clock), listener-not-running detection, no attempt consumed, settings refusal vs template | `tests/crd_provisioner.rs` |
| Daemon integration | enrolment endpoint: bearer, 401/404/409/429, only Starting rows, minter revoke of the previous token | `tests/listener_enrollment.rs` |
| Chart | `scripts/chart-check.sh` + `scripts/tests/chart-listener.test.sh` (as `chart-provisioner.test.sh`): `provisioner.enabled=false` renders nothing new, a default install renders the `crd` objects (provisioner on by default), default backend is `crd`, a default render does not trip the provisioner guards (T035), `backend: pod` opt-in renders today's pod Role, `backend: crd` guards, Role verbs, no ClusterRole, credential Secret mounts | `scripts/` |
| Kind e2e | A1..A10 (with A8b) below, real images | `scripts/e2e-kind.sh`, CI `kube-e2e` |
| Geometry gates, quickstart visual pass | not applicable: no UI | |

## kind e2e plan (FR-018)

A new shard, modelled on the `provisioner` shard (#1957 T040).

**Wiring.**
1. `.github/workflows/ci.yml`, `kube-e2e` matrix (next to `shard: provisioner`, ~line 1259): add `- shard: listener` (default backend, no `backend` override), `suites: ops`, `matrix: "0"`, `listener: "1"`; env `MICOLD_E2E_LISTENER: ${{ matrix.listener || '0' }}`. Runs with the `run-e2e` label like the others.
2. `scripts/e2e-kind.sh`: a block `if [ "${MICOLD_E2E_LISTENER:-0}" = 1 ]` after the provisioner block; prints a skip line otherwise (the provisioner block's last lines).
3. Share, not copy: the provisioner block's `prov_call` (websocat client call), owner sign-in (`prov_setup` lines minting the local link and token), `prov_wait_gone` and `provk` move into `scripts/e2e-kind-common.sh` as `e2e_owner_signin`, `e2e_client_call`, `e2e_wait_gone`, `e2e_ns_kubectl`; both blocks call them (the duplication budget, CLAUDE.md). `scripts/tests/e2e-kind-common.test.sh` gets cases for them.
4. New `deploy/helm/micold/ci/listener.yaml`: `ci/provisioner.yaml` plus `listener.replicas: 2` (`provisioner.enabled`, backend `crd` and `listener.enabled` are the chart defaults, so the file does not set them), `daemonTemplates.default` with `maxInstances: 2`, storage `1Gi`, retention `delete`, and `daemonTemplates.keep` with retention `keep` and `maxInstances: 1`, coordinator `cpuMilli: 250`, `memoryBytes: 268435456`. The harness loads the listener image (= the daemon image) via the existing `load-e2e-images` action; no new image.
5. Setup: namespace, CA and link Secrets (`make_ca_and_link_secrets`), **`kubectl apply -f $CHART/crds/`** (helm does not upgrade CRDs; the e2e proves the documented step), `install_chart wait 300s -f ci/auth.yaml -f ci/listener.yaml --set database.existingSecret=null --set postgres.enabled=true --set provisioner.namespace=$prov_ns --set provisioner.advertiseUrl=`.

**Assertions** (each `listener_fail "<text>"` on a miss; `kubectl` in the sessions namespace unless stated):

| Step | Action | Asserts |
|---|---|---|
| A1 | wait for the listener Deployment Available; read the Lease | 2 listener pods, one `holderIdentity`, `DaemonTemplate/default` present |
| A2 | RBAC | `kubectl auth can-i create pods` / `create secrets` / `create persistentvolumeclaims --as=system:serviceaccount:<ns>:<release>-provisioner -n sessions` all `no`; `can-i create daemoninstances` `yes`; listener SA `can-i get pods -n kube-system` `no`; `kubectl get clusterrolebindings -o json` has no subject of either SA; a raw `POST` of a pod to `kube-system` with the listener token answers 403 (as the provisioner block does) |
| A3 | owner `add_provisioned_daemon` (settings from the template) + `start_provisioned_daemon` | `daemoninstance/micold-<id>` exists; pod with the template image and limits (jsonpath `resources.limits.cpu=250m`, `memory=268435456`) exists; phase `Ready`; `list_provisioned_daemons` state `running` within 120 s (SC-001) |
| A4 | start a session on that daemon through the client API (the existing create-session request the e2e-link suites use) | pod count by label stays 1, `kubectl get daemoninstances` still 1, the session's reported target is that pod (SC-006, US2.1) |
| A5 | `kubectl apply` a `role: worker` instance with a parent; then an instance carrying `spec.image`, `spec.privileged`, `spec.volumes` | worker: no pod, `status.reason=Unsupported`, no other object changed; strict server-side validation rejects the forbidden fields (`--validate=strict`), and with `--validate=false` the stored object has none of them and the A3 pod's spec is unchanged (US5.2) |
| A6 | apply a second valid instance (count 2), then a third | third `Pending/TemplateFull`, no pod for it; deleting the second frees it and the third proceeds (maxInstances, US5.1) |
| A7 | `kubectl delete pod` of the A3 pod (no instance change) | a new pod, same name pattern, instance `Ready`, daemon `running` again within 120 s, never two pods at once (poll every 2 s) (SC-005, US4.1); orchestrator pod restarted (`rollout restart`) mid-flight does not create a second instance (US4.2) |
| A8 | `stop_provisioned_daemon`; `remove_provisioned_daemon`; and a second daemon removed while `kubectl rollout restart deployment/<release>-listener` runs | stop: pod gone within 60 s, PVC stays, instance `Suspended`; remove: no pod, Secret or PVC with `micold.dev/daemon=<id>` within 60 s (SC-002); the listener-restart run: same; listener scaled to 0 before a delete, up afterwards: leftovers gone (US3.2) |
| A8b | `install_chart` again with the same `-f`/`--set` plus `--set provisioner.crd.template=keep`, wait for the listener and orchestrator rollouts; add and start a daemon (from the `keep` template, `maxInstances: 1`), then `remove_provisioned_daemon` | no pod or Secret with the daemon label within 60 s, the PVC survives (US3.5); the test deletes the PVC, then restores `provisioner.crd.template=default` the same way (`install_chart` plus rollout wait) before A9 |
| A9 | `install_chart` again with the same `-f`/`--set` plus `--set provisioner.advertiseUrl=https://127.0.0.1:1` (or `--reuse-values`), then wait for the listener and orchestrator rollouts (the pod enrols against the enrol URL but dials a link that does not answer), add and start a daemon | within ~150 s the daemon row is `failed` with cause `LinkTimeout` (the spec's `NotEnrolled`); its instance, pod, PVC and Secrets are gone; #1957's attempt count is 1 (US3.3, FR-009); then `install_chart` again with `advertiseUrl=` restored and wait for the rollouts, before A10 (or run A10 before A9) |
| A10 | `kubectl scale deployment/<release>-listener --replicas=0`, add and start a daemon | within 30 s the row shows cause `ListenerNotRunning` (FR-019), the instance stays and is not counted `NotEnrolled`; scale back to 2: the instance reaches `Ready` and the daemon runs |
| leak | `kubectl get daemoninstances,events -o yaml` and `kubectl logs` of the orchestrator and listener pods | no `mce_` (token prefix), no Secret `data` value (FR-012) |

The listener restart and lease handover (FR-016) are exercised by A7/A8 on the 2-replica Deployment. Failure logs: the existing harness dumps pods, describe, events and logs; the shard additionally dumps `daemontemplates,daemoninstances -o yaml` and the Lease.

## Local stack (FR-020, SC-007; jaro 2026-12-18)

The local stack uses the production chart topology (#2657: CloudNativePG, enrollment), so the provisioner prerequisites hold and `crd` is the default; the work is in the wiring.
- `deploy/helm/micold/ci/local.yaml` (read by `scripts/local-stack-kind.sh`, `-f "$CHART/ci/local.yaml"`): states `provisioner.enabled: true`, `provisioner.backend: crd`, `listener.enabled: true`, `listener.replicas: 1`, a `daemonTemplates.default` with `image: micold-daemon:local`, `pullPolicy: Never`, and enrollment reachable from the listener; `ci/local-fakes.yaml` inherits it.
- `scripts/local-stack-kind.sh`: the listener runs the daemon image, which is already built and `kind_load_image`d (`micold-daemon:local`); the script checks it is on the node (its `crictl` loop already lists it) and adds `kubectl --context "$CONTEXT" apply -f "$CHART/crds/"` before `helm upgrade --install`, on first run and on rerun alike; after the release it waits for `deployment/<release>-listener` Available.
- e2e: the `local-stack-kind` CI job (`.github/workflows/ci.yml`, folded into the production-chart kind e2e per #2657) and `scripts/tests/local-stack*.test.sh` assert the listener Deployment is Ready and that a daemon instance can be added through the orchestrator's owner path (`add_provisioned_daemon`, shared `e2e_client_call` helpers of `scripts/e2e-kind-common.sh`) and reaches `Ready`.
- Docs: `docs/development` local-stack page notes the provisioner is on.

## Project Structure

### Documentation (this feature)

```text
specs/2689-crd-daemon-listener/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md
├── contracts/ {daemon-crds.md, listener-enrollment.md, chart-values.md}
├── checklists/requirements.md
└── tasks.md             # not written here (tasks unit)
```

### Source code

```text
crates/micold-core/src/daemon_instance/        # NEW: spec types, crd manifests, reconcile::plan, retry, names
crates/micold-core/tests/daemon_instance_crd.rs  # NEW
crates/micold-core/src/orchestrator/provisioning/pod.rs  # reused as is; maybe pub(crate) helpers
crates/micold-daemon/src/listener/             # NEW: mod.rs (run, wiring), store.rs (InstanceStore + kube impl), lease.rs, token_client.rs, executor.rs
crates/micold-daemon/src/orchestrator/mod.rs   # Mode::Listener in parse_mode, provisioner_for(settings)
crates/micold-daemon/src/main.rs               # dispatch `listener`
crates/micold-daemon/src/orchestrator/provisioning/crd.rs            # NEW: CrdProvisioner, InstanceApi trait + kube impl
crates/micold-daemon/src/orchestrator/provisioning/fake_instances.rs # NEW: test double
crates/micold-daemon/src/orchestrator/listener_api.rs                # NEW: /listener/v1 routes on the enrol listener
crates/micold-daemon/tests/{listener_reconcile,crd_provisioner,listener_enrollment}.rs  # NEW
deploy/helm/micold/crds/{daemontemplates,daemoninstances}.yaml       # NEW, generated
deploy/helm/micold/templates/{listener-deployment,listener-rbac,listener-credential,provisioner-crd-rbac,daemontemplate}.yaml  # NEW
deploy/helm/micold/templates/{provisioner-rbac,networkpolicy}.yaml  # edit: backend switch, listener egress
deploy/helm/micold/{values.yaml,ci/listener.yaml}
scripts/{e2e-kind.sh,e2e-kind-common.sh,chart-check.sh}, scripts/tests/{chart-listener,e2e-kind-common}.test.sh
.github/workflows/ci.yml                       # listener shard
docs/user-guide/{provisioned-daemons.md,daemon-templates.md}
```

**Structure Decision**: pure rules in `micold-core` next to `edge::crd` (the project's precedent), I/O in `micold-daemon` behind two small traits so tests need no cluster; one backend behind the existing `Provisioner` trait.

## Milestone

One milestone, **M7 of #1957** (clarification Q2): "crd backend, listener and kind e2e". The tasks unit may split it into reviewable PRs in this order: (a) core types, CRDs, `reconcile::plan`, chart CRDs and values; (b) listener executor, lease, enrol endpoint, chart Deployment and RBAC; (c) `CrdProvisioner`, backend switch, docs, kind shard. Each PR passes its own tests; the kind shard lands with (c) since it needs all three (a partial e2e that cannot reach the real path is not shipped). The same PR (c) pins `provisioner.backend: pod` in `ci/provisioner.yaml` (or the #1957 `provisioner` shard's `--set`) so that shard keeps testing the pod backend (T034), and adds the upgrade note to the user guide. #1957's issue gets M7 added and #2460's description a dependency line (both done by the orchestrator after jaro's review, not by this unit).

## Risks

- **Instance spec immutability vs `suspended`**: CEL `oldSelf` rule must allow only `suspended` to change; covered by a contract fixture.
- **Token endpoint on the enrol listener** widens that listener's surface: the route is mounted only with `listener.enabled`, bearer-guarded, and the NetworkPolicy allows the listener pod to the enrol Service only.
- **kind and a pod watch**: wake-ups are an optimization; the 30 s resync (D4) keeps correctness if a watch drops.
- **M5/M6 churn** in the web client or wire types: M7 touches none (R1); a new `FailureCause::ListenerNotRunning` is the single wire-visible addition and goes in core `failure.rs` (check the generated client types in the first task).

## Complexity Tracking

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| none against the constitution | | |

Additional moving parts accepted (not violations): a second Deployment (the listener) and one shared credential Secret; both exist to keep pod and secret rights out of the orchestrator (FR-004, FR-011), the point of the feature. Folding the listener into the orchestrator (Edge precedent) was rejected in D4.
