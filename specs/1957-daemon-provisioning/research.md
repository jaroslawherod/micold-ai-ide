# Research: Daemon provisioning in the orchestrator (Kubernetes pod only)

Amended 2026-12-13 for the Kubernetes-only decision. Decisions keep their first numbers; D8 (SSH host
key trust), D11 (container kind) and D15 (adapting `kube::start`) are dropped, D1, D6, D7, D12, D13, D14
and D16 are rewritten. Dropped decisions are listed in the ledger, "Dropped by the Kubernetes-only decision".

**Constraint**: #2492 removes `micold_core::{sandbox, ssh, provision, kube}`. Nothing here may call them
(FR-026). Pod provisioning is new code in `micold_core::orchestrator::provisioning` (neutral) and the
orchestrator crate. `CancelToken` is #2492's neutral `micold_core::cancel::CancelToken` (already on main), re-exported from the failure module.

## D1 Start sequence: the pod runs the daemon image, nothing is copied

- **Chosen**: no copy, no SSH, no `exec`. The pod is built like the chart's StatefulSet daemon, including its `seed` init container (reusing `files/seed-catalog.sh` with kubernetes kind, no listener, the advertise URL and the daemon id) that writes `daemon.toml` and creates the data, home and clone-root directories on the PVC; the config Secret feeds the seed step. A Secret
  `<name>-enroll` holds the single-use token minted at start (`EnrollmentMinter`); an `enroll` init container
  runs `micold-daemon enroll --token-file ... --enroll-url ... --ca-sha256 ... --out-dir <volume>/enrollment`;
  an optional `clone` init container clones the project repository (FR-016a); the main container runs
  `micold-daemon --config <volume>/daemon.toml`, whose `[orchestrator]` keys come from a config Secret
  `<name>-config`. The enroll Secret is created only when the volume has no enrollment yet and is deleted once `AwaitLink` succeeds (a restart keeps the certificate). The orchestrator then waits for the daemon id to link (`AwaitLink`, `LinkOutcomeSink`).
  Steps: `CreateSecrets`, `CreateVolume`, `CreatePod`, `AwaitPod`, `AwaitLink`, `VersionCheck`.
- **Why**: reuses the in-repo enrollment pattern; the only sequence needing neither `ssh/` nor `provision/`
  (removed by #2492); the daemon dials out (#1726/#1734) so no client or bridge holds it.
- **Rejected**: keep 806's reach/copy/install over SSH to the pod (needs the removed `ssh/`, `provision/`,
  and a pod sshd); `kubectl exec` or port-forward (rights outside FR-018).
- **Verify**: the `enroll` subcommand writes the certificate into the volume the main container reads, as in
  `deploy/helm/micold/templates/daemon-statefulset.yaml` (init container `enroll`).

## D2 Where the code lives

- **Chosen**: pure rules in `micold_core::orchestrator::provisioning` (settings, state, rules, failure,
  pod manifest); trait, supervisor, REST adapter, pod provisioner, fake and store in
  `crates/micold-daemon/src/orchestrator/provisioning/`. This is the neutral layout #2492 asks for.
- **Why**: core is the render-free fast test target; the orchestrator crate already hosts every orchestrator
  service. **Rejected**: a new crate (churn, no isolation gain); placing code in `kube/` (removed by #2492).

## D3 Persistence and secrets

- **Chosen**: tables `provisioned_daemons` and `provision_attempts` (data-model.md), migration
  `NNNN_provisioned_daemons.sql` (the next free number; 0016 on the branch) in
  `crates/micold-daemon/migrations/{sqlite,postgres}`, queried by `db/provisioned.rs` over `sqlx::Any`. Rows
  hold names and ids only; the token and config are Kubernetes Secrets created at start and deleted by
  rollback, stop-of-pod and remove. The orchestrator stores no key or archive file.
- **Why**: FR-023 "by reference to a secret": no secret value is in SQL. **Rejected**: a secret column.
- **Verify**: `state.mode=file` has no SQL store; the pod kind is then not offered with the reason
  "provisioning needs the SQL store" (FR-024).

## D4 Lifecycle supervision, concurrency and restart

- **Chosen**: a `Supervisor` holds one task slot per daemon id behind a short `std::sync::Mutex` never held
  across an await. `start` runs `UPDATE ... SET state='starting', attempt=attempt+1 WHERE id=$1 AND state IN
  ('stopped','failed')`; zero rows answers `already_starting`. The task owns a `CancelToken`; `stop` cancels it
  and awaits rollback. Every created object is appended to `provision_attempts.created_resources` (the
  persisted ledger); on boot a `starting` row becomes `failed {cause: interrupted}` and the next start or
  remove first rolls the ledger back.
- **Why**: FR-010 across browsers and restarts needs the database as arbiter; FR-011 follows from one task
  per daemon and no shared lock across cluster calls. **Rejected**: in-memory flag; global queue.

## D5 Progress and cross-browser sync

- **Chosen**: `Snapshot.provisioned: Vec<ProvisionedSummary>` (id, name, desired, state, step, failure
  summary); the feed's diff carries changes; `GetStartAttempt` serves the detail view. **Why**: FR-008 and
  the two-owners edge case need the feed's resume machinery. **Rejected**: a new push channel.

## D6 Kubernetes access without the `kube` crate

- **Chosen**: `provisioning/cluster_rest.rs` implements a small `Cluster` port (defined in the orchestrator
  provisioning module, not in `micold_core::kube`) over `ureq` against `https://$KUBERNETES_SERVICE_HOST`,
  bearer token read from the ServiceAccount token file at call time, CA from `ca.crt`, namespace from the chart
  value. Verbs: create, get, delete, list-by-label on pods, persistentvolumeclaims, secrets (`update` on
  secrets only). `PodStatusView` carries phase and conditions; scheduling and storage failures are classified
  from pod conditions and PVC phase; a Forbidden reply is `RbacDenied { verb, resource }`; a clash with an
  object lacking our labels is `NameClash` and never adopted.
- **Why**: FR-018 grants pods, PVCs and secrets only. `ureq` is already a dependency; the `kube` crate is not
  in `Cargo.lock`. **Rejected**: re-adding `kube`; widening the Role; `kubectl` in the image.
- **Verify**: `ureq` 3 accepts a specific root certificate (`RootCerts::Specific`).

## D7 Pod object shape

- **Chosen**: pure `PodManifest` builder in `micold_core::orchestrator::provisioning::pod` returning the
  Secrets, PVC and pod objects as data: one namespace, labels `app.kubernetes.io/managed-by=micold` and
  `micold.dev/daemon=<id>`, non-root, read-only root filesystem, resource requests and limits, the volume at
  the data dir, no ServiceAccount token mounted, config and token in Secrets, allowed secrets mounted only
  when the owner allowed them. The daemon dials the in-cluster URL `[provisioning] advertise_url` (FR-015).
- **Rejected**: reusing `kube/manifest.rs` (removed by #2492).

## D9 Web client shape

- **Chosen**: extend Settings > Daemons with `ProvisionedDaemons.tsx` and `AddDaemonDialog.tsx` on
  `AppDialog`, `ChoiceGroup`, `OverflowMenu`; one new shared `StepProgress.tsx` in
  `apps/client/src/components/`. Hidden for non-owners by the role the client already reads for
  `EnrollmentTokens.tsx`. **Rejected**: a new route; a feature-local progress list.

## D10 Version check and Replace

- **Chosen**: the supported version is the orchestrator's protocol range. The link listener reports
  `(daemon_id, Accepted | Refused{VersionMismatch, announced_version})` to a `LinkOutcomeSink`;
  `VersionMismatch` fails the attempt at `VersionCheck` and the row shows both versions. `Replace` (delete the
  pod, create it again from the current image) is offered only with no sessions; sessions are never ended to
  resolve a mismatch (FR-007a). **Rejected**: comparing a build id string.

## D12 Credential shares and sign-ins (FR-016)

- **Chosen**: `KubernetesSettings.allowed_secrets` lists Secret names (and what each is for) the owner
  allows; only those are mounted into the pod, and the clone init container uses only a git credential among
  them; with none allowed none is mounted. Orchestrator-owned secret settings stay out of scope. **Rejected**:
  mounting orchestrator tokens into daemons (#2126 hands per-task tokens over the link).

## D13 Stop, remove, leftovers

- **Chosen**: stop deletes the pod and keeps the PVC (FR-020). Remove deletes pod, PVC and Secrets selected by
  label, each with a UID precondition; the registry record is always removed and the certificate revoked
  through `EnrollmentService::revoke_daemon`; an unreachable cluster yields a named `Leftovers` list in the
  reply and the audit detail (FR-021). **Rejected**: blocking remove on an unreachable cluster.

## D14 Capabilities and gating

- **Chosen**: `ListProvisioners` answers `{kind: kubernetes, offered, reason}`: offered only with chart
  `provisioner.enabled` (env `MICOLD_PROVISION_POD_NAMESPACE` set), a readable ServiceAccount token and the SQL
  store. The web client renders the form only when offered; the API refuses otherwise with the reason.

## D16 FR-025: no client-side provisioning

- **Chosen**: `scripts/tests/no-client-provisioning.test.sh` (in `mise run gate`) fails when `apps/client` or
  `packages/protocol` source reference a cluster client, `kubectl` or `kubeconfig`, or when a crate other than
  `micold-daemon` and `micold-core` uses `micold_core::orchestrator::provisioning`. The desktop app is gone
  (#2491), so the check is small; it stays because it is cheap and FR-025 is a requirement.
- **Rejected**: dropping FR-025 (it still guards the web client and `packages/protocol`).
