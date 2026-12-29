# CI speed: measurements and options

Measured on 2026-12-29 from the GitHub API and job logs: the last 50 merged pull requests (merged
2026-12-28 07:07 to 2026-12-29 13:35 UTC), their `ci.yml` runs, and the `main` pushes of the same
window. Times are minutes. **Replay** and **estimate** mark figures that were not measured.

## Recommendation

1. **Get more than 20 concurrent jobs.** This is the largest saving and changes no code. In the
   replay, a limit of 40 takes the median push-to-green from 52 to 36 and the p90 from 107 to 44.
2. Then fix the tests that fail across unrelated branches, and take the small cuts below.
3. **Do not split crates, adopt Bazel or move to Go to speed up CI.** Each costs far more and saves
   less.

## Where the time goes

| Measure | n | median | p90 |
|---|---|---|---|
| Push to `ci complete`, green non-draft runs | 54 | 58 | 88 |
| First run of a merged head commit to its first green run | 50 | 59 | 117 |
| The same runs with e2e on kind | 38 | 65 | 103 |
| The same runs without | 16 | 23 | |
| Pull request opened to merged | 50 | 159 | 702 |

**Runners.** Across all CI runs of the window, the number of jobs running at once never exceeded 20,
and was exactly 20 for 43% of the time. 20 is the
[limit of GitHub Free](https://docs.github.com/en/actions/reference/limits) (Pro: 40, Team: 60).
The plan of the account is not visible to the API token, so the limit is inferred. Jobs that waited
more than 10 minutes did so while 19 or 20 jobs ran. A full run has about 30 jobs. On the critical
path, waiting averages 26 of 56 minutes.

**Critical path.** The job that finished last in the 54 green runs: a kind e2e job in 38 (`workers`
15, `core` 14, `tokens2` 5, `listener2` 1, a `local-*` leg 3), Chromium e2e of the web client in 9,
others in 7.

| Job (medians) | runs | queue (p90) | setup | compile | tests | total run |
|---|---|---|---|---|---|---|
| `build + test` | 32 | 5 (26) | <1 | 9 | 19, plus 2 for the coverage report | 29 |
| kind `workers` | 20 | 17 (35) | 1 | 0 | 25, cluster start included | 26 |
| production path `local-d` | 19 | 7 (20) | 1 | 0 | 23 | 24 |
| web e2e, one browser | 13 to 31 | 4 to 7 (12 to 16) | 2 | 0 | 18 to 22 | 20 to 23 |
| kind `core` | 36 | 9 (29) | 1 | 0 | 18 | 19 |
| `e2e images` | 38 | 9 (30) | 1 | 9 to 10 (release 7, e2e suites 3.5) | 0; images 1.4 | 12 |
| `build, timed and doc tests` | 32 | 7 (32) | 1 | about 8 | about 2 | 11 |
| `shell suites` | 44 | 5 (25) | 1 | inside some suites | 5 | 6 |
| `web client` | 31 | 4 (17) | 1 | 0 | 3 (Jest), 1 (export) | 5 |
| `fmt + clippy` | 32 | 7 (31) | <1 | 2 | 0 | 3 |

Inside the slow jobs:

- `build + test` runs 9,257 tests in 184 test binaries. Test time sums to 4,732 s over 1,210 s of
  wall time, so about four at a time. `micold-orchestrator` integration tests are about 80% of the
  sum; `worker_pods` alone is 1,609 s.
- Only the four workspace crates compile there; dependencies come from the cache.
- Playwright runs 664 tests on 2 workers per browser.
- Kind suites run with `--test-threads=1`.

**Runner time.** 32,800 runner-minutes for the merged pull requests' runs and `main`: kind, policy
and compose 17,700; web e2e 5,200; Rust test, extras and lint 5,000; e2e images 1,700; mutants 900.
Pushes to `main` took 9,600 of them (29%).

## Repeated runs

207 runs of the merged pull requests' branches; median 3 per pull request, p80 7, maximum 27.

| Outcome | runs | runner-minutes |
|---|---|---|
| green | 70 | 12,000 |
| superseded by a newer push | 83 | 1,600 |
| cancelled by `fail-fast` (a cheap check was red) | 32 | 5,600 |
| red | 13 | 3,200 |
| cancelled otherwise, or running | 9 | 500 |

10 runs had a second attempt. 19 of the 50 pull requests merged `main` into their branch at least
once (68 merge commits), although the ruleset does not require an up-to-date branch
(#3201).

**Failures that are not the pull request's own** (the same test failed on branches that differ, or
on `main`; flaky and broken-on-`main` are not told apart):

- `tuning::t5_without_the_listener_…` (kind `workers2`, #3200);
- `desk-bottom.spec.ts` (WebKit, #3102, closed); `default-models.spec.ts` (#3184, fixed by #3187);
- `no-daemon-` `toHaveCount` in the `local-a` leg (#3133);
- `micold-orchestrator` `worker_pods` tests that fail after about 22 s, a different one each time
  (#2979, #3121, #3185, #3190, #3193).

Also frequent, but real findings: the platform import check (`docs check` with `shell suites`), and
`mutants` whose unmutated baseline failed on the branch.

## What CI selects

143 pull-request runs with a readable plan:

- all e2e in all three browsers: 63 (44%). Plan reasons seen often: a change to
  `ci-kind-checks.txt` or `ci.yml`, the `ci:full` label, a whole-workspace selection;
- all four crates: 102 (71%); no crate: 38; three crates: 3.

Changed areas of the 50 pull requests: docs 28, specs 25, web client 23, orchestrator 21, core 20,
scripts 20, daemon 11, e2e 8. Of the 25 that touched a crate, 20 touched `micold-core`, so almost
every Rust change rebuilds and retests everything.

## Options

The **replay** re-runs the measured job durations and dependencies of every run in the window
against a concurrency limit. At 20 it gives median 52 and p90 107 (actual 56 and 103), so treat
differences of a few minutes as noise. It does not model that runs cancelled early would now get
further.

| # | Option | Saving | Effort | Protection lost |
|---|---|---|---|---|
| 1 | 40 concurrent jobs (GitHub Pro on the owner account, after checking the plan; or ask GitHub Support) | replay: median 52 → 36, p90 107 → 44 | minutes, a subscription | none |
| 2 | Fix the failures listed above | each avoided red saves a whole cycle of about an hour | per test | none |
| 3 | If the limit stays at 20: on `main` pushes run Chromium only and the pull-request kind legs; all of it nightly | replay: median 52 → 46, p90 107 → 89 | small | a break in Firefox, WebKit or a full-set kind test shows up to a day later, over several merges; the release has to dispatch a full run |
| 4 | Playwright `workers: 4` | estimate 35% of test time: replay median 52 → 48 at 20; little at 40 | one line, then watch for flakes | none; risk of timing flakes |
| 5 | `e2e images`: compile the e2e suites beside the release build, or in the jobs' own cache | estimate 3.5: replay median 36 → 34 at 40 | small to medium | none |
| 6 | Orchestrator tests: more test threads, and replace real-time waits in `worker_pods` | estimate 6 on `build + test` | try threads first (small); waits are medium | none |
| 7 | Split kind `workers`, `local-c`, `local-d` in two | replay: with a limit of 40, median 36 → 33; **nothing at 20** | medium | none |
| 8 | Narrow selection: full e2e on fewer runs (`ci:full` use, `ci-kind-checks.txt` changes) | runner time, not measured | small | a wrong plan is found only on `main` |
| 9 | Move `tokens-ts-drift` (300 s) and `retired-env-release` (263 s) out of `shell suites` into the job that already compiles | runner time, under 5 per run | small | none |

With 4, 5 and 6 together, the replay gives median 45 at 20 and 32 at 40.

Not worth it now:

- **sccache**: dependencies are already cached; the workspace crates that miss are the changed ones
  and their dependents, and linking is not cached (estimate: little gain).
- **nextest archives and test shards**: removed in #2845 because each hand-over waited for a runner.
  Reconsider only with option 1.
- **Bigger runners**: GitHub's larger runners are for organizations on Team or Enterprise, and a
  self-hosted runner on a public repository runs code from forks.
- **Image reuse**: already done (#2473).

The repository's cache is also at its 10 GB limit (10.3 GB, 15 entries, two 1.3 GB
`test-extras` entries), so entries are evicted.

## Crate split

`micold-core` has 149,000 lines of source. References between its domain folders (`crate::…` paths,
test modules and comments left out):

| Folder | lines | uses |
|---|---|---|
| `platform` | 36,600 | sessions 51, workspaces 38, coordination 25, trackers 13, fleet 12, access 9, review 6 |
| `coordination` | 25,900 | fleet 20, platform 11, sessions 10, access 6, workspaces 6, trackers 2 |
| `sessions` | 20,300 | platform 22, workspaces 6, access 2, fleet 2 |
| `fleet` | 18,400 | platform 36, sessions 9, coordination 7, workspaces 6, access 3, trackers 1 |
| `workspaces` | 13,800 | review 55, trackers 19, platform 15, sessions 11, fleet 3, access 2 |
| `review` | 12,900 | platform 5, sessions 2, trackers 2, workspaces 1 |
| `access` | 12,100 | fleet 11, platform 10, trackers 5, coordination 1, sessions 1, workspaces 1 |
| `trackers` | 8,600 | review 22, platform 21, workspaces 3, sessions 2, access 1 |

19 of the 28 pairs depend on each other, and all eight folders form one cycle. `platform`, the
intended base, imports every domain (912 entries in `platform-imports.baseline` across the crates).

Order, if it is done for other reasons:

1. Move the wire types (`platform/protocol`, `platform/client_api`) and settings that name domain
   types into a crate above the domains.
2. Work off the platform baseline until `platform` imports no domain; make it the base crate.
3. Break the remaining pairs from their smaller side (several are 1 to 3 references).
4. Extract leaf domains first; keep `micold-core` as a facade that re-exports them.

For CI it gains little. `micold-daemon` and `micold-orchestrator` use nearly every domain, so both
still rebuild and retest. The most changed folders (`coordination` and `platform`, 14 pull requests
each) are the most central. The orchestrator also depends on the daemon (`github_http`,
`orchestrator_link`, `carrier`); moving those out would spare the orchestrator a rebuild only for
daemon changes without core changes, which were 3 of 50.

## Bazel

What it adds over today: a remote cache of build actions and of test results, so an unchanged target
is neither rebuilt nor retested.

- Its Rust unit is the crate. 20 of the 25 crate-touching pull requests changed `micold-core`, which
  invalidates every crate and every test. Without a finer split, at most about 5 in 25 would hit for
  Rust tests (estimate from those counts).
- Path selection already skips Rust for client-only and documentation changes.
- Kind e2e, the largest cost, needs a live cluster and images; its results are not safely cacheable.
- It needs a remote cache service; the GitHub cache is already full.
- Cost (estimate, large): `BUILD` files and `rules_rust` for four crates and 184 test binaries,
  JavaScript rules for Expo, Jest and Playwright, image rules in place of the Dockerfiles, and
  rebuilding the coverage gate, mutants, the PostgreSQL tests and the plan scripts.

Verdict: no.

## Go

About 557,000 lines of Rust (source 317,000, tests 240,000), plus 92,000 lines of TypeScript.

**What Go could shorten:** compile and link. That is 9 of 29 minutes in `build + test`, about 10 of
12 in `e2e images`, 2 in `fmt + clippy` and about 8 in `test-extras`.

**What it would not:** 19 minutes of Rust tests that mostly pass through time and PostgreSQL, every
kind and Playwright job, image and cluster start, and the web client.

Replay with all of that compile time gone (an upper bound): median 52 → 39 at a limit of 20, and
36 → 27 at 40. With 80% gone: 42 and 28. So a limit of 40, without touching code, does better than
a rewrite at 20.

**Cost (estimate):** months of the whole project's output with features frozen or written twice; a
rewrite of the shared core, the daemon, the orchestrator and their tests; new generation of the
TypeScript protocol types (today `schemars` on the Rust types); and new CI, coverage, mutation and
release tooling.

**What Rust gives this code today:** exhaustive matching and `Result` over a large state and protocol
model, data-race freedom in a concurrent daemon and orchestrator, a compile-time boundary that keeps
the core free of UI and PTY code, one definition of the protocol types for both servers, and small
static binaries. Go would keep the last; the others would become tests and review.

**Parts worth writing in Go:** none. A Go component would add a second toolchain and a generated
copy of the shared types, and no existing part is both slow to compile and independent of the core.
A new, self-contained Kubernetes controller would be the one case to weigh, on its own merits and not
for CI speed.
