# Diff guardrails: coverage and mutation testing on changed lines

Two checks look only at the lines a pull request changed (#1931). They answer different questions:

| Check | Question | CI job | Merge-blocking? |
|-------|----------|--------|-----------------|
| Diff coverage | Do the tests run the changed lines? | `build + test`, its last step | **Yes** |
| Mutants on the diff | Would the tests notice if the changed lines were wrong? | `mutants on the diff` | No, advisory |

Both are Linux-only, pull-request-only, and skipped on a documentation-only change.

## Scope

`scripts/ci/guardrails-scope.conf` is the one place that says which files count: a path-glob list per
language (`**` crosses directories, `*` does not), plus the coverage threshold (80%).

- `[rust]` today: `crates/micold-daemon/src/**`, `crates/micold-orchestrator/src/**`, and the `access`,
  `coordination` and `fleet` domains of `crates/micold-core/src` with the orchestrator's few rules in its other domains.
- A moved file is compared with the file it was, so only the lines the move edited count (#2914).
- `micold-client` and `micold-material` (the desktop app) were removed in #1959.
- `[web]` is empty. When the web client exists, list its sources there and point
  `scripts/ci/diff-coverage.py --lang web --lcov <file>` at its lcov file (any tool that writes lcov).
  Nothing else in the scripts changes.

## Diff coverage

The `test` job runs the workspace suite once, through `cargo llvm-cov nextest`, which also writes
`lcov.info`. The doctests, the release frame-budget step and the wall-clock budget tests listed in
`NEXTEST_TIMED` in `ci.yml` stay outside the instrumented run, because instrumentation slows them past
their bounds; `test-extras` runs them uninstrumented. In-scope changed files with no lcov
record (no test binary built them) are listed as not instrumented rather than passed silently. On a
pull request the job's last step (#2845; a job of its own before) runs `scripts/ci/diff-coverage.py` on that file, which takes the lines
added or changed against the merge base, keeps the in-scope files, and compares the executable ones
(those with a line record in the lcov file) with their hit counts. It passes at the threshold or
above, and when no executable line in scope changed. The parsing lives in
`scripts/autopilot/lcov_diff.py`, shared with `review-facts.py`, which shows the same uncovered
lines to the autopilot reviewers (`review-facts.py --lcov`).

## Mutants on the diff

`scripts/ci/mutants-diff.sh` runs `cargo mutants --in-diff` on the diff, limited to the `[rust]` globs,
testing each mutant with its own crate's tests under nextest, so a mutant in `micold-daemon` is not
tried against any `micold-orchestrator` test, including those that run a real daemon linked to an
orchestrator, and can survive though they would catch it. CI splits the mutants over 4 shards
(`MUTANTS_SHARD=k/n`, 0-indexed, cargo-mutants `--shard`), each job capped at 45 minutes. A
mutant the tests do not catch is listed in the job summary and in `missed.txt`.

A day of `main` can hold more mutants than fit in those 45 minutes, and a job cancelled at its limit
reports nothing. CI therefore sets `MUTANTS_BUDGET` (seconds, below the job's limit): the script ends
cargo-mutants then, reports the survivors found so far, and says how many mutants were tested. The
rest of that run's mutants are not tested later. A shard that tested none stays red.

The job is on demand (#2568): a pull request labeled `run-mutants` (or `full-ci`), a dispatch, and the nightly on
main, which mutates what changed since the previous nightly and opens or updates one `mutants-survivor` issue
when a mutant survives (`scripts/ci/mutants-report.sh`). The nightly sets `MUTANTS_ADVISORY`, so a
survivor does not turn its run red. A pull request without the label starts no shard.

## Output

The job summary plus a small artifact (`diff-coverage`: lcov and the report; `mutants-diff-<shard>`, one per each of 4 shards: the
missed and timed-out mutants). Never a pull request comment.

## Blocking or advisory: one setting each

`ci-complete` reads two switches at the top of `.github/workflows/ci.yml`:

```yaml
GUARDRAIL_COVERAGE_BLOCK: "true"   # diff coverage red blocks the merge
GUARDRAIL_MUTANTS_BLOCK: "false"   # mutants red is shown, never blocks
```

Flip the value to change it. With `GUARDRAIL_COVERAGE_BLOCK` false the step's red does not fail
the `test` job. Both jobs are in `ci-complete`'s `needs`, so
`crates/micold-core/tests/ci_gate_covers_every_job.rs` stays satisfied either way; an advisory one
prints `advisory` instead of `ok` or `BLOCKED` in the gate step.

## Locally

Not part of `mise run gate`. Both are opt-in and need `cargo install cargo-llvm-cov cargo-mutants
--locked` (and `rustup component add llvm-tools-preview`):

```sh
mise run coverage-diff   # core + daemon suites under llvm-cov, then the changed-line check
mise run mutants-diff    # minutes; BASE=<ref> overrides origin/main for both
```

`.specify/memory/tdd-profile.md` records both commands, so `speckit-tdd-verify` uses them.
