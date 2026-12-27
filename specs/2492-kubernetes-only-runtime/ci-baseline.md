# CI baseline (before) - #2492

Before-measurements for SC-004 (CI cost) and SC-003 (test counts), SC-005 (line count). M13 repeats
every table after M11 and compares. Taken 2026-12-13 at `origin/main` 803f728d3.

## Method

Research R6. Runs chosen: the three most recent successful `ci.yml` runs on `main` whose head commit
changes at least one `crates/**/*.rs` file (checked with `git show --stat <sha>`).

```bash
gh run list --workflow ci.yml --branch main --limit 100 --json databaseId,conclusion,headSha \
  -q '.[]|select(.conclusion=="success")|"\(.databaseId) \(.headSha)"'
gh run view <id> --json jobs -q '.jobs[]|[.name,.conclusion,.startedAt,.completedAt]|@tsv'
```

Job minutes = `completedAt - startedAt` of each job that ran (skipped jobs excluded). Runner minutes =
sum of job minutes. All jobs ran on `ubuntu-latest` (job `labels` of the first two runs); no arm
runner appears, so there is no separate arm column. Longest pole = the longest single job.

| Run id | Head | Change | Jobs run | Jobs skipped |
|---|---|---|---|---|
| 49097154237 | bd2195d93 | feat(2349): answer a confirmation late (7 `.rs` files) | 15 | 9 |
| 48706241275 | 698d6b712 | 3 `.rs` files | 15 | 2 |
| 48642269424 | 9ec71e10a | 6 `.rs` files | 10 | 7 |

Resolve each with `gh run view <id>`.

## Result

| Run id | Runner minutes (sum of jobs) | Longest-pole job (min) | Rust test shards |
|---|---|---|---|
| 49097154237 | 235.6 | docs check (22.0) | 4 (`build + test`, shards 1/4 to 4/4, 9.4-10.5 each) |
| 48706241275 | 480.4 | docs check (36.6) | 1 (`build + test`, 26.7) |
| 48642269424 | 281.6 | docs check (32.6) | 1 (`build + test`, 24.8) |
| **Median** | **281.6** | **32.6** | **4 on current `main`** (1 before the shard change) |

Jobs named for removed runtimes (the SC-004 targets), minutes per run in the order above:

| Job | 49097154237 | 48706241275 | 48642269424 |
|---|---|---|---|
| `sandbox against a real runtime (linux)` (`sandbox-runtime`) | 21.3 | 26.7 | 31.9 |
| `remote daemon over a real sshd (linux)` (`ssh-remote`) | 17.3 | 26.7 | 31.9 |
| `static Linux daemons (musl)` (`linux-daemons`) | 21.0 | 36.4 | 31.9 |
| Sum of the three | 59.6 | 89.8 | 95.7 (median 89.8) |

Caveat: job `startedAt` to `completedAt` on `ubuntu-latest` includes runner queueing and, in the two
older runs, many jobs share nearly one wall time (36.4, 31.9), so job minutes there are an upper
bound, not CPU time. M13 uses the same method on three new runs, so the comparison is like for like;
read a drop in the median runner minutes together with the fall in job count (24 listed jobs on the
newest run) and the removed jobs above.

## SC-005 line count baseline

`git ls-files 'crates/*.rs' | xargs cat | wc -l` = **414865** lines (the goal: at least 25,000 fewer).

## SC-003 test counts (`cargo test -p <crate> --all-targets -- --list`)

Sum of the `N tests` line of every test binary (unit, integration, doc excluded by `--all-targets`).

| Crate | Tests | Test binaries |
|---|---|---|
| micold-core | 4560 | 30 |
| micold-daemon | 2991 | 139 |
| micold-e2e | 74 | 11 |

M13 recounts the same way; a fall is explained by the removed-test list of each removal PR (FR-009).

# After the last removal (M13, T056)

Taken 2026-12-27. The last removal is 7b3eb2d4f (M11 and M12, #3040).

## Method, and where it differs from T001

- **Runs**: T001 took three *successful* runs. `main` was red for most of the time after 7b3eb2d4f, so only one
  run was green, and CI's plan skipped its `web client` and `web client e2e` jobs, so no after-M11 run has
  every job green. The other two are completed runs with one failed job each. That job ran to its
  end, so the durations count in full. Each head changes a `crates/**/*.rs` file.
- **Before-values computed again**: the runner minutes and longest poles in the T001 table above cannot be
  reproduced from the API (for example `docs check` is 22.0 min there and 0.2 min in the API). The table below
  uses one script for all six runs: `completed_at - started_at` of each job that was not skipped, from
  `gh api repos/{owner}/{repo}/actions/runs/<id>/jobs`. Read SC-004 from this table, not from the T001 one.

| Run id | Head | `.rs` files | Result |
|---|---|---|---|
| 51916923704 | 7b3eb2d4f | 5 | `web client e2e (chromium)` failed, the rest passed |
| 51917115067 | a81745e39 | 10 | success |
| 51922330024 | a85efe1e7 | 233 | `production path end to end on kind (local-a)` failed, the rest passed |

## Result

| | Run id | Jobs run | Runner minutes | Longest pole (min) | Three removed jobs (min) | kind jobs: count, min | Other jobs (min) |
|---|---|---|---|---|---|---|---|
| before | 49097154237 | 15 | 109.8 | web client e2e (17.7) | 38.5 | 0, 0 | 71.3 |
| before | 48706241275 | 15 | 172.1 | orchestrator on kind (33.7) | 38.4 | 2, 50.0 | 83.7 |
| before | 48642269424 | 10 | 98.2 | build + test (24.8) | 35.8 | 0, 0 | 62.5 |
| | **Median before** | **15** | **109.8** | **24.8** | **38.4** | | **71.3** |
| after | 51916923704 | 29 | 310.1 | build + test (26.0) | 0 | 14, 192.1 | 118.0 |
| after | 51917115067 | 25 | 244.4 | orchestrator on kind, workers (24.0) | 0 | 14, 191.2 | 53.2 |
| after | 51922330024 | 29 | 308.4 | orchestrator on kind, workers (24.0) | 0 | 14, 190.9 | 117.5 |
| | **Median after** | **29** | **308.4** | **24.0** | **0** | | **117.5** |

- `sandbox-runtime`, `ssh-remote` and `linux-daemons` are gone. They took about 38 runner minutes per run.
- Total runner minutes **rose** from 109.8 to 308.4. The 14 kind jobs of an after-run take about 191 minutes.
  Two of the three before-runs ran no kind job and one ran two; the shards came with other features. The browser
  matrix of the web client e2e job is larger too.
- The longest pole fell by 0.8 minutes, which is within the spread of the runs (17.7 to 33.7 before).

# SC-001 to SC-007 (M13, T057)

Checked at `origin/main` ae9aae396 unless a row says otherwise.

| Criterion | Result | Evidence |
|---|---|---|
| SC-001 | Met | No code in `crates/` starts `docker`, `podman`, `sshd` or a sidecar, except the kind test harness (`micold-e2e/src/fleet/cluster.rs` runs `docker` or `podman exec` on a kind node; SC-001 exempts it). `ssh` is started in one place, `trackers/github.rs` (`ssh -G`, which reads the local config to resolve a GitHub alias and makes no connection); git also uses `ssh` for SSH remotes. Neither runs a daemon or a session. `runtime_variants::kubernetes_is_the_only_kind_and_runtime` passes |
| SC-002 | **Not met** | No milestone merge commit that ran code jobs has a fully green CI run on `main`; see the table below. Every PR head had a green `ci complete` before its merge. Green `main` runs came only on later commits; see below the table |
| SC-003 | Met, by the lists and samples | Counts and removed tests below. `tdd/verification.md` found one weakened guard; this PR restores it (`every_kind_is_listed`, `every_runtime_is_listed`) |
| SC-004 | **Not met** | The three jobs are gone. The longest pole fell from 24.8 to 24.0 minutes. The total runner minutes rose from 109.8 to 308.4 |
| SC-005 | **Not met** as written | 414,865 lines before, 508,575 at 7b3eb2d4f, 485,919 at ae9aae396: other features added more than this one removed. The ten commits of this feature remove 26,809 lines net, above the goal of 25,000. #3002 (issue #2998, not counted) removes another 28,905 |
| SC-006 | Met | No page, link or command starts a daemon outside Kubernetes. One stale sentence in `docs/user-guide/orchestrator-mode.md` ("starts the ordinary daemon, exactly as before") is corrected in this PR. `docs check` passes on a81745e39 |
| SC-007 | Met | `runtime_variants::a_registry_of_removed_runtimes_loads_unsupported_and_is_saved_unchanged` passes |

#2459 and #2457 are closed.

## SC-002: CI on each merge commit

| Milestone | Merge commit | Run on `main` |
|---|---|---|
| M0 | f594a25b4 | green, docs only: the code and kind jobs were skipped |
| M1 | 0018ed73e | failed: network policy (Calico), production path, shell suites |
| M2 | bb42ac3be | failed: network policy (Calico), production path |
| M3 | b571e0025 | failed: web client e2e on the real stack; the kind jobs passed |
| M4 | 2e6edd6d2 | failed: web client e2e on the real stack; the kind jobs passed |
| M5a | 838fe9935 | cancelled |
| M7 | 35cf4f489 | failed: build + test shard 1/4, the sandbox job; the kind jobs passed |
| M5b | fadcc0e60 | cancelled |
| M6 | cf7db6380 | cancelled |
| M8 to M10 | a6bff5c9b | cancelled |
| M11, M12 | 7b3eb2d4f | failed: web client e2e (chromium); the kind jobs passed |

First green `main` run seen after a milestone: M5b on 04ee592f8 (run 51347742605), M6 on 668a81a97
(51850247692, shell suites, fmt and chart jobs skipped by the plan), M8 to M10 on 622b80b20 (51873148207),
M11 and M12 on a81745e39 (51917115067, web client jobs skipped by the plan).

On the PR heads the kind jobs ran and passed for M3, M5b, M6, M8 to M10 and M11/M12. For M1, M2, M4, M5a and M7
CI's plan skipped most of them.

## SC-003: test counts (`cargo test -p <crate> --all-targets -- --list`)

| Crate | Before | After |
|---|---|---|
| micold-core | 4560 | 4079 |
| micold-daemon | 2991 | 2049 |
| micold-orchestrator | (part of daemon and core) | 1963 |
| micold-e2e | 74 | 153 |
| Sum | 7625 | 8244 |

After is ae9aae396, without the two tests this PR adds. 1,703 test names of 803f728d3 no longer exist (renames
included). By the commit that removed them:

| Commit | Names | Why |
|---|---|---|
| M8 to M10, a6bff5c9b | 558 | removed runtimes: `removed-tests-m8.md` |
| M6, cf7db6380 | 106 | other `kind` values and retired settings: the table in PR #3013 |
| M11, 7b3eb2d4f | 5 | the basic image |
| #3037, a85efe1e7 (#2999) | 561 | another issue: desktop-window leftovers |
| #3002, 2ae040b72 (#2998) | 466 | another issue: core modules unused since the desktop app |
| three others | 9 | other issues |

The rows add to 1,705, two more than the total; the difference was not traced.

The removals were checked by these lists and by samples (`tdd/verification.md`), not one by one.
