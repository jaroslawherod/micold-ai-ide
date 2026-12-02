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
| Live down/reset, SC-003 timing | T026 | not run: no kind in the cloud | corrected (M4, F2): PR #2086's live job did not run `down` or `reset`; it only gave the up times (fresh 409 s, reuse 40 s). The live check of both is T029 | |

## M2 (after the fact, T031)

M2 kept no cycle log. These rows are after-the-fact: the red is the mutation evidence of
`tdd/verification.md`, not a test-first run.

| Behaviour | Tasks | Red | Green | Notes |
|---|---|---|---|---|
| Postgres password generated once in the data directory, 0600, the same on every rerun | T016 | after the fact: mutant M9 (password regenerated every run) caught by `local-stack-kind.test.sh` | 0 FAIL | TEST_AFTER |
| A stopped node is started and awaited until Ready, then reused | T017 | after the fact: mutant M13 (stopped-node start skipped) caught (hang plus 3 FAIL) | 0 FAIL | TEST_AFTER |
| Reuse checks the data mount first; a missing cluster is recreated on the kept data | T018 | after the fact: mutant M4 (mount-check negation dropped) caught (hang plus 6 FAIL) | 0 FAIL | TEST_AFTER |

## M4 (TDD remediation)

Stub tests with `/usr/bin` first on PATH; helm and kind are not downloadable here (403), so the chart
and live checks are proven in CI only.

| Behaviour | Tasks | Red | Green | Notes |
|---|---|---|---|---|
| Data directory 0700, subdirectories 0777 | T033 | mutants `chmod 700`→755 and `chmod 777`→755 each FAIL the new case | 53 ok, 0 FAIL | |
| A failed helm install exits 1 with diagnostics, cluster and data kept; an exited forward stops the stack | T030 | mutant: `exit 1` after the diagnostics replaced by `true`: 2 FAIL | 0 FAIL | |
| Synchronous runs under `timeout 60` | T037 | mutant: `flock` removed: FAIL `held reset`, `second run (124)`, whole file 62 s | 0 FAIL | |
| Only the runtime probe runs on a missing tool | T032 | a stub log with a `kubectl` line is rejected (in-file case) | local-stack-kind 53 ok, e2e-kind 40 ok | |
| Guide names the data dir, ephemeral, down, reset | T038 | `local-stack-reset` deleted from a copy of the page: FAIL | 4 ok | |
| Empty `hostData.path` asserted on the render; non-local PVCs; `postgres.password` | T027, T028, T035 | not run here (no helm) | CI `helm chart and orchestrator image (linux)` and `local stack on kind (linux)` | |
| Live `down`/`reset`/reset-again; files in orchestrator/ and daemon-0/; SC-003 reuse ≤ 70% of fresh | T029, T034 | not run here (no kind) | CI `local stack on kind (linux)` | |

## CI evidence on main (T039)

`main` push of `f4002a381` (#2091), run https://github.com/jaroslawherod/micold-ai-ide/actions/runs/46935739350:
`helm chart and orchestrator image (linux)` success (job 143656902293), `local stack on kind (linux)` success (job 143656902312). Live log:

```
local-stack-kind-live: SC-003: reuse up 38 s, fresh up 426 s
local-stack-kind-live: down deleted the cluster and kept the data
local-stack-kind-live: reset removed the data directory without sudo
local-stack-kind-live: reset with nothing there exits 0
```
