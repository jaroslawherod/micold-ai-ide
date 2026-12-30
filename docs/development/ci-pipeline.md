# The CI pipeline: what runs, what gets skipped, and why

Every pull request used to compile the whole workspace — including the 27% of merged pull requests
that changed no code at all (measured over the last 100 merges). A change that only adds a bug
report under `specs/` or fixes a sentence in the user guide cannot affect what the compiler or the
test suite sees, so it no longer pays for a Rust compilation.

Linux is the only supported platform (#1897): every job runs on a Linux runner, and there is no
macOS or Windows leg, package or release job.

This page explains how that decision is made, what still runs, and what to do when the pipeline
surprises you.

## The two paths

Every run is classified as **documentation-only** or **code-affecting**, and takes one of two
shapes:

| Job | Code-affecting | Documentation-only |
|-----|----------------|--------------------|
| `classify change` | runs | runs |
| `fmt + clippy` | runs; skipped on a [proven main push](#main-pushes-that-repeat-the-pull-request-run), and on a pull request or main push with [no Rust-affecting path](#rust-only-jobs-follow-the-rust-output) | **skipped** |
| `shell suites` | runs the suites the [build plan](#the-build-plan-ci-plansh) lists (#2463); skipped on a proven main push, and on a pull request or main push whose plan lists none | **skipped** |
| `build + test (ubuntu-latest)` | runs; skipped on a pull request or main push with no Rust-affecting path | **skipped** |
| `static Linux daemons (musl)` | runs; skipped on a pull request or main push with no Rust-affecting path | **skipped** |
| `mutants on the diff` | [on demand](#mutants-on-demand) only (#2568): a pull request labeled `run-mutants`, a dispatch, or the nightly, and only with a Rust-affecting path | **skipped** |
| `assertion freeze (advisory)` | runs; skipped on a proven main push | **skipped** |
| `web client` | runs on the nightly; on a pull request or main push only with [web client paths](#path-gated-jobs) or when the plan needs it | **skipped** |
| `e2e images, built once`, `orchestrator end to end on kind` (7 shards, 2 of them on a pull request), `production path` and `local stack on kind` (3 legs), `network policy` and `compose example` (they load its images) | [planned by path](#e2e-by-changed-path): a pull request runs the ones its changed paths map to; main pushes, nightly and dispatch always | **skipped** |
| `docs check` | runs | **runs** |
| `ci complete` | runs | runs |

Three jobs on a documentation-only run.

The `container daemon end to end` job (#1281) drove the desktop client's container bring-up; it was
retired with the desktop app (#1959).

The remote-daemon-over-sshd job (feature 489) is gone (#2826), and so are the sandbox job, its test archive
and the basic image's workflow (#2492): Kubernetes is the only runtime, and the kind jobs test it.

`docs check` is deliberately unconditional: it is the one gate a documentation-only change can
actually break, so skipping the build must not skip it. Delete a required document and the run
fails, exactly as before.

For the same reason it is where the documentation site's pre-merge checks live — as steps in this
job, never as a job of their own, which a documentation-only change would skip. Besides the
required-document lists, `docs check` runs:

- `site/checks/page-set.sh` — every page under `docs/` is listed in `SUMMARY.md` and every entry
  names a file that exists, and the site stylesheet is still drawn from the design tokens rather
  than from literals;
- `site/checks/media-references.sh` — every media directive in a page names a manifest entry, and
  every manifest entry names a scene that exists and is referenced by some page;
- `site/checks/links.sh --sources` — every internal link and heading fragment in the sources
  resolves, without fetching a single external URL.

They fail on the pull request, where the page is still in front of its author, rather than at
render time on the release branch after the tag. The rest of a publication — the capture, the
render, and the checks that need a built site — is described in
[The documentation site](docs-site.md).

## What counts as documentation

The declaration lives in **`.gitattributes`**, as the attribute `micold-docs`:

```gitattributes
docs/**       micold-docs
specs/**      micold-docs
/*.md         micold-docs
/LICENSE      micold-docs
/*.png        micold-docs
.claude/skills/** micold-docs
.specify/memory/**                micold-docs
.specify/templates/**             micold-docs
.specify/extensions/*/commands/** micold-docs
.specify/extensions/*/templates/** micold-docs
```

That file is the single source of truth. Two consumers read it, both through the same matcher
(`git check-attr micold-docs`), so they cannot drift apart:

- `scripts/ci/classify-change.sh` — which paths did this change touch?
- `crates/micold-core/tests/documentation_is_not_read.rs` — which paths may no test read?

**Anything not listed is code.** Source, manifests, `Cargo.lock`, toolchain and tool
configuration, `scripts/`, `packaging/`, `assets/`, and the workflows themselves are all
code-affecting — even when only their comments change.

**Only `skills/` under `.claude/` is documentation.** Those files instruct the coding agent and
nothing in the build, the suite or the package opens them. The rest of that directory is the app's
own runtime state — `worktrees/`, local settings — which is untracked, so it stays code by default
rather than being declared prose it is not.

**Spec Kit prose under `.specify/` is documentation.** That is `memory/` (the constitution and its
history), `templates/`, and each extension's `commands/` and `templates/` markdown. No crate, script,
workflow or test reads them (#2523). `.specify/scripts/`, the JSON and YAML config, manifests,
registries and workflows stay code: tooling executes or parses them.

**`CHANGELOG.md` is documentation.** The desktop app compiled it into a "what's new" view
(`metadata.rs`); nothing embeds it since that code went (#2491), so `/*.md` covers it.

To check any path yourself:

```bash
git check-attr micold-docs -- path/to/file
```

`set` means documentation. `unset` and `unspecified` both mean code.

## How the classification is made

`scripts/ci/classify-change.sh` diffs against the **merge base** (`base...head`, three dots), so the
verdict comes from everything the pull request changes, not from whichever commit happened to be
last. A pull request that changes a Rust file in its first commit and only prose afterwards is
still code-affecting.

Two rules govern it:

1. A change is documentation-only only when **every** touched path is declared documentation. One
   path outside the set makes the whole change code-affecting.
2. **Every failure path lands on code-affecting.** A base ref that cannot be resolved, an unrelated
   history, a diff that fails — all fall back to running everything. There is no input for which
   "something went wrong" means "skip the build".

## Path-gated jobs

Beyond the docs-only verdict, `classify change` publishes more booleans. The first, `packaging`, is true when
**any** touched path is declared `micold-packaging` in `.gitattributes` (`packaging/**`, the
workspace `Cargo.toml` and `Cargo.lock`, `release.yml`, `LICENSE`,
`build-lock.sh` and the toolchain pins). It is written to the run summary; since the Windows ARM64
package job was removed with Windows support (#1897), no job is gated on it.

The other, `client` (#1735), is true when **any** touched path is declared `micold-client`:
`apps/client/**`, `packages/protocol/**`, `pnpm-lock.yaml`, `pnpm-workspace.yaml` and the root
`package.json`. It gates the `web client` job (pnpm install, lint, typecheck, Jest with coverage,
diff coverage of the changed lines, the static web export; under ten minutes). `ci.yml` itself is
not in this set, so an edit to the job rides on that verdict only
through a `full-ci` label or a client path. Every failure path lands on `client=true`.
`scripts/tests/client-pins.test.sh` keeps the job's node and pnpm pins equal to `mise.toml`.

A third, `rust` (#2382), is true when **any** touched path is declared `micold-rust`: `crates/**`,
the root Rust and tool pins (`Cargo.toml`, `Cargo.lock`, `clippy.toml`, `rustfmt.toml`,
`rust-toolchain*`, `mise.toml`, `.cargo/**`, `.config/**`), `scripts/**`, `deploy/**`,
`packaging/**`, `Dockerfile*`, `assets/**`, every workflow and local action, `packages/protocol/**`
(generated from the Rust API types) and the few docs a test reads. The set is
deliberately wider than the crates, because it must cover everything a Rust test or a shell suite
can read. A client-only or documentation-only change leaves it false. Every failure path (a missing
base, an unreadable diff, the `full-ci` label) lands on `rust=true`. Jobs read it as described in
[Rust-only jobs follow the `rust` output](#rust-only-jobs-follow-the-rust-output).

## Rust-only jobs follow the `rust` output

`fmt + clippy`, `static Linux daemons (musl)`, `build + test` and `mutants on the diff` (#2382; on demand since #2568, [see below](#mutants-on-demand))
run on a pull request only when the build plan selects a crate (`plan_rust`; #2463: before that, also
whenever `rust` was true). A path only the shell suites read (`scripts/**`, `site/**`, `evals/**`,
`.claude/**`, `docs/user-guide/**`) is `micold-rust`, yet selects no crate unless a file under
`crates/` names it or its file name. A push to `main` follows the same plan ([Main runs the planned scope](#main-runs-the-planned-scope)); the nightly always runs them, so a
break no pull request's paths exposed is still caught within a day. The web client jobs their `client` gate, and `web client e2e on the real
stack` builds the daemon itself under that client gate, so none of them depends on the Rust jobs
having run.

`ci complete` checks the skip itself (`scripts/ci/ci-complete-verdict.sh`, driven by
`scripts/tests/ci-complete-verdict.test.sh`). A skipped `fmt + clippy`, `build + test` or
`static Linux daemons (musl)` is success only when the change is documentation-only, or the push was
proven by its pull request (`fmt + clippy` only), or it is a pull request that `full-ci` does not
force whose `rust` is `false` or whose plan selects no crate. A skipped `shell suites` is success
only for a documentation-only change, a proven main push, or a plan that lists no suite. A Rust job skipped while `rust` is true, or unset because
`classify` failed, is **BLOCKED**. The job summary states `rust`, `docs_only`, `full_ci` and why a
skip was or was not expected.

To gate another job the same way: declare an attribute in `.gitattributes`, emit one more boolean
from `scripts/ci/classify-change.sh` (the `packaging` block is the pattern), pin it in
`scripts/tests/classify-change.test.sh`, expose it as a `classify` output, and put it in the
job's `if:`.

## The build plan (`ci-plan.sh`)

`scripts/ci/ci-plan.sh [<base> [<head>]]` (`mise run ci-plan`, defaults `origin/main` and `HEAD`) prints
what a change needs as one JSON document, and the reason on stderr (#2382). `classify` runs it and the
jobs below read it ([How the jobs use the plan](#how-the-jobs-use-the-plan)).

```json
{"rust": {"crates": [], "run_lint": false, "run_mutants": false},
 "client": {"jest": [], "e2e": [], "run_real_stack": false},
 "shell": [], "kube": false,
 "docs_only": false, "reason": "...", "full": false}
```

- **crates**: the workspace crates (from `cargo metadata --no-deps`) that own a changed path, plus
  every crate that depends on them by path. A micold-rust path outside any crate (`Cargo.lock`,
  `Cargo.toml`, `rust-toolchain.toml`, `clippy.toml`, `.cargo/**`, `scripts/**`, `deploy/**`, ...) or a
  `build.rs` selects the whole workspace. `run_mutants` needs a changed `.rs` file.
- **client**: `jest` lists changed files under `apps/client/{src,app,tests}` (for
  `jest --findRelatedTests`); `e2e` lists changed specs when nothing else of the client changed;
  `"*"` means all (client config, `packages/**`, the pnpm files, or source changes for `e2e`).
  `run_real_stack` is true for any client change or a daemon-runtime path.
- **shell**: the suite of a changed script (`scripts/x.sh` runs `scripts/tests/x.test.sh`) or test file;
  every suite for shared helpers, `site/**`, `.gitattributes`, `mise.toml` or a script with no suite.
- **kube**: the `micold-kube` attribute.
- **docs_only**: every path is documentation; everything else is then off.

It places paths with the `.gitattributes` declarations and `scripts/ci/classify-change.sh`, so a new
crate or suite needs no edit here. Every doubt selects everything (`full: true`, crates `["*"]` when
`cargo metadata` itself failed): an error, an empty or unreadable diff, a path no rule places, a
`.github/workflows` or `.github/actions` change, a change to a script that makes the plan
(`ci-plan.sh`, `ci-plan-select.sh`, `ci-main-base.sh`, `classify-change.sh`, `ci-complete-verdict.sh`),
`FORCE_FULL_CI` (the `ci:full` label), and any event
but `pull_request` and `push` (schedule, dispatch, release). The script never prints a smaller plan after an
error. `scripts/tests/ci-plan.test.sh` pins it with fixtures (leaf and shared crate, lockfile,
client-only, workflow change, unreadable diff, unknown path), stubbing `cargo metadata`.

## Triage of a red PR (`ci-triage.sh`)

`scripts/ci/ci-triage.sh <pr>` (#2716) classifies the failed jobs of the PR's latest `ci.yml` run and prints
one JSON document under 4 KB:

```json
{"pr": 2378, "run": 48793706378, "overall": "CODE",
 "jobs": [{"id": 150017678872, "name": "build + test (ubuntu-latest)", "class": "CODE",
           "evidence": "thread '...' panicked at crates/..."}]}
```

- **Jobs**: every job that failed or timed out, except `ci complete`. Cancelled and skipped jobs are not
  classified. The worst class is listed first; past 12 jobs (fewer if the output would pass 4 KB) the
  rest is counted in `omitted`.
- **Classes**, first match in the job's log wins: `KNOWN_FLAKE` when a `ci/flakes.yaml` signature matches
  (the job names the entry `flake` and its `issue`); `CODE` for `FAIL [`, `panicked at` or a compile
  error, also when an infrastructure line is present; `INFRA` for a registry rate limit
  (`429 Too Many Requests` from `auth.docker.io`), a runner shutdown and similar; `CODE` when nothing
  matches or the log is empty. The log is `gh run view --log-failed`, then the jobs API when that is empty.
- **overall**: the worst class, `CODE` over `KNOWN_FLAKE` over `INFRA`; `NONE` when no job failed.
- **Exit**: 0 no `CODE` job, 1 any `CODE` job, 2 the run is unreadable or `ci/flakes.yaml` is invalid.

`ci/flakes.yaml` is a `flakes:` list (empty today). Each entry has `id`, `issue` (a link to the tracking
issue, or `#<n>`) and `signature` (an extended regex matched against one log line). An entry without an
issue link is rejected with exit 2. A change to `ci/**` runs only `scripts/tests/ci-triage.test.sh`
(`ci-plan.sh` places it; `.gitattributes` marks it `micold-rust`). The suite drives the script with a
stand-in `gh` and the logs under `scripts/tests/fixtures/ci-triage/`.

## Hunting a flaky test (`flake-hunt.sh`)

`scripts/flake-hunt.sh <crate> <test> --profile cpu|io|single|order [--iterations N]` (#2718) builds the
crate's test binaries once, then loops only that test (default 500) under one stress profile and stops at
the first failure: that iteration's whole output is saved under `flake-hunt-logs/` and the profile, seed
and iteration are printed. Exit 0 all green, 1 a failure, 2 usage, a missing load tool or a build failure
(a profile never runs unloaded). `cpu` is stress-ng (busy loops without it), `io` a write-and-fsync loop,
`single` one pinned core with one test and one tokio worker thread, `order` a per-iteration seed passed to
libtest's shuffle. The `Flake hunt` workflow (`workflow_dispatch`: `crate`, `test`, `iterations`) runs the
four profiles as parallel jobs with stress-ng and uploads the failing log as `flake-hunt-<profile>`. Run one
profile at a time on a host (8 GiB); all four at once only in CI. The procedure a unit follows, with both
endings (fix after 200 loaded green iterations, or a `ci/flakes.yaml` entry), is
`.claude/skills/speckit-autopilot/tasks/flake-hunt.md`. Suite: `scripts/tests/flake-hunt.test.sh`.

## Main runs the planned scope

A push to `main` (#2578) uses the same plan as a pull request (as does a [merge group](#merge-queue)): the crates and their dependents, the
client jobs, the shell suites, and `docs_only`. The range is not the push's own diff. #2577 skips the
commits superseded while waiting, so `classify` plans from **the newest earlier commit of main that
has a CI run** (`scripts/ci/ci-main-base.sh`, cases in `scripts/tests/ci-main-base.test.sh`) to the pushed
commit, and the skipped commits are inside it. A run counts when it has finished
and was not cancelled or skipped, and only on an ancestor of the pushed commit. None found (the API
failed, no run, a force push) is the all-zero SHA: the plan and the classifier read it as "base
unavailable" and select everything.

- **Full on main:** a change to `.github/workflows` or `.github/actions`, to a script that makes the
  plan, a path the plan cannot place, any error.
- **Full by event:** the nightly schedule, a `workflow_dispatch` and the release dispatch have no
  base; their plan is full, so they run every job. `ci:full` / `full-ci` still force it on a pull request.
- **Unchanged:** the e2e jobs (kube, local stack) keep running on every main push that is not documentation-only; `pr-proven.sh` still skips
  what a merged pull request proved (a measured 4 of 24 recent main pushes, 17%, were proven).
- **`ci complete`:** it blocks a job the plan needs that was skipped on a push too, and lets a skip the
  plan allows pass (`planned_event` in `ci-complete-verdict.sh`). The nightly's skips are still
  blocked. `ci-notify-failure.sh` is unchanged.
- **Release gate:** `release-e2e-gate.sh` reuses a green run of the release SHA; a SHA with no run
  (skipped, or all e2e jobs skipped by a documentation-only range) gets a dispatch of `ci.yml`, which runs everything.
- **A red nightly:** the nightly runs everything, so a break the planned runs missed shows there;
  bisect it over the day's merges (the commits since the last green nightly). `ci-plan-miss.sh`
  files an issue naming the job the plan would have skipped.

## Red on main is reported

**Notification.** When `ci complete` fails on a push to `main` or on the nightly run, its last step
(`scripts/ci/ci-notify-failure.sh`, cases in `scripts/tests/ci-notify-failure.test.sh`) says so:

- push: a comment on the merged pull request that carries the commit, mentioning its author (a bot
  author is named, not mentioned);
- no merged pull request (a direct push) or the nightly run: the tracking issue **CI is red on
  main** is opened, or commented on when one is already open.

The step has `pull-requests: write` and `issues: write` through `permissions:` on the `ci complete`
job alone; no other job holds them. It does not run on pull requests. Auto-revert is not done. A
[merge queue](#merge-queue) catches a break between pull requests before it lands.

## Merge queue

`ci.yml` runs on `merge_group` (#3131), so the default branch can require GitHub's merge queue: each
pull request is tested on the tree that lands, and nobody merges `main` in by hand and waits again.
Turning the queue on is the owner's step, and it needs an organization-owned repository.

**What a merge-group run does.** It reports `ci complete`, and fails when a job it selects fails or
is skipped. It is planned like a pull request, by the paths it changes against
`merge_group.base_sha` (the commit the group is built on): the same crates, client jobs, shell
suites and e2e jobs, in Chromium alone. `assertion freeze` judges the same range. A red cheap check
cancels the run.

**What it does not do.** A merge group carries no pull request, so:

- the labels `full-ci`, `ci:full`, `run-e2e` and `run-mutants` do not reach it: what a label adds to a
  pull request's run is not repeated in the queue, and `mutants` never runs there;
- diff coverage (Rust and web), `no new images`, the user-guide gate and the documentation
  completeness check do not run again. They need the pull request, and `ci complete` was green on it
  before it could enter the queue.

**Main after the queue.** The group's head commit becomes `main`'s, and the push to `main` runs as
before. [`pr-proven.sh`](#main-pushes-that-repeat-the-pull-request-run) proves it only when the tree
equals the pull request's head, so a pull request that was behind `main` gets the planned run again.
The release gate counts a green e2e job of the merge-group run, as it is the same commit.

**Settings for the owner.** Require the merge queue on `main` with merge method **squash** (the
ruleset requires linear history), keep `ci complete` as the required check, and set the queue's
status-check timeout above the longest CI run.

**Merging with a queue.** A direct merge (`PUT pulls/<n>/merge`) is refused: "Changes must be made
through the merge queue". The pull request is queued instead:

- **Web:** **Merge when ready**.
- **CLI and autopilot:** `scripts/autopilot/wait-merge.sh <n>` as before. Its `gh pr merge` queues
  the pull request, it prints `QUEUED` and waits for the queue's merge, or prints `MERGE-FAILED` when
  the queue drops it (read the `merge_group` run).
- **Cloud thread** (REST only): enable auto-merge, which queues the pull request once its
  requirements are met. Steps: `.claude/skills/speckit-autopilot/rules/cloud.md`, *Merge*.

The queue paths are tested against a stub only; neither has run against a real queue.

## Main pushes that repeat the pull request run

A merged pull request already ran the pipeline on the tree that lands on `main`, so a push to
`main` re-running all of it (about 25 minutes, twice as many runner-minutes as needed) proves
nothing new. When the push is **PR-proven** (#959) it skips what the pull request run covered and
keeps what pull requests may skip:

| Job on a proven push | |
|---|---|
| `fmt + clippy`, `shell suites`, `assertion freeze` | **skipped** (lint and the shell suites ran on the PR) |
| `build + test (ubuntu-latest)`, `build, timed and doc tests, release checks` | run (`test_os` is the Linux leg on a proven push too) |
| `docs check` | runs (cheap, and deliberately unconditional) |

**Detecting it.** `classify change` runs `scripts/ci/pr-proven.sh` on a push (cases in
`scripts/tests/pr-proven.test.sh`) and exposes `pr_proven`. It is `true` only when exactly one
**merged** pull request into `main` carries the pushed commit (`GET commits/{sha}/pulls`) **and**
that pull request's head commit has the same git tree as the pushed commit. Everything else is
`false` and keeps the full pipeline: a direct push, several pull requests, a tree mismatch (a
rebase-merge of a branch that was behind `main` produces a tree no run tested), an API error. The
nightly schedule and pull requests are never proven, so the nightly still runs everything.

**The assumption.** The pull request's run was green on its head tree. That holds because the
branch ruleset requires `ci complete` and requires branches to be **up to date** before merging;
with it off, trees would differ more often and the script would just fall back to the full run, but
a PR run that was red and merged anyway (admin bypass) would be taken as proven. A merged pull
request that skipped jobs by path (docs-only) skipped them on the push too:
`classify` still reads the push's own diff, so the path gates behave as before.

**How the skipped jobs keep `ci complete` honest.** `fmt + clippy` is skipped, not failed. The heavy
jobs no longer need it (#2382, [Fail fast on a red cheap check](#fail-fast-on-a-red-cheap-check)), and
they spell their condition out (`!cancelled()`, `classify` succeeded, then the path gates) instead of
the implicit `success()`. The `test` matrix takes its leg from the `test_os` output of `classify change`. `ci complete` and its
name are unchanged and treat skipped as satisfied.

**Notification.** The nightly run's tracking issue now mentions the author of the commit it tested,
as a direct push's does.

### How the jobs use the plan

`classify` runs `ci-plan.sh` after the change classifier and exposes the JSON as its `plan` output, with
`plan_rust` and `plan_client` (does the plan need the Rust jobs, the client jobs). The run summary prints
what it selected and the reason for each skip, and the plan script's own reasons. The jobs read the plan
through `scripts/ci/ci-plan-select.sh` (tested by `scripts/tests/ci-plan-select.test.sh`), never with their
own jq:

| Job step | Takes from the plan |
| --- | --- |
| `lint`: clippy | `-p <crate>` for the selected crates; `--workspace` when the plan is full, names `*`, or names every crate. `cargo fmt` and clippy of `micold-core` stay workspace-wide. |
| `test`: the coverage run under nextest | the same selection |
| `test-extras`: build, doctests, timed, release budgets (#2633) | the same selection; the `micold-core`, `micold-daemon` and `micold-orchestrator` steps (release budgets, timed history tests, the `micold` command in the real AI CLIs) run when the selection has that crate |
| `client`: Jest | `--findRelatedTests <changed files>`; the whole suite for `*`, an empty list and a full plan |
| `client-e2e`: Playwright (one job per browser, #2618) | the changed spec files; every spec for `*`, and on a full e2e run (a push to main, `run-e2e`) that changes the client at all, since the release gate reuses it (#2850); none when the plan lists none (each browser job runs `--project=<browser> --pass-with-no-tests`) |

A client job also runs when the plan needs it (`plan_client`), on top of the existing `client`
output. The Rust jobs and `mutants` (when asked for, #2568) run when the plan needs them (`plan_rust`, #2463), and an
unusable plan needs them. `shell suites` runs `scripts/ci/ci-shell-suites.sh`, one suite per CPU at a time (#2845), over the list of `scripts/ci/ci-plan-select.sh shell-suites`: the suite of
a changed script, the suites that name a selected crate (its name or directory), or every suite for
a shared helper, a whole-workspace change, a full plan or an unusable one. Not touched here: the
e2e jobs, which the plan's `e2e` object selects ([E2E by changed path](#e2e-by-changed-path)). Caching: [Caches and superseded runs](#caches-and-superseded-runs).

**Safety.** An error or an unparsable plan is empty, and every consumer reads an empty plan as
everything: the whole workspace, the whole Jest suite, every spec, both job groups needed. The nightly,
dispatch and release runs are `full`. `ci-plan.test.sh` and `ci-plan-select.test.sh` must be green
before `ci.yml` changes.

**`ci complete` compares the plan with what ran.** On top of the `rust=false` check, a Rust job or a
client job (`client`, `client-e2e`) or e2e job (see [E2E by changed path](#e2e-by-changed-path)) that the plan needs and that was skipped
is BLOCKED, as is every such job when the plan is missing or unparsable. A job the plan selected that
did not run at all (no result, cancelled) is already blocked. A documentation-only change needs neither.
`scripts/tests/ci-complete-verdict.test.sh` pins it.

## Caches and superseded runs

- **Superseded runs are cancelled.** `ci.yml`'s `concurrency` group is the pull request number, with
  `cancel-in-progress` on `pull_request` events only: a new push to a PR cancels that PR's older run.
  Main pushes share the group `ci-main` with `cancel-in-progress` off (#2577): see below. The nightly
  and a manual dispatch key on their own run id, so they are never cancelled or dropped.
- **Main runs the latest waiting commit only (#2577).** A run in progress is never cancelled. Pushes
  that arrive meanwhile queue behind it, and GitHub keeps only the newest as pending, replacing the
  older one. Commit 1 runs; commits 2, 3 and 4 land meanwhile; when run 1 ends, a run for 4 starts and
  2 and 3 never run. A superseded commit has no run of its own, so a red run on main may belong to
  several merged commits: bisect over the range since the last green run, not the one commit.
  Consumers of a per-commit run cope: `ci-notify-failure.sh` comments on the pull request of the
  run's own commit; `release-e2e-gate.sh` finds no e2e run for a superseded SHA and dispatches `ci.yml`
  (its own group) for it; `pr-proven.sh` compares trees, not runs.
- **Rust caches save on main only (#2382).** Every `Swatinem/rust-cache` step but `mutants` sets
  `save-if: github.ref == 'refs/heads/main'`. The cache key is the job, the toolchain and
  `Cargo.lock`; a pull request restores main's entry and writes none. Before, each PR saved its own
  copy (up to 1 GB for `test`), which pushed the repository past GitHub's 10 GB cache limit and
  evicted main's entries. `mutants` runs on demand and nightly, not on main pushes, so it keeps saving its own, with
  `save-if: matrix.shard == 0` (#2441): the key is the job id, not the shard, so the 4 shards share one entry
  and only shard 0 writes it (before, 3 of the 4 saves failed).
- **pnpm and Playwright.** `setup-node` caches the pnpm store and `actions/cache` the Playwright
  browsers, both keyed on `pnpm-lock.yaml`; a hit saves nothing, so a PR no longer duplicates them
  once main's entry stays resident.
- **No cache shared between jobs.** `lint` builds clippy metadata, `test` an instrumented (`llvm-cov`)
  build, `test-extras` a plain debug and release build:
  no two produce the same artifacts, so each job keeps its own cache. The kind jobs compile nothing.
- **nextest.** The workspace suite, the core included (under `cargo llvm-cov nextest`), the timed
  history tests and the release budgets all run under nextest; the release budgets one test at a
  time (`--test-threads 1`), because they measure wall-clock time. Doctests still run with
  `cargo test --doc`: nextest does not run them.

## The Rust test jobs

Two jobs, both needing `classify` only, so both start with the run (#2845):

- **`test`** (`build + test`) builds the plan's crates instrumented, runs every test but the timed ones
  under `cargo llvm-cov nextest`, writes `lcov.info` and, on a pull request, checks the
  [coverage of the changed lines](diff-guardrails.md#diff-coverage) as its last step. The build has no
  debuginfo (#2462): a failing test still prints its message and location.
  Its limit is 60 minutes (#3236): a slow full selection has taken about 45.
- **`test-extras`** (#2633) runs what is not the coverage run, uninstrumented: the build of the selected
  crates, the timed history tests (`NEXTEST_TIMED`), the doctests, the release budgets and the `micold`
  command in the real Claude Code and Copilot (#3180, versions from `packaging/sandbox/Containerfile`,
  a stand-in for the model). Each step
  runs even when an earlier one failed. No PostgreSQL service: no step runs the store suite.

`ci complete` reads both results, and the diff coverage step's own.

Until #2845 a large selection was built into an archive by one job, run by four shards and checked by a
coverage job. Each hand-over waited for a runner again, and a shard spent about two of its five minutes
on tests, the rest on setting up, unpacking and reporting. The core's tests also ran twice; now they run once, in
`test`. That the render-free core compiles alone (Principle I) is checked by the core clippy step of `fmt + clippy`.

## What the tests depend on

**Tools.** `git`, `bash` and `sh`, and the usual process tools (`ps`, `pgrep`, `fuser`, `mkfifo`,
`perl`); `ssh-keygen` for the session-files key tests; `strace` and unprivileged user namespaces for
the orchestrator's network proof (`MICOLD_ALLOW_NETNS_SKIP=1` skips it). `cargo-nextest` runs the
suite in CI and `mise run test`. Run as a normal user: as root the permission tests fail
(`scripts/dev/run-unprivileged.sh`).

**Variables that add tests.** `MICOLD_TEST_POSTGRES_URL` runs the store suite on PostgreSQL
(`MICOLD_REQUIRE_POSTGRES=1` fails without it); `MICOLD_REQUIRE_SHELLS=1` requires fish and zsh;
`MICOLD_E2E` and `MICOLD_E2E_*` belong to the [kind suites](kube-e2e.md).

**Variables the tests never see (#2395).** A Micold session hands its programs credentials and the
daemon's own settings. Cargo's runner for Unix, `scripts/dev/test-env.sh` (`.cargo/config.toml`),
removes them from test executables and doctests, so a run inside a session gives CI's result and a failing
assertion cannot print a live token:

- git credentials: `GH_TOKEN`, `GITHUB_TOKEN`, `GH_HOST`, `GH_ENTERPRISE_TOKEN`,
  `GITHUB_ENTERPRISE_TOKEN`, `GIT_ASKPASS`, `GIT_SSH_COMMAND`, `GIT_SSL_CAINFO`, `GIT_TERMINAL_PROMPT`;
- git configuration and author: `GIT_CONFIG*`, `GIT_AUTHOR_*`, `GIT_COMMITTER_*`;
- daemon and task: `MICOLD_TASK_*`, `MICOLD_DAEMON_CONFIG`, `MICOLD_GIT_FALLBACK_HELPERS`,
  `MICOLD_GIT_CREDENTIAL_ROOT`, `MICOLD_GIT_IDENTITY_MISSING`,
  `MICOLD_STATUS_RELAY`, `MICOLD_ORCHESTRATOR_SOCKET`, `MICOLD_KUBERNETES_POD`.

`MICOLD_SESSION_CWD` is kept, so deleting a worktree still ends a process a test run left behind. A
test that needs a removed variable sets it itself. Programs started by `cargo run` keep them. A test executable
started by hand, without cargo, gets no such protection. CI sets marker values for the main ones on its
test step, and `micold-core`'s `session_env_hidden` tests fail if a test process sees one, or if the daemon
builds a git variable in `git_env.rs` that the runner does not remove.

## No test left out without a word

A test can disappear while every check stays green: the `listener2` shard was in the workflow's matrix
but not in the plan's list, so its leg stopped early and passed (#2830). What guards against it (#2845):

- The kind shards are listed once, in `scripts/ci/ci-kube-shards.json`. The plan and both matrices come from it.
- A leg runs all its steps or never starts. An unreadable list fails the job; a target of
  `scripts/ci/ci-e2e-map.txt` that no job has makes the plan full.
- `scripts/tests/e2e-images.test.sh` checks that every suite under `crates/micold-e2e/tests` runs in
  exactly one shard of its set or by its own script (`edge`, which needs a second cluster, is the one named
  exception), and that every timed test the coverage run leaves out is run by `test-extras`.
- A kind suite whose binary is missing, or whose filter matches no test, fails its job.
- A path pattern in a workflow, `.gitattributes` or `scripts/ci/ci-e2e-map.txt` that matches no tracked file (a moved
  file left behind) fails `scripts/checks/check-ci-paths.py`, whose test runs before it.
- `scripts/ci/ci-shell-suites.sh` fails when a suite left no result.

## The merge gate

The default branch requires exactly one status check: **`ci complete`**. It summarises the run
rather than enumerating the pipeline, and that is what makes the skipping possible at all —
requiring individual job names welds the merge gate to the pipeline's internal shape, so no job can
be skipped without leaving a required check unreported and the pull request unmergeable forever.
A [draft's run](#draft-pull-requests-run-the-cheap-checks) reports `draft checks` instead, so it
cannot satisfy the requirement.

`ci complete` fails if any job it covers failed or was cancelled. A **skipped** job satisfies it: a
job that did not need to run is not a failure.

Two properties are load-bearing, and both are asserted by
`crates/micold-core/tests/ci_gate_covers_every_job.rs` rather than left to review:

- **`if: always()`.** Without it the implicit `success()` applies, so the gate would be *skipped*
  whenever a covered job failed — and a skipped check reports success. The gate would go green
  exactly when the run went red.
- **Every job appears in its `needs:`.** A job added later and forgotten is a job whose failures
  stop blocking merges, silently. Nothing in GitHub Actions notices; the workflow stays valid.

Renaming the `ci complete` job breaks the merge gate for every pull request, and no pull request
can fix it — the ruleset lives in repository settings, not in the repo.

## Fail fast on a red cheap check

Until #2382 the heavy jobs (`build + test`, sandbox, sshd) listed `fmt + clippy` in `needs:` (#957),
and `build + test` also waited on `static Linux daemons`. A red lint then showed in about 2 minutes,
but a green run started the tests about 8 minutes late. Now every heavy job needs only `classify`
and starts at once, beside the cheap checks; the `fail-fast` job (`cancel the run on a red cheap
check`) undoes the cost when one of them goes red:

- It `needs: [classify, lint, client]` and runs on `failure()` of any of them, on pull requests
  and [merge groups](#merge-queue) only. It calls `gh run cancel` for its own run with a token holding `actions: write` (that job's
  permission alone). Main pushes and the nightly run on, so their red shows every failure.
- **The red check still blocks.** `ci complete` runs on `always()` and reads lint's and the
  client's own results (`failure` is `BLOCKED`). The cancelled jobs report `cancelled`, also
  `BLOCKED`. `fail-fast` itself is listed in `ci complete`'s `needs:` but is information only: its
  result never decides the verdict.
- A fork's token cannot cancel. The step then warns and the run goes on, as before #2382.

## The user-guide gate

Constitution Principle VII says a user-facing feature is not done until its documentation exists,
and the Documentation gate requires the guide to be updated in the same pull request. Half of that
was already mechanical — the docs build runs in CI — and half was not: whether the guide had in
fact been updated was left to review, which is the half a reviewer skips when the diff is long and
the feature works. `scripts/checks/check-user-guide-updated.sh` is the other half.

It blocks a pull request when **all** of these hold:

1. Its title is a conventional-commit **feature** — `feat:`, `feat(scope):`, either with a `!`.
2. It touches a path declared `micold-user-facing` in `.gitattributes`. No path is declared since
   the desktop app was retired (#1959), so the gate does not fire until the web client's screens are.
3. It touches no page declared `micold-user-guide` — that is, nothing under `docs/user-guide/`.

A developer doc does not satisfy it. The reader Principle VII protects is the person using the
application, not the person building it.

### Why features and not every edit

The word in the principle is "feature", and holding the gate to it is what makes it worth having.
Replayed over the sixty merges before the gate existed, firing on any edit under the declared
paths would have blocked ten changes — eight of them bug fixes whose guide page says nothing
different. A label applied that often stops being read. Firing on `feat` alone would have blocked
two, and both were real omissions: naming the AI CLIs the service cannot find, and the Settings
icon rail.

Nothing lints the title prefix today, so writing `fix` gets past this. It is a guard against
forgetting, not against intent — and the convention is already load-bearing, since release-please
reads the same prefixes to decide version numbers.

The component library underneath the screens (`ui/material/**`, `ui/cdk/**`) is deliberately
excluded: Principle VII is satisfied for it by
the component library guide, and a ripple timing or a token tweak changes
pixels without changing anything the user guide says.

### Getting past it

Either update the page in `docs/user-guide/` that the change makes wrong, or label the pull
request **`docs-not-needed`**. Like `full-ci`, applying a label starts a fresh run, so the waiver
takes effect without a push.

The label is a decision somebody signs, not a way to make the check quiet. If you find yourself
applying it to most features, the declared path set is wrong — widen or narrow `.gitattributes`
rather than training everyone to reach for the label.

The gate runs on pull requests only; a push to main has already been through it. Its own cases are
in `scripts/tests/check-user-guide-updated.test.sh` and run in the same job, before it.

## The PostgreSQL service container (#1948)

The `test` job starts a `postgres:17` service container (port 5432, a `pg_isready` health check;
user, password and database come from the job's `env`) and sets `MICOLD_TEST_POSTGRES_URL` to it.
Before the tests, the job turns off `fsync`, `full_page_writes` and `synchronous_commit` on that
server (`ALTER SYSTEM`, then a reload; #3236). The server is thrown away with the job, so it has
nothing to keep through a crash; do not copy these settings to a server whose data matters.
The orchestrator's shared store suite (`crates/micold-orchestrator/tests/orchestrator/store_suite.rs`,
`postgres` module) and the PostgreSQL cases in `store_migrations.rs` and `store_scan.rs` run there;
each case creates and drops a database of its own.

Locally the cases print `skipped: MICOLD_TEST_POSTGRES_URL not set` and pass when the variable is
unset. CI also sets `MICOLD_REQUIRE_POSTGRES=1`, which turns that skip into a failure: a missing or
misnamed service fails the job instead of passing silently. To run them locally, point the variable
at a server whose user may create databases, for example
`MICOLD_TEST_POSTGRES_URL=postgres://postgres:pw@localhost:5432/postgres`.

## Linux only (#1897)

Linux is the only supported platform. #1877 first switched the macOS and Windows CI legs off;
#1897 removed them for good, together with the macOS bundle and Windows installer scripts, their
packaging inputs, the platform code paths and the `macos` and `windows` release jobs. Nothing is
kept for a later restore: bringing a platform back is a new feature, not a revert. The
`linux-daemons` job in `release.yml`, which used to hand its static daemons to those jobs, is gone too.

## The daemon's integration tests are grouped into five binaries (issue 1175)

Each file in `crates/micold-daemon/tests/` used to be its own test binary, compiled and linked on
every run. The files that touch no environment variable are now modules of five binaries, `tests/<group>/main.rs`
with one `mod <former file name>;` per file:

| Binary | Holds |
|---|---|
| `connection` | wire protocol, framing, viewers, terminal and scrollback tests |
| `sessions` | session start, supervision, activity and attention, mutation semantics |
| `settings` | the `*_setting` and `settings_*` files, the catalog and pane layout |
| `mcp` | the `mcp_*`, `worktree_*`, `env_include_*` and review files (not `hooks_receiver`, which installs a global `tracing` subscriber) |

- **Test names keep their file name**: `mutation_semantics::<test>` where it was `<test>` in the
  `mutation_semantics` binary, so `cargo test -p micold-daemon -- --list` lists the same tests.
- **Support files** (`tests/support/*.rs`) are declared once per binary in its `main.rs`; the
  modules take them with `use crate::conn;`. File-level `#![cfg(...)]` attributes stay at the top
  of the module file, where they gate that module alone.
- **What stays a binary of its own**: every file that sets or removes an environment variable (or
  uses a support module that does), because tests of one binary share a process and an
  environment; and the five files that install a global `tracing` subscriber or re-run the test
  binary by test name (`osc8_passthrough`). A new test that touches neither belongs in a group.

## Reading a run

The `classify change` job writes its verdict to the run summary, so the top of any run says which
path it took and why. On a code-affecting run it also lists the paths that decided it — the first
place to look when a change you expected to be cheap ran the full build.

`ci complete` writes a table of every covered job's result, including whether each one was gated.

### Job timings, critical path and peak memory (#2382)

Below the verdict, `ci complete` writes *Job timings* (`scripts/ci/ci-run-report.sh`, information
only, never blocks): the wall time from the run's first job to `ci complete`, the critical path, and
one row per job that ran with its result, minutes queued, minutes run, the minute it finished and
its peak memory.

- **Critical path**: from the job that finished last, step back along its `needs:` in ci.yml to the
  needed job that finished last. A long *Queued* figure on a path job is runner wait, not work.
- **Peak memory**: the heavy jobs (lint, client, e2e, test,
  mutants, kube) start `.github/actions/peak-memory` right after checkout. It samples
  the VM's used memory (MemTotal minus MemAvailable, containers included) every 2 s with
  `scripts/ci/ci-peak-memory.sh`, and its post step, which runs even when the job fails, posts the peak
  as a `peak memory` annotation. A job without the action shows `-`. These figures size the daemon's
  memory budget (#2383).

### The nightly plan-miss check (#2382)

The nightly run selects everything. Its `ci complete` then runs `scripts/ci/ci-plan-miss.sh`: it builds
the plan (`scripts/ci/ci-plan.sh`, as for a pull request) for the range from the previous nightly's
commit to this one, and when a job failed or timed out that this plan would have skipped, it opens
an issue labeled `ci-plan-miss` (or comments on the open one). A miss means one of two things: a
path is missing from `.gitattributes` or `ci-plan.sh`, so a pull request with that change would
have merged green; or the failure has nothing to do with the range (a flaky test, the runner), and
the issue is closed. The check is per job: a failing test in a crate the plan left out, inside a
job the plan needed, is not seen. Nothing to compare (no earlier nightly, no new commit, a full
plan) prints the reason and files nothing.

A green `ci complete` on a documentation-only run means **nothing needed building** — not that the
build passed. The skipped jobs are shown as skipped precisely so the two are never confused.

## E2E by changed path

A pull request runs the cheap checks and the e2e that its changed paths need, in Chromium only. Main,
the nightly, a dispatch and the release run all of it (#2826; it was every e2e job on every code pull
request from #2633, about 210 runner-minutes).

The plan (`scripts/ci/ci-plan.sh`) carries an `e2e` object: which kind shards (`core`, `provisioning`, `auth2`,
`tokens2`, `listener`, `listener2`, `coordinator`), `prod`, `policy`, `compose` and
`local` to run, whether `e2e images, built once` is needed (any kind job), and the web client
browsers. `scripts/ci/ci-e2e-map.txt` maps path globs to targets (`crates/micold-e2e/tests/auth/*|core,auth2`).

**Two kind jobs for the orchestrator (#2852).** Whatever a pull request changes in the product, the chart or the images, it starts
at most `core` (install, link, refusal, sign-in, tokens, a worker's GitHub access, restart, shutdown) and `provisioning`
(provisioner, listener, coordinator pods). They run the checks that need the real deployment. The other shards run the rest, each
check of it with a cluster-free twin ([declare a kind check](kube-e2e.md#declare-a-kind-check-2850)): in the full set, and on a
pull request that changes such a test, its helpers, the script that runs it or a file of its twin (#2943). The target `breakage` is no job: with it, `core`
also runs the seeded chart breakages, for a change to the chart or to the suites that catch them, and in the full set.

A path no line names gets a floor: a daemon-runtime path runs the `core` shard, any other kube path
runs `core` with the breakages, `provisioning`, `prod`, `policy`, `compose` and `local`. A doubt, a full plan, a push to main and the
`run-e2e` label select everything, in all three browsers.

- **How a job skips.** A job whose family the plan does not select is skipped at job level. The matrices of
  `kube-e2e` and `kube-prod-e2e` are the selected entries of `scripts/ci/ci-kube-shards.json`
  (`ci-plan-select.sh e2e-matrix <job>`), so a leg the plan does not select never starts (#2845).
- **Adding an e2e.** A fix needs a kind test only for a fault in Kubernetes behaviour, an image or the chart
  ([which test a fix needs](kube-e2e.md#which-test-a-fix-needs)). Declare it in `scripts/ci/ci-kind-checks.txt`; an undeclared
  test or script step fails CI. Put its path in `scripts/ci/ci-e2e-map.txt` with the shard that runs it. A new shard is an
  entry of `scripts/ci/ci-kube-shards.json`; a name in the map that no job has makes the plan full.
- **`ci complete`** counts a skipped e2e job the plan did not select as passing and lists it in its
  summary; a skip of a job the plan selects, or of any job when the plan is missing, is **blocked**.
- **Not run any more (#2826):** the web client against the real stack (the UI tests run against the
  mock backend only), the process-mode local stack, the local-stack carry-over from an earlier layout
  (`upgrade-a/b/c`), the remote daemon over a real sshd and the static musl daemons job. The kind
  jobs cover the real stack.
- **After the merge** every push to main and the nightly run everything, and a red run reports through
  [the failure notice](#red-on-main-is-reported) (an issue, or a comment on the merged PR).
- **Release**: `publish` in `release.yml` runs `scripts/ci/release-e2e-gate.sh` first. It reuses a
  green run of the release commit (the push to main, the nightly or a dispatch); without one it
  dispatches `ci.yml` on the tag and waits. It requires every shard of `scripts/ci/ci-kube-shards.json`, network policy, compose
  and the web client in each browser (`scripts/ci/release-e2e-gate.sh jobs` lists them). A red or missing e2e run keeps the release a draft.
- `gh workflow run ci.yml --ref <branch>` runs everything on a branch.

## Draft pull requests run the cheap checks

A push to a draft pull request runs the cheap checks only. Marking it ready starts the full run,
without a push (`ci.yml` runs on `ready_for_review`), and a ready pull request
gets on each push the jobs the sections above describe (#2849).

| On a draft | Jobs |
|------------|------|
| run, as planned by path | `classify change`, `fmt + clippy`, `shell suites`, `build + test`, the build, timed and doc tests, `web client` (lint, typecheck, Jest, export), `assertion freeze`, `docs check`, fail-fast, and mutants on demand |
| do not run | the web client's browsers, `helm chart and orchestrator image`, the e2e images and every kind job, the compose example |

- **Labels.** `run-e2e`, `full-ci` and `ci:full` run everything on a draft too.
- **A draft never satisfies the merge gate.** The gate job of a draft's run is named `draft checks`,
  never `ci complete`, so a commit tested only as a draft stays unmergeable after it is marked ready
  until the full run reports `ci complete`. That holds for a labelled draft that ran every job: mark it
  ready, and the full run runs again.
- **How it works.** `classify` sets `fast_lane` (`ci-plan-select.sh fast-lane`: a draft with none of
  those labels). With it, the plan's selector picks no e2e job, the browser and chart jobs read the
  output in their `if`, and the verdict accepts those skips. A skipped cheap check still blocks.
- **The autopilot** opens its pull request as a draft, and `scripts/autopilot/wait-merge.sh` marks it
  ready before it waits. It reads only the full run's checks (`scripts/autopilot/draft-runs.sh`), so a
  red or cancelled draft run on the same commit is not taken for the result, by the tooling-only
  bypass either. Nor is any result, green or red, of a check that started before the pull request was
  last marked ready, whoever marked it: the script reads that time from the pull request's timeline,
  and merges nothing while it cannot.

## Forcing the full pipeline

Label the pull request **`full-ci`** (alias **`ci:full`**, #2382). Applying it starts a fresh run that ignores the
classification, sets `rust=true` and runs everything.

It has to be a fresh run: re-running an existing one replays the original event payload, which
would not contain a label added afterwards. Removing the label is deliberately not a trigger — the
next push reclassifies anyway.

Use it when you are changing the pipeline itself, when you suspect the classification is wrong, or
when something moved underneath the branch.

## Why skipping is safe

The whole scheme rests on one condition: **no test or build step reads the contents of the
documentation set.** If one did, the change that broke it would be exactly the change CI declined
to run.

That condition is not a promise in a document. `documentation_is_not_read` scans every Rust source
under `crates/` for a string literal that resolves to a real path carrying `micold-docs`, and fails
the build if it finds one. A handful of literals resolve to documentation paths while reading
nothing — a fixture branch name that happens to look like a directory, a filename created inside a
temporary repository — and those are allowlisted individually with a written reason. A stale
allowlist entry fails too.

The constitution's Development Workflow & Quality Gates section names this exemption and points at
that check (v1.6.0).

## Troubleshooting

| Symptom | Cause | Fix |
|---------|-------|-----|
| A change you expected to be cheap ran the full build | Something it touched is not declared documentation | Read the offending paths in the `classify change` summary. This is usually correct behaviour — widen `.gitattributes` only if the path genuinely cannot affect a build |
| The classifier reports `base ref unavailable` | The base ref was not fetched. `actions/checkout` with `fetch-depth: 0` does **not** create `origin/<base>` on a pull request | The `classify` job fetches it explicitly; if that step was changed, restore it. Symptom: everything looks fine and the full pipeline always runs |
| `ci complete` is pending forever | The ruleset requires a context nothing produced — usually the gate job was renamed | Restore the job name, or update the ruleset. Only the latter is possible from repository settings |
| `ci complete` is green but a job failed | The job is missing from the gate's `needs:`, or `if: always()` was dropped | Fix both, and check why `ci_gate_covers_every_job` did not catch it |
| `documentation_is_not_read` fails on a literal that reads nothing | A fixture string that happens to name a real documentation path | Add it to the test's `ALLOWED` list with a reason |
| A job fails in `Install … system dependencies` with `apt-get update` exit 100 and a 403 or timeout from a host this project does not use | A vendor repository the runner image preconfigures (Microsoft, Google Chrome) had an outage. `apt-get update` fails if *any* configured repository fails | Already handled: the step empties `/etc/apt/sources.list.d` except `ubuntu.sources` before updating, so only the Ubuntu archive is consulted. If this reappears, the archive itself is down — re-run |

## Mutants on demand

`mutants on the diff` (4 shards, 45 minutes each, advisory: `GUARDRAIL_MUTANTS_BLOCK=false`) took four
runners on every Rust pull request, so since #2568 classify's `run_mutants` output is false on a pull
request and the shards are skipped, not failed. `ci complete` counts the skip as passing and its
gating is unchanged. The documentation-only and no-Rust-path skips still apply on top.

- **Nightly**: the scheduled run on main mutates the Rust changed since the previous scheduled run
  (its head commit; a day back when there is none). A survivor (missed or timed-out mutant) opens one
  issue labeled `mutants-survivor`, titled "Surviving mutants on main (nightly)", or comments on it while
  it is open (`mutants tracking issue`, `scripts/ci/mutants-report.sh`). Never blocks.
- **On a pull request**: label it **`run-mutants`** (`full-ci` and `ci:full` also run it). Applying the
  label starts a fresh run.
- **Dispatch**: `gh workflow run ci.yml --ref <branch>` mutates the lines the branch changed against `main`.
- The autopilot's own mutation step (`speckit-tdd-verify`) runs `scripts/ci/mutants-diff.sh` locally and
  does not depend on this job.
