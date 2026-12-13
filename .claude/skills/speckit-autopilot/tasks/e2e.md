# Task: run the e2e jobs on demand before a merge

When: [merge.md](merge.md), and the PR touches what the e2e jobs cover. The jobs (kind e2e shards,
`local stack on kind`, `web client e2e on the real stack`) do not run on a PR by default (#2475):
`ci complete` is green without them and its summary names the skipped ones.

1. **Decide from the paths.** Run them when the diff touches `micold-kube` paths (chart,
   orchestrator image, `deploy/kind`, local-stack and kind scripts), the web client or the paths its
   e2e specs read, or the e2e scripts and this workflow's e2e jobs. Source of truth:
   `scripts/classify-change.sh` (`kube_paths`, `client`) and `scripts/ci-plan.sh`. A docs-only or
   Rust-unit-only diff skips this task.
2. **Ask for them**: `gh pr edit <n> --add-label run-e2e` (starts a fresh run), or
   `gh workflow run ci.yml --ref <branch>`. `ci complete` then waits for them.
3. **A red e2e job is red CI**: [red-ci.md](red-ci.md); never rerun to get green.

Main and the nightly always run them, and a release waits for a green run of its commit
(`docs/development/ci-pipeline.md`, *E2E on demand*).
