# Research: Daemon provisioning in the orchestrator

Each decision: chosen, why, rejected alternatives. "Verify" marks a fact the tasks unit turns into a
first test rather than assuming.

## D1 Start sequence: reuse 806's, replace only the last step

- **Chosen**: keep `provision::ensure_build` (reach, probe, copy) and the install step as they are. Replace
  `start_step` (which opens `remote bridge` and a client handshake, `provision/mod.rs`) with
  `provision::start_linked`: write `<state>/daemon.toml` with the `[orchestrator]` keys
  (`url`, `enroll_url`, `ca_sha256`, `enrollment_token_file`, the same keys `enroll_api::config_line` renders)
  and the token file (mode 0600), start `micold-daemon` detached under `nohup`, return. The orchestrator then
  waits (bounded by `StepBounds.start`) for the bound daemon id to link.
- **Why**: the daemon of this feature dials out (#1726/#1734); there is no client holding a bridge. Every
  other step, its failure causes, `AttemptLedger` rollback and `StepBounds` are already tested.
- **Rejected**: (a) keep the bridge handshake in the orchestrator: it would make the orchestrator a
  second, parallel link to the daemon and leave the daemon unenrolled; (b) a new sequence per kind:
  duplicates the tested `provision` and `ssh` sequences, which `mise run duplication` budgets (the pod's
  object-creation phases are the one kind-specific part, D15).

## D2 Where the code lives

- **Chosen**: pure rules in `micold_core::orchestrator::provisioning` (new module, next to `enroll`,
  `registry`); trait, supervisor, adapters and store in `micold-daemon/src/orchestrator/provisioning/`.
  `micold_core::{provision,ssh,kube,sandbox}` stay in place.
- **Why**: core is the render-free fast test target (`mise run test-core`); the orchestrator crate already
  hosts every orchestrator service (`enroll_api.rs`, `tokens.rs`, `upstreams.rs`).
- **Rejected**: a new `micold-provision` crate (churn, new workspace member and CI wiring for no isolation
  gain: core has no GUI dependency since #2048); moving the sequences into `micold-daemon` (their tests
  and fakes sit in core).

## D3 Persistence and secrets

- **Chosen**: tables `provisioned_daemons` and `provision_attempts` (data-model.md), migration `0012` in
  `crates/micold-daemon/migrations/{sqlite,postgres}`, queried by `db/provisioned.rs` over `sqlx::Any` like
  `db/upstreams.rs`. Private SSH keys, uploaded image archives and a pod's access Secret source live in
  owner-only files named by the daemon id under `<data_dir>/provisioning/` (`micold_core::owner_only`).
  Rows hold names and fingerprints only.
- **Why**: same split as #2126 D1 and `upstream_credentials` (0009): values in files, metadata in SQL;
  PostgreSQL then never holds a private key, which satisfies FR-023 "encrypted or by reference".
- **Rejected**: private keys encrypted in a SQL column (a key-management feature of its own, out of scope);
  Kubernetes Secret for the orchestrator's own keys (breaks local mode, Principle IV).
- **Verify**: what `state.mode=file` maps to in the orchestrator (`orchestrator/mod.rs` reads a `[database]`
  table, else the SQLite file). If a registry-only JSON mode exists without the SQL store, no kind is
  offered there, with the reason "provisioning needs the SQL store" (FR-024).

## D4 Lifecycle supervision, concurrency and restart

- **Chosen**: a `Supervisor` holds one task slot per daemon id (`HashMap<WireDaemonId, Slot>` behind a short
  `std::sync::Mutex`, never held across an await). `start` first runs
  `UPDATE provisioned_daemons SET state='starting', attempt=attempt+1 WHERE id=$1 AND state IN
  ('stopped','failed')`; zero rows updated answers `already_starting`. The task owns a `CancelToken`
  (`provision::attempt`); `stop` cancels it and awaits the task's rollback before answering. Every created
  resource is appended to `provision_attempts.created_resources` as it is created (the persisted
  `AttemptLedger`), so on boot a row left in `starting` becomes `failed {step, cause: interrupted}` and the
  next `start` or `remove` first rolls back that ledger.
- **Why**: FR-010 must hold across two browsers and across a restart, which only the database arbitrates;
  FR-011 follows from no shared lock across target calls and one spawned task per daemon.
- **Rejected**: an in-memory flag only (loses FR-010 across restarts); a global provisioning queue (one slow
  target would delay all others, violating FR-011).

## D5 Progress and cross-browser sync

- **Chosen**: add `provisioned: Vec<ProvisionedSummary>` to `Snapshot` (id, name, kind, desired, state,
  current step label, copy percent, failure summary). The feed (`feed.rs`, one poll per second, `diff`)
  carries changes, so a second owner's browser updates without reload and a reload or a returned mobile tab
  re-reads the snapshot. The install output tail and the full failure come from `GetStartAttempt`, polled
  by the open detail view only.
- **Why**: FR-008 and the "two owners" edge case need exactly the feed's resume and epoch machinery; nothing
  depends on a long-lived connection beyond the existing reconnect logic (`ConnectionBanner`).
- **Rejected**: a new server push channel (a second protocol to resume); polling `ListProvisionedDaemons`
  (reload-safe but slower to sync and no diff).
- **Verify**: `client_api/diff.rs` and `ChangeLog` are per-row generic enough that one new list is one arm;
  if not, add `Change::Provisioned` explicitly and bump nothing else.

## D6 Kubernetes access without the `kube` crate

- **Chosen**: `provisioning/cluster_rest.rs` implements the `kube::Cluster` port over `ureq` against
  `https://$KUBERNETES_SERVICE_HOST:$KUBERNETES_SERVICE_PORT`, bearer token from
  `/var/run/secrets/kubernetes.io/serviceaccount/token`, CA from `ca.crt` in the same directory, namespace from
  the chart value (not read from the cluster). Verbs used: create, get, delete, list-by-label on pods,
  persistentvolumeclaims, secrets. The port loses `port_forward`, `events`, `namespace_exists` and
  `access_review`; `PodStatusView` gains `pod_ip`. Scheduling and storage failures are classified from pod
  conditions and PVC phase (`kube/classify.rs` already classifies conditions); the Forbidden reply of a missing
  right is classified as RBAC denied naming verb and resource.
- **Why**: FR-018 grants pods, PVCs and secrets only; `events`, `configmaps`, `namespaces`, `pods/exec` and
  `pods/portforward` are not in the Role. `ureq` is already a dependency (workspace `Cargo.toml`, rustls); the
  `kube` crate is not in `Cargo.lock` since #2048 and brings a large tree for six REST verbs.
- **Rejected**: re-adding `kube` and `k8s-openapi` (supply chain and compile cost; its `ws` portforward is what
  FR-018 forbids); widening the Role to events and configmaps (breaks the spec's least-privilege line);
  `kubectl` in the distroless orchestrator image (not present, and a shell-out with the token on argv).
- **Verify**: `ureq` 3 accepts a specific root certificate for the in-cluster CA (`RootCerts::Specific`); the
  chart's ServiceAccount token is mounted by default (`automountServiceAccountToken`).

## D7 Reaching a pod and configuring it

- **Chosen**: the pod runs the 686 shared SSH image and is reached at `<pod_ip>:22` over the cluster network,
  by the same `ensure_build` plus install plus `start_linked` sequence as a container. The pod's
  `daemon.toml` rides in the pod's own Secret (`<name>-config`) mounted read-only, replacing 686's ConfigMap;
  the manifest builder (`kube/manifest.rs`) changes `ObjectKind::ConfigMap` use to `Secret`. The daemon dials
  the orchestrator's in-cluster Service address (FR-015) taken from `[provisioning] advertise_url`, which the
  chart sets to the orchestrator Service DNS name.
- **Why**: reuses the whole tested sequence (copy, install, AI CLIs, version), needs no `exec` or
  `portforward` right, and the orchestrator and pod are in one cluster so the pod IP is routable. The enrollment
  token is a secret value, so a Secret is the right object anyway.
- **Rejected**: a pod whose entrypoint is `micold-daemon` itself (no copy, but no AI CLI install step and the
  daemon image's tools would need to track every AI CLI; diverges from 686's image contract); `exec` into the
  pod (right outside FR-018); port-forward (right outside FR-018).
- **Risk**: a NetworkPolicy that blocks orchestrator to pod port 22 fails the reach step with the named cause
  `NoSshServer`; documented in `kubernetes-daemons.md` and chart README.

## D8 SSH host key trust and key generation

- **Chosen**: at add, the orchestrator generates an ed25519 key (existing `provision::keys::DaemonKeys`,
  `ssh-keygen` through the system ssh adapter) and shows only the public line. `ConfirmHostKey`
  flow: the orchestrator runs `ssh-keyscan -t ed25519,ecdsa,rsa` against the host, stores the offered keys'
  SHA-256 fingerprints as `pending_host_key`, the web client shows them, and `ConfirmHostKey {daemon,
  fingerprint}` writes `<data_dir>/provisioning/<id>/known_hosts` containing exactly that key. Every ssh run
  uses `StrictHostKeyChecking=yes -o UserKnownHostsFile=<that file> -o GlobalKnownHostsFile=/dev/null`, so an
  unknown or changed key is refused by ssh itself and mapped to `SshFailure::HostKeyUnknown` or `HostKeyChanged` (`ssh/classify.rs`). Re-pinning is the same confirm call with a new fingerprint and is audited.
- **Why**: FR-013 and 489 FR-010: nothing is pinned before the owner confirms, and the check is ssh's own, not
  ours.
- **Rejected**: `StrictHostKeyChecking=accept-new` (auto-accepts, forbidden); reusing the orchestrator user's
  `~/.ssh/known_hosts` (shared across daemons, writable by other tools); an owner-pasted known-hosts entry (the
  clarification says it is not needed).
- **Verify**: `ssh-keyscan` is present wherever `ssh` is (openssh-clients); the container kind needs no pin
  (loopback to a container the orchestrator created, key generated per daemon).

## D9 Web client shape

- **Chosen**: extend Settings > Daemons: `ProvisionedDaemons.tsx` (list rows with state, step, actions) and
  `AddDaemonDialog.tsx` on `AppDialog` with per-kind field groups from `ChoiceGroup`, `SecretInput` (never used for
  keys: keys are generated) and `CopyField` (the public key to authorize). One new shared component,
  `StepProgress.tsx`, in `apps/client/src/components/`. Hidden for non-owners by the role the client already
  reads for `EnrollmentTokens.tsx`.
- **Why**: the daemons view and its confirmations already live there; Principle VIII asks for promotion into
  the shared library.
- **Rejected**: a new top-level route (more navigation for a settings task); a feature-local progress list.

## D10 Version check and Replace

- **Chosen**: the orchestrator-supported version is its protocol range (`orchestrator/announce.rs` accepts a
  compatible range). The link outcome is reported to the supervisor through a NEW `LinkOutcomeSink` the link
  listener calls with `(daemon_id, Accepted | Refused{reason: VersionMismatch, announced_version})`.
  `VersionMismatch` fails the attempt at `VersionCheck` and the row shows both versions. A running daemon whose
  record version falls outside the range after an orchestrator upgrade stays linked only if accepted, otherwise
  shown offline with both versions. `Replace` (stop, copy the new build, start) is offered only when the
  daemon runs no sessions; sessions are never ended to resolve a mismatch (FR-007a).
- **Verify**: what the link listener keeps of a refused announcement (`registry.claim_failed`); if it keeps
  nothing, the listener passes the announced `protocol_version` to the sink.
- **Rejected**: comparing a build id string (the announcement has none; adding one changes the link format
  for a display need).

## D11 Container kind

- **Chosen**: `container.rs` drives `sandbox::cli::CliRuntime` (docker or podman CLI via `sandbox/exec.rs`
  adapters) with `ImageChoice` (basic image, user reference, or archive file uploaded earlier), the
  `SandboxProfile` limits (CPU, memory, process count, storage; applied on every start), and a published
  loopback SSH port stored on the row. It maps the container to the orchestrator through the advertise URL
  (default `host.containers.internal` / `host.docker.internal` with an explicit `--add-host` when needed).
  The released daemon image is not offered or defaulted (FR-012; `sandbox::basic_image` already carries the
  rule). Archive upload is an owner-authenticated streaming `PUT` on the orchestrator's HTTP listener
  (`auth_http.rs` family), size-capped, written owner-only; the WebSocket stays JSON.
- **Unavailable**: no `docker` or `podman` on the orchestrator host (`detect` of the `ContainerRuntime` trait, implemented by `CliRuntime`), or running
  in the chart's distroless image: kind not offered (FR-024).
- **Rejected**: a Docker socket mount in the chart (hands the orchestrator root on the node); uploading the
  archive over the JSON WebSocket (base64 inflation and one huge frame).

## D12 Credential shares and AI CLI sign-ins (FR-016)

- **Chosen**: `KindSettings::{Container,Pod}` carry `ai_clis: AiCliSelection` and `credential_shares:
  Vec<CredentialShare>` (container, 806 FR-013) or `allowed_secrets: Vec<KubeCredential>` (pod, 686 FR-008). With
  none allowed nothing is mounted or created. AI CLI sign-ins use the same `provision/login.rs` flow over the
  target's state directory. Orchestrator-owned secret settings stay out of scope.
- **Why**: unchanged semantics are the clarification's answer; the code in `kube/credentials.rs`,
  `sandbox` shares and `provision/login.rs` is reused.
- **Rejected**: mounting the orchestrator's GitHub tokens into daemons (the work-order path of #2126 already
  hands per-task tokens over the link).

## D13 Stop, remove, leftovers

- **Chosen**: stop ends the daemon process (container stop, `kill` of the recorded pid over ssh, pod delete
  with PVC kept) and keeps worktrees (FR-020). Remove runs per kind: container remove plus its volume; SSH host
  removes the build, state dir and the key line it installed in `authorized_keys` (identified by a marker
  comment) and tells the owner to revoke a hand-authorized key; pod deletes pod, PVC and secrets labeled with
  the daemon (`kube/names.rs is_ours`, UID preconditions as `kube/lifecycle.rs`). The registry record is always
  removed and the certificate revoked through `EnrollmentService::revoke_daemon`; unreachable targets produce a
  named `Leftovers` list in the reply and the audit detail (FR-021).
- **Rejected**: blocking remove on an unreachable target (the spec says the record goes anyway).

## D14 Capabilities and gating

- **Chosen**: `ListProvisioners` answers per kind `{offered, reason}`. Container: runtime detected and SQL
  store present. SSH host: `ssh` present and SQL store present. Pod: chart value `provisioner.enabled`
  (env `MICOLD_PROVISION_POD_NAMESPACE` set) and ServiceAccount token readable. The web client renders only
  offered kinds, and the API refuses an unoffered kind with the reason.
- **Rejected**: a feature flag in the client build (gating must be server-truth, FR-024).

## D15 What happens to `kube::start` for the pod kind

- **Chosen**: keep `kube/start.rs` phases that create and wait on objects (secrets, PVC, pod, wait `Running`,
  drift handling, `kube/clone.rs` clone) and adapt them to the trimmed `Cluster` port: `namespace_exists` and
  `access_review` calls go (a missing right comes back as `Forbidden` and is classified `RbacDenied`);
  `events` use goes (conditions and PVC phase classify scheduling and storage failures); `port_forward` is
  replaced by reading `pod_ip` (NEW field of `PodStatusView`) and the shared sequence. Its client-side
  connect and relay part is deleted. `start_tests.rs` and `kube::fake::FakeCluster` change with the trait in
  the same task, test first. `Cluster::replace` on Secrets is kept for credential drift, so the Role grants
  `update` on `secrets` only (chart.md); pods and PVCs get no `update`.
- **Clone (FR-016a)**: after the pod is `Running` and before `Copy`, a `Clone` step runs `kube/clone.rs`
  (over SSH to the pod) with a push/pull credential only from `allowed_secrets`; failure cause `CloneFailed`.
- **Rejected**: forking a second start module for the pod kind (duplicates 956 lines); leaving the trait as is
  (needs rights FR-018 forbids).

## D16 FR-025: no client-side provisioning

- **Chosen**: the iced client crates are gone (#2048); `micold-core`'s `provision`, `ssh`, `kube`, `sandbox`
  modules remain a library used only by the orchestrator. A script test `scripts/tests/no-client-provisioning.test.sh`
  (NEW, in `mise run gate`) fails when `apps/client` or `packages/protocol` source references `ssh`, `docker`,
  `podman`, `kubectl`, `kubeconfig` spawn or file access, or when any crate other than `micold-daemon` and
  `micold-core` depends on `micold-core`'s provisioning modules. The web client only calls the API.
- **Rejected**: deleting `micold-core::provision` from core (the orchestrator crate depends on it and its
  tests and fakes live there).
