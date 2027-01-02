# The CI pipeline

The default branch requires one check: **`ci complete`** (`.github/workflows/ci.yml`). Linux only.

## Documentation-only changes

Every run is classified as documentation-only or code-affecting (`scripts/ci/classify-change.sh`). A
documentation-only change runs `classify change`, `docs check` and `ci complete`; nothing is compiled.

The documentation set is declared in `.gitattributes` as `micold-docs`; every other path is code.
`scripts/tests/documentation-set.test.sh` pins the verdicts, and
`crates/micold-core/tests/documentation_is_not_read.rs` fails a test that reads a documentation path
without an exception.

`docs check` always runs. It requires some pages to exist, runs `site/checks/page-set.sh` (every page is
in `SUMMARY.md`), `media-references.sh` and `links.sh --sources` (links and anchors resolve), and the
user-guide gate: a `feat:` PR that touches a `micold-user-facing` path must touch the user guide.
No path is declared user-facing today.

## Code changes

`classify change` also sets `rust`, `client` and `packaging` from `.gitattributes`. The build plan
(`scripts/ci/ci-plan.sh`, preview with `mise run ci-plan`) then picks the crates and their dependents,
the client jobs, the shell suites and the e2e jobs for the changed paths. Pushes to `main`, pull requests
and merge groups are planned the same way; a push to `main` that only repeats a tested pull request run
skips the covered jobs.

A test may read another crate's sources, so the plan also selects that reader (#3370):

- a file under a crate's `src/` selects the crates that name it, or a directory above it, as
  `<crate dir>/src/…`. Write such a path whole: one built from parts is not seen;
- a test that walks every crate declares it with a `//! ci-reads: every crate` line, and its crate runs
  with every changed `.rs` file of a crate.

### Only some tests of a crate

A crate selected for its test files alone (a changed test, a test that reads a changed path or walks every
crate) builds and runs only the test targets and modules that reach those files (#3472,
`scripts/ci/ci-test-select.py`). A crate with a changed source, or a dependency on one, runs every test.
`build + test` does this; lint, the build and the doctests stay per crate.

- A module is reached when it changes, or names a reached module (`crate::x`, `super::x`, a `use` group,
  a bare path beside a glob import or in the parent), or reads its file by name.
- A changed target root (other than new `mod` lines), a macro, or an `impl` for a type from elsewhere takes
  the whole target.
- A fixture or other data file, a file no target compiles, a test file a source names, or a module tree the
  plan cannot read takes the whole crate.
- A test that walks directories (`CARGO_MANIFEST_DIR` with `read_dir`, or the wiring check) is taken to read
  the crate's test files and runs with them. One that reads only sources or data says so with a
  `//! ci-reads: no test files` line.

What a pull request no longer runs: a test that depends on a changed test module in a way the plan does not
see (for example a path built from parts). The nightly runs everything.

#### Measured (#3509)

Successful pull-request runs from 2027-01-01 16:08 UTC (#3495 merged) to 2027-01-02, `build + test (ubuntu-latest)`
job time:

| Runs | Tests run | Count | Job time, median (range) |
|---|---|---|---|
| every test | about 10,400 | 13 | 41 min (36 to 53) |
| only `micold-core` narrowed | about 5,450 | 5 | 45 min (36 to 51) |
| `micold-core` and `micold-orchestrator` narrowed | 27 and 33 | 2 | 4.5 min (both) |

Skipping `micold-core` tests alone saved no job time that shows above the spread between runs: in three full runs
their durations summed to 200 to 339 s, against 6,700 to 8,800 s for `micold-orchestrator` and 570 to 618 s for
`micold-daemon` (summed over test threads, not wall time). The saving comes when `micold-orchestrator` is narrowed.

The one nightly of the period (run 53241509130) passed `build + test`; its failed job was `mutants on the diff`. No
failure that the narrowed selection let through was found.

### What narrows the selection

Every doubt still selects everything. A comment line in Rust names nothing. Each narrowing gives up something (#3205):

| Change | Selects | Not run | Still catches it |
|---|---|---|---|
| a file under a crate's `tests/` or `benches/` | that crate and the crates that name its path; no kind job for it | the dependents' tests, which do not compile it | a path built from parts that the plan cannot read: the nightly |
| a script, doc or `packages/protocol` file that crates name | the readers: a test's crate alone, a source's crate and dependents | other crates' tests | a path a crate builds from parts without the file name: the nightly |
| a documentation path | readers of its full path only | a reader that joins the file name | `documentation_is_not_read.rs`, the nightly |
| `scripts/ci/ci-kind-checks.txt` | every kind shard | the Rust workspace, Firefox, WebKit, `prod`, `policy`, `compose`, `local` | the nightly |

## E2E by changed path

`scripts/ci/ci-e2e-map.txt` maps paths to the kind jobs (`core`, `provisioning`, `auth2`, ...), `prod`,
`policy`, `compose`, `local` and the web client browsers. A pull request runs what its paths need, in
Chromium. A push to `main` runs what its paths need too, in Chromium, Firefox and WebKit, with every client
spec (#3369). The nightly, a dispatch, a release and the `run-e2e` label select everything.
[Declare a kind check](kube-e2e.md#declare-a-kind-check) explains how checks are split between jobs.

### What a push to main gives up

A push to `main` used to run every e2e job. Narrowed by path (#3369, about a quarter of its runner-minutes):

- a break in a job the push's paths do not select is found by a later push that selects the job, or by the
  nightly, up to a day later. A nightly that is already red can hide it;
- a red e2e job is not run again by the next push unless that push's paths select it, so a green push does not
  say the break is gone;
- a release of such a commit dispatches a full run first: a job the push left out is missing to the release gate
  (`scripts/ci/release-e2e-gate.sh`). Every e2e job must still be green on the release commit.

## Browser tests against a real orchestrator

`client e2e real` runs the tests of a task's steps, a task's named flow and a project's flow with a real orchestrator, real daemons and
the flow program, in Chromium (`mise run client-e2e-real` runs these and the others of the kind). A change under
`crates/`, `flow/` or `apps/client/` runs it; a draft does not.

## Build reuse

`e2e images` compiles the e2e suites beside the release builds. It uploads the binaries as the artifact
`e2e-bin-<hash of the compile inputs>` (3 days). A later run with the same inputs takes them from a run of
`main` or of its own branch and only builds the images. A nightly or dispatched run always compiles.
`scripts/ci/e2e-bin-reuse.sh` lists the inputs.

The Actions cache holds 10 GB. On each push to `main`, `ci complete` deletes the entries a newer lockfile
superseded (`scripts/ci/ci-cache-prune.sh`).

## How `build + test` runs the tests

The tests are CPU-bound, mostly the orchestrator's. The job builds the dependencies at `opt-level = 2`
(`--config` on the command line, so local builds are unchanged) and runs 8 tests at once on the
runner's 4 cores. The workspace's own crates are not optimized. Its rust-cache entry has its own
`key`; a run that finds none compiles the optimized dependencies first, some minutes more.

## Reusing a green result

A job does not run again when its inputs have passed before (`scripts/ci/ci-reuse.sh`, run by
`classify change`, so a skipped job starts no runner). The `classify change` and `ci complete`
summaries name each such job and the run it relies on.

**Inputs.** Each job and matrix leg has a key: a hash of every tracked file, what the plan selects for
it, and for `test`, `client`, `shell suites` and the chart job the pull request's diff. Workflows,
scripts and lock files are tracked files. A push to `main` has no pull request diff, so for those
four jobs it also looks for a pass whose tree and diff are the pushed commit's tree and its diff
against its parent, which is what the squashed pull request ran on. Diff coverage and no-new-images
run only on a pull request, and `chart-local.test.sh` compares with the same base there, so that run
checked at least what the push would. Another tree or another diff runs the job. Left out, by class of job:

| Jobs | Left out |
|---|---|
| `shell suites` | nothing |
| `fmt + clippy`, the Rust tests | documentation and the web client, unless also `micold-rust` |
| web client e2e | documentation that is not `micold-rust`, and `crates/` |
| every other | documentation that is neither `micold-rust` nor `micold-client` |

**What counts.** A job's pass is recorded as an artifact `ok-<job>-<hash>`
(`.github/actions/record-green`). It is reused only from a `ci.yml` run of this repository that
concluded `success` on its first attempt, and for 3 days. An expired or deleted artifact runs the job.
Artifacts do not use the 10 GB cache.

**Who reuses.** Pull requests, merge groups and pushes to `main`. The nightly, a dispatch, a release
and the `full-ci`, `ci:full` and `run-e2e` labels run everything, and so does a change under
`.github/` or `scripts/ci/`. Any error runs the job.

**What a key does not see.** The floating toolchain and images, the runner image, the clock and
flakiness. The 3 days, the second-attempt rule and the runs that reuse nothing bound this. To run
everything on a pull request, label it `full-ci`.

A push to `main` is therefore no longer a second run of what merged; the nightly is. A release whose
commit has a skipped e2e job dispatches a full run first. A job skipped on `main` also does not refresh
the caches it would have saved.

`assertion freeze`, `docs check`, `client e2e real` and `mutants` are never skipped this way.

## Pushes to main a pull request already proved

On a push to `main`, `scripts/ci/pr-proven.sh` calls the push proven when exactly one pull request merged into
`main` carries the commit and its head has the same git tree. A proven push skips `fmt + clippy`,
`shell suites` and `assertion freeze`, and the chart job when the chart paths changed. Any doubt runs them.

The branch ruleset does **not** require a branch to be up to date before merging
(`strict_required_status_checks_policy` is `false`). The skip rests on:

- the tree comparison: when merging a branch that is behind `main` gives a tree other than its head's, the
  push is not proven and those jobs are not skipped as proven;
- the ruleset requiring `ci complete` on the pull request, with no bypass actors. The script does not
  check either: if the ruleset stops requiring it, or someone may bypass it, a red pull request counts as proof.

## Draft pull requests

A draft runs only the cheap checks and reports `draft checks`, never `ci complete`, so it cannot merge.
Marking it ready starts the full run. The labels `run-e2e`, `full-ci` and `ci:full` run everything on a
draft too.

## Opening a pull request with a label

`gh pr create --label` adds the label after it opens the pull request, so two runs start and the second
cancels the first. On a ready pull request that leaves a failed `ci complete`. Open it as a draft, and mark
it ready at once when it should be:

```bash
gh pr create --draft --label run-e2e …
gh pr ready <n>
```

The cancelled runs are then draft ones, stopped within seconds, and the ready run is the only full one.

A label added later also cancels the run going. Micold and the autopilot scripts ignore a cancelled run that
a newer run on the same head replaced (#3391); GitHub's list keeps its checks. The gate still fails on every
cancel, because a skipped required check counts as passed.

## Labels

| Label | Effect |
|---|---|
| `full-ci` (or `ci:full`) | ignore the classification and run everything |
| `run-e2e` | run every e2e job |
| `run-mutants` | run mutation testing ([diff guardrails](diff-guardrails.md)) |
| `docs-not-needed` | waive the user-guide gate |

## When a run is red

`scripts/ci/ci-triage.sh` sorts a red pull request into code, flaky or infrastructure. A flaky test is
filed once per test with `scripts/ci/flake-report.sh` by whoever meets it, and hunted later with
`scripts/flake-hunt.sh`. A red push to `main` files an issue. The nightly reports plan misses
and surviving mutants.

## Rules for changing the pipeline

- `ci complete` needs `if: always()` and every job in its `needs:`
  (`crates/micold-core/tests/ci_gate_covers_every_job.rs`). Renaming it breaks merging.
- A job that did not need to run counts as passing; a failed or cancelled one does not.
