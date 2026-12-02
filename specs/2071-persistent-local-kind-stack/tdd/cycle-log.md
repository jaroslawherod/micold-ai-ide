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
| `down`/`reset` subcommands: lock, absent data dir exits 0, down keeps data, reset deletes, container fallback, leftover exits 1, safety refusals | T020, T022 | after the fact: M3's `local-stack-kind.test.sh` run against origin/main (ce46e2d80) scripts: `FAIL down: local-stack: orchestrator ws://...`, `FAIL down none: ...`, `FAIL no kept message`, `FAIL no mount (1)` (main ignores the subcommand and starts the stack; run stopped after 32 ok, 5 FAIL) | `local-stack-kind.test.sh` with /usr/bin first on PATH: 49 ok, 0 FAIL | tests were written in the T022 commit; red produced afterwards |
| Reset container fallback uses `--entrypoint sh` and `find /d -mindepth 1 -delete`; data dir that is an ancestor of `$HOME` refused | T022 (review A-F1, A-F2, A-F3/B-F4) | assertion changed before the script: the stub test's `docker run` pattern failed against the old line | 0 FAIL | review fix |
| `local-stack.sh down|reset` pass-through | T021 | not recorded | `local-stack-tools.test.sh` 3 ok | |
| Live down/reset, SC-003 timing | T026 | not run: no kind in the cloud | CI `local-stack-kind` job on PR #2086 | |
