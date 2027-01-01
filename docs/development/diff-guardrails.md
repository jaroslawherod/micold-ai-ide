# Diff guardrails: coverage and mutants

Two checks look only at the lines a pull request changed. `scripts/ci/guardrails-scope.conf` says which files
count and sets the coverage threshold (80%).

| Check | Question | Blocks the merge? |
|---|---|---|
| Diff coverage (last step of `build + test`) | Do the tests run the changed lines? | Yes |
| Mutants on the diff | Would the tests notice if the lines were wrong? | No, advisory |

Mutants run on demand (label `run-mutants` or `full-ci`) and nightly on `main`, which files a
`mutants-survivor` issue. The switches `GUARDRAIL_COVERAGE_BLOCK` and `GUARDRAIL_MUTANTS_BLOCK` are at the top
of `.github/workflows/ci.yml`.

The mutation run builds the dependencies at `opt-level = 2`: the orchestrator's tests are CPU-bound,
mostly in them, and run once for the baseline and again for each mutant, inside CI's 40-minute budget.

Locally (needs `cargo install cargo-llvm-cov cargo-mutants --locked`):

```sh
mise run coverage-diff
mise run mutants-diff
```
