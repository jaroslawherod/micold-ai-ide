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

The script:

1. deletes any cluster with the same name, then creates `micold-e2e`;
2. builds `packaging/orchestrator/Dockerfile` as `ghcr.io/jaroslawherod/micold-orchestrator:e2e` and
   loads it into the cluster (`<runtime> save` and `kind load image-archive`);
3. installs the chart `deploy/helm/micold` through the helmfile (*What is installed: the helmfile*, below) with `deploy/environments/e2e/micold.yaml` and `--wait`, into namespace
   `micold-e2e`;
4. runs `cargo test -p micold-e2e --test <suite>` once per suite, in the order `ops`, `restart`,
   `link` (`restart` expects an empty registry, so it goes before the suites that register
   daemons), with `MICOLD_E2E=1` and `MICOLD_E2E_REQUIRED=1`;
5. runs `tokens` (#2126) after them: it builds the daemon image (`--target daemon`, with `git` and
   `gh`) and the fake GitHub (`--target fake-github`), runs `scripts/checks/image-smoke.sh` on the daemon
   image (it fails naming a program of `scripts/checks/image-binaries.list` that the image lacks), loads
   both, installs the chart `deploy/e2e/fake-github/` and upgrades the release with `deploy/environments/e2e/tokens.yaml` (postgres token
   store, the client API, the daemon listener) and adds three provisioned daemons through the client API
   (`scripts/e2e/e2e-kind-daemons.sh`; the third announces `sessions` only). The suite (`--test-threads=1`, in
   this order) adds tokens, maps a project, reads the
   issue list, review status and a pull request's files through `/api/ws`, and checks from the
   fake's request log which token each read used and from the logs and the daemon's `/proc` argv and
   environment that no token value leaked (SC-003, SC-008); see *The `tokens` suite, sub-epic B*. Its `relay` test (#2175 M17, SC-018 to
   SC-020) starts a real Claude Code session in the cloned project (no model call: Claude Code is
   not signed in in CI), reads the MCP binding file the daemon gave the CLI, calls the relay at the
   address and with the session's token found there, and checks from the fake upstream's log that the
   real header arrived, the agent's own did not, a token for another upstream, an invented one and an
   ended session's are refused `403` with nothing forwarded, and that `SECRET_PROBE` (in the daemon's
   environment by `deploy/environments/e2e/tokens.yaml`) is absent from the session and the setup script until the project
   allowlists it; its `git_author` test (#2261) sets a project's git author through `update_project`, has a terminal session commit and reads the commit's author and committer, then clears the author and checks that a new session's commit is refused with `MICOLD_GIT_IDENTITY_MISSING` set;
6. runs `refusal`: it reinstalls the chart with `deploy/environments/e2e/corrupt-registry.yaml` (an init container
   plants an invalid `orchestrator/registry.json`) and expects the pod never Ready and its log to
   name the file;
7. runs the seeded-breakage matrix (SC-003): for each of `command`, `user`, `volume`, `dataDir`
   and `opsPort` it uninstalls the release (which deletes its PVC, so the corrupt registry
   cannot leak), installs it with `--set testing.breakage=<v>` and runs `ops`, `restart` and
   `link` until one fails. A breakage no suite catches fails the run;
8. on failure, writes pods, `describe`, events and container logs to
   `target/e2e-logs/<cluster>/` (CI uploads that directory as the `kube-e2e-logs-<shard>` artifact);
9. deletes the cluster.

The `link` and `restart` suites reach the orchestrator's link socket through the chart's test
daemon (`testDaemon.enabled`, set by `deploy/environments/e2e/micold.yaml`): a second container, same image, running
`micold-daemon e2e-link idle`. The suites `kubectl exec` `e2e-link register --name N [--hold]` and
`e2e-link list` into it; no other path to the socket exists.

A failing step does not stop the later ones, so one CI round reports every failure; the exit status
is the first failure's.

The exit status is the suites' exit status. If the install never becomes Ready, the script prints
the pods, the `describe` output and the last log lines. On `ImagePullBackOff` it also names the
image the node could not pull.

## Skips

- The harness runs on Linux amd64 only. On any other host it prints a `skip` line and exits 0.
- A missing tool exits 1 and names the tool, before any cluster work.
- Run outside the harness (for example by `cargo test --workspace`), every suite test prints
  `skipped <test>: MICOLD_E2E is not set ...` and passes. With `MICOLD_E2E_REQUIRED=1` that skip
  fails the test instead.

## Environment

| Variable | Default | Meaning |
|---|---|---|
| `MICOLD_E2E_CLUSTER` | `micold-e2e` | kind cluster name; a distinct name runs beside another cluster |
| `MICOLD_E2E_NAMESPACE` | `micold-e2e` | namespace of the release, passed to the tests |
| `MICOLD_E2E_SUITES` | every directory under `crates/micold-e2e/tests` | comma list, e.g. `ops,link` |
| `MICOLD_E2E_MATRIX` | `1` with the default selection, else `0` | `1` runs the seeded-breakage matrix for a chosen selection, `0` skips it |
| `MICOLD_E2E_KEEP` | unset | `1` keeps the cluster for debugging |
| `MICOLD_E2E_LOG_DIR` | `target/e2e-logs/<cluster>` | where failure logs go |

The tests also read `MICOLD_E2E_CONTEXT` (default `kind-micold-e2e`), which the harness sets. Every
`kubectl` call names that context and the namespace, so a suite never acts on your current
context.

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

How the harness reads it: a shard of `scripts/ci/ci-kube-shards.json` with `"set": "pr"` or `"set": "full"` passes `MICOLD_E2E_SET`
to `scripts/e2e/e2e-kind.sh`, which runs the tests declared `pr`, or all the others. A suite with `full` tests needs one shard
of each, and `scripts/ci/ci-e2e-map.txt` selects the `full` one for the test files and the harness only. A script step declared
`full` is wrapped in `if kind_step <script> <step>; then`, and the shard with the script's switch and no `"set": "pr"` runs it. The
seeded chart breakages are `pr` with no twin: only a chart change can break what they check, so they run in `core` when the chart
changes and in the full set (`"matrix": "chart"`, #2852). Unset, as in a local run, everything runs.

`scripts/tests/e2e-inventory.test.sh` fails for a check that is not declared, is declared twice or does not exist, and for a twin
that does not exist. `edge` needs a second cluster and runs nowhere; it is the one named exception (`none|edge|*`).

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
`deploy/environments/local/micold.yaml`); see the [user guide](../user-guide/web-client.md). CI runs it as
the `local stack on kind` legs. `scripts/local-stack/local-stack-session-probe.sh` checks a session on it.

### Web client API coverage

The probe covers the requests the web client needs to create a worktree, run a session and see its changes.
It does not cover every client API request; the orchestrator tests do.
