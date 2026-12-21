# Task: the e2e jobs before a merge

When: [merge.md](merge.md), and the PR touches what the e2e jobs cover. The jobs (kind e2e shards,
`local stack on kind`, `web client e2e on the real stack`) run on every code PR (#2633; on demand
before): only a docs-only PR skips them, and `ci complete` names the skipped ones.

1. **Decide from the paths.** Run them when the diff touches `micold-kube` paths (chart,
   orchestrator image, `deploy/kind`, local-stack and kind scripts), the web client or the paths its
   e2e specs read, or the e2e scripts and this workflow's e2e jobs. Source of truth:
   `scripts/classify-change.sh` (`kube_paths`, `client`) and `scripts/ci-plan.sh`. A docs-only or
   Rust-unit-only diff skips this task.
2. **They run on their own** (#2633): every code PR runs them; no label needed (`run-e2e` is harmless).
   `gh workflow run ci.yml --ref <branch>` runs them on a branch. `ci complete` waits for them.
3. **A red e2e job is red CI**: [red-ci.md](red-ci.md); never rerun to get green.

Main and the nightly always run them, and a release waits for a green run of its commit
(`docs/development/ci-pipeline.md`, *E2E on every code pull request*).
