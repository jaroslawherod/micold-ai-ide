# Research: Persistent local kind stack

## R1 Where state lives on the host
- **Decision**: one host dir bind-mounted via kind `extraMounts` at `/var/micold-local`; chart uses `hostPath` subdirectories.
- **Rationale**: kind's default `local-path` PVCs live inside the node container and die with the cluster (US2). `extraMounts` is kind's documented way to expose a host path; `hostPath` is valid on a single node.
- **Alternatives**: PVCs on local-path with the provisioner's dir mounted from host (provisioner names dirs by PVC UID, new on every recreate, so data is orphaned); a named container volume (not visible/removable by the user, runtime specific).

## R2 Opt-in chart value
- **Decision**: `hostData.path` (empty default); only `ci/local.yaml` sets it.
- **Rationale**: FR-011; one value switches all three volume owners consistently.
- **Alternatives**: per-component `existingClaim` with static PVs (more objects, still needs the mount).

## R3 Permissions without sudo
- **Decision**: script pre-creates subdirectories mode 0777 under a 0700 parent; `hostPath type: Directory`; reset falls back to removing via a container of the already-pulled node image.
- **Rationale**: on rootful docker files are written as UIDs 70/65532 and the host user cannot delete them; a container's root can. On rootless podman container root is the host user, so plain `rm` works. fsGroup does not apply to hostPath.
- **Alternatives**: chown init containers (need root in pod, conflicts with restricted security contexts); `sudo rm` (violates FR-015).

## R4 Single-run guard (FR-014)
- **Decision**: `mkdir` lock dir in the data dir with a PID file; stale when the PID is dead.
- **Rationale**: atomic on every POSIX fs, works on macOS (no `flock`), lives next to what it guards.
- **Alternatives**: `flock` (absent on macOS); probing ports (already done, but does not cover the build phase).

## R5 Stopped node after reboot
- **Decision**: `$RT start micold-local-control-plane`, wait for node Ready; on failure advise `local-stack-down` (data survives, US2).
- **Rationale**: kind does not restart nodes itself on podman; docker uses restart policy but may race.

## R6 Detecting a cluster without the mount
- **Decision**: inspect the node container's mounts for destination `/var/micold-local` and matching source.
- **Rationale**: kubelet cannot tell; the runtime can. Also catches a changed data dir.

## R7 Seed overwrote the catalog
- **Decision**: write `projects.json`/`daemon.toml` only when absent.
- **Rationale**: the init container runs on every pod start; with a persistent dir it would erase user projects.

## R8 Postgres version compatibility
- **Decision**: no automatic migration; a failing Postgres pod surfaces through the existing helm failure diagnostics; docs point to `local-stack-reset`.
- **Rationale**: spec Out of Scope; PGDATA is versioned (`/var/lib/postgresql/18/docker`), so a major bump fails loudly rather than corrupting.

No dependency added or bumped; existing pins unchanged.
