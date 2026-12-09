# Research: orchestrator enrolls managed daemons (#1731)

## R1 Where provisioning runs
**Decision**: orchestrator process, adapters over the existing `micold_core` libraries (FR-010). **Rejected**: new client-side orchestration (the client is retired); a second delivery implementation (duplicates #1526-#1528).

## R2 Placement delivery per kind
**Decision**: host: write `daemon.toml` and `secrets/enroll.token` locally (0600); SSH: `ssh::provision` with `ProvisionTarget.config = ConfigDelivery{config, secrets}` (hash-based upload exists); container: NEW deliver-only function in `sandbox` that copies the config and token into the running container through the runtime (no start, no install); pod: NEW deliver-only function in `kube` that applies the ConfigMap and a token Secret (`kube::manifest::{config_map,secret}`) to the Owner's existing namespace, without calling `kube::start` (it starts a pod). Core's `ConfigDelivery` is documented as `None` for containers and pods, so it is reused for host and SSH only. In a pod the Owner's prepared pod spec mounts the token Secret read-only at a path separate from a writable identity volume; the daemon reads the token from the Secret mount and writes `key_file`/`cert_file` (0600) to the writable identity volume. A read-only Secret file cannot be deleted by the daemon, so FR-013's removal in a pod means the orchestrator deletes the token Secret object on first `Enrolled` (pod kind only; tested with the kube fake). Files are 0600 (FR-005): Secret `defaultMode` 0600. **Rejected**: env var for the token (leaks to sessions and `/proc`); putting the token in `daemon.toml` (violates the by-path rule, FR-003). The existing `ConfigDelivery` code paths have no caller today: tasks must first prove each still works against its fake.

## R3 Hiding key and token from sessions (FR-004)
Finding: in a container or pod the daemon and its sessions share one uid (`runAsUser: IMAGE_USER_UID` in `kube/manifest.rs`, `--user` in `sandbox/dialect`), so file mode cannot hide a file. The pod drops all capabilities and uses RuntimeDefault seccomp, which normally blocks `unshare`/`mount`. **Decision**: the session child is spawned (`crates/micold-core/src/spawn.rs`) with a Landlock ruleset denying the identity directory (the single path `[orchestrator]` names for key and token); Landlock needs no capability. Where Landlock is unavailable the session start is refused, not run unprotected. The test drives it: red probe first. **Rejected**: private mount namespace (blocked by the pod's seccomp and dropped capabilities); second uid (needs root or a privileged helper in every image); an in-memory-only key (link needs `key_file`). **Risk**: if Landlock is blocked by the seccomp profile or kernel, the spike's probe shows it first; the fallback is a manifest change (identity held by a separate container), recorded in plan Complexity Tracking, and an escalation.

## R4 Spent token removal and start-up enrollment (FR-013)
**Decision**: at start, if no identity and `enrollment_token_file` set, call `enroll::enroll` in-process, remove the token file after success only; failure keeps the daemon running and surfaces the reason on the daemon's status. **Rejected**: keep `micold-daemon enroll` as the only path (SC-004 needs zero manual steps); remove the file before the call (loses the token on a transient failure).

## R5 One live token per daemon id (FR-011)
**Decision**: `provision` revokes any pending token bound to the id and creates the new one in one store transaction, serialised per id; an enrolled id is refused with `daemon_enrolled` (create already does). **Rejected**: "replace identity" (out of scope, clarification).

## R6 Enrollment state without storage (FR-006, FR-012)
**Decision**: derive from token rows bound to the id (pending, expired, revoked), the registry (enrolled), a refused-reason recorded on the token row at a refused enroll (Assumptions allow this), and a bounded in-memory delivery-attempt map (delivery failed). **Rejected**: a managed-daemon table (spec says none); polling the placement.

## R7 Client surface
**Decision**: a `provision_daemon` request on the existing client API with a reply that omits the token; the token never reaches the browser. Pending daemons appear as rows from token state. **Rejected**: reusing `create_enrollment_token` (would return the secret to the browser).
