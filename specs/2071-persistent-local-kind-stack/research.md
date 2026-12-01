# Research: Persistent local kind stack

## R1 Where state lives on the host
- **Decision**: one host dir bind-mounted via kind `extraMounts` at `/var/micold-local`; chart uses `hostPath` subdirectories.
- **Rationale**: kind's default `local-path` PVCs live inside the node container and die with the cluster (US2). `extraMounts` is kind's documented way to expose a host path; `hostPath` is valid on a single node.
- **Alternatives**: PVCs on local-path with the provisioner's dir mounted from host (provisioner names dirs by PVC UID, new on every recreate, so data is orphaned); a named container volume (not visible/removable by the user, runtime specific).

## R2 Opt-in chart value
- **Decision**: `hostData.path` (empty default); only `ci/local.yaml` sets it.
- **Rationale**: FR-011; one value switches all three volume owners consistently.
- **Alternatives**: per-component `existingClaim` with static PVs (more objects, still needs the mount).

## R3 Permissions without sudo, and SELinux
- **Decision**: script pre-creates subdirectories mode 0777 under a 0700 parent; `hostPath type: Directory`; reset always removes the container-written subdirectories through `$RT run --rm` of the already-pulled node image, then removes the rest from the host. The kind extraMount sets `selinuxRelabel: true`.
- **Rationale**: files are written as pod UIDs 70/65532. On rootful docker those are foreign host UIDs; on rootless podman they map to subordinate UIDs, not the host user. A host `rm` fails on both, while the container's root (real root, or the host user mapped to root in the user namespace) can remove them. On SELinux-enforcing hosts (Fedora, RHEL) a bind mount without relabelling is denied to the node container; `selinuxRelabel: true` makes kind add `:z`. fsGroup does not apply to hostPath.
- **Alternatives**: chown init containers (need root in pod, conflicts with restricted security contexts); `sudo rm` (violates FR-015); `podman unshare rm` (podman only).

## R4 Single-run guard (FR-014)
- **Decision**: `flock -n` on the fixed per-cluster path `${XDG_RUNTIME_DIR:-/tmp}/micold-local.lock` (outside the data dir, never unlinked; background children close fd 9), held on an fd for the script's lifetime.
- **Rationale**: the kernel releases the lock on exit or crash, so no stale-lock detection or takeover is needed; util-linux `flock` is on every Linux host and the project is Linux only (CI decision #1897).
- **Alternatives**: a `mkdir` lock dir with a PID file and stale takeover (rejected after plan review rounds 1-3: every takeover variant, `rm -rf` or `mv`, let a late contender steal a fresh lock); probing ports (does not cover the build phase).

## R5 Stopped node after reboot
- **Decision**: `$RT start micold-local-control-plane`, wait for node Ready; on failure advise `local-stack-down` (data survives, US2).
- **Rationale**: kind does not restart nodes itself on podman; docker uses restart policy but may race.

## R6 Detecting a cluster without the mount
- **Decision**: inspect the node container's mounts for destination `/var/micold-local` and a source equal to the data dir canonicalised with `cd "$dir" && pwd -P` (the same canonical path is written into the kind config).
- **Rationale**: kubelet cannot tell; the runtime can. Also catches a changed data dir.

## R7 Seed overwrote the catalog
- **Decision**: write `projects.json` only when absent; regenerate `daemon.toml` on every start.
- **Rationale**: the init container runs on every pod start; with a persistent dir it would erase user projects. `daemon.toml` holds config only and must follow chart changes.

## R8 Postgres version compatibility
- **Decision**: no automatic migration; a failing Postgres pod surfaces through the existing helm failure diagnostics; docs point to `local-stack-reset`.
- **Rationale**: spec Out of Scope; PGDATA is versioned (`/var/lib/postgresql/18/docker`), so a major bump fails loudly rather than corrupting.

No dependency added or bumped; existing pins unchanged.
