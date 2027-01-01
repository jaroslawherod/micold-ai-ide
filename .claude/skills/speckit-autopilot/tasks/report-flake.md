# Task: report a flaky test (whoever met it)

When, without asking: `scripts/ci/ci-triage.sh <pr>` classes a failed job `KNOWN_FLAKE` (pass its
entry id as `--flake`), or a rerun went green after a red with no code change.

```
scripts/ci/flake-report.sh --test <name> --job <job> --run-url <url> --log <log> [--flake <id>] [--bugfix]
```

`<log>` is the failed run's log, saved before the rerun (`wait-merge.sh` names it). The script keeps
one open issue per test: a new one, or a comment with the run. `--bugfix` only when a spec describes
the behaviour wrongly ([../flows/choose.md](../flows/choose.md)).

Report only: do not fix, hunt or quarantine it, add no `ci/flakes.yaml` entry, do not wait on it.
This allows no rerun that the rules do not already allow.

Hands on: put `#<n>` in the `followups` of your `DONE`. On `FLAKES_UPDATED` commit `ci/flakes.yaml`
with your PR; with no PR left, name the new link in `followups`.
