# Research: DaemonTemplate, DaemonInstance and the listener (#2689)

Each decision names what was rejected. R1 to R3 are the facts the spec left open (Assumptions); checked 2026-12-17 against `origin/main` (a7effc4) and the GitHub REST API.

## R1. State of #1957

M1 to M4 merged (#2521, #2588, #2594, #2664). M5 (web client) is open as PR #2667; M6 (restart, gate script, parity) is pending. **M7 (this feature) needs neither**: it plugs in below the `Provisioner` trait (`provisioning/mod.rs`), which M1 to M4 fixed, and the web client already reads whatever the `Supervisor` stores. M7 must not edit files M5 or M6 still change (`crates/micold-client`/web client, `provisioned_daemons` list wire types); it adds none.

## R2. The `Cluster` trait has no watch

`provisioning/cluster.rs`: `create`, `get`, `delete`, `list` on pods, PVCs and Secrets; `RestCluster` is `ureq` over blocking `spawn_blocking`. `PodProvisioner::await_pod` polls (`StepBounds.poll` = 2 s). Consequence:

- **Listener** (needs event-driven reconcile): uses the `kube` crate already in `micold-daemon` (`kube 5.3`, features `client, rustls-tls, ring, runtime, derive`; `k8s-openapi` v1_36) for the two custom kinds, the lease and the watch; it reuses the existing `Cluster` port (`RestCluster`) for pods, PVCs and Secrets, so `FakeCluster` (`fake_cluster.rs`) tests the listener's object writes unchanged.
- **Orchestrator side** (`CrdProvisioner`): polls the instance every 2 s like `await_pod`. No watch is needed for a start bounded at 120 s, and polling keeps the `ureq` adapter style.

## R3. How the Edge controller observes its resources

`orchestrator/edge_controller.rs`: `kube::Api::list` every `RESYNC` = 5 s plus server-side-apply status (`PatchParams::apply("micold-orchestrator").force()`), behind the small `EdgeApi` trait so tests use an in-memory API; CRD types and the CRD manifest are generated from schemars types in `micold_core::edge::crd` and a test compares them with `deploy/helm/micold/crds/edge.yaml` (`MICOLD_UPDATE_CRD=1` rewrites). We copy that shape for the two new kinds (D1, D2). Edge has no watch either, so the listener's watch is new ground: `kube::runtime::watcher` with a 30 s full resync as the safety net (D4).

## Decisions

### D1. Core owns types, CRD manifests and the pure reconcile
`micold_core::daemon_instance` (new): `DaemonTemplateSpec`, `DaemonInstanceSpec/Status`, phases, reasons, the CRD generators, and `reconcile::plan(instance, template, observed) -> Vec<Action>`. The listener only executes actions. Rejected: logic in the listener crate (not testable without a cluster, repeats the Edge-controller lesson that core owns the rules).

### D2. Two CRDs in `deploy/helm/micold/crds/`, group `micold.dev`, `v1alpha1`
`daemontemplates.yaml`, `daemoninstances.yaml`, generated and checked like `edge.yaml`. Structural schema with `additionalProperties: false` semantics (no `x-kubernetes-preserve-unknown-fields`), so unknown fields are pruned or rejected (FR-005). Status is a subresource. Rejected: one kind with an embedded template (cannot share a template or cap instances); `v1` (the shape may still change).

### D3. A second `Provisioner` backend, kind `kubernetes`, chosen by `provisioner.backend`
`CrdProvisioner` implements `Provisioner` with `kind() = Kubernetes`; `mod.rs::pod_provisioner` becomes `provisioner_for(settings)` choosing `PodProvisioner` or `CrdProvisioner` by the chart value (FR-015, Q1; default `crd` per jaro 2026-12-18). One kind, one writer. Rejected: a new `ProvisionKind::KubernetesCrd` (the owner would see two kinds, and a deployment could mix them).

### D4. Listener: separate Deployment, same image, `micold-daemon listener`
New `Mode::Listener` in `orchestrator::parse_mode` (`main.rs` already dispatches on the first argument). `kube::runtime::watcher` on `DaemonInstance` and `DaemonTemplate`, plus a `kube` watcher on Pods carrying the managed-by label, used only to wake the instance (reads and writes of pods stay on the `Cluster` port; the Role has `watch` on pods). Every event, and a 30 s resync, enqueues the instance; the reconcile of one instance is serialized by key. Rejected: in the orchestrator process like Edge (orchestrator would hold pod rights, defeating FR-004/FR-011); `kube::runtime::Controller` wholesale (its own requeue and finalizer helpers are fine, but we need the lease and the pure `plan`; `Controller` is used only for the watcher plumbing if the task unit finds it fits).

### D5. Leader election: a `coordination.k8s.io` Lease, 15 s duration, renew every 5 s
Hand-written (about 80 lines) over `Api<Lease>`: acquire when absent or expired, renew, lose leadership on a failed renew and stop reconciling. FR-016. The orchestrator's `get` on the Lease is the FR-019 liveness signal (renew within 30 s). Rejected: no election with `replicas: 1` forced (rolling update overlaps two pods); a crate for election (new dependency for 80 lines; `kube` has none).

### D6. Pod, PVC and Secrets come from `pod::build` (Q3)
The listener maps template + role to `KubernetesSettings` and calls `micold_core::orchestrator::provisioning::pod::build` (`PodInputs`), the same manifest and `enroll` init container as the pod backend, so FR-006's single-use flow and the sign-in secrets need no new code. Objects are named by `pod::names(daemonId)` and labelled with `pod::labels`; they get an `ownerReference` to the instance (garbage collection as a safety net) and the finalizer `micold.dev/daemon-instance` orders deletion. Rejected: StatefulSet/Deployment (second controller, spec Q3).

### D7. Enrollment token handoff: listener pulls from an orchestrator endpoint, shared bearer credential
FR-006. `POST /listener/v1/enrollment` on a new orchestrator listener route (`contracts/listener-enrollment.md`), bearer = a random Secret `<release>-listener-credential` mounted in both pods, constant-time compare, TLS pinned to the orchestrator CA. The handler calls the existing `EnrollmentMinter::mint` (`link_outcome.rs`), only for a daemon id whose `provisioned_daemons` row is `Starting`, and answers `409 already_enrolled` when the volume already holds a certificate (then `pod::build` gets `enrollment: None`). Rejected: TokenReview with the listener's ServiceAccount token (`tokenreviews` create is cluster-scoped, no ClusterRole allowed); the orchestrator writing the Secret (needs secret `create`, FR-004/FR-011); the token in the instance (FR-012); a projected SA token with audience verified by JWKS (orchestrator would fetch cluster keys, more moving parts than one rotating shared Secret for a first version).

### D8. Stop and the volume: `spec.suspended`
#1957's stop keeps the volume and restart reuses it, but FR-004 forbids the orchestrator from touching PVCs and deleting the instance would apply template retention. **Gap found by the plan**: the spec's instance has no way to say "stopped". Add `spec.suspended: bool` (default `false`) and phase `Suspended`: the listener deletes pod and enrolment Secret and keeps the volume; start clears it. This is additive and not a pod field (FR-005 holds). The spec is amended (FR-002, FR-005, US3) and goes back through spec review with the plan.

### D9. What the instance names: `daemonId`, `displayName`
`pod::build` needs the orchestrator's daemon id (names, labels, link registration) and display name (`daemon.toml`). FR-005's "a name" is read as these two strings plus `metadata.name = pod::names(id).pod`; both are validated (DNS-safe length, no control characters). Same amendment as D8.

### D10. Settings with the `crd` backend come from the template
`provisioner.crd.template` (default `default`) names the `DaemonTemplate`. `CrdProvisioner::create` reads it (get on templates) and stores image/storage/limits on the row; `validate` refuses a per-daemon image, storage or limits that differs from the template (field errors the web client already shows), and allows only secrets the template allows. Rejected: letting the owner override (the CR could then carry a pod design, FR-005); a per-daemon template choice (later, additive).

### D11. Failure and retry bounds
Listener: pod creation errors and crash loops retry with backoff 5 s, 10 s, 20 s, at most 5 attempts, then `Failed` with the cause until the instance is replaced (FR-017); each attempt count lives in `status.attempts`. `NotEnrolled` is the orchestrator's (FR-009): `CrdProvisioner::start` waits `run.links.wait(120 s)`, on timeout returns `ProvisionFailure` with `FailureCause::LinkTimeout` (the spec's `NotEnrolled`; the existing variant, no new one), the Supervisor rolls back by deleting the instance (the listener cleans up) and #1957's attempt ledger bounds new tries. The 120 s clock starts when the instance's status first shows a phase (FR-019). Rejected: listener-side `NotEnrolled` (it cannot see enrolment, spec FR-009).

### D12. Chart: one switch family, nothing rendered when off
`provisioner.backend: crd|pod` (default `crd`, jaro 2026-12-18; `pod` opt-in); `listener.enabled` (default true, rendered only with `provisioner.enabled` and `backend: crd`; `fail` when those are set and it is false, or when it is true without `state.mode=postgres`, enroll and link enabled; same guards as `provisioner-rbac.yaml`). With `backend: crd` the pod Role of `provisioner-rbac.yaml` is NOT rendered; the orchestrator gets the instance Role instead (FR-011). Rejected: always render both Roles (the orchestrator would keep pod rights).

### D13. Test double for the instance API
`InstanceApi` trait (orchestrator side: create/get/delete instance, get template, get lease) with `FakeInstances` in `provisioning/fake_instances.rs`, and `InstanceStore` trait (listener side: list, patch status/finalizer, lease) with an in-memory impl. Both thin over `kube::Api`, mirroring `EdgeApi`.

### D15. `crd` is the default backend (jaro, 2026-12-18)
`provisioner.enabled` stays the master switch. Defaulting `backend` to `crd` means a release with the provisioner on gets the listener, the instance Role and the `DaemonTemplate` without more values; the CRDs ship in `crds/` and install on first `helm install`. Consequence for existing pod-backend installs: they must pin `provisioner.backend: pod` before upgrading (no automatic migration; mixing backends would give a daemon two writers, FR-015). #1957's e2e `provisioner` shard and `ci/provisioner.yaml` relied on the pod default and set `provisioner.backend: pod` explicitly (T034). Rejected: keeping the default `pod` (jaro's decision); a render-time fallback to `pod` when pod resources exist (the chart cannot see the cluster).

### D16. `provisioner.enabled` defaults to true (jaro, 2026-12-18)
A default install renders the provisioner with the `crd` backend: listener, CRDs, orchestrator instance Role, `DaemonTemplate`. `provisioner.enabled=false` renders zero new objects (SC-004 restated). Consequences: (1) installs that never used the provisioner get it at upgrade, with a running listener (2 replicas) but no pod until an owner adds a daemon; they opt out with `provisioner.enabled: false`. (2) The existing render guards (postgres state, enroll and link) would fail sqlite or no-enroll default installs, so they fail only when `enabled` is set explicitly; a defaulted `enabled` skips rendering and warns in NOTES (T035; Q4 decided on the recommendation, jaro may change). (3) CI values files and kind shards that assumed it off set `provisioner.enabled=false` (T035). Rejected: keeping it off (jaro's decision); a render-time probe of the cluster (the chart cannot see it).
