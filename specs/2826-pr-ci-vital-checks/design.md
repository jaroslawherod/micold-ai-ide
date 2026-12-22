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
| Check | Selected by | Browser / scope on the PR |
|---|---|---|
| web e2e, mock API | client paths | Chromium only |
| web e2e, real stack | client paths, or orchestrator/daemon source or `crates/micold-e2e/**` | Chromium only |
| e2e images + kube `base` | orchestrator/daemon source, `crates/micold-e2e/**`, kube paths | always the first kind check |
| kube `auth`/`auth2`, `tokens`, `coordinator`, `provisioner`, `listener`, `pod` | the suite's own test directory, or the source it owns (a path-to-shard map declared in `.gitattributes`, like `micold-kube`) | only the selected shards, plus `base` |
| kube-prod `prod`, kube-policy, compose, kube-chart | `deploy/**`, `Dockerfile.orchestrator`, chart/kind scripts, `deploy/examples/**` | as today, but not for Rust-only PRs |
| local stack on kind | `scripts/local-stack*`, local overlay, `deploy/helm/**` | after the drops below |
| sandbox | sandbox source, `packaging/sandbox/**` | |
| sshd | remote-daemon/ssh source | |
| musl daemon bundle | `scripts/remote-daemon-bundle.sh`, Cargo files, release workflow | |

The rule that keeps "every fix ships its e2e": a change under `crates/micold-e2e/tests/<suite>/` always runs that suite's shard on the PR, and a source path with no entry in the map falls back to `base` plus the `full-ci` label hint. The `full-ci` and `run-e2e` labels still force Tier 3 on a PR.

### Tier 3: push to main, nightly, dispatch, `full-ci` label
Everything left in the suite: Firefox and WebKit for both web e2e jobs, all kind shards, kube-prod, policy, compose, local stack, sandbox, sshd, musl bundle, mutants (nightly). The release gate (`release-e2e-gate.sh`) is unaffected, because main stays full. Cost of the narrower PR run: a regression in a shard the map did not select shows up on main within ~35 min, and the existing red-main notification and `ci-triage` handle it.

### Drops (jaro, 2026-12-22)
1. **Local-stack carry-over:** shards `upgrade-a/b/c`, rows S5 and M1-M9, `deploy/e2e/previous-local-stack/`, `scripts/e2e-kind-upgrade.sh`, `scripts/lib/local-stack-migrate.sh`, its shell suites, `remove-old-layout` and `ci/local-sidecar.yaml`. Saves ~38 runner-min per run. The migration is a one-off on the developer's machine and has been done.
2. **Legacy local stack with fixed daemons (`MICOLD_LOCAL_DAEMONS=N`):** the variable, `daemons.count` in the local overlay, the enrollment helper for static daemons, and rows L03-L07, L10, L12, B1, B2 (they all assume `local-<i>` daemon pods). Rows that stay: L01, L02, L08, L09, L11, L13, L14, L15, L16-L18, B3, S1-S4, with the provisioner/coordinator rows becoming the stack's daemon proof. `local-a` and `local-b` then collapse to one shard.
3. **Only provisioned pods are supported (jaro, 2026-12-22):** daemons exist only as pods the listener creates from `DaemonInstance` objects (#2689). Removed with their tests: chart `daemons.mode: sidecar` and the static `pod` StatefulSet (`daemons.count`, `ci/pod-mode.yaml`, `ci/daemon-pods.yaml`, `ci/local-sidecar.yaml`, `chart-daemon-pods.test.sh`), and the kube-e2e `pod` shard (9.8 min). `ci/tokens.yaml` runs three sidecar daemons today; the `tokens` suite, the `coordinator` suite and `restart`'s pod-recovery case are the tests that need them, so they move onto provisioned daemons (the `provisioner`/`listener` shards already show how). That move is the one non-mechanical part of the work: those are also the flakiest shards today (coordinator 10 red of 76, tokens 5 of 77), so it is a chance to fix their flakes (#2621, #2684) rather than carry them. **Not covered by this rule yet (D5):** the real-stack web e2e runs `scripts/local-stack.sh` in `MICOLD_LOCAL_MODE=process` (a daemon and orchestrator as plain processes, no kind), which is a second setup besides provisioned pods.

### Merges
- compose example (0.9 min, its own runner) joins the `prod` shard.
- `local-a` + `local-b` become one shard after drop 2.

### Estimated cost (runner-min, median job times above)
| PR kind | today | proposed |
|---|---|---|
| web client only | ~280 | ~25 (jest 3.5 + mock Chromium 7.3 + real-stack Chromium 9.1 + cheap checks) |
| daemon/orchestrator Rust change | ~280 | ~100-110 (cheap ~55, images 7.4, `base` 8.7, real-stack Chromium 9.1, plus selected shard(s)) |
| chart/deploy change | ~280 | ~85 (images, `prod`, policy, compose, chart, `base`) |
| docs only | ~3 | ~3 |
| main / nightly | ~290 / ~530 | ~230 / ~450 |

## Implementation (two PRs, per "fewer, larger PRs")
1. **Tiering:** `ci-plan.sh` gains `e2e` selectors (suites, browsers, kube extras, sandbox, sshd, musl) and tests; `ci.yml` jobs read them and the browser matrix is `[chromium]` on a PR, all three otherwise; `ci-complete-verdict.sh` and `ci_gate_covers_every_job.rs` learn the new allowed skips; `ci-pipeline.md` is updated. A plan test per row of the table above proves the selection, and a workflow test proves a push to main and a dispatch select everything.
2. **Drops:** removal of the carry-over, the fixed-daemon local-stack mode and the sidecar/static-pod chart modes with their rows in `e2e-inventory.txt`, specs and docs; `tokens`, `coordinator` and pod-recovery tests moved to provisioned daemons.

## Decisions for the owner
- **D1** Approve the tiers above (recommended), or keep `base` plus `auth` as the PR default for any runtime change.
- **D2** Path-to-shard map: start from the test directory ownership (recommended), fall back to `base` only.
- **D3** Provisioned pods only (decided): confirm it ships in the same PR as drop 2 (recommended), or as a third PR so the tokens/coordinator move gets its own review.
- **D5** Real-stack web e2e: keep process mode as a fast test harness, Chromium only on a PR (recommended; ~9 min, no cluster), or move it onto the kind stack with provisioned pods so the only thing under test is the supported setup (images + cluster + stack start, ~15-20 min per browser, and the process mode and its local-stack code go away).
- **D4** Musl daemon bundle and sandbox/sshd off ordinary PRs (recommended).
