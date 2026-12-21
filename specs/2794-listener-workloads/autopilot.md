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
  suffix) is deleted **before** the Deployment is applied, in the same pass: never two pods with one
  daemon identity or on one RWO claim; costs one restart. Claim reused; Secrets re-made as #2689's
  repair did (new token only if not enrolled).
- `Cluster` port: `ObjectKind::Deployment` (`apis/apps/v1`, `deployments`), `patch` (JSON merge
  patch), `ObjectView.generation` and `.replicas`. `FakeCluster` plays the Deployment controller
  (pods `<deployment>-rs-<n>`, made without a logged call; status counts them).
- Delete: `DeleteOwned` deletes the Deployment explicitly (owner ref also set) plus any bare pod;
  the finalizer waits until no workload, pod, bare pod, Secret (or claim) is left.
- Chart: listener Role gains `apps/deployments` get/list/watch/create/patch/delete; pods are
  get/list/watch only; orchestrator Role unchanged. `scripts/tests/chart-listener.test.sh` checks it.
- e2e `scripts/e2e-kind-listener.sh`: B1 (after A4), B2 and B3 (after A7), B4 (after A8); A2 checks
  the listener cannot create/delete pods; A7 counts live (non-terminating) pods; delete loops wait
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
