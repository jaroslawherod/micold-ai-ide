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

### Declare a kind check (#2850)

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

### Placeholder suites: `network` and `ui`

`network` (blocked on #1732) and `ui` (blocked on #1954) exist as placeholders. The harness lists
them as `suite <name>: skipped, blocked on #<issue>` and runs no cargo test for them; run directly,
their one test prints the same skip reason. To make one real, in its own directory plus the
harness list only:

1. Remove its entry from `PLACEHOLDERS` in `scripts/e2e/e2e-kind.sh`.
2. `network`: replace `crates/micold-e2e/tests/network/main.rs` with tests that start with the
   gate above. `ui`: add the Playwright project in `e2e/ui/` (see its README) and have the suite
   run it with the web URL from the harness.
3. Set any chart values the suite needs (for `ui`, `web.enabled=true`) in `deploy/environments/e2e/micold.yaml`.

## Images built once in CI (#2473)

Locally the scripts build their images themselves. In CI no e2e job compiles anything for its images:
the `e2e-images` job runs `scripts/e2e/e2e-images.sh`, which compiles the daemon (plain and with
`auth-test-control`), `micold-fake-github`, `micold-fake-idp` and `micold-fake-model` inside the Dockerfile's own builder image
(so they match the runtime images' glibc), with a target dir and cargo home that `Swatinem/rust-cache` keeps
between runs (main saves it, a pull request restores it). It then builds the five images from those binaries
(`packaging/orchestrator/Dockerfile --build-arg BIN_SOURCE=prebuilt`), tags them `micold-prebuilt/<key>:ci`
(`scripts/lib/e2e-prebuilt.sh`), compiles the `micold-e2e` suites into one test binary each (`e2e-bin/tests/<suite>`,
#2845) and uploads both as the `e2e-images` artifact. Each job that
`needs` it (`kube-e2e` shards, `kube-prod-e2e`, `kube-policy`, `compose-example`) runs
`./.github/actions/load-e2e-images`, which `docker load`s the images, unpacks the test binaries and sets `MICOLD_E2E_PREBUILT=1`. With
that switch `e2e-kind.sh`, `e2e-kind-prod.sh`, `e2e-kind-policy.sh`, `e2e-compose.sh` and
`local-stack-kind.sh` tag the loaded image under the name they use, run the prebuilt suites and build nothing (unset, they build as
before; an image or a test binary that is missing fails the run naming it). `e2e-images` also runs the chart job's image
check (`chart-check.sh --image`) on its image; the chart job builds one of its own, compiling inside the Dockerfile as a
release does, only when there is none, when `packaging/orchestrator/Dockerfile`, `.dockerignore`, a `Cargo.toml`, `Cargo.lock`, a `build.rs` or `.cargo/` changed, and on the nightly. The web image of the local stack is still
built there.

When the flow framework (`flow/`), an image's build file, the check itself or its stand-in for the model changed, and
on the nightly, `e2e-images` also runs `scripts/checks/flow-plugin-smoke.sh --images` (#3060): the orchestrator's image
and both daemon images hold the framework, and the real `claude` in the daemon images follows frozen instructions, not
the branch's, against `micold-fake-model` (`crates/micold-e2e/src/sessions/fake_model.rs`). To run it on an image of your own:
`scripts/checks/flow-plugin-smoke.sh <image>`, after `scripts/e2e/e2e-images.sh compile`.

A pull request runs two shards of `scripts/ci/ci-kube-shards.json` (#2852), about 13 minutes each:

- `core`: the suites on the default release, then on the sign-in release, then on the tokens release, then `refusal` and, when
  the chart changed, the seeded breakages (about two minutes more). The release is uninstalled with its claims
  (`fresh_release`) before the tokens release, before `refusal` and before each breakage, so no step meets what another left.
- `provisioning`: the pod provisioner with a coordinator's state area, then on a new release the listener's steps A1 to A5, B1, B5
  and A8, then the coordinators' pods C4, C5, C7 and C9 on that same release.

The full set runs them too, and the shards of what they leave out: `auth2` and `tokens2` (the tests declared `full` of `auth`,
and of `tokens`, `coordinator` and `access`), `listener`, `listener2` and `coordinator` (every step of their scripts, since the
steps build on each other), and `workers` and `workers2` (the `workers` suite, split by `workers_args`: its `tuning::` tests
have a cluster of their own).

A suite can also be split with `MICOLD_E2E_ARGS_<suite>`, extra libtest arguments of that suite's `cargo test` (a filter in one
shard, its `--skip` complement in another). `restart`'s pod-recovery case runs on the
tokens release after the `tokens`, `coordinator` and `access` tests, on new daemon pods (`tok_fresh_daemons`): kubelet's crash backoff
counts per pod, so the restarts those tests made do not reach it, whichever of them ran (#2621). `scripts/tests/e2e-images.test.sh`
checks from the matrix that every suite and the breakage matrix run, a split suite as a filter and its `--skip`
complement.

The `listener` steps (`scripts/e2e/e2e-kind-listener.sh`) are split by step, not by suite (#2830): they took 24 to 25 minutes
on one cluster, so `listener` runs part `a` (A1 to A7, B1 to B3, B5 to B9) and `listener2` part `b` (A3, A8, B4, A8b, A9, A10),
each on its own cluster, with `MICOLD_E2E_LISTENER_PART`; both end with the leak check, and an unset part runs every step, as a
local run does. `e2e-images.test.sh` checks that one shard of the full set runs each part.

## What is installed: the helmfile

`deploy/helmfile.yaml.gotmpl` is the one place that installs a chart or an operator into a cluster (#2913); no script runs
`helm install` or applies an operator's manifest. It has one environment per setup:

| Environment | Used by | Installs |
| --- | --- | --- |
| `local` | `mise run local-stack` | CloudNativePG, the fake GitHub when asked, the chart |
| `prod` | `e2e-kind-prod.sh` | Gateway API, Envoy Gateway, `deploy/e2e/gateway/`, CloudNativePG, the fake identity provider, the chart |
| `policy` | `e2e-kind-policy.sh` | Calico, the chart |
| `e2e`, `e2e-auth`, `e2e-signin`, `e2e-bindrule`, `e2e-tokens`, `e2e-provisioner`, `e2e-listener`, `e2e-coordinator`, `e2e-workers`, `e2e-refusal` | `e2e-kind.sh` | the chart with that step's values, and the fake it needs |

- The values of real setups are in `deploy/environments/<name>/`; the chart's own `ci/` holds only values that test the chart.
- What a release needs before or after it is a hook in `deploy/hooks/`: namespaces, CRDs, generated Secrets, CloudNativePG's
  webhook answering. A Secret's value goes through files, never an argument.
- `networkPolicyFile` names the local stack's `network-policy.yaml` (#3015). With the fake GitHub on, the helmfile adds its pods to that list of
  exceptions: a list in a later values file would replace the owner's.
- Scripts call it through `helmfile_sync` (`scripts/lib/helmfile.sh`); `-l tier=cluster|fakes|app` picks a part. The kind
  cluster itself, image builds and loads, the database dump and the test steps stay in the scripts.
- To read what an environment installs, with no cluster: `helmfile -f deploy/helmfile.yaml.gotmpl -e e2e --state-values-set
  capabilityChecks=false template`. The charts of the operators must be installed for `local`, `prod` and `policy`
  (`scripts/dev/install-kube-tools.sh cloudnative-pg`, for example). `scripts/tests/helmfile.test.sh` checks every environment.
- A local stack from before the helmfile has the CloudNativePG operator from its plain manifest. The next `mise run
  local-stack` hands it to the chart and keeps the database (`deploy/hooks/cloudnative-pg-adopt.sh`); row L25 checks it.

## The production and policy jobs

Two more CI jobs run on the same `micold-kube` paths as `kube-e2e` and need no suite shard. Both
install the operators from charts that `scripts/dev/install-kube-tools.sh` pins (sha256-checked, #1740), through the helmfile.

- `kube-prod-e2e` is a matrix of five shards, each capped at 25 minutes (#2657, SC-008; the registry's test pins the cap): `prod` runs `scripts/e2e/e2e-kind-prod.sh` (rows P1..P8), `local-a` to `local-d`
  run parts a to d (`MICOLD_E2E_PART`) of `scripts/e2e/e2e-kind-local.sh` (the local stack, rows S1..S4, L01..L29, B1..B3, below; L25, L10, L15, B1, B2 in part b; L20, L21, L29 in part c and
  L22..L24 in part d: a coordinator's daemon, volume, sign-in file, conversation and worker's session record over each restart of the
  stack, #2829; a worker resumed from its conversation needs a signed-in CLI, so only in-process tests cover it). The carry-over from an earlier
  local-stack layout (`upgrade-a/b/c`, rows S5, M1..M9) is gone (#2826), and so is the process-mode local stack. A pull request runs the legs
  its changed paths select ([CI pipeline](ci-pipeline.md#e2e-by-changed-path)). `scripts/e2e/e2e-inventory.txt`
  lists the rows of each shard; every row prints `check: <ID> ok|skip|FAILED` and the shard compares them with the registry;
  `scripts/tests/e2e-inventory.test.sh` keeps the registry, the scripts, the matrix and the spec together. The `prod` shard:
  It creates `deploy/kind/prod.yaml` with NodePorts published, installs Gateway API,
  Envoy Gateway and CloudNativePG, then the chart with `deploy/environments/prod/micold.yaml` (host,
  CNPG database, two random OAuth Secrets, a random enrollment token) and `deploy/e2e/gateway/`.
  It checks the routes through the gateway, scans `helm get values`, the pod environment and the
  logs for each random secret value (SC-004), checks that a changed config rolls the pod, and
  rotates an OAuth Secret and reads the new file in the pod. The `gateway` suite
  (`crates/micold-e2e/tests/gateway`, sign-in, a daemon through the in-cluster Services, orchestrator
  pod delete, the `/metrics` scrape) runs once that directory exists; it waits on #1742 (T042, T048).
- `kube-policy` runs `scripts/e2e/e2e-kind-policy.sh`: a kind cluster without the default CNI
  (`deploy/kind/policy.yaml`) with Calico, the chart with `deploy/environments/policy/micold.yaml`, and the `policy`
  suite (`crates/micold-e2e/tests/policy`): a probe pod reaches the database, DNS and an external 443
  stand-in and nothing else; only the gateway namespace reaches the API and web, and the ops port
  only the monitoring namespace. `daemons` (#3015) tries the policy of the daemon pods from a pod with their label, beside an ordinary
  one that gets through, clones and pushes over TLS, and runs the chart's check with the policy there and deleted.

**The daemon pods' policy on kind's own network** (#3015) is in the `workers` suite (`crates/micold-e2e/tests/workers/reach.rs`, full
runs only): `r1` what the pods of a worker, a coordinator and an added daemon reach, `r2` off, on and an exception with a coordinator and a worker
running, `r3` the check with the policy on, deleted, not enforced, and with a target nobody reaches. kind's network enforces policies with a kernel module
(`nfnetlink_queue`) that some hosts lack, a cloud session among them: there these three fail and Calico is the way to try the policy. Row L27 of the local
stack covers its start: checked, and a warning once the policy is deleted.

**Stand-ins outside the cluster.** `scripts/e2e/e2e-kind-outside.sh` (sourced by the policy and workers scripts) runs one container beside the kind node that
holds a public-looking address (203.0.113.10) and one address of each blocked range, with a route to each in the node. It answers on 443 with a
certificate of a throwaway CA (`MICOLD_E2E_OUTSIDE_CA`) in front of the fake GitHub, and on 80 and 8443 in plain text.
`crates/micold-e2e/src/fleet/outside.rs` has the addresses and one clone and push from a pod; `fleet/probe.rs` the probe pods;
`fleet/network_policy.rs` the check's command as the notes print it. The render twins and the check's script with stand-in tools are in
`scripts/tests/chart-policy.test.sh`.

- `compose-example` runs `scripts/e2e/e2e-compose.sh` (no kind): it renders `deploy/examples/compose` with
  `docker compose config`, starts it with random secret files, polls `/readyz` and tears it down.
  Logs of a failed run are the `compose-example-logs` artifact.

`scripts/e2e/e2e-kind.sh` skips the `policy` and `gateway` directories when it discovers suites: those
run in their own jobs. Logs of a failed run are the `kube-prod-e2e-logs` and `kube-policy-logs`
artifacts.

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

`mise run local-stack` (#1732 M5, #2657) installs the production chart on its own kind cluster `micold-local`
(`deploy/kind/local.yaml`): `deploy/environments/prod/micold.yaml` plus the one overlay `deploy/environments/local/micold.yaml` (images, test
fakes, access by published ports, the data binding, the provisioner), no other values source. Access has no
`kubectl port-forward` (BUG-2925): `deploy/kind/local.yaml` maps `127.0.0.1:8730` and `:8731` (the script substitutes
other ports) to the NodePorts 30730 and 30731; the web Service takes 30731 (`web.service.nodePort`), and
`orchestrator.api.nodePort` adds an `api-relay` container (`micold-daemon relay`) that carries 30730 to the API on the
pod's loopback. Mappings are fixed at cluster creation, so a kept cluster without them is refused. The database is CloudNativePG,
the web client is `packaging/web/Dockerfile`, and there are **no fixed daemons** (#2838): every daemon is a provisioned pod
`micold-<id>` (container `daemon`, from a `DaemonInstance` the listener makes, #2689): one that the orchestrator makes by itself (#3074),
and those that a coordinator needs or the owner adds through the client API.
`MICOLD_LOCAL_DAEMONS` is refused. A daemon's requests and limits come from its `DaemonTemplate`
(`daemonTemplates.<name>.roles` in the chart). `chart-local.test.sh` renders the production values with and without the overlay
and fails on any difference outside the allowed groups; the `local` shard asserts the running pods. The local stack's script tests run with stub
binaries and need no cluster (`scripts/tests/local-stack-kind.test.sh`,
`scripts/tests/chart-local.test.sh`, `scripts/tests/local-stack-probe.test.sh`); the live run is
the `local-a` to `local-d` shards of `kube-prod-e2e` (`scripts/e2e/e2e-kind-local.sh`). It uses the daemon that the orchestrator made (L16) and stops it, since the runner's memory holds
one pod of the `coordinator` entry at a time. It adds a provisioned daemon through the client API and runs the black-box
session probe (L06, #2115, `scripts/local-stack/local-stack-session-probe.sh`) on it, with `MICOLD_PROBE_POD` and `MICOLD_PROBE_DAEMON`: with `MICOLD_LOCAL_FAKES=1`
(`deploy/environments/local/fakes.yaml`) git clones `https://github.com/<owner>/<repo>` from the fake GitHub
(`deploy/e2e/fake-github/`, #2126: REST, GraphQL and git over HTTP, `octo/repo`), the orchestrator reads
GitHub's API from it (`MICOLD_GITHUB_API_URL`) and a stand-in `claude` in `/tmp/fake-bin` leads the daemon's `PATH` (a provisioned pod
gets `daemons.env` too, #2722); the
probe adds a project by that URL over `/api/ws` on the provisioned daemon (the pod `micold-<id>` it
execs into, #2317), waits for the clone and reads a `claude_code`
terminal session's output. Before it writes the stand-in (#2205), it starts a structured
`claude_code` session with a first prompt in a new worktree, as the web client's new worktree from
an issue does, against the image's real `claude`: CI's daemon is not signed in, so the answer must
carry `sign_in_needed`. Then it restarts the daemon (`kill 1` in the pod's `daemon` container) and requires the session to come back from its record on the volume (#2309), then adds the project again. And a `codex` session (not in the image) must show `state: error` with a
`start_failure` naming Codex. `mise run doctor` (`scripts/local-stack/local-stack-doctor.sh`) diagnoses a running
stack in plain words. User guide:
[the web client and the local stack](../user-guide/web-client.md).

### The flow micold is for: worktree, session, change, push (#2199)

The same run covers, against the real daemon image and the fake GitHub, in this order:

1. the project's token is added (`add_github_token`, owner `octo`) and the project cloned by URL;
2. `create_worktree` on a new branch (`probe-work`);
3. a `claude_code` session in that worktree with the **real** `claude` of the image (the stand-in is
   planted only afterwards): its terminal output must carry Claude Code's own first screen. Not signed
   in, that is its welcome, theme or login text; the asserted text is `Claude Code`, with escape
   sequences stripped;
4. in the same worktree a second session, the stand-in CLI, commits a new file and runs
   `git push origin HEAD:refs/heads/probe-pushed` with the session's own credential helper (the
   daemon's `git-credential`, which asks the project's token over the task socket);
5. the fake GitHub's `GET /__pushes` (read through the API server's service proxy) must list that
   ref at the worktree's `HEAD` commit, pushed with the project's token (a push without a
   `fake-good*` token is refused with 401 and not recorded); the worktree must be clean and
   0 commits ahead of `origin/probe-pushed`.

What it does not prove: the stand-in, not Claude Code, makes the commit and push (a signed-in Claude
Code needs an account), and the rewrite of `https://github.com/` to the fake is added by the stand-in
to its own git: a session's git environment is the daemon's (`GIT_CONFIG_*` is not inherited), so the
rewrite the daemon's own git has through `deploy/environments/local/fakes.yaml` does not reach it. The helper, the
token handed per task and the push itself are the product's.

#2255: the project's git author is set first. The session an agent starts over MCP (`create_worktree`)
must, with its own environment, show `gh auth status` using GH_TOKEN (the fake token is no real one, so
gh may call it invalid), give the author, and commit and push to the fake GitHub with the project's
token.

`crates/micold-daemon`'s
`task_tokens_git` test runs the same push with a task's environment on any machine. Without a
cluster, `scripts/tests/local-stack-session-probe.test.sh` runs the probe against a stub `kubectl`
and a stub `/api/ws`.

### Web client API coverage (#2120)

The web client talks to the orchestrator only over `/api/ws`; its HTTP side is the ops port
(`/healthz`, `/readyz`, covered by the `ops` suite). The same black-box run
(`scripts/local-stack/local-stack-session-probe.sh`) drives these requests on the real stack, after the
project is cloned and the fake `claude` session runs:

- covered: `list_daemons`, `list_providers`, `add_project` (by URL), `subscribe`, `create_session`,
  `open_terminal` (and its `terminal_output`), `end_session`, `list_sessions`, a refused `read_session` (a terminal
  session has no structured content), `rename_session` (refused at the project root, accepted in a worktree), `list_branches`, `create_worktree`, `get_settings`, `update_settings`,
  `list_changes`, `file_diff`, `edit_review` (`add`), `set_reviewed`, `get_review`, and a refused
  `list_changes` of an unknown location.
- **Permission modes of structured sessions (#2206, FR-016).** The stand-in `claude` also records the
  arguments of every launch (`/tmp/fake-claude-argv.<pid>`, one per line), and a structured launch
  (`stream-json`) then `exec`s the **real** Claude Code of the image, so the real CLI parses the flags
  the daemon built. The probe reads each command line from the daemon container and asserts: a
  structured create in `auto` launches `--permission-mode auto` with the prompt tool, the real process
  stays up, and the row shows `auto` (or, when the real CLI falls back, `default` with
  `auto_unavailable`); a create that names **no** mode launches `--permission-mode auto` too (the
  absent-mode default since #2206 M2, FR-005); `default` launches no `--permission-mode` and `plan` launches `--permission-mode
  plan`, each with its row; `set_permission_mode default` on the Auto session is answered `ok` by the
  real CLI; a terminal create launches no `--permission-mode` and a `permission_mode` on it is refused
  `not_structured`. Offline the real CLI reaches `system/init` with the requested mode before its
  sign-in failure, so no account is needed. A daemon build that omits the flag fails the assertion.
- `list_issues` (#2126 M10, FR-021): the session probe lists the fake GitHub's open issues.
- not covered, because each needs something the stack does not fake yet: `ping`,
  `review_status`, `list_pr_changes` and `set_reviewed` with `pr` (a fake `gh`/GitHub API);
  `list_tickets`, `get_jira_token`, `set_jira_token` (a fake Jira); `get_github_tokens`,
  `set_github_tokens`, `set_github_token`, `get_label_mapping`, `set_label_mapping` (settings
  writes that need their own persistence check); `forget_project` (it would drop the probe's
  project from later restart checks); the structured-session requests `open_transcript`,
  `close_transcript`, `send_prompt`, `answer_permission`, `set_effort`, `set_model` (a fake
  `claude` speaking stream-json; only the launch and permission mode of structured sessions are covered, above); `terminal_input`, `terminal_resize`, `close_terminal`; the other `edit_review`
  operations, `send_review` and `file_diff` with `force_large`.

## The fake GitHub and the missing `gh` (#2126, FR-021, FR-022)

`crates/micold-e2e/src/bin/micold-fake-github.rs` is the fake GitHub of the local stack and the
`tokens` suite: REST, `POST /graphql` (the orchestrator sends the very requests `gh api` would) and
git smart-HTTP through `git http-backend` over the bare repository `octo/repo` it creates at start.
It answers a bearer token starting with `fake-good`, answers `fake-<status>` with that status and
logs every request's `Authorization` header; `GET /__requests` returns that log. It never writes a
token value to its own log. A git push (`git-receive-pack`) needs a `fake-good*` token even for a
public repository and is served with `REMOTE_USER` set; `GET /__pushes` lists the pushes it served
(`repo`, `ref`, `commit`, `token`). It also serves the fake upstream MCP server under `/mcp/<name>`
(`micold_e2e::trackers::fake_upstream`, #2175 M17): `401` without an `X-Api-Key` starting with
`fake-upstream-good`, `400` when the agent's own `Authorization` arrives, `initialize` answers an
`Mcp-Session-Id` and any other call needs it. The log lists the credential each call carried (the
pod's own log says only that one was present).

It is the model of a worker as well, for the test `flow` of the `workers` suite (#3060). `POST /__model` sets the rules of
`crates/micold-e2e/src/sessions/fake_model.rs`, by which `POST /v1/messages` answers, and `GET /__model` returns what was asked.
The project of that test names it in its `.claude/settings.json`; the sessions of every other test are signed out. The rules,
`crates/micold-e2e/tests/workers/flow/rules.json`, have the worker call the program of the flow and do what it answers. When a new
CLI answers in other words, adapt them: the test prints what the worker's tools said.

**Why the existing tests missed the missing `gh`.** The daemon reads GitHub by running `gh`
(`micold-core/src/trackers/github.rs`, `Command::new(&self.gh)`), so on any host with `gh` every unit and
integration test passed; `deploy/environments/local/fakes.yaml` faked `claude` and rewrote clones to local files but
faked no `gh`; the #2120 kind e2e never called the issue list; and the daemon image was never
checked for the programs the daemon starts. Three things close it: `gh` is installed in the daemon
image, `scripts/checks/image-smoke.sh` fails naming any program of `scripts/checks/image-binaries.list` that an
image lacks (`scripts/tests/image-smoke.test.sh` removes `gh` and expects that), and
`crates/micold-daemon/tests/image_binaries.rs` fails when a `Command::new("<literal>")` in the daemon
or core sources names a program that list does not. The `tokens` suite reads the issue list
against the fake.

**The same gap for a session's autopilot tools (#2247).** The daemon image had `git` and `gh` but no
`jq`, `python3`, `mise` or `uptime`, which `scripts/autopilot/preflight.sh` and the other autopilot
scripts call, so every unit test passed and the preflight stopped the first session. The list's
`session` rows (`<binary> daemon session`) are those tools: `image-smoke.sh` smokes them like every
`daemon` row, `scripts/tests/session-tool-list.test.sh` fails when a script uses a tool of its fixed set
that is no `session` row (or a row no script uses), and the probe's `kx uptime`, `kx jq --version`
and `kx mise --version` prove them in the provisioned daemon. arm64 is checked at release only.

## The `tokens` suite, sub-epic B (#2126 M7, T058 to T060, FR-015, FR-021, FR-025, SC-012)

The release runs three provisioned daemons (`scripts/e2e/e2e-kind-daemons.sh` adds them through the client API, in the
sessions namespace, each the Deployment `micold-<id>` with its data directory `/var/lib/micold-daemon` on its own volume) in the
real daemon image; the third announces only `sessions` through `MICOLD_LINK_CAPABILITIES`, set on its Deployment, so the
orchestrator meets a daemon of an older release. The suite never starts a fake `claude`:
sessions are terminals, started through `create_session`, so only GitHub is faked. The fake takes
`--seed owner/repo` (public) and `--seed-private owner/repo` (git answers only a `fake-good*` token;
`deploy/e2e/fake-github/` seeds `acme/lib`, `globex/app`, `initech/core`, `octo/recovery`; `octo/repo` is public, git serves it without asking the credential helper, so a test that counts tokens needs a private one), and the suite reads
which token each git request carried from `GET /__requests` (`micold_e2e::trackers::fake_github::git_token`).

- `tests/tokens/flow.rs` (A, M3): tokens, mapping, reads through the orchestrator, on the first daemon.
- `tests/tokens/b_flow.rs` (T058): `acme-token` and `globex-token` by owner; clone, fetch (a terminal
  of the project runs `git fetch origin` with its task's token; the fake's count for the repository
  grows and every new request carries that token; forgetting a project and adding it again finds the
  clone and asks git nothing), a worktree from a new `issue-7-...`
  branch, and a terminal in three locations. Every git request for a repository carries that
  repository's token only; `get_held_tokens` lists three tasks with their project and token name and
  no value; no reply, log, argv or environment holds a value (SC-003); ending the sessions empties
  the list and leaves no `micold-tasks-*` directory (SC-004).
- `tests/tokens/migration.rs` (T059): the same private repository on both daemons; each daemon's
  `github/token` is seeded by `exec` and the daemon restarted (`kill -TERM 1`; the volume
  survives), then the suite waits for the token file to go. The token list grows by `daemon-<id>`,
  the registry keeps one row with two placements, and a retry (confirmation deleted, token and
  marker restored with the same id) changes neither. A terminal on the second daemon survives the first one's
  migrations. A daemon's own sessions end with its process: that is not tested.
- `tests/tokens/pairs.rs` (T060): the third daemon, a real daemon announcing `sessions` only, clones a
  public repository (`olden/repo`) and starts a terminal the old way: no error, no token on the fake's
  log, and `get_held_tokens` for it is refused `unsupported` (the client's "needs a newer daemon").
  `Cluster::hold_announcing` links a test daemon that announces another
  protocol version and capability set. Protocol 97 with no capability is online, listed with what it
  announced, and `get_held_tokens` for it is refused `unsupported` while the first daemon answers; 97 with
  `work-order/1` lists exactly that; 96 is `needs_update`, never online.

**Daemon git base.** `MICOLD_GITHUB_GIT_URL` (daemon environment; unset in production) points the
daemon's clones and a task's git at another forge than `https://github.com`, as the orchestrator's
`MICOLD_GITHUB_API_URL` does for its reads. `deploy/environments/e2e/tokens.yaml` sets it to the fake GitHub; a task's git
gets `url.<base>/.insteadOf = https://github.com/` so the remote's identity stays GitHub's.
`MICOLD_LINK_CAPABILITIES` (comma list, unset in production) replaces the capabilities a daemon
announces; kind only.

**Not covered on kind.** The new daemon against an older orchestrator: there is no older orchestrator
image and, by design, no production knob to make this one act older. The in-process `ws_*` tests
(`crates/micold-daemon/tests`) and `version_mismatch.rs` cover that direction. Failures print
`Api::diagnostics()`: both daemons' logs, the fake's log and its request list.
