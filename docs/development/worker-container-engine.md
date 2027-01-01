# A container engine in worker pods (research)

Goal: a worker can create and use a [kind](https://kind.sigs.k8s.io/) cluster, which the gateway trial
(#3018) needs. Research of 2027-01-01; nothing is in the product yet. The [proof](#proof-3479) of the
same day ran it by hand-made pods and **does not trigger the stop rule**: kind works with a user
namespace, no `privileged` container and no host mount.

Marks: **[doc]** stated by the linked primary source, **[read]** read in the linked source code,
**[unverified]** our inference, **[proven]** seen in the proof.

## Today

A worker pod runs as UID 65532 with no capabilities, `allowPrivilegeEscalation: false`, a read-only
root filesystem and the `RuntimeDefault` seccomp profile. It has no user namespace of its own, no
`/dev/fuse` and no `/dev/net/tun`. No container engine can start there, rootless ones included: their
`newuidmap` helper is setuid, which `NoNewPrivs` disables.

## Recommendation

Run the worker pod in a **user namespace** (`hostUsers: false`) and add a **podman sidecar** that is
root inside that namespace. Never `privileged: true`. The agent container keeps its security context
and drives podman over a Unix socket in a shared `emptyDir` (`CONTAINER_HOST`). Off unless the
administrator allows it for a template **and** a person switches it on for the project.

No primary source shows kind working this way; the [proof](#proof-3479) does. If a later change needs
`privileged: true`, no user namespace or a writable host mount, stop and ask the owner.

The closest proven recipe is [Usernetes in Kubernetes][u7s] **[doc]**: Kubernetes nodes as pods with
`hostUsers: false`, all capabilities, unmasked `/proc`, unconfined seccomp and AppArmor, writable
cgroups, tested in CI on k3s. It is not kind and uses no podman.

## Proof (#3479)

`scripts/engine-proof/engine-proof.sh` creates the pod in the current kubectl context, runs
`kind create cluster` from an agent container with today's worker security context, and fails unless the
inner node, a probe pod and every system pod are Ready. `--without SETTING` removes one setting,
`--ablate` all of them in turn, `--minimize-caps` searches the capability list. The manually started
workflow `engine-proof.yml` runs it on a k3s node installed on a GitHub-hosted runner.

### Node prerequisites

- containerd 2.1 or later with a runtime handler that has `cgroup_writable = true` and
  `SystemdCgroup = true`, and a RuntimeClass `engine` for it (see the workflow).
- The proof's node also had the modules `overlay br_netfilter nf_tables ip_tables ip6_tables
  iptable_nat ip6table_nat` loaded and `fs.inotify.max_user_watches=524288`,
  `max_user_instances=512`.

### Versions

| Component | Version |
|---|---|
| Kubernetes (node) | v1.37.4+k3s1 |
| containerd | 2.3.8-k3s1 |
| runc | 1.6.0 |
| Kernel | 7.0.0-1020-azure, Ubuntu 24.04.5 |
| podman | 5.8.9 (service and remote client) |
| kind | 0.33.0, node image v1.37.0 (containerd 2.3.4) |

### Settings

SETTINGS_TABLE

### `/sys`, remote podman, cgroups

- The node provides nothing for `/sys`, and no `hostPath` is used. The pod's `/sys` is read-only and
  the sidecar cannot remount it, so the kernel refuses every new writable sysfs. Two workarounds are
  needed **[proven]**: `containers.conf` binds the sidecar's `/sys` into its containers (`sys.conf`),
  and an OCI runtime wrapper inside the kind node does the same for inner pods (`runc-sys.sh`).
  Without the second, `kube-proxy` never starts: the API server and a probe pod run, Services do not.
- Inner pods therefore see a read-only `/sys` of the sidecar's network namespace. An inner workload
  that writes `/sys` or reads its own interfaces there would not work.
- kind worked through a remote podman (`CONTAINER_HOST`) from the agent container. The wrapper is
  installed with `podman exec` after `kind create cluster`, so the product needs the same step (or a
  node image that ships it).
- Rootful podman in the user namespace is the choice. Rootless needs `/dev/fuse` and `/dev/net/tun`.
- **The agent container can create cgroups** once the pod has writable cgroups: its `/sys/fs/cgroup`
  belongs to UID 65532. The pod's limits still hold.

### Resources of one single-node cluster

| | |
|---|---|
| Memory, sidecar cgroup | 2.7 GiB peak with page cache, about 0.6 GiB anonymous |
| CPU | about 45 CPU-seconds to create, 60 to 90 millicores idle |
| Disk, `/var/lib/containers` | 3.0 GB |

## Findings

### Cluster and node requirements

| Requirement | Source |
|---|---|
| Linux 6.3 or later (idmapped tmpfs mounts) | [user namespaces][userns] **[doc]** |
| containerd 2.1 or later (user namespaces need 2.0, writable cgroups 2.1), or CRI-O | [userns][], [u7s][] **[doc]** |
| runc 1.2 or later, or crun 1.9 or later | [userns][] **[doc]** |
| Every pod volume's filesystem supports idmapped mounts (not NFS) | [userns][] **[doc]** |
| Kubernetes 1.36 or later: `hostUsers` and `procMount` are stable (beta and on by default from 1.33) | [userns][], [ProcMountType][procgate] **[doc]** |
| cgroup v2 with `cpu`, `memory` and `pids` delegated | [kind entrypoint][entry] **[read]** |
| Kernel modules for the inner network (`ip_tables`, `iptable_nat`, IPv6 twins, or nftables) and raised inotify limits | [kind rootless][kindrootless] **[doc]**, for a host; in a pod **[unverified]** |

### Why each setting is needed

- **User namespace.** Capabilities then act only inside it ([userns][] **[doc]**). Default ID range:
  65,536 per pod, so inner images with higher IDs fail.
- **Capabilities.** Mounting, creating namespaces and setting up the inner network need
  `CAP_SYS_ADMIN` and `CAP_NET_ADMIN`. [Usernetes][u7s] adds `ALL`; the smallest set is unknown.
- **`procMount: Unmasked`.** A nested container cannot mount `/proc` over a masked one. Kubernetes
  allows it only with `hostUsers: false` ([userns][] **[doc]**).
- **Seccomp.** containerd's default profile allows `mount`, `unshare` and `setns` to a container with
  `CAP_SYS_ADMIN`, but lists neither `pivot_root` nor `keyctl` ([seccomp_default.go][seccomp]
  **[read]**). That these block kind is **[unverified]**; a `Localhost` profile may replace `Unconfined`.
- **AppArmor.** containerd's default profile has `deny mount` ([template.go][apparmor] **[read]**).
- **Writable cgroups.** Unprivileged containers get `/sys/fs/cgroup` read-only, and the node's
  systemd cannot start. containerd needs a runtime handler with `cgroup_writable = true`
  ([config][ctrdcfg]), selected by a RuntimeClass ([u7s][] **[doc]**). The pod field for it,
  `cgroupOptions` ([KEP-5474][kep5474]), is alpha in 1.38; use it once it is beta.

### Podman and kind

- kind runs its node containers with `--privileged` ([provision.go][provision] **[read]**). In our pod
  that means every right the sidecar has, and no more.
- `CONTAINER_HOST` makes podman a remote client ([podman(1)][podman] **[doc]**). kind calls the
  `podman` program, so it should work from the agent container **[unverified]**.
- A root podman service reports `rootless: false`, so kind skips what it does for rootless hosts: the
  `KubeletInUserNamespace` feature gate (beta and on by default from 1.37,
  [gate][kubeletgate]), kube-proxy's conntrack settings and `/dev/fuse` ([kubeadm config][kubeadm],
  [util.go][podutil] **[read]**). A kind config file must supply them. The alternative, rootless
  podman inside the namespace, needs `newuidmap` and a sub-ID range within the 65,536. #3479 picks.
- The node picks its snapshotter itself and uses overlayfs in a user namespace when a test mount
  works ([entrypoint][entry] **[read]**), so `/dev/fuse` should not be needed **[unverified]**.
- The inner API server listens on the sidecar's loopback, which is the pod's, so `kubectl` in the
  agent container reaches it.
- The inner cluster's pod and service ranges must not overlap the outer cluster's. kind's defaults
  (`10.244.0.0/16`, `10.96.0.0/16`) are common outer ranges too.
- Pods with `hostUsers: false` *inside* the inner cluster are not expected to start
  ([kind#4326](https://github.com/kubernetes-sigs/kind/issues/4326) **[doc]**).

### Open risk: `/sys`

The kernel mounts a fresh writable sysfs in a user namespace only if one is already fully visible, and
a pod's `/sys` is read-only. [Usernetes][u7s] **[doc]** hits this for privileged pods of its inner
cluster and mounts a host-made sysfs instance by `hostPath`. A kind node is a privileged container
with its own network, so it may hit the same **[unverified]**. That `hostPath` is a further weakening;
a read-only one does not help. #3479 answers this first.

### Alternatives

| Option | Verdict |
|---|---|
| `privileged: true` sidecar or pod | Rejected: the agent is root on the node. |
| The node's container socket mounted into the pod | Rejected: same, and it reaches every other pod. |
| [gVisor](https://gvisor.dev/) (#3016) | Rootless podman works only with host networking and `vfs` storage ([gvisor#13944](https://github.com/google/gvisor/issues/13944) **[doc]**); kind is not mentioned. Not now. |
| Kata Containers | Strongest boundary, needs (nested) virtualization. Excluded by the owner, 2026-12-25 (#3014). |
| [Sysbox](https://github.com/nestybox/sysbox) | Runs kind in unprivileged pods with fewer pod settings. Needs its runtime installed on every node; its [install guide](https://github.com/nestybox/sysbox/blob/master/docs/user-guide/install-k8s.md) lists Kubernetes 1.28 to 1.35 **[doc]**. Fallback if #3479 stops. |
| A VM or remote podman host outside the cluster | No pod weakening, but a machine and its credential per worker. |
| No engine: a virtual or throwaway cluster handed to the worker | Smallest weakening, but not `kind create cluster`. Fallback. |

## Isolation: every weakened setting

"Sidecar" settings are usable by the agent too: whoever drives the socket is root in the sidecar.

| Setting | Where | Risk |
|---|---|---|
| `runAsUser: 0`, `runAsNonRoot: false` | sidecar | Root in the pod's namespace. Unprivileged on the node unless the kernel has a namespace escape. |
| Added capabilities (`ALL` to start) | sidecar | Opens kernel code that only privileged users reach (mount, netfilter, BPF-related paths): the usual source of local root exploits. |
| `allowPrivilegeEscalation: true` (forced by `SYS_ADMIN`) | sidecar | setuid programs work in the sidecar. |
| `procMount: Unmasked` | sidecar | Kernel information and `/proc/sys` of the pod's namespaces are no longer hidden or read-only. |
| Seccomp `Unconfined` (or a wider `Localhost` profile) | sidecar | Every system call reaches the node's kernel. |
| AppArmor `Unconfined` | sidecar | No mandatory access control behind the namespace. |
| `readOnlyRootFilesystem: false` | sidecar | The agent can change the engine's own files until the pod restarts. |
| Writable cgroups (RuntimeClass) | **whole pod** | The handler applies to every container. The agent container's user should not own the cgroup **[unverified]**; #3479 checks. Pod limits still hold; many child cgroups can load the node. |
| `CAP_NET_ADMIN`, `CAP_NET_RAW` in the pod's network | sidecar | The agent can change the pod's interfaces and rules and capture the daemon's traffic. The NetworkPolicy is enforced outside the pod and still holds **[unverified]**. |
| Host-made sysfs by `hostPath` (only if #3479 needs it) | sidecar | A node path in the pod; shows the node's device tree. Writes are refused by ownership ([u7s][]). |
| Namespace at Pod Security level `privileged` | **namespace** | Admission no longer blocks a dangerous pod from anyone who can create pods there. [Baseline][pss] forbids the added capabilities and `Unconfined` even with `hostUsers: false`. |
| `cgroup_writable` handler and kernel modules on nodes | **node** | More kernel code loaded; any pod that may choose the RuntimeClass gets writable cgroups. |

Gained: `hostUsers: false` for the whole worker pod, so an escape from it lands as an unprivileged
user. Even so, the pod is a weaker sandbox than today's against kernel flaws; dedicated nodes for
engine pods reduce what a break-out reaches.

## What the product needs

- **Pod:** `hostUsers: false`, the administrator's RuntimeClass, the sidecar, a socket `emptyDir` that
  group 65532 can use, an `emptyDir` with a size limit for `/var/lib/containers`, and
  `CONTAINER_HOST` and `KIND_EXPERIMENTAL_PROVIDER=podman` in the agent container. The daemon volume
  and sign-in secrets are not mounted into the sidecar, so inner bind mounts of the worktree and
  kind's `extraMounts` do not work.
- **Resources:** the sidecar carries the cluster's memory and CPU. Figures are unknown until #3479.
- **Images:** an engine image (podman, crun, netavark, aardvark-dns, nftables); a podman client in the
  daemon image. kind and kubectl come through mise.
- **Network:** images come from public registries on port 443, which the
  [network policy](../admin-guide/kubernetes-install.md) allows; a private mirror needs an exception.
- **Lifetime:** the inner cluster is lost when the pod restarts.

## Milestones

Each merges on its own and changes nothing until an administrator and a person opt in.

1. #3479: proof by hand-made pods, smallest settings, stop rule.
2. #3480: engine image and podman client.
3. #3481: the sidecar, off by default, allowed per template and switched per project.
4. #3482: the switch in the web client and failure messages.
5. #3483: end-to-end check of `kind create cluster` inside a worker pod.

[u7s]: https://github.com/rootless-containers/usernetes/blob/master/kubernetes/README.md
[userns]: https://kubernetes.io/docs/concepts/workloads/pods/user-namespaces/
[procgate]: https://kubernetes.io/docs/reference/command-line-tools-reference/feature-gates/
[kubeletgate]: https://kubernetes.io/docs/tasks/administer-cluster/kubelet-in-userns/
[pss]: https://kubernetes.io/docs/concepts/security/pod-security-standards/
[kep5474]: https://www.kubernetes.dev/resources/keps/5474/
[kindrootless]: https://kind.sigs.k8s.io/docs/user/rootless/
[entry]: https://github.com/kubernetes-sigs/kind/blob/main/images/base/files/usr/local/bin/entrypoint
[provision]: https://github.com/kubernetes-sigs/kind/blob/main/pkg/cluster/internal/providers/podman/provision.go
[podutil]: https://github.com/kubernetes-sigs/kind/blob/main/pkg/cluster/internal/providers/podman/util.go
[kubeadm]: https://github.com/kubernetes-sigs/kind/blob/main/pkg/cluster/internal/kubeadm/config.go
[podman]: https://github.com/containers/podman/blob/main/docs/source/markdown/podman.1.md
[seccomp]: https://github.com/containerd/containerd/blob/main/contrib/seccomp/seccomp_default.go
[apparmor]: https://github.com/containerd/containerd/blob/main/contrib/apparmor/template.go
[ctrdcfg]: https://github.com/containerd/containerd/blob/main/docs/cri/config.md
