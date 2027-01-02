# A container engine in worker pods

Goals, in order (owner, 2027-01-01):

1. Testcontainers-style tests and image builds, on runc now and under [gVisor](https://gvisor.dev/) later (#3016).
2. `kind create cluster` on runc, which the gateway trial (#3018) needs.
3. kind under gVisor: later, not covered here.

Layout: **rootless podman without a daemon, inside the agent's own container**. No sidecar.

Nothing is in the product. #3479 ran the layout by hand-made pods; this page is the result.

**Verdict.** On runc all goals work, with no `privileged`, no host mount and the pod in its own user
namespace. Under gVisor rootless podman cannot start a container on a bridge network, so goal 1 works
there only with host networking and tests that know it.

**Decision** (owner, 2027-01-02): podman on both runtimes. Under gVisor, accept host networking and
changed tests until gVisor fixes netlink.

Marks: **proven** seen in the #3479 runs, **sourced** stated by the linked source and not run here,
**unproven** neither.

## The experiment

`scripts/engine-proof/engine-proof.sh` creates one pod in the current kubectl context and runs the
goals inside its only container. What differs per runtime is in `profiles/`. `--without SETTING`
removes one setting. The workflow `engine-proof.yml`, started by hand, builds the experiment image and
runs every leg, one after another, on a throwaway k3s cluster on a GitHub-hosted runner.

| Component | Version |
|---|---|
| Kubernetes | v1.37.4+k3s1 |
| containerd | 2.3.8-k3s1 |
| runc / runsc | 1.6.0 / release-20261231.0 |
| Kernel | 7.0.0-1020-azure, Ubuntu 24.04 |
| podman (Debian trixie) | 5.4.2 |
| Docker Engine (comparison) | 29.10.2 |
| Testcontainers for Python | 4.16.0 |
| kind | 0.33.0, node image v1.37.0 |

Testcontainers ran against the podman API socket, which `podman system service` serves as a process
of the agent's user: Redis and PostgreSQL on mapped ports, two containers reaching each other by name,
and an image built by Testcontainers, with its reaper (Ryuk) on.

## runc: the settings of the agent container

The agent keeps UID 65532, `runAsNonRoot`, a read-only root filesystem and `drop: [ALL]`.

| Setting | Needed for | Seen without it | Under gVisor |
|---|---|---|---|
| `hostUsers: false` | all (because of `procMount`) | API: `` `hostUsers` must be false to use `Unmasked` `` | Rejected by the kubelet (sourced, [gvisor#13303][g13303]); the profile omits it |
| `procMount: Unmasked` | all | `netavark: Sysctl error: ... Read-only file system` | Not set: it requires `hostUsers: false` (proven, API rule) |
| seccomp `Unconfined` | all | `cannot clone: Operation not permitted` | Needed too (proven) |
| AppArmor `Unconfined` | all | `mount .../storage/overlay: permission denied` | Not set (unproven) |
| `allowPrivilegeEscalation: true` | all | `newuidmap: write to uid_map failed: Operation not permitted` | Set in the rootless profile; necessity unproven |
| Capabilities `SETUID`, `SETGID` | all | `fork/exec /usr/bin/newuidmap: operation not permitted` | Set, with `DAC_OVERRIDE`; necessity unproven |
| `/dev/net/tun` | all | `pasta failed with exit code 1` | Given by the handler; necessity unproven |
| `/dev/fuse` | kind | `stat /dev/fuse: no such file or directory` | Unproven (kind is not a gVisor goal) |
| Writable cgroups | kind | kind node never reaches `Multi-User System` | Not used (proven: builds work without) |
| `/sys` bound into the engine's containers | kind | `crun: mount sysfs to sys: Operation not permitted` | Not used |
| `/sys` and UID rewrite in the inner cluster's runtime | kind | `kubeadm`: API server `connection refused` | Not used |
| Writable root filesystem | nothing | | Docker profile had it; necessity unproven |

Not needed: Ubuntu's `kernel.apparmor_restrict_unprivileged_userns` at 0 (all goals passed with 1).

`newuidmap` and `newgidmap` need **file capabilities** on runc. As setuid binaries they run as the
pod's root, which has no `DAC_OVERRIDE`: `newuidmap: open of uid_map failed: Permission denied`.

### The two kind workarounds

The node provides nothing for `/sys`. kind runs podman directly, in the agent's container: no remote
podman is involved.

- The pod's `/sys` is read-only and locked, so the kernel refuses a new writable sysfs. `containers.conf`
  binds the pod's `/sys` into the containers (`sys.conf`).
- The inner cluster needs the same, and one more: the pod has 65,536 IDs and the agent's own is one of
  them, so nested containers get 0 to 65534, while the `pause` sandbox runs as 65535. `runc-sys.sh`,
  mounted into the kind node at its creation, rewrites both.

Limits that stay: **no inner container can run as UID 65535**, and inner pods see the pod's `/sys`,
read-only.

### Node prerequisites

- Linux 6.3 or later and containerd 2.1 or later ([user namespaces][userns], sourced).
- A runtime handler and RuntimeClass with `cgroup_writable = true` and a `base_runtime_spec` that adds
  `/dev/net/tun` (10:200) and `/dev/fuse` (10:229) and sets `process.noNewPrivileges` to false. The
  devices come from the node's configuration, not from a `hostPath`.
- The proof's node had the modules `overlay br_netfilter nf_tables ip_tables ip6_tables iptable_nat
  ip6table_nat tun fuse` and raised inotify limits; neither was removed (unproven whether needed).

With writable cgroups the agent can create cgroups under its own; the pod's limits still hold.

### Resources

One run of all goals, the agent container's cgroup: 3.0 GiB memory peak with page cache (0.5 GiB
anonymous), 66 to 86 CPU-seconds in two runs, 2.5 GB of images and volumes under `~/.local/share/containers`.

## gVisor

The handler ran with `--allow-suid --net-raw --allow-packet-socket-write`; no user namespace and no
`procMount`.

| Variant | Testcontainers | Build |
|---|---|---|
| Rootless podman | Fails: `netavark: Netlink error: Invalid argument` | Works |
| **Rootless podman, host networking** (chosen, `gvisor-podman-hostnet`) | Only with changed tests and Ryuk off | Works |
| podman as root in the sandbox | Fails (netavark, `vfs` storage errors) | Fails |
| Docker as root in the sandbox | **Works unchanged** | Works |

What a test has to do under gVisor (`pod/tc.py` with `TC_HOST_NETWORK=1`):

- give the container `network_mode="host"` and reach it at `127.0.0.1` on its own port: there are no
  mapped ports, so two containers cannot listen on the same one;
- drop networks and their aliases: containers reach each other over `127.0.0.1`;
- set `TESTCONTAINERS_RYUK_DISABLED=true`, and remove its containers itself.

A build on the command line takes `--network=host`. Run `gvisor-podman` again after a gVisor release:
once it passes, host networking and the changed tests go.

- The netlink gaps behind netavark are open upstream (sourced: [#18307][g18307], [#19068][g19068],
  [#19069][g19069], [#13944][g13944]).
- The Docker variant is gVisor's [own recipe][gdocker]: `dockerd` with `--iptables=false`, legacy
  iptables, a `tmpfs` at `/var/lib/docker`, all capabilities, root. It is a daemon, and the sandbox is
  its only boundary. It still runs in one container.

## Rejected

| Option | Why |
|---|---|
| `privileged: true` | The agent is root on the node. |
| The node's container socket in the pod | The same, and it reaches every other pod. |
| A podman sidecar | Dropped by the owner: the agent's container alone does (proven on runc). |
| Kata Containers | Excluded by the owner, 2026-12-25 (#3014). |

## What the product needs

- **Image:** podman 5 (Debian trixie; bookworm has 4.3), `uidmap` with file capabilities, `passt`,
  `netavark`, `aardvark-dns`, `crun`, an `/etc/subuid` for 65532, kind and kubectl through mise.
- **Pod:** the settings above, off unless the administrator allows them for a template and a person
  switches them on. Without kind: no writable cgroups, `/dev/fuse` or `/sys` workarounds.
- **gVisor:** its own profile: no `hostUsers`, no `procMount`, seccomp `Unconfined`, setuid
  `newuidmap` and `newgidmap`, `vfs` storage, host networking, no cgroups.
- **Start:** the entrypoint moves the processes into a child cgroup and enables its controllers, and
  starts `podman system service` for Testcontainers.
- **Namespace:** Pod Security `baseline` refuses `Unconfined` profiles, so the namespace needs
  `privileged` level (unproven for this layout).
- **Network:** images come from public registries on port 443.

The milestones #3480 to #3483 were written for a sidecar and need to be rewritten.

[g13303]: https://github.com/google/gvisor/issues/13303
[g13944]: https://github.com/google/gvisor/issues/13944
[g18307]: https://github.com/google/gvisor/issues/18307
[g19068]: https://github.com/google/gvisor/issues/19068
[g19069]: https://github.com/google/gvisor/issues/19069
[gdocker]: https://github.com/google/gvisor/blob/master/g3doc/user_guide/tutorials/docker-in-gvisor.md
[userns]: https://kubernetes.io/docs/concepts/workloads/pods/user-namespaces/
