# TDD cycle log — #2071 M1

What was actually run in the cloud session (no helm, no kind, no cargo-nextest available).
The stub tests ran with `/usr/bin` first on PATH, because the cloud's rm-guard `rm` otherwise
gives 8 baseline FAILs.

| Behaviour | Tasks | Red | Green | Notes |
|---|---|---|---|---|
| Seed keeps an existing `projects.json`, writes a missing one, regenerates `daemon.toml` | T005, T006 | `local-stack.test.sh` with `seed-catalog.sh` stashed to main: `FAIL seed overwrote projects.json` | same test after T006: all ok | real test-first red |
| Data dir, kind config mount, keep-by-default, EPHEMERAL, KEEP ignored, mount check on reuse, lock | T007–T011, T013 | none recorded: `local-stack-kind.sh` was changed before the tests were written | `local-stack-kind.test.sh`: 0 FAIL | see drift-M1.md |
| Forwards run with `9>&-` (a killed holder's live forwards do not keep the lock) | T010, T013 | mutation: with `9>&-` removed, `FAIL after killed holder: another local-stack is running` | restored: 0 FAIL | red produced after the fact |
| Chart `hostData.path` volumes; an empty value renders main's manifests | T001–T004 | not run: helm cannot be downloaded here (403) | not run: `chart-local.test.sh` skips without helm; CI's chart job is the proof | see drift-M1.md |
| Live stop/rerun (SC-001), last run EPHEMERAL | T014 | not run: kind cannot run in the cloud | CI `local stack on kind` job on the PR | |
