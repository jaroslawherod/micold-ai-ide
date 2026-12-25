# Research: limit what daemon pods can reach

Sources: the tree at main e27b9c8, Helm 4.3.2's source, and a probe on 2026-12-25 with the pinned kind 0.33.0 (node 1.37.0) and
Helm 4.3.2: a small chart with this policy and this check, first on kind's own network, then on Calico 3.33.1. What the probe did not
show is marked *open*, with the task that settles it.

## R1. Where the setting lives

**Decision**: `networkPolicy.daemons.enabled` and `networkPolicy.daemons.exceptions`. It is read apart from `networkPolicy.enabled`, and
`micold.nodePortChecks` does not look at it, so published node ports stay allowed. It reuses `networkPolicy.dns` and
`networkPolicy.clusterCIDRs`.

**Why**: one place for the DNS and range facts (spec, Assumptions), and the guide's *Restrict the network* block grows by one key.

**Rejected**: the existing switch (refuses node ports, #3014 Decisions); a top-level `daemonNetworkPolicy` (needs the DNS and range keys
again or points across); a key under `daemonTemplates` (one list per template needs new pod labels, which restarts pods).

## R2. Which pods the policy selects

**Decision**: `micold.dev/daemon` exists. `pod::labels` (`crates/micold-core/src/fleet/provisioning/pod.rs`) puts it on every daemon pod
of both backends, and `deployment()` in `fleet/daemon_instance/workload.rs` copies it to the pod template. No other pod of the chart has it.

**Why**: no pod changes, so none restarts (FR-013). No Rust product code changes at all.

**Rejected**: also asking for `app.kubernetes.io/managed-by: micold`. The check's pod would then need both labels, and both together are
what makes an object Micold's own in `fleet/kube/names.rs`; with the daemon label alone nothing adopts or deletes it.

## R3. The blocked ranges

**Decision**: the `except` list of the 443 rule is the five fixed ranges, written in a template helper and not in the values, then the IPv4
entries of `networkPolicy.clusterCIDRs`, without duplicates. IPv6 entries are left out: Kubernetes refuses one in the `except` of an IPv4
range, and IPv6 is closed anyway because no rule names it.

**Why**: FR-005. Nothing in the values can shorten the fixed part.

**Rejected**: a default list in `values.yaml` (an administrator's list replaces it).

## R4. The shape of an exception

**Decision**: `{cidr}` or `{podLabels, namespace?}`, and `ports`: a list of numbers (TCP) or `{port, endPort?, protocol?}`. See
[contracts/chart-values.md](contracts/chart-values.md). Each entry becomes one egress rule. Without `namespace` the peer has only a pod
selector, which means the policy's own namespace, the sessions namespace.

**Validation**: the schema closes the keys; the template refuses the rest with `fail`, so the message names the entry by its place in the
list and the fault, before anything reaches the cluster. An invalid range is caught by a pattern for IPv4 (octets up to 255, prefix up to
32) and IPv6 (prefix up to 128).

**Rejected**: raw Kubernetes egress rules (a rule without `to` or without `ports` opens everything, which FR-008 must refuse); schema
messages alone (they point at a JSON path and say "oneOf failed"); a map keyed by name (merges well over several files, but the plan and the
spec say list).

## R5. The check: `helm test`

**Decision**: test hooks in the sessions namespace, in this order: a Service and a one-pod Deployment that listens (*target*); an ordinary
pod that must reach it (*before*); a pod with the daemon label that must not (*daemon*); the ordinary pod again (*after*). Details in
[contracts/policy-check.md](contracts/policy-check.md).

**Why each part**:

- Helm runs hooks one after the other and waits for a hook Pod to finish, so the listener cannot be a hook Pod. It waits for no other kind
  (`statuswait.go`, `WatchUntilReady`), so a Deployment works.
- The ordinary pod runs before **and** after: a target that dies in between, or starts late, cannot pass as a block.
- The daemon pod tries for up to 30 s and passes only after three failures in a row, because a policy may take a moment to reach a new pod.
- It takes the target's address from the Service variable that Kubernetes puts in every container, not from DNS: with a DNS that needs an
  exception, a failed lookup would look like a block.
- The verdict is a line in the pod's log. `helm.sh/hook-output-log-policy: hook-succeeded,hook-failed` prints it without `--logs`, also when
  the sessions namespace is another one; `helm test --logs` reads only the release's namespace (`release_testing.go`). The annotation
  exists since Helm 3.18; an older Helm still names the failed pod.

**Shown by the probe**: enforced on Calico: exit 0 in 19 s, three lines `ok`. Policy off, and policy deleted: exit 1 in 38 s, `NOT
RESTRICTED`. Target with no pod: exit 1 in 34 s, `THE TEST DID NOT WORK`. An image that cannot be pulled: exit 1 when the pod's deadline
ends, with the pod's name and no verdict line. Policy present but not enforced: the same `NOT RESTRICTED` (on kind's network the probe's
machine lacks the kernel part `nft_queue`, and the network then lets everything pass). After each run nothing was left in the namespace,
and in all of these the pods were in another namespace than the release.

**Rejected**: the Kubernetes API or the DNS pods' other ports as target (a public address on 443 in some clouds, the pod's own node in
kind); one pod that starts the others through the API (needs an account that may create pods); a permanent listener (runs for nothing); also
proving that the daemon pod reaches the orchestrator (fails when the orchestrator is elsewhere, and the spec does not ask it).

## R6. Values an old release does not have

`helm upgrade --reuse-values` from an older version renders with no `networkPolicy.daemons` at all. The helper reads it as an empty map, so
the policy is off and the notes say so (FR-014), instead of failing on a missing key.

## R7. The local stack

**Decision**: the owner's choice is a file `network-policy.yaml` in the data directory of the stack (`MICOLD_LOCAL_DATA_DIR`), with the same
keys as `networkPolicy.daemons`. The helmfile's `local` environment reads it and puts it over `deploy/environments/local/micold.yaml`,
which turns the policy on. With the fake GitHub on, the helmfile **adds** its entry to the owner's list: a list in a later values file
would replace it. See [contracts/local-stack.md](contracts/local-stack.md).

**Why the data directory**: it is outside the repository, outlives `down` and a new cluster, is documented, and each test run has its own.
Today a directory with files but without `layout` is refused, so the file's name is left out of that look: it may be written before the
first start.

**The check** is its own script, `scripts/local-stack/local-stack-policy.sh` (`mise run local-stack-policy`); the start calls it last and
prints its result last. It asks the release for its values (`helm get values -a`), so a deleted policy still counts as on and is warned about.

**Rejected**: an environment variable (forgotten at the next start, FR-016); a file in `~/.config` (tests on the owner's computer would read
it); asking the cluster whether the policy object is there (a deleted one would read as turned off).

## R8. Stand-ins outside the cluster

**Decision**: `scripts/e2e/e2e-kind-outside.sh` starts one container on kind's Docker network that holds 203.0.113.10, 172.31.255.10,
192.168.255.10, 100.64.0.10 and 169.254.169.254 on its loopback, and adds one route per address in the node. It runs the nginx image the
policy environment uses already: TLS on 443 with a certificate for 203.0.113.10, plain listeners on 80 and 8443. Behind it, in the same
network namespace, runs the existing fake GitHub image on loopback, so the fake needs no TLS of its own.

**Shown by the probe on Calico**: an ordinary pod opens all of them; a daemon pod opens only 203.0.113.10:443. The other-port, private,
100.64, metadata, other-pod and node-port cases are closed to it.

**Rejected**: TLS in `micold-fake-github` (a new code path for a test); pods with the host's network (their address is the node's, inside
172.16.0.0/12); addresses on the node itself (kind's network does not filter a pod's traffic to its own node).

## R9. The client API as a target

**Decision**: `deploy/environments/e2e/workers.yaml` sets `orchestrator.api.nodePort`, as the local stack does. The relay then listens on
the pod's address and on the node port, while the API stays on loopback.

**Rejected**: `orchestrator.api.bindAll` turns off the one-time sign-in link the suite signs in with.

## R10. The pod's own node

On Calico (`d1`, run in this session): a daemon pod cannot open its node's kubelet, and a process on the node opens the pod's port. On kind's
network the source of its policy engine says the same (kindnetd v20260820 has kube-network-policies v1.0.1-0.20260528073847-f67f0fb35e2b,
`pkg/dataplane/controller.go`): a chain at the input hook puts new connections from a pod to its own node through the policies, and
connections that a root process of the node makes are accepted unseen. `r1` pins both; no run has shown it yet, CI's is the first. The guide
states it. A difference later fails the test and so asks for a new sentence in the guide.

## R11. Which checks run on a pull request

The `policy` suite (Calico) runs on pull requests: its new tests are `pr` rows. The `workers` suite runs in the full set and when its files
change; its new tests are `full` rows, whose twins are renders in `scripts/tests/chart-policy.test.sh`. That suite also runs the check's
own script with a stand-in for `nc`, so the logic of the four cases is tested without a cluster.

## R12. Overlap with PR #3009 (#2996)

Both change `values.yaml`, `values.schema.json`, `README.md` of the chart, `ci-kind-checks.txt`, `tests/workers/main.rs` and
`e2e-kind-workers.sh`, in different places, and #3009 one line of `scripts/ci/ci-kube-shards.json`, which this feature changes only if
the `reach` shard split is used (plan, Risks). To keep it small: the helpers go in their own file `templates/_daemon-policy.tpl` and not in
`_helpers.tpl`, no listener, pod or provisioning code changes, no CRD, and `ci-kube-shards.json` stays as it is. Expected
conflicts: the last lines of the workers block in `ci-kind-checks.txt` and the `mod` lines of `tests/workers/main.rs`; keep both sides.

## R13. What can be tried in a cloud session

Docker starts there (`dockerd`), and kind works with `failCgroupV1: false` and containerd's `restrict_oom_score_adj = true`. Its kernel
has no `nft_queue`, so kind's own network enforces nothing there; Calico with VXLAN does (images from docker.io/calico). The kind suites'
verdict therefore comes from CI.
