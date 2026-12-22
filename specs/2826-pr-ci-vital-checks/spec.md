# #2826: Pull request CI runs the vital checks; main runs the full matrix

Status: **proposal, waiting for the owner's approval. No workflow changes in this PR.**

## Why

Measured on 55 completed `ci.yml` runs, 2026-12-19 to 2026-12-22 (new job names only; job durations from the Actions API):

| | runs | median runner-minutes | median wall | red |
|---|---|---|---|---|
| pull request | 38 | 282 | 47 min | 17 (45%) |
| push to main | 16 | 292 | 36 min | 10 |

The #2633 choice (e2e on every code PR, ~210 runner-min) has grown to ~280 as shards were added (listener, coordinator, local, upgrade). Most red PR runs are flakes in jobs unrelated to the change (below). The target stays 10-20 min and ~100 runner-min per PR (`ci-speedup-plan`).

## Audit

Medians of the job over its runs; `fail` is red jobs of that name in the 55 runs (any cause, not only flakes).

| Job | min | fail | Protects | Today on a code PR |
|---|---|---|---|---|
| classify, fmt+clippy, shell suites, assertion freeze, docs check | 0.2 / 2.6 / 11.5 / 0.3 / 0.3 | 1 | style, scripts, doc and assertion rules | planned by path |
| build + test (nextest, Postgres, 4 shards) + build archive | 5 each + 8 | 8 | Rust unit and in-process tests | planned by crate |
| core/build/timed/doc tests | 11.2 | 1 | release budgets, doctests | planned |
| diff coverage | 0.3 | 0 | 80% of changed lines | blocking |
| static Linux daemons (musl) | 11.2 | 0 | builds the remote-daemon release bundle; no test reads its artifact | every Rust PR |
| web client (jest, tsc) | 3.5 | 0 | client logic | client paths |
| web client e2e, mock API (chromium / firefox / webkit) | 7.3 / 8.5 / 11.0 | 1 / 0 / 0 | UI flows | client paths, 3 browsers |
| web client e2e, real stack (chromium / firefox / webkit) | 9.1 / 8.2 / 9.0 | 3 / 4 / 0 | client against real orchestrator and daemon | every code PR, 3 browsers |
| e2e images, built once | 7.4 | 0 | feeds every kind job below | every code PR |
| kube-e2e `base` (ops, restart, link, refusal, seeded matrix) | 8.7 | 0 | API, restart, link, refusal | every code PR |
| kube-e2e `auth`, `auth2` | 6.1, 6.0 | 1 | sign-in, sockets, refresh | every code PR |
| kube-e2e `tokens` | 8.8 | 5 | GitHub token, stateless restart, pod recovery (#2621, #2684) | every code PR |
| kube-e2e `pod` | 9.8 | 0 | daemons as StatefulSet pods; 16 token tests | every code PR |
| kube-e2e `provisioner`, `listener` | 9.1, 18.7 | 1 | daemon add/start/stop/remove, CRD listener | every code PR |
| kube-e2e `coordinator` | 15.5 | **10** | coordinator pods, board, queue, PR monitors | every code PR |
| kube-prod `prod` | 3.0 | 0 | production chart: Gateway, CNPG, secret scan, rotation | every code PR |
| kube-policy (Calico) | 5.2 | 0 | NetworkPolicy allow/deny | every code PR |
| compose example | 0.9 | 0 | `deploy/examples/compose` boots | every code PR |
| kube-chart (helm lint, image smoke) | 8.5 | 0 | chart renders, image runs | kube paths |
| kube-prod `local-a`, `local-b` | 13.7, 17.1 | 1 | kind-mode local stack (`mise run local-stack`) | every code PR |
| kube-prod `upgrade-a`, `-b`, `-c` | 16.0, 10.9, 11.4 | 1 | carry-over from the old sidecar local stack | every code PR |
| real-runtime archive, sandbox, sshd | 3.7, 8.0, 9.6 | 8 (sandbox) | OS sandbox limits, remote daemon over sshd | every code PR |
| mutants | 6 per shard | 1 | advisory | label, nightly |

Known flakes in the same window: coordinator shard 10 of 76 (13%), sandbox 7-8 of 77, tokens 5, real-stack Firefox 4, real-stack Chromium 3. Open flake issues: #2770, #2738, #2767, #2766, #2684, #2621.

## Proposal

Principle: a PR runs (a) every cheap check, (b) the one e2e per area its paths touch, in Chromium. Main, the nightly and `workflow_dispatch` run everything, as today, minus what is dropped. A skipped job already satisfies `ci complete` when the plan allows it (`planned_event` in `ci-complete-verdict.sh`).

### Tier 1: every code PR (cheap, planned by path as today)
classify, fmt+clippy, shell suites, nextest shards, test-extras, diff coverage, assertion freeze, docs check, web client jest/tsc.

### Tier 2: on a PR only when its paths select it
`scripts/ci-e2e-map.txt` maps path globs to targets; `ci-plan.sh` puts the result in the plan's `e2e` object and the jobs read it with `ci-plan-select.sh e2e-job|e2e-shard|browsers`.
| Check | Selected by | Scope on the PR |
|---|---|---|
| web e2e, mock API | client paths (as today) | Chromium only |
| e2e images + kube shards | the suite's own test directory under `crates/micold-e2e/tests/`, or the source it owns (map lines) | only the selected shards; a daemon-runtime path with no map line runs `base` |
| kube-prod `prod`, kube-policy, compose, local stack legs | `deploy/**`, `Dockerfile.orchestrator`, chart and kind scripts, `deploy/examples/**`, `scripts/local-stack*` | the selected ones; a kube path with no map line runs `base`, `prod`, `policy`, `compose`, `local` |
| sandbox against a real runtime | sandbox source, `packaging/sandbox/**`, `packaging/basic/**` | selected only by those |

The rule that keeps "every fix ships its e2e": a change under `crates/micold-e2e/tests/<suite>/` always runs that suite's shard on the PR, and a source path with no map line gets the floor above. The `full-ci` and `run-e2e` labels force Tier 3 on a PR.

### Tier 3: push to main, nightly, dispatch, `full-ci` and `run-e2e` labels
Everything left in the suite: Firefox and WebKit for the web e2e, all kind shards, kube-prod, policy, compose, local stack, sandbox, mutants (nightly). The release gate (`release-e2e-gate.sh`) is unaffected, because main stays full. Cost of the narrower PR run: a regression in a shard the map did not select shows up on main within ~35 min, and the existing red-main notification and `ci-triage` handle it.

### Drops (jaro, 2026-12-22)
1. **Local-stack carry-over (done):** shards `upgrade-a/b/c`, rows S5 and M1-M9, `deploy/e2e/previous-local-stack/`, `scripts/e2e-kind-upgrade.sh`, `scripts/lib/local-stack-migrate.sh`, its shell suites, `remove-old-layout` and `ci/local-sidecar.yaml`. Saves ~38 runner-min per run.
2. **UI tests run against the fake backend only (done, D5):** the real-stack web e2e (`client-e2e-stack`, `apps/client/e2e/stack/`, `playwright.stack.config.ts`, `mise run client-e2e-stack`), the process-mode local stack (`MICOLD_LOCAL_MODE=process`, now refused) and its shell suite are removed. The real stack stays covered by the kind jobs. Coverage that moves out of the browser: the stack specs' sign-in, reconnect and coordinator-queue gate-of-one cases; the kind suites (`signin::`, `restart`, `coordinator`) cover the server side.
3. **Containers are the only supported runtime (done in CI, D4):** the `remote daemon over a real sshd` job and the musl `linux-daemons` job are removed (no test read the bundle). `sandbox against a real runtime` stays, planned by path. The SSH remote-daemon feature code (`crates/micold-core/src/ssh`, `ssh_real` tests) is **not** deleted here: it overlaps epic #2492 ("Kubernetes is the only runtime"), whose open tasks T041-T057 remove it with the sandbox, `packaging/*` and sidecar mode.
4. **Not done in this PR (stage 2):** the legacy local stack with fixed daemons (`MICOLD_LOCAL_DAEMONS=N`, `daemons.count` in the local overlay, `local-stack-enroll.mjs`, rows L03-L07, L10, L12, B1, B2) and the chart's `daemons.mode: sidecar` plus the static `pod` StatefulSet (`ci/pod-mode.yaml`, `ci/daemon-pods.yaml`, the `pod` shard). `ci/tokens.yaml` runs three sidecar daemons that the `tokens`, `coordinator` and `restart` pod-recovery tests need, so they must move to provisioned daemons first. That work cannot run in the cloud (no kind), so it needs CI rounds and is sequenced with #2492.

### Merges
None needed: with the path map the compose example and the `local` legs only run when their paths select them.

### Estimated cost (runner-min, median job times above)
| PR kind | before | now |
|---|---|---|
| web client only | ~280 | ~15 (jest 3.5 + mock Chromium 7.3 + cheap checks) |
| daemon/orchestrator Rust change | ~280 | ~85 (cheap ~55, images 7.4, `base` 8.7, plus selected shard(s)) |
| chart/deploy change | ~280 | ~85 (images, `prod`, policy, compose, chart, `base`, local) |
| docs only | ~3 | ~3 |
| main / nightly | ~290 / ~530 | ~230 / ~450 |

## Implementation
1. **Tiering and drops (PR #2827):** `ci-plan.sh`, `ci-e2e-map.txt`, `ci-plan-select.sh`, `ci.yml`, `ci-complete-verdict.sh`, `ci-plan-miss.sh`, their tests and `ci-pipeline.md`.
2. **Stage 2 (a later PR, with #2492):** the fixed-daemon local stack and the sidecar/static-pod chart modes, with the tokens, coordinator and pod-recovery tests moved to provisioned daemons.

## Decisions (jaro, 2026-12-22)
- **D1** Tiers as above: approved ("go with recommendations").
- **D2** Path-to-shard map from test-directory ownership, floor `base`: approved.
- **D3** Only provisioned pods are supported: approved; shipped as stage 2.
- **D4** Containers only, no sshd or musl job: approved; CI jobs gone, feature code left for #2492.
- **D5** UI tests only against the fake backend: approved; the real-stack web e2e and process mode are gone.
