# Contract: the Provisioner trait and the pod start sequence

Code: `crates/micold-daemon/src/orchestrator/provisioning/mod.rs` (trait, `Supervisor`), `pod.rs` (the pod
implementation), `cluster_rest.rs` (REST adapter), `fake.rs` (test double). Pure types:
`micold_core::orchestrator::provisioning`. Nothing here imports `micold_core::{sandbox,ssh,provision,kube}`
(FR-026).

## Trait (FR-001)

```rust
pub trait Provisioner: Send + Sync {
    fn kind(&self) -> ProvisionKind;                       // Kubernetes
    fn availability(&self) -> Availability;                // Offered | Unavailable(reason)
    fn validate(&self, settings: &KindSettings) -> Result<(), Vec<FieldError>>;
    fn create(&self, d: &ProvisionedDaemon) -> BoxFuture<'_, Result<Prepared, ProvisionFailure>>;
    fn start(&self, run: StartRun) -> BoxFuture<'_, Result<Started, ProvisionFailure>>;
    fn stop(&self, d: &ProvisionedDaemon) -> BoxFuture<'_, Result<(), ProvisionFailure>>;
    fn remove(&self, d: &ProvisionedDaemon) -> BoxFuture<'_, Result<Leftovers, ProvisionFailure>>;
    fn state(&self, d: &ProvisionedDaemon) -> BoxFuture<'_, TargetState>;   // Present | Absent | Unknown
}
```

`StartRun` carries the daemon, a `CancelToken`, the `EventSink` (progress), an `EnrollmentMinter` that returns
`EnrollmentGrant { url, enroll_url, ca_sha256, token }` (the token a single-use secret) and a handle to append
to the persisted ledger. The `Supervisor` is the only caller; it is the only place that writes state, audit and
progress, which makes FR-002 true. The trait stays because tests need a second implementation
(`FakeProvisioner`); there is one production implementation.

## Start sequence (FR-007)

1. Supervisor: CAS `state -> Starting`, open the attempt row. The enrollment token is minted at
   `CreateSecrets`, so a slow earlier step cannot outlive it.
2. `CreateSecrets`: the config Secret (`daemon.toml`, `[orchestrator]` keys) and the enroll Secret (token),
   plus only the Secrets the owner allowed (FR-016). `CreateVolume`: the PVC. `CreatePod`: pod with `seed` and `enroll`
   init containers, optional `clone` init container (FR-016a, git credential only from allowed Secrets), main
   container. Every created object is appended to the ledger as it is created. A name clash with an object
   lacking our labels fails `NameClash`; it is never adopted.
3. `AwaitPod`: wait for the pod to run, classifying scheduling, quota and storage-class failures from pod
   conditions and PVC phase.
4. `AwaitLink`: wait up to `StepBounds.start` for the `LinkOutcomeSink` to report the daemon id. `Accepted`
   then `VersionCheck` passes and state `Running`; `Refused(VersionMismatch)` fails at `VersionCheck` with both
   versions.
5. Any failure or cancel: `rollback(ledger)` deletes what this attempt created (pod, PVC, Secrets), revokes
   the unused token (on success the enroll Secret is deleted once `AwaitLink` passes), writes `Failed {step, cause, elapsed}` (FR-009). A failure that cannot be rolled back lists
   the leftovers in the failure.

## Pod kind

| | Kubernetes pod |
|---|---|
| Adapter | `provisioning/cluster_rest.rs` (`Cluster` port over `ureq`, ServiceAccount token read per call) |
| Advertise URL | the chart's in-cluster Service URL (`[provisioning] advertise_url`, FR-015) |
| Stop | delete pod, keep PVC |
| Remove | delete pod, PVC, Secrets by label, UID precondition |
| Unavailable when | chart provisioner off, no ServiceAccount token, or no SQL store |

## Concurrency and isolation (FR-010, FR-011)

One task per daemon. The slot map's mutex is held only to insert or remove an entry. Cluster calls run in the
daemon's task or `spawn_blocking`. A panic or failure in one task is caught at the task boundary, recorded as
that daemon's failure, and touches no other row.

## Restart

`Supervisor::restore` at orchestrator start: `Starting` rows become `Failed {cause: interrupted}` with their
ledger intact; `Stopping`/`Removing` rows resume. `Running` rows are left alone: the daemon re-links by itself
with its certificate (FR-022, SC-007).

## Errors

`ProvisionFailure { step, cause, output }` is defined in `micold_core::orchestrator::provisioning::failure`
with causes `LinkRefused(VersionMismatch)`, `LinkTimeout`, `RbacDenied { verb, resource }`, `QuotaExceeded`,
`StorageClassMissing`, `CloneFailed`, `NameClash`, `PodUnschedulable`, `Interrupted`, `Cancelled`. Texts name the
cause and never contain a secret.
