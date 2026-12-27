# Assertions removed from the local-stack suites (FR-017, #2657 M1)

Every group below is "sidecar-only": it asserted the sidecar topology (the built-in Postgres, daemons as containers of the
orchestrator pod, `ci/local.yaml`) or the old layout (`postgres/`, `orchestrator/`, `daemon-<i>/`). None is dropped without a
successor: the table names where the behaviour is checked now. Derived from `git diff <merge-base> HEAD` of the five files; the
sidecar render checks of `chart-local.test.sh` live on, unchanged, in `scripts/tests/chart-local-sidecar.test.sh` (the fixture
`ci/local-sidecar.yaml`, which M2 migrates from).

| File | Removed assertion | Reason | Successor |
|---|---|---|---|
| `chart-local.test.sh` | `ci/local.yaml` renders; Postgres StatefulSet with a pinned image, its Service on 5432, its Secret with password and URL | sidecar-only (built-in Postgres) | CloudNativePG `Cluster` in the production render (S1, P1); `chart-local-sidecar.test.sh` |
| `chart-local.test.sh` | orchestrator config names the URL file; database config and Secret mounted | sidecar-only | production render is identical but for the five groups (S1) |
| `chart-local.test.sh` | API on pod loopback with both origins allowed | sidecar-only (access) | the overlay's allowed origins (group c of FR-002), S1 |
| `chart-local.test.sh` | sidecars `daemon-0`, `daemon-1` with seeds `seed-0`, `seed-1`; `SEED_DEMO` on seed-0 only; each daemon on its own `hostPath` with `HOME` inside it | sidecar-only | StatefulSet pods with a PVC each bound to `daemon-pvc-<i>` (S1, L03, L08); demo seed on daemon 0 (L02) |
| `chart-local.test.sh` | `daemons.resources` on every daemon container and on no other; schema refusal of `resources.cpu`; `ci/tokens.yaml` bounded daemons | sidecar-only (the container list of one pod) | same keys on the daemon pods (S1 `daemons.resources`), L05 live; the `tokens` fixture assertion stays in `chart-local-sidecar.test.sh` |
| `chart-local.test.sh` | fakes' `PATH`, git rewrite and API URLs on the daemon sidecar | sidecar-only | group (b) of FR-002 on the daemon pods (S1), L06 live |
| `chart-local.test.sh` | the daemon sidecar's image `micold-daemon:local`; daemon-0 state on the data PVC | sidecar-only | group (a) images; L08 |
| `local-stack-kind.test.sh` | image build and load commands, the `helm upgrade --install ... ci/local.yaml` line, the port-forward lines | sidecar-only (old values and three loaded images) | rewritten for the pod topology (S2): values sources, loads incl. pull policy, forwards |
| `local-stack-kind.test.sh` | default data directory has `postgres`, `orchestrator`, `daemon-0`; generated Postgres password mode 0600; same password across reruns; `--set-file postgres.password` | sidecar-only (old layout) | layout `dumps/`, `orchestrator-pvc/`, `daemon-pvc-<i>/`, `secrets/` with modes (S2, L08); no secret in argv (S2, L15) |
| `local-stack-kind.test.sh` | one sign-in line per daemon targets `-c daemon-<i>` | sidecar-only (target moved) | `pod/micold-daemon-<i> -c daemon` (S2, L04) |
| `local-stack-kind.test.sh` | reuse restarts `deployment`; stopped-node, mount-refusal, lock, down/reset, ephemeral and daemon-count cases keyed on `postgres/marker` and `orchestrator/marker` | sidecar-only (marker paths) | same cases on the new directories (S2); live L07..L12, B3 |
| `local-stack-doctor.test.sh` | stub answers and expectations for `deployment/micold-orchestrator -c daemon-<i>` | sidecar-only | `pod/micold-daemon-<i> -c daemon`, same checks and summary |
| `local-stack-session-probe.test.sh` | restart `daemon-0` through `kill 1` in the orchestrator pod's container | sidecar-only | `kill 1` in the daemon pod's container (L06) |
| `deploy/helm/micold/README.md` | `daemons.count` row describing sidecars of the orchestrator pod | sidecar-only | the production StatefulSet rows; the sidecar mode is the M2 fixture only |

## BUG-2925 (published ports instead of port forwards)

| File | Removed assertion | Reason | Successor |
|---|---|---|---|
| `local-stack-kind.test.sh` | "API and web forwarded" (the two `kubectl port-forward` calls); "port overrides reach ... the forwards" | the script starts no forward | no `port-forward` call; the kind config's two loopback mappings; the ports in the config and `webPort` |
| `local-stack-kind.test.sh` | "TERM keeps the cluster" on a default run | the default run returns, so there is nothing to TERM | "up returns after the summary", "the cluster is kept"; TERM is checked on the ephemeral run |
| `local-stack-kind.test.sh` | "an exited port-forward stops the stack" (`STUB_FWD_EXIT`) | no forward can exit | L07 (e2e): the ports answer after the pods are deleted |
| `e2e-kind-local.sh` | L07: TERM keeps the cluster, then probe through fresh forwards on 18730/18731 | the command has returned; nothing to TERM | L07: web and orchestrator pods deleted, probe on the published ports |
