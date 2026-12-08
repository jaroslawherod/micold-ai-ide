# Contract: the Provisioner trait and the start sequence

Code: `crates/micold-daemon/src/orchestrator/provisioning/mod.rs` (trait, `Supervisor`), one file per kind.
Pure types: `micold_core::orchestrator::provisioning`.

## Trait (FR-001)

```rust
pub trait Provisioner: Send + Sync {
    fn kind(&self) -> ProvisionKind;                       // Container | Ssh | Kubernetes
    fn availability(&self) -> Availability;                // Offered | Unavailable(reason)
    fn validate(&self, settings: &KindSettings) -> Result<(), Vec<FieldError>>;
    fn create(&self, d: &ProvisionedDaemon) -> BoxFuture<'_, Result<Prepared, ProvisionFailure>>;
    fn start(&self, run: StartRun) -> BoxFuture<'_, Result<Started, ProvisionFailure>>;
    fn stop(&self, d: &ProvisionedDaemon) -> BoxFuture<'_, Result<(), ProvisionFailure>>;
    fn remove(&self, d: &ProvisionedDaemon) -> BoxFuture<'_, Result<Leftovers, ProvisionFailure>>;
    fn state(&self, d: &ProvisionedDaemon) -> BoxFuture<'_, TargetState>;   // Present | Absent | Unknown
}
```

`create` allocates what exists before the first start (an SSH key pair; nothing for container and pod).
`StartRun` carries the daemon, a `CancelToken`, the `EventSink` (progress), a NEW `EnrollmentMinter` that
`StartLinked` calls to get `EnrollmentGrant { url, enroll_url, ca_sha256, token }` (the token a single-use secret), and a handle to
append to the persisted ledger. The `Supervisor` is the only caller; it does authorization-free work (the
API layer already authorized) and is the only place that writes state, audit and progress, which is what
makes FR-002 true for every kind.

## Start sequence (all kinds)

1. Supervisor: CAS `state -> Starting`, open the attempt row. The enrollment token is minted later, at
   `StartLinked`, so a slow copy cannot outlive it.
2. Kind prelude, each step emitting `ProvisionEvent::Entered(step)`:
   - Container: `Acquire` (image), `CreateContainer` (limits, loopback SSH port, advertise host mapping).
   - SSH host: pinned-key check (refuse before any connection when `pinned_fingerprint` is null).
   - Pod: `Acquire` is the pod's image pull; create Secrets, PVC, pod; wait `Running`; read `pod_ip`; `Clone` step (FR-016a, `kube/clone.rs`, credential only from
     `allowed_secrets`, failure cause `CloneFailed`).
3. Shared (`micold_core::provision`): `Reach`, `Probe` (platform known or fail naming it before any copy),
   `Copy`, `InstallAiClis` (app-owned targets only), then **`StartLinked`** (new): write `daemon.toml` and the
   token file, start the daemon detached, record its pid in the state directory.
4. **`AwaitLink`** (new step label "waiting for the daemon to link"): wait up to `StepBounds.start` for the
   `LinkOutcomeSink` to report the daemon id. `Accepted` then `VersionCheck` passes and state `Running`;
   `Refused(VersionMismatch)` fails at `VersionCheck` with both versions.
5. Any failure or cancel: `rollback(ledger)` deletes everything this attempt created (container, state
   directory it created, pod, PVC, secrets), revokes the unused token, writes `Failed {step, cause, elapsed}`
   (FR-009). A failure that cannot be rolled back lists the leftovers in the failure.

Bounds: `StepBounds::container()` for container and pod; `StepBounds::user_host(connect_deadline)` for an SSH
host (copy unbounded with progress). The orchestrator's own bound on the whole attempt is the sum.

## Per kind

| | Container | SSH host | Kubernetes pod |
|---|---|---|---|
| Runtime adapter | `sandbox::cli::CliRuntime` (docker/podman) | `ssh::system::SystemSsh` | `provisioning/cluster_rest.rs` (`kube::Cluster` over `ureq`) |
| Reach | `127.0.0.1:<published port>`, generated key | `Reach::UserConfig`-style target built from settings, key file, pinned `known_hosts` | `<pod_ip>:22`, key in the pod's access Secret |
| Ownership | `AppOwned` | `UserHost` (nothing installed, only the build and state) | `AppOwned` |
| Advertise URL | `[provisioning] advertise_url` or the runtime's host alias | required `advertise_url` or the public URL | the chart's in-cluster Service URL (FR-015) |
| Stop | stop container, keep volume | kill recorded pid | delete pod, keep PVC |
| Remove | remove container and volume | delete build, state dir; tell the owner to revoke the key | delete pod, PVC, Secrets (labeled, UID precondition) |
| Unavailable when | no docker/podman, or no SQL store | no `ssh`, or no SQL store | chart provisioner off, no ServiceAccount token, no SQL store |

## Concurrency and isolation (FR-010, FR-011)

One task per daemon. The slot map's mutex is held only to insert or remove an entry. Target calls run in the
daemon's task or in `spawn_blocking` for the blocking adapters. A panic or failure in one task is caught at the
task boundary, recorded as that daemon's failure, and touches no other row.

## Restart

`Supervisor::restore` runs at orchestrator start: rows in `Starting` become `Failed {cause: interrupted}`
with their ledger intact; rows in `Stopping`/`Removing` resume their operation. Rows in `Running` are left
alone and not touched on the target: the daemon re-links by itself with its certificate (FR-022, SC-007).

## Errors

`ProvisionFailure { step, cause, output }` is the existing type (`provision/failure.rs`) with new causes
`HostKeyNotConfirmed`, `HostKeyChanged` (existing ssh cause), `LinkRefused(VersionMismatch)`, `LinkTimeout`,
`RbacDenied { verb, resource }`, `QuotaExceeded`, `StorageClassMissing`, `CloneFailed`, `NameClash` (a cluster object
without our labels: never adopted, FR edge). Texts name the cause and never contain a secret.
