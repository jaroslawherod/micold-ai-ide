# Feature Specification: Daemon instances from a template, created by a listener from a custom resource

**Feature Branch**: `claude/project-thread-27y3xf` (spec number = issue number)

**Created**: 2026-12-17

**Status**: Closed 2026-12-18 — shipped in PRs #2691 (design), #2706 (M7). Open follow-ups: `tasks.md` Phase 7 (T037-T045, test strength from `tdd/verification.md`)

**Input**: Issue #2689. jaro, 2026-12-17: "I would like to implmenet something similar to github runners. That there is an listener and daemon template then orchestrator can create an instance by creating the crd the listener should create pod deployment. Initially start with 1 coordinator = 1 pod and workers created by coordinator are running withing same pod but that will change in future"

## Summary

Model it on GitHub's Actions Runner Controller (ARC): a **template** says what a daemon pod looks like, a **listener** (controller) watches **custom resources** and makes the cluster match them, and the orchestrator only has to **create or delete a custom resource** to get or release a daemon instance. The orchestrator no longer needs the right to create pods, volumes or secrets for this path (the listener creates all three). First version: one coordinator is one pod, and the workers that coordinator starts run inside that same pod. The shape of the resources must let a worker get its own pod later without changing them.

| ARC | Here |
|---|---|
| `AutoscalingRunnerSet` (holds the pod template) | **DaemonTemplate** custom resource (image, resources per role, storage, credentials allowed) |
| `EphemeralRunner` (one runner, one pod) | **DaemonInstance** custom resource (one daemon, one pod; created by the orchestrator) |
| controller + listener | **Listener**: watches both kinds in one namespace, creates, repairs and deletes the pod, its volume and its secrets (it creates the enrolment Secret), and writes status |
| runner registers with GitHub | the pod's daemon enrols with the orchestrator (existing single-use token flow) |

## Background: what exists today (verified in the tree)

- **Provisioner (#1957, #2492).** The orchestrator owns a `Provisioner` contract with one backend, the Kubernetes pod: `crates/micold-daemon/src/orchestrator/provisioning/` (`cluster.rs`, `cluster_rest.rs`, `pod.rs`, `supervisor.rs`, `service.rs`), pure rules in `micold_core::orchestrator::provisioning`. It creates the pod, volume claim and secrets itself, through a ServiceAccount whose Role (pods, persistentvolumeclaims, secrets; no ClusterRole) is rendered by `deploy/helm/micold/templates/provisioner-rbac.yaml` only when `provisioner.enabled`. Milestones M1 to M4 are merged (M4 is PR #2664, merged). The owner adds, starts, stops and removes a daemon in the web client; the pod's daemon dials the orchestrator with a single-use enrollment token. Spec: `specs/1957-daemon-provisioning/`.
- **A custom resource and controller already exist** for another purpose: the `Edge` CRD (`deploy/helm/micold/crds/edge.yaml`, group `micold.dev`, kind `Edge`, namespaced, `v1`) and the Edge controller in the orchestrator (`orchestrator.edgeController.enabled`, a namespaced Role on `edges` and `edges/status`; `crates/micold-daemon/src/orchestrator/edge_registry.rs`, test `tests/edge_controller.rs`). This is the project's precedent for a `micold.dev` CRD, a namespaced Role and an opt-in switch.
- **Dedicated pods plan.** `specs/2286-orchestrator-bots/mvp.md` (*Dedicated pods*) plans P1 to P5; P5 (#2460) is "one daemon pod per coordinator and per worker, created on demand ... through the Kubernetes API from a pod template in values", with the kind acceptance "creating a coordinator and a worker makes two pods with their own limits; cleanup deletes the worker pod; a pod start that does not enrol in 120 s is released and retried". It is blocked on P4 (#2459) and M18 (#2454).
- **Today's sessions.** Daemons are stateless; durable session state is the orchestrator's (constitution II). A coordinator and its workers are sessions on daemons; placement (M18) picks the daemon.

## How this relates to #1957 and #2460 (decided, see Clarifications)

This feature adds a **second backend behind the same `Provisioner` contract**; it does not replace the contract and does not change what the owner sees.

- **#1957 (owner: epic #1722; this feature is its new milestone M7).** Its contract, SQL tables (desired and last known state, attempt ledger), failure causes, web client actions and enrollment flow stay. The pod backend is unchanged and stays available as an opt-in alternative (`provisioner.backend: pod`); the `crd` backend is the default (jaro, 2026-12-18). `provisioner.enabled` stays the master switch and now defaults to **true** (jaro, 2026-12-18), so a default install renders the provisioner; `provisioner.enabled=false` is the opt-out. New: a `crd` backend whose "create the pod" step is "create a `DaemonInstance`" and whose "is it up" step reads the instance's status plus the daemon's own enrolment. The backend is chosen once per release by chart value, never per daemon, so one deployment never has two writers for the same daemon.
- **#2460 / P5 (owner: epic #2286, under #2286's pods line).** P5's "create a pod through the Kubernetes API from a pod template in values" is satisfied by this feature: the template becomes a `DaemonTemplate` and the creation a `DaemonInstance`. P5's per-role limits (small coordinator, build-sized worker), 120 s enrol-or-retry rule and cleanup rule are requirements here (FR-007, FR-009, FR-010). P5 therefore depends on this feature for its creation mechanism; its own issue keeps worker pods, placement ("new pod" as an M18 choice) and the namespace-quota cap.
- **Epic that owns it.** #2689 is folded into #1957 as a new milestone (M7, after M4 which is merged; M5 web client is open in #2667 and M6 is pending; M7 does not depend on them). #1957 stays under #1722; #2460 (P5) depends on this milestone for its creation mechanism. (Q2.)

## Clarifications

### Session 2026-12-17

- Q: Which epic owns #2689, and does it block #2460? -> A: Fold into #1957 as a new milestone (M7); #2460 (Pods 5) depends on it. _(decided by user: jaro, card tap)_
- Q: Add a second backend or replace #1957's pod backend? -> A: Add `crd` as a second backend behind #1957's `Provisioner` (`provisioner.backend: crd|pod`, default `crd`); removal of `pod` is decided later. _(jaro 2026-12-18: crd is the default; pod stays as an opt-in alternative. Supersedes the 2026-12-17 recommendation of default `pod`.)_
- Q: Pod or Deployment/StatefulSet per instance? -> A: A bare Pod per instance, restarted by the listener, reusing `pod.rs`. _(proceeding on the recommendation; jaro may change)_
- Plan finding (2026-12-17, research.md D8, D9): FR-002 and FR-005 gain the daemon id, display name and `suspended` (phase `Suspended`), because #1957's stop must keep the volume and the orchestrator may not touch volume claims. Additive; no pod field. Other requirements unchanged.
- Review finding (plan review round 1): the orchestrator also patches `spec.suspended` (stop and start), so FR-004 and FR-011 gain the `patch` verb, limited to that field by the CRD's immutability rule; the instance still carries no pod field.
- Decision 2026-12-18 (Q1, jaro): `provisioner.backend` defaults to `crd`. Effect: FR-013 and FR-015 are reworded (listener and CRDs ship enabled by default, rendered with the provisioner), SC-004 is restated, and an *Upgrade and migration* section is added; existing installs and CI shards that relied on the pod default set `provisioner.backend=pod` explicitly (or move to `crd`).
- Decision 2026-12-18 (Q1b, jaro): `provisioner.enabled` defaults to **true** (it was `false`). Effect: a default install renders the `crd` backend (listener, CRDs, orchestrator instance Role, `DaemonTemplate`) with no values set; FR-013 and SC-004 are rewritten; existing installs that never enabled the provisioner now get it on at upgrade (see *Upgrade and migration*); CI values files and kind shards that must not have it set `provisioner.enabled=false` (T035). Supersedes the earlier "`provisioner.enabled` stays false by default" wording.
- Decision 2026-12-18 (local stack, jaro): the provisioner (backend `crd`, listener) MUST also be enabled on the local stack, `scripts/local-stack-kind.sh` with `deploy/helm/micold/ci/local.yaml` (and `ci/local-fakes.yaml`), which per #2657 use the production chart topology (CloudNativePG, enrollment). Effect: new FR-020 and SC-007; plan section *Local stack*; task T036.
- Decision 2026-12-18 (Q4, decided on the recommendation; jaro may change): the render guards fail only when `provisioner.enabled` is set explicitly; with the default, an install lacking postgres state or enroll and link skips rendering the provisioner objects and warns in NOTES. Effect: FR-013 and *Upgrade and migration* reworded; T035 implements it.
- Effect on requirements: apart from the 2026-12-18 decision above, none of Q1 to Q3 changed one. FR-015 already states one backend per deployment; the epic move changes who tracks the work (#1957 gets milestone M7 in its tasks), not the behaviour.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The orchestrator gets a coordinator pod by creating one resource (Priority: P1)

An operator installs the chart with the listener enabled and a daemon template. When the orchestrator needs a coordinator daemon (the owner adds one in the web client today; coordinator creation, #2451, later), it creates one `DaemonInstance` naming the template. The listener creates the pod, its volume and its configuration from the template, the pod's daemon enrols, and the daemon appears online.

**Why this priority**: it is the whole ask. Everything else builds on it.

**Independent Test**: on a kind cluster, apply a template, create one instance through the orchestrator's normal path, and wait for the daemon to show online in the daemon list.

**Acceptance Scenarios**:

1. **Given** the listener and a template are installed, **When** the orchestrator creates a `DaemonInstance` for role `coordinator`, **Then** exactly one pod with the template's image and the coordinator limits exists in the sessions namespace, the instance's status shows each step it is in, and the daemon is online in the orchestrator within the start bound.
2. **Given** the orchestrator has no right to create pods (only instances), **When** it creates the instance, **Then** the pod still appears (the listener holds that right).
3. **Given** the listener is not running, **When** the orchestrator creates an instance, **Then** no pod exists and, within the detection bound of FR-019 (30 s), the orchestrator reports the daemon as failed with cause "listener not running" (the orchestrator writes this, since the listener cannot), rather than a hang.

---

### User Story 2 - Workers run in the coordinator's pod, and may later have their own (Priority: P1)

In this version a worker session started by a coordinator runs on the coordinator's daemon, in the same pod. The resources carry enough to move a worker to its own pod later without a new kind or a changed meaning of a field.

**Why this priority**: jaro states both the first step and the direction; the first step must not paint the direction into a corner.

**Independent Test**: on kind, start a coordinator instance, start a session on that instance's daemon (the worker case; how a coordinator itself launches workers is #2451 and is not required here), and confirm the session runs in that pod and that no second pod appears. A contract test (no cluster) shows an instance with `role: worker` and a `parent` is accepted by the schema and reported by the listener as `Unsupported` in this version.

**Acceptance Scenarios**:

1. **Given** a running coordinator instance, **When** a session is started on that instance's daemon, **Then** no new `DaemonInstance` and no new pod is created and the session reports that pod.
2. **Given** a `DaemonInstance` with `role: worker`, **When** the listener sees it, **Then** it creates no pod, sets a status reason saying worker pods are not supported yet, and touches nothing else.
3. **Given** the template defines limits per role, **When** only coordinator instances exist, **Then** the worker limits are unused and the coordinator pod's limits come from the coordinator entry.

---

### User Story 3 - Deleting the resource releases everything (Priority: P1)

When the orchestrator no longer needs the daemon, it deletes the `DaemonInstance`; the listener deletes the pod, and the volume and secrets according to the template's retention setting, and only then lets the instance go.

**Why this priority**: leaked pods and volumes are the usual failure of controllers and cost money.

**Independent Test**: kind: create then delete an instance; list pods, volume claims and secrets by the instance's label; expect none (retention `delete`), or only the volume (retention `keep`).

**Acceptance Scenarios**:

1. **Given** a running instance, **When** it is deleted, **Then** its pod, secrets and (retention `delete`) volume are gone before the resource disappears.
2. **Given** the listener was down when the instance was deleted, **When** it starts again, **Then** it completes the cleanup.
3. **Given** a pod that did not enrol within 120 s, **When** the orchestrator (FR-009) deletes the instance and creates a new one, **Then** the first instance's objects are gone and the second starts clean.
4. **Given** a running instance, **When** the orchestrator sets `suspended: true` (#1957's stop), **Then** the pod and enrolment Secret are gone, the volume claim stays whatever the retention, and the phase is `Suspended`; **When** it sets `suspended: false` (start), **Then** a new pod is created that reuses the same volume claim.
5. **Given** a template with retention `keep`, **When** an instance is deleted, **Then** its pod and secrets are gone and its volume claim remains.

---

### User Story 4 - The listener repairs drift and survives restarts (Priority: P2)

Someone deletes the pod by hand, the node is lost, or the listener or orchestrator restarts. The listener recreates the pod from the instance, and the orchestrator re-reads the instances it owns instead of trusting memory.

**Why this priority**: ARC's value over "a script that makes a pod" is reconciliation; without it this is the existing provisioner with extra steps.

**Independent Test**: kind: delete the pod of a running instance; a new pod with the same identity appears and the daemon re-enrols. Restart the listener mid-start; the instance still reaches `Ready`.

**Acceptance Scenarios**:

1. **Given** a running instance, **When** its pod is deleted, **Then** the listener recreates it, a fresh enrollment is used, and the daemon is online again within the start bound.
2. **Given** the orchestrator restarts, **When** it comes back, **Then** its view of instances matches the cluster's instances, with no duplicate created.
3. **Given** a pod that crash-loops, **When** the retry limit is reached, **Then** the instance is `Failed` with the cause and the listener stops retrying until the instance is replaced.

---

### User Story 5 - An operator reads and bounds what is running (Priority: P2)

`kubectl get daemoninstances` shows name, role, phase and reason. The template limits how many instances may exist and which fields an instance may set, so anyone who can create an instance cannot obtain a pod of their own design.

**Why this priority**: the listener turns "may create a CR" into "may run a pod", so the CR's authority must be small.

**Independent Test**: contract test on the schema and a kind test that an instance carrying a field outside the allowed set never reaches a pod (rejected, or pruned by the structural schema), and that the instance over `maxInstances` stays `Pending` with reason `TemplateFull`.

**Acceptance Scenarios**:

1. **Given** a template with `maxInstances: 2`, **When** a third instance is created, **Then** no pod is made for it and its reason names the limit.
2. **Given** an instance that sets an image, a command, a host path or a privileged flag, **When** it is created, **Then** the API server rejects it (strict field validation) or prunes the unknown field, and in either case the value never reaches the pod; the test asserts the pod is unchanged, and asserts rejection only where the CRD sets strict validation.
3. **Given** the listener's credentials, **When** it asks for pods in another namespace, **Then** the cluster refuses.

### Edge Cases

- Instance created for a template that does not exist or is invalid: `Pending`, reason `TemplateMissing` or `TemplateInvalid`, no pod; fixed template picked up without recreating the instance.
- Template edited while instances run: running pods are not changed; the change applies to the next created instance (pods are immutable; replacing is the owner's act). The status shows the template generation the pod was built from.
- Two instances with the same name: the API server refuses; the orchestrator derives the name from its own daemon record so a retry after a crash finds the existing one instead of making another (concurrency, Principle II).
- Listener running twice (rolling update, two replicas): at most one reconciles an instance at a time (leader election or lease); a second never makes a second pod.
- Orchestrator deletes the instance while the pod is still pulling its image: the listener stops the start and cleans up; no orphan.
- Namespace quota exhausted or image never pulls: instance `Failed` or `Pending` with the cluster's reason copied in plain words; nothing retried forever.
- Enrollment secret leaked in the CR: forbidden (FR-012); a status or event never contains a secret value.
- CRDs not installed (helm does not upgrade a `crds/` directory): the listener fails its start with a message naming the missing CRD, and the orchestrator reports "listener not running" (FR-019). The chart does not try to detect CRDs at render time. Because `crd` is the default, a first `helm install` ships the CRDs from `crds/`; on `helm upgrade` the operator applies them first (`kubectl apply -f deploy/helm/micold/crds/`).
- Empty input: an instance with no role or no template reference is rejected by the schema.
- Different Kubernetes versions and CNIs: the e2e runs on kind; behaviour that depends on a network policy is stated, not assumed.
- Browsers: no web-client change in the first version beyond the existing daemon list (Principle VI untouched; any new web text goes through the existing client's browser matrix).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The system MUST define a **DaemonTemplate** custom resource (namespaced, group `micold.dev`) holding what a daemon pod is built from: image, per-role resources (coordinator, worker), storage size and retention (`delete` or `keep` the volume on release), allowed credentials, `maxInstances`.
- **FR-002**: The system MUST define a **DaemonInstance** custom resource (namespaced, group `micold.dev`) with a template reference, a `role` (`coordinator` or `worker`), the orchestrator's daemon id and display name, a `suspended` flag (default false: true deletes the pod and keeps the volume, so #1957's stop keeps its meaning) and, for a worker, a `parent` reference to the coordinator instance. A status reports a phase (`Pending`, `Creating`, `Starting`, `Ready`, `Suspended`, `Failed`, `Terminating`), a reason, the pod's name, the template generation used and the last transition time.
- **FR-003**: A **listener** MUST watch both kinds in one configured namespace and make the cluster match: for each instance it creates the pod, its volume claim and its secrets from the template; it repairs a missing or failed pod; on deletion it removes everything it created, then releases the instance.
- **FR-004**: The orchestrator MUST be able to obtain, suspend, resume and release a daemon instance by creating, patching (`spec.suspended` only) and deleting a `DaemonInstance` alone, without a right to create pods or volume claims for this path.
- **FR-005**: An instance MUST NOT be able to set anything about the pod beyond the template reference, role, parent, the daemon's id and display name and `suspended`: not an image, command, environment, volume, host path, privilege or service account. An unknown or forbidden field MUST NOT reach the pod: the schema rejects it or the API server prunes it, and the listener ignores any field it does not know.
- **FR-006**: The daemon in the pod MUST enrol with the orchestrator through the existing single-use token flow. The **listener** creates the enrolment Secret for the instance (labelled and owned by it) and mounts it in the pod; the orchestrator mints the token and hands it to the listener over an authenticated orchestrator endpoint the listener calls with a chart-provisioned credential (mechanism detailed in the plan), so the orchestrator never needs the right to create Secrets. The token MUST never travel through the instance, its status, an event or a log.
- **FR-007**: The pod's resources MUST come from the role's entry in the template (a small coordinator, a build-sized worker), so P5 limits (#2460) need no new mechanism.
- **FR-008**: In this version a `coordinator` instance MUST run exactly one pod, and the workers that coordinator starts MUST run in that pod. A `worker` instance MUST NOT create a pod; the listener MUST report it `Unsupported` in its status and leave it alone. The resource shape MUST NOT change when worker pods are supported (additive only).
- **FR-009**: The orchestrator, which alone knows whether the daemon enrolled, MUST treat an instance that has not enrolled within 120 seconds of creation as failed with cause `NotEnrolled` and delete it; it may then create a new instance (attempts bounded by #1957's attempt ledger); the listener cleans the old one up (FR-010; matches #2460's acceptance). While FR-019 (listener not running) is active, the instance is not counted `NotEnrolled`: the 120 s clock starts only once the listener has written a status, and the FR-019 failure neither consumes a #1957 attempt nor triggers re-creation. The listener does not itself mark `NotEnrolled` and does not retry it: FR-017's bound covers listener-side failures (pod creation errors, crash loops), `NotEnrolled` is the orchestrator's to handle.
- **FR-010**: Deleting an instance MUST remove its pod and secrets and, with retention `delete`, its volume claim, before the instance disappears, including when the listener was down at the time of deletion. Nothing the listener created may outlive its instance.
- **FR-011**: The listener's rights MUST be a namespaced Role in the sessions namespace only (pods, persistentvolumeclaims, secrets, the two kinds and their status and finalizers, events, its own lease); no ClusterRole. The orchestrator's rights for this path MUST be only to create, get, list, watch, patch (`spec.suspended` only, enforced by the CRD's immutability rule) and delete instances, read templates and get the listener lease; it MUST hold no right on pods, persistentvolumeclaims or secrets (RBAC cannot scope `create` to named objects, so the orchestrator is given no secret `create` at all). The listener's credential to the orchestrator endpoint MUST grant no other orchestrator right.
- **FR-012**: No secret value MAY appear in an instance, a template, a status, an event, a log line or an audit record. The listener holds the enrollment token only in memory and in the Secret it creates.
- **FR-013**: `provisioner.backend` MUST default to `crd`, and the CRDs (`crds/`) and the listener (`listener.enabled: true`) MUST ship enabled by default, rendered whenever `provisioner.enabled` is true and the backend is `crd`. `provisioner.enabled` MUST default to `true` (jaro, 2026-12-18), so a default install renders the listener, the CRDs, the instance Role and the `DaemonTemplate`; with `provisioner.enabled=false` the chart renders no listener, no Role, no `DaemonTemplate` and no pod Role. The default render MUST succeed: the existing provisioner render guards (postgres state, enroll and link enabled) MUST NOT break a default install: they fail only when `provisioner.enabled` is set explicitly, and otherwise skip the provisioner objects with a NOTES warning (Q4; see Upgrade and migration). With `provisioner.backend: pod` the chart renders no listener, no instance Role and no `DaemonTemplate`, and the `pod` backend of #1957 behaves as today (opt-in). With the backend `crd`, `provisioner.enabled` true and `listener.enabled: false`, the render fails (FR-015).
- **FR-014**: The orchestrator MUST show the owner a failure of the instance (cause in plain words) in the same place it shows a provisioner failure today, and MUST NOT report a daemon online from the instance status alone: online means the daemon is enrolled and linked.
- **FR-015**: A single deployment MUST use exactly one provisioning backend (`crd`, the default, or `pod`), chosen by the chart, so the same daemon never has two writers.
- **FR-016**: At most one listener MUST reconcile a given instance at a time, including during a rolling update.
- **FR-017**: The listener MUST NOT retry a failing instance without limit: a bounded retry, then `Failed` with the cause until the instance is replaced.
- **FR-018**: The feature MUST ship with a kind end-to-end test that creates an instance through the orchestrator's real path, shows the pod and the enrolled daemon, runs a session on the instance's daemon in the same pod, deletes the instance and shows nothing left (project rule: every milestone ships an e2e; see *Test plan*).
- **FR-019**: The orchestrator MUST detect a missing listener: an instance with no status written within 30 seconds of creation, or a listener lease not renewed within 30 seconds, MUST be reported to the owner as a failure with cause "listener not running" (FR-014) and the instance left in place so the listener resumes it on return.
- **FR-020**: The local stack (`scripts/local-stack-kind.sh`, `mise run local-stack`) MUST run with the provisioner enabled and `provisioner.backend: crd` (`ci/local.yaml`, so also `ci/local-fakes.yaml` runs): the script loads the listener image (the daemon image `micold-daemon:local`) into kind, applies `deploy/helm/micold/crds/` before every `helm upgrade --install` (helm does not upgrade `crds/`), and the release comes up with the listener Ready. A daemon instance can be added on it through the orchestrator.

### Key Entities

- **DaemonTemplate**: the recipe for a daemon pod and its limits. Edited by the operator, read by the listener.
- **DaemonInstance**: one wanted daemon. Created, deleted and suspended or resumed (`spec.suspended`) by the orchestrator; status written by the listener.
- **Listener**: the controller that owns the pod, volume and secrets (including the enrolment Secret) of an instance and nothing else.
- **Enrollment secret**: single-use token delivered to one pod, created by the listener from a token the orchestrator mints; deleted with the instance.
- **Instance record (orchestrator)**: reuses #1957's provisioned-daemon row; its columns are a plan matter.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: From creating the instance to the daemon online, a warm-image coordinator pod takes at most 120 s on the kind e2e (the same bound #2460 states for enrolment).
- **SC-002**: After deleting an instance, no pod, secret or (retention `delete`) volume claim carrying its label exists within 60 s, in 100% of the kind e2e runs, including the run where the listener restarts during the deletion.
- **SC-003**: With the listener enabled, the orchestrator's ServiceAccount cannot create a pod or a secret in the sessions namespace (checked by `kubectl auth can-i`), and the listener's cannot read pods in `kube-system`.
- **SC-004**: A fresh default install (no values) that meets the provisioner prerequisites (postgres state, enroll and link enabled) renders the `crd` backend; one that lacks them renders none of the provisioner objects and warns in NOTES (Q4). The `crd` render is: the listener (Deployment, ServiceAccount, Role, credential Secret, NetworkPolicy egress), the CRDs, the orchestrator instance Role and one `DaemonTemplate`, and nothing else new (no pod Role). With `provisioner.enabled=false` (whatever the backend) the chart renders zero new objects and is identical to the pre-feature chart without the provisioner (checked by the chart test). `backend: pod` with the provisioner enabled renders exactly today's `provisioner-rbac.yaml`.
- **SC-005**: After a manual pod deletion, the instance is back to `Ready` within the same 120 s bound, with one pod, never two.
- **SC-006**: A session started on a coordinator instance's daemon in this version creates zero additional pods.
- **SC-007**: On the local stack (FR-020), the local-stack e2e (the `local-stack-kind` CI job, folded into the production-chart kind e2e per #2657) asserts the listener Deployment is Ready and that a daemon instance can be added and reaches `Ready`; a second `mise run local-stack` run (CRDs already present) still passes.

## Test plan (outline; the plan unit details it)

- **Unit and contract (no cluster)**: pure rules in `micold_core` (template to pod manifest, phase transitions, retry bound, name derivation); the CRD schemas rejected-field table; the listener against the existing `FakeCluster` of `provisioning/fake_cluster.rs` (create, repair, delete with the listener down, leader lease).
- **Chart**: `chart-check` cases for `provisioner.enabled=false` renders nothing new, a default install renders the `crd` objects, `backend: pod` opt-in renders today's pod Role, Role contents, no ClusterRole, the listener's orchestrator credential grants nothing else.
- **kind e2e (mandatory, FR-018)**: a `listener` shard in `scripts/e2e-kind.sh` (as the `provisioner` shard, `MICOLD_E2E_PROVISIONER=1`, is wired), run in the `kube-e2e` job with the `run-e2e` label: install with the default backend (`crd`, listener enabled), apply a template, create an instance through the orchestrator's owner path, wait for the daemon online, start a session on that daemon and assert one pod, delete the pod and assert recovery, delete the instance and assert nothing left, a never-enrolling image reaches `Failed` `NotEnrolled` and is released, RBAC `can-i` checks (the orchestrator cannot create pods or secrets; the listener cannot read pods in `kube-system`), and a listener scaled to zero reports "listener not running" within 30 s. The real daemon image is used; no stub stands in for the daemon.

## Decisions (were open questions; answered in Clarifications)

- **Q1: add a backend, or replace #1957's pod backend?** Decided: add (`provisioner.backend: crd|pod`, default `crd` per jaro, 2026-12-18; `pod` is the opt-in alternative); removal is a later decision, after the `crd` backend has run in production.
- **Q2: which epic owns #2689, and does it block #2460?** Decided: fold into #1957 as a new milestone (M7); #2460 depends on it.
- **Q3: pod or Deployment/StatefulSet per instance?** Decided: a **bare Pod** per instance, restarted by the listener, reusing `pod.rs` (same manifest and enrol init container as #1957); a one-replica Deployment or StatefulSet would add a second controller that can race with ours.
- Not marked, decided here, change on request: the listener is a **separate Deployment** from the same image (a `listener` subcommand) rather than a thread of the orchestrator, so the orchestrator never holds pod rights; the Edge controller runs inside the orchestrator and is the cheaper precedent if you prefer one process. Template content lives in `DaemonTemplate` resources (rendered from chart values by default), not only in values, so several templates can coexist later. Enrollment tokens are minted by the orchestrator and fetched by the listener, which writes the Secret (see FR-006). The API group is `micold.dev`, version `v1alpha1`, so the shape can still change; `Edge` is `v1` and unaffected.

## Upgrade and migration (crd is the default, 2026-12-18)

- An install that never set `provisioner.enabled` is **no longer unaffected**: the new default turns the provisioner on at the next `helm upgrade`. It then renders the listener Deployment (2 replicas), its ServiceAccount, Role, credential Secret and NetworkPolicy egress, a `DaemonTemplate`, and the orchestrator instance Role and RoleBinding on the provisioner ServiceAccount, and the web client offers provisioned daemons. It starts no pod by itself (pods appear only when the owner adds a daemon). To opt out and keep today's behavior, set `provisioner.enabled: false` (render is then identical to before). Release notes say so.
- A default render MUST NOT fail on installs that lack the provisioner prerequisites (`state.mode=postgres`, enroll and link enabled): those installs either set `provisioner.enabled: false` or the chart guard turns into a skipped render with a NOTES warning (decided, Q4; implemented in T035).
- An install already running the pod backend (`provisioner.enabled: true`, no `backend` key) would switch to `crd` on upgrade, leaving its existing pod daemons (and their pods, volume claims and Secrets) owned by no writer. It MUST pin `provisioner.backend: pod` before upgrading (release notes and `docs/user-guide/provisioned-daemons.md` say so); nothing is migrated automatically. Moving such an install to `crd` means removing its pod daemons and adding them again through the orchestrator; FR-015 forbids mixing backends in one release.
- Before the first upgrade with the default `crd`, the operator applies the CRDs (`kubectl apply -f deploy/helm/micold/crds/`); helm does not upgrade a `crds/` directory.
- CI: kind shards and values files that relied on the pod default (the #1957 `provisioner` shard, `ci/provisioner.yaml`, any other file setting `provisioner.enabled: true`) MUST set `provisioner.backend: pod` explicitly (T034) or be moved to `crd`; the `listener` shard uses the default. Shards and values files that assumed the provisioner off (every other kind shard, `ci/*.yaml` without a provisioner, chart-check cases comparing against the old render) MUST set `provisioner.enabled=false` unless they are meant to cover it (T035).
- **Q4: what do the render guards do with the new default?** Decided on the recommendation (jaro may change): the existing guards in `provisioner-rbac.yaml` (postgres state, enroll and link) fail the render only when `provisioner.enabled` is set explicitly. With the default (`enabled` not set by the user), an install lacking postgres state or enroll and link renders none of the provisioner objects and `NOTES.txt` warns why and how to opt in or out. An explicit `provisioner.enabled: true` still hard-fails, as does backend `crd` with `listener.enabled: false`.

## Out of scope

- A pod per worker, worker placement into new pods, the namespace-quota cap, and per-pod build caches (#2460, #2458); this feature only keeps the shape open.
- Durable coordinator state across pod loss (M13 to M15) and restart on another daemon (M19).
- Autoscaling, a pool of idle daemons, or scale-to-zero (ARC's scale-set behaviour).
- Multiple namespaces or clusters per listener; cross-namespace templates.
- Any change to the web client beyond showing the instance failure cause where provisioner failures show today.
- Removing the `pod` backend.

## Assumptions

- Kubernetes is the only runtime (#2492); the cluster allows CRDs and the operator can install them (helm installs a `crds/` directory once and does not upgrade it, so a CRD change needs a documented step).
- The existing enrollment, link and mTLS flow (#1726, #1734) is reused unchanged; the orchestrator is still the CA.
- Checked by the plan (2026-12-17, research.md R1 to R3): #1957 M5 is open as PR #2667 and M6 is pending, M7 needs neither; the `Cluster` trait has no watch (create, get, delete, list only); the Edge controller polls (`list` every 5 s).
