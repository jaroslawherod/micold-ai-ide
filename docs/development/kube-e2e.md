# End-to-end tests on kind

The orchestrator's end-to-end suites run against the real image and the real Helm chart on a
throwaway [kind](https://kind.sigs.k8s.io/) cluster. `scripts/e2e/e2e-kind.sh` does the whole run, and
CI's `kube-e2e` job (shards listed in `scripts/ci/ci-kube-shards.json`, two of them for a pull request) runs the same script on every change to a `micold-kube` path
(`.gitattributes`).

## Run it locally

You need docker (or podman: `MICOLD_CONTAINER_RUNTIME=podman`, picked automatically when docker is absent), kind, kubectl, helm, helmfile and cargo on `PATH`. `scripts/dev/install-kube-tools.sh kind
kubectl helm helmfile` installs the pinned versions into `~/.local/bin`.

```sh
mise run e2e-kind
```

The script creates the cluster, builds and loads the images, installs the chart through the helmfile, runs
the suites of `crates/micold-e2e/tests` in turn and deletes the cluster. A failed step does not stop the later
ones. Logs of a failed run are in `target/e2e-logs/<cluster>/`.

It runs on Linux amd64 only and skips elsewhere. Outside the harness every suite test skips, unless
`MICOLD_E2E_REQUIRED=1`. `MICOLD_E2E_SUITES=ops,link` picks suites, `MICOLD_E2E_KEEP=1` keeps the cluster and
`MICOLD_E2E_CLUSTER` names it. The script's header lists the rest.

## Add a suite

A suite is a directory `crates/micold-e2e/tests/<name>/` with a `main.rs` (`mod` lines for its
files) and a `[[test]]` entry with the same name in `crates/micold-e2e/Cargo.toml`. Add the name to
`KNOWN_SUITES` in `scripts/e2e/e2e-kind.sh`. Every test starts with the gate:

```rust
let Some(cluster) = micold_e2e::platform::env::cluster_or_skip("<suite>::<test>") else { return };
```

Use `cluster.exec(...)`, `cluster.port_forward(...)` and `cluster.kubectl(...)` from
`micold_e2e::fleet::cluster`. Do not call `kubectl` directly.

### Which test a fix needs

Every fix ships with an end-to-end test (constitution, Principle I). A real orchestrator with a real daemon over
real sockets counts, and needs no cluster: `crates/micold-orchestrator/tests/orchestrator`. Write a kind test only when the
fault is in Kubernetes behaviour (a restart, a probe, a mount, RBAC, the network), in an image or in the chart.

### Declare a kind check

`scripts/ci/ci-kind-checks.txt` names every kind test and every step of the kind scripts, once:

- `pr|<suite or script>|<check>`: runs on the pull requests whose paths select its shard, and in the full set.
- `full|<suite or script>|<check>|<twin>|<fault>|<failure>`: runs in the full set only (push to main, nightly, dispatch, the
  `run-e2e` and `full-ci` labels) and on a pull request that changes the test, the script that runs it or a file of its twin.

A check may be `full` only with a **twin**: a test without a cluster that was seen to fail on the same seeded fault (of what the
chart renders, a render of a shell suite: `scripts/tests/chart-listener.test.sh::dimage`). The
row names the twin, the fault and the failure. To move a check off pull requests, seed the fault, watch the twin fail, revert
the fault and write the row. If the twin stays green, fix the twin first; until then the check stays `pr`.

A pull request that changes a twin's file also runs the check's full-set shard (#2943): #2883 changed a behaviour, updated
the twin alone, and the kind test it had not updated failed on main. The plan reads the twins from the rows, so there is
nothing to add to the map. It does not catch a change that alters the behaviour and leaves the twin's file alone.

`scripts/tests/e2e-inventory.test.sh` fails for a check that is not declared and for a twin that does not
exist.

## Debugging

Keep the cluster with `MICOLD_E2E_KEEP=1 mise run e2e-kind`, then use the context `kind-micold-e2e`
and the namespace `micold-e2e`. The orchestrator image is distroless and has no shell. To look
inside the pod, attach an ephemeral debug container that shares the orchestrator's process
namespace:

```sh
kubectl --context kind-micold-e2e -n micold-e2e debug -it deploy/micold-orchestrator \
  --image=busybox:1.37 --target=orchestrator -- sh
```

Reach the ops port with `kubectl port-forward svc/micold-orchestrator 9090` and
`curl localhost:9090/readyz`. When you are done, delete the cluster with
`kind delete cluster --name micold-e2e`.

## The local stack on kind

`mise run local-stack` installs the production chart on the cluster `micold-local` (the overlay
`deploy/environments/local/micold.yaml`); see [run on one computer](../admin-guide/local.md). CI runs it as
the `local stack on kind` legs. `scripts/local-stack/local-stack-session-probe.sh` checks a session on it.

### Web client API coverage

The probe covers the requests the web client needs to create a worktree, run a session and see its changes.
It does not cover every client API request; the orchestrator tests do.
