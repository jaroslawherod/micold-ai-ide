# #2794 autopilot notes

## M1 built (branch `claude/project-thread-cojun9`)

- `micold-core::daemon_instance::workload` (new, pure): `deployment(pod, instance, replicas)` wraps
  the `pod::build` pod into a Deployment (1 replica, `Recreate`, `revisionHistoryLimit` 2, selector
  `micold.dev/instance`); `observe(generation, replicas, status) -> Workload {replicas, ready,
  stalled}` (ready = observedGeneration caught up, updated and ready replicas, no extra old pod;
  stalled = `Progressing=False/ProgressDeadlineExceeded`).
- `reconcile::plan`: `Action::Create` -> `ApplyWorkload {settings, pvc, replicas}` (only when no
  Deployment exists); new `ScaleWorkload {replicas}` (suspend 0, resume 1, a merge patch);
  `DeletePod` -> `DeleteBarePod` (migration only). No delete-and-retry loop: a failing pod is
  `Starting` with its reason (`CrashLoop`, `ImagePull`; stalled without a pod reason ->
  `Unschedulable`) and is never `Failed` by the listener. `attempts` now counts apply errors only
  (executor, backoff `retry::backoff`). `Observed` gained `workload`, `pod_name`, `bare_pod`.
- Status: `workloadName` (set on apply, carried); `podName` = the current pod's name (None when
  suspended). CRD regenerated.
- Migration choice: the bare pod (`micold-<id>` with the instance label; a Deployment's pods carry a
  suffix) is deleted **before** the Deployment is applied: while it exists, terminating included,
  the pass only deletes it (once) and requeues; the Deployment is applied in a later pass once it is
  gone. Never two pods with one daemon identity or on one RWO claim; costs one restart. Claim reused; Secrets re-made as #2689's
  repair did (new token only if not enrolled).
- `Cluster` port: `ObjectKind::Deployment` (`apis/apps/v1`, `deployments`), `patch` (JSON merge
  patch), `ObjectView.generation` and `.replicas`. `FakeCluster` plays the Deployment controller
  (pods `<deployment>-rs-<n>`, made without a logged call; status counts them).
- Delete: `DeleteOwned` deletes the Deployment explicitly (owner ref also set) plus any bare pod;
  the finalizer waits until no workload, pod, bare pod, Secret (or claim) is left.
- Chart: listener Role gains `apps/deployments` get/list/watch/create/patch/delete; pods are
  get/list/watch/delete, never create (delete: the bare pod of a migrating or removed M7 instance;
  CI run 156681338216 B4 showed the migration stuck on a forbidden delete); orchestrator Role unchanged. `scripts/tests/chart-listener.test.sh` checks it.
- e2e `scripts/e2e-kind-listener.sh`: B1 (after A4), B2 and B3 (after A7), B4 (after A8); A2 checks
  the listener cannot create pods (and may delete them, for M7); A7 counts live (non-terminating) pods; delete loops wait
  for the Deployment too. Not run (no kind here): first CI run of the listener shard is the proof.
- Docs: `docs/user-guide/daemon-templates.md` (upgrade note, watching it).
- Open check (spec): nothing addresses a daemon by pod name. The crd backend's `target_ref` is the
  instance name (= Deployment name), display only; pod backend unchanged.

## Deviations from the spec

- `ApplyWorkload` carries `pvc` too, and is a create (POST) not server-side apply; replica changes
  are a separate `ScaleWorkload` merge patch, so suspend needs no template or token.
- Pending-with-reason after an apply error now increments `attempts` (it was kept as is).

## Handover for M2

- Template hash: put `micold.dev/template-hash` on `spec.template.metadata.annotations` in
  `workload::deployment`. Beware: the enrol init container exists only when the token endpoint
  grants a token, so re-applying a running instance's template with `AlreadyEnrolled` changes the
  pod spec; hash the template inputs, not the built pod, and patch `spec.template` only when the
  hash differs (`Cluster::patch` merge patch replaces arrays whole; object keys that disappear must
  be nulled, or switch to server-side apply with a field manager).
- `Workload.ready` already compares `observedGeneration` with `metadata.generation`, which an
  `Updating` phase needs. Add `watch` on `daemontemplates` to the Role.
- #2792 (branch `claude/project-thread-x823v5`) edits `reconcile.rs`/`spec.rs` tests: merge main and
  expect conflicts in the test helpers `observed()`/`status()` of `reconcile.rs` only.

## M2 built (branch `claude/project-thread-cojun9`)

- Hash: `workload::template_hash(settings, env)` = sha256 (16 hex) of `settings_for`'s output minus
  `storage_size`/`storage_class`, the template `env` and `POD_BUILDER_VERSION` (a manual constant,
  bump when `pod::build`/`deployment` output changes). On the pod template as
  `micold.dev/template-hash`; status `templateHash` + `templateGeneration`. Serialised settings, so
  #2792's requests/limits fields enter the hash without code change (one rollout when it lands).
- `reconcile::plan`: `ApplyWorkload` carries `hash`; new `UpdateWorkload {settings, hash}` when the
  Deployment's hash differs from the template's (an M1 Deployment, no hash, rolls once). Phase
  `Updating` until the workload is ready; pod failure reasons kept. Pacing: `Observed.others_rolling`
  (siblings `Creating`/`Starting`/`Updating` without `RolloutPending`) >= `rolloutConcurrency` ->
  `Updating/RolloutPending`; a failed rollout stays in flight, so it holds the queue. Missing or
  invalid template: no rollout. Storage: `Observed.claim` (claim's requested size and class) vs the
  template -> `Reason::StorageDrift` with a message naming both; className drift only when the
  template names one.
- Executor: `ObjectView.spec` (new, the object's spec) gives the Deployment's hash and the claim's
  storage. Update = Secrets re-made as for apply, then `workload::template_patch` (merge patch of
  `spec.template`, nulling keys the new template lacks). Statuses written in a pass feed later
  instances of the same pass (pacing within one pass). A failed update stays `Updating` with the
  reason (`apply_failed`), carrying workload/template fields.
- Watch: `store::templates_api`; `listener::serve` runs an instance and a template watcher, either
  wakes a pass. Listener Role already had `watch` on daemontemplates (no RBAC change).
- CRD/chart: template `rolloutConcurrency` (default 1, min 1; CRD, values, schema, template), status
  `templateHash`, phase `Updating`, reasons `RolloutPending`/`StorageDrift`. Template image already
  renders from `daemons.image`; chart test checks it plus `rolloutConcurrency` and the template watch.
- FakeCluster: the Deployment controller replaces pods whose spec/annotations differ from the
  template (Recreate).
- e2e (after B2, before B3): B7 listener restart -> same pod uid and hash; B5 patch template cpu
  300 -> pod replaced (never two live), 300m request, same claim, daemon running, A4 project/session
  in the snapshot, repo on the volume; B9 storage 2Gi -> `Ready/StorageDrift`, same pod, claim 1Gi,
  then back; B8 second daemon, cpu 350 -> never both busy, both on the new hash; B6 tag the daemon
  image `:e2e-b6`, `kind load`, `helm upgrade` with template image empty and `daemons.image` -> pod
  runs it; then the release's values are restored (one more rollout). Not run here (no kind).
- Tests: core `daemon_instance` (reconcile, workload), CRD test, daemon `listener_reconcile` (+5),
  `crd_provisioner`, `provisioning_cluster_rest`, `main kube_adapters`, listener lib; clippy
  core+daemon `-D warnings`; `cargo check --workspace --tests`.

## M2 deviations and review notes

- `POD_BUILDER_VERSION` is a manual constant, not the package version: a Micold upgrade that
  changes no pod input rolls nothing (B7 holds across upgrades); the image change rolls via B6's
  path. Bump the constant when the pod builder's output changes.
- No server-side apply: update is a merge patch of `spec.template` computed against the current
  spec (`template_patch`); replicas/selector/strategy untouched.
- `Creating`/`Starting` siblings count against `rolloutConcurrency` (B8's "never both not-ready"),
  so an instance stuck crash-looping outside a rollout also holds the queue.
- #2792 conflicts expected in: reconcile/workload test templates (`cpuMilli` JSON), e2e B5/B8
  `listener_template_patch` (`roles.coordinator.cpuMilli`) and their `requests.cpu` checks.
