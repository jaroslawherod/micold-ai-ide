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
