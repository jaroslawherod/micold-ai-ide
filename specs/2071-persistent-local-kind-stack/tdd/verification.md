---
feature: 2071-persistent-local-kind-stack
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # resolved: no override, no preset
verified_at: 6cae0880a # short SHA audited (feature base 6b8cc665a; merges 5d0292a73, ce46e2d80, 6cae0880a)
behaviors: 10 # no tdd/test-list.md exists: derived from tdd/cycle-log.md rows plus the M2 tasks T016-T019
proven: 0
likely: 2
test_after: 7
no_test: 1
high_smells: 1 # F1 (conditional logic / mystery guest); F2-F5 are HIGH findings of other kinds (criteria without test, weakened test, TEST_AFTER, survivor in a DONE behavior)
criteria_total: 19 # rows of the Traceability table
criteria_covered: 10 # end to end; 2 more partial (US1 AC2, FR-004), 7 not covered
mutation_score: unmeasured # no mutation tool for shell; 16 hand-picked deliberate mutants: 12 caught, 4 survived (1 equivalent). Not a score.
mutants_survived: 4 # M3 equivalent, M7 and M8 (F6), M12 (F5)
suite: "local-stack-kind 49 ok / 0 FAIL (2s); local-stack 16 ok / 0 FAIL (1s); local-stack-tools 3 ok; container-runtime 11 ok; e2e-kind 39 ok (5s); chart-local SKIPPED (helm absent, exits 0)"
---

# TDD Verification: Persistent local kind stack (#2071)

**Verdict: FAIL.** The FR-011 chart regression test (`scripts/tests/chart-local.test.sh:79-95`) is skipped in every PR's CI and fails on `main` after the merge, so `main` CI was red for M1 and M2 (`5d0292a73`, `ce46e2d80`) and the non-local chart defaults have no working regression guard. Seven of ten behaviors are `TEST_AFTER`, and FR-006/FR-015 (`down`/`reset`) never run against a real runtime.

This audit was run by a fresh session, not the one that wrote the tests (independent). It re-read every file cited. Environment: no `helm`, `kind`, `kubectl`, `shellcheck`, `bats`, or mutation tool; `docker`/`podman` binaries exist but no daemon was used. CI facts below come from the GitHub REST API (check runs and job logs), read-only.

## Test-first evidence

No `tdd/test-list.md` exists, so there is no per-behavior id list to check. Each PR was squash-merged to one commit (`5d0292a73`, `ce46e2d80`, `6cae0880a`; each has a single parent), so git cannot show test-before-source ordering for anything. Evidence is the cycle log alone, which is self-reported. `PROVEN` is therefore unreachable, and `LIKELY` is the ceiling.

| # | Behavior (tasks) | Class | Evidence |
|---|---|---|---|
| B1 | Seed keeps existing `projects.json` (T005, T006) | LIKELY | Cycle log records `FAIL seed overwrote projects.json` with the script stashed. Squashed history cannot corroborate. Mutant M15 (always overwrite) is caught, so the test is real. |
| B2 | Data dir, kind mount, keep-by-default, EPHEMERAL, KEEP ignored, mount check, lock (T007-T011, T013) | TEST_AFTER | Cycle log: "none recorded: `local-stack-kind.sh` was changed before the tests were written"; `drift-M1.md` says the same. |
| B3 | Forwards run with `9>&-` (T010, T013) | TEST_AFTER | Red "produced after the fact" by removing `9>&-`. Mutant M10 in this audit confirms the test now catches it. |
| B4 | Chart `hostData.path` volumes; empty value renders main's manifests (T001-T004) | TEST_AFTER | "not run: helm cannot be downloaded here". Never run red or green locally; first run was CI. The FR-011 half is broken (F1). |
| B5 | Live stop/rerun, SC-001 (T014) | TEST_AFTER | "not run: kind cannot run in the cloud". No red possible before CI. |
| B6 | M2: stopped-node restart, recreation, Postgres password kept (T016-T018) | TEST_AFTER | The cycle log has no M2 row at all. `drift-M2.md` is untracked (`git ls-files` returns nothing). Tests and `scripts/local-stack-kind.sh` changed in one squashed commit. |
| B7 | `down`/`reset` subcommands (T020, T022) | TEST_AFTER | Tests written in the T022 commit; red produced afterwards against origin/main's scripts (a recorded, honest after-the-fact red). |
| B8 | Reset container fallback and `$HOME`-ancestor refusal (review fixes) | LIKELY | "assertion changed before the script: the stub test's `docker run` pattern failed against the old line". A red is stated, but no output is quoted. |
| B9 | `local-stack.sh down\|reset` pass-through (T021) | TEST_AFTER | Cycle log: "not recorded". |
| B10 | Live `down`/`reset`, SC-003 timing (T026) | NO_TEST | `scripts/local-stack-kind-live.sh` has no `down`/`reset` call (its only `down()` is a local helper that TERMs the stack). The cycle log row cites "CI `local-stack-kind` job on PR #2086" as the green. That job does not exercise the subcommands. |

### Pre-existing tests changed by the feature

| Where | Before | After | Judgment |
|---|---|---|---|
| `scripts/tests/chart-local.test.sh:33` | `grep volumeClaimTemplates` asserted, label "with a pinned image and a PVC" | assertion dropped | See F3. The replacement (`:62-75`) pins hostPath only. The "PVC still exists when `hostData.path` is empty" assertion moved into the FR-011 test, which is broken. |
| `scripts/tests/local-stack-kind.test.sh` (old `run_stack` TERM case) | `has "kind delete cluster" && pass "TERM deletes the cluster"` | inverted to "TERM keeps the cluster" | Legitimate behavior change (FR-001). EPHEMERAL asserts the delete (`:102`). |
| `scripts/tests/local-stack-kind.test.sh:210` | missing-tool case asserted `[ ! -s "$tmp/missing" ]` (no tool call at all) | `! grep -qv "^docker --version"` | Loosened for the #2074 `docker --version` probe. Narrow and justified in `drift-M1.md`, but it is still a weakened assertion (F3b). |
| `scripts/tests/e2e-kind.test.sh:64` | `! grep -q "^kubectl\|^helm\|^docker"` | same, after `grep -v "^docker --version"` | Same justification, same narrow loosening. The file is outside the feature's plan. |
| `scripts/tests/local-stack-kind.test.sh` (old `MICOLD_LOCAL_KEEP=1` case) | KEEP keeps the cluster | KEEP ignored, cluster kept | Legitimate behavior change (spec 2026-12-01). |

No test was skipped, renamed out of a filter, or excluded through config, and no threshold was lowered. The `skip` in F1 is inside the test body.

## Findings

Ordered by severity.

| # | Sev | Finding | Evidence |
|---|---|---|---|
| F1 | HIGH | **FR-011 test is skipped in PR CI and red on `main`.** It uses `git merge-base HEAD origin/main` and compares the chart against main's chart. On PR jobs `origin/main` is absent: the logs of PR #2077 and #2086 show `skip  no origin/main to compare the empty hostData.path render against`. After the merge, main's chart already has `hostData`, so on push-to-`main` CI the comparison fails: `FAIL  hostData.path empty changes the local render: 118a119,138` (jobs 143266078897 and 143266078769 on `5d0292a73`; 143420940242 and 143420940230 on `ce46e2d80`; run conclusion `failure` for `ce46e2d80`). The failure aborts the "scripts' own cases" step, so the `local stack on kind` job's live step did not run on main for M1 or M2. This is a conditional-logic and mystery-guest smell: whether it asserts depends on repository git state, and it can never guard a future chart change. `5d0292a73` and `ce46e2d80` also did not pass `kube-chart`. | `scripts/tests/chart-local.test.sh:79-95` |
| F2 | HIGH | **FR-006, FR-015, US3 AC1 and AC2, SC-004 have no test through the real entry point.** `mise run local-stack-down` and `local-stack-reset` are only run against stub `kind` and `docker` (`local-stack-kind.test.sh:170-199`, `local-stack.test.sh` pass-through). The live script never invokes them, and FR-015's "no sudo, docker and rootless podman" is never run on a real runtime. The cycle log's B10 green cites CI as proof; the file contradicts it, so that claim should be corrected. Also, T026 is ticked `[x]` with no recorded live result. | `scripts/local-stack-kind-live.sh` (no `down`/`reset`); `tdd/cycle-log.md` last row; `tasks.md` T026 |
| F3 | HIGH | **Weakened existing assertions.** (a) The `volumeClaimTemplates` check on the Postgres StatefulSet was removed from `chart-local.test.sh:33`; its replacement is the broken F1 test, so nothing running now pins the non-local PVC/emptyDir defaults that FR-011 promises (`chart-check.sh` and `chart-conformance.test.sh` were not read, so another guard may exist). (b) Two missing-tool assertions were loosened to ignore `docker --version`. (b) is minor and justified. | `chart-local.test.sh:33`; `local-stack-kind.test.sh:210`; `e2e-kind.test.sh:64` |
| F4 | HIGH | **Seven of ten behaviors are `TEST_AFTER`, one has no test.** For M1 core (B2), M2 (B6), M3 (B7, B9) the implementation preceded or came with the tests. M2 has no cycle-log entry at all. History cannot be repaired. The mutation run below supplies the missing "would it fail" evidence for the stub-testable parts. | Cycle log; `drift-M1.md`, `drift-M3.md` |
| F5 | HIGH | **Failed-helm path is untested; mutant survives.** Spec edge case: "A failed helm install keeps the cluster and data and prints diagnostics, never deleting data." Dropping `exit 1` after the diagnostics (`local-stack-kind.sh:213`) leaves all 49 cases green (mutant M12). No test makes the `helm` stub fail. Related, also untested: "port-forward drop: the script stops but cluster and data are kept" (`:230-231`), and the `kind create` failure branch (`:176-188`, mostly pre-existing). | `scripts/local-stack-kind.sh:207-214, 230` |
| F6 | MED | **Mode bits are unpinned.** Mutant M7 (`chmod 700 "$DATA_REQ"` to 755) and M8 (subdirectory `chmod 777` to 755) both survive. M7 is the "0700 parent keeps other host users out" design claim. M8 would stop pods running as UIDs 70 and 65532 from writing, a real bug that only the live CI job could catch (it passed on PR heads). Assert `stat -c %a` on the data dir and the three subdirectories, as is already done for the password file (`:92`). | `local-stack-kind.sh:111,114`; `local-stack-kind.test.sh:87` |
| F7 | MED | **SC-003 and FR-004's data (worktrees, sessions) are not asserted.** The live script prints durations (CI log of PR #2086: `up in 409 s` fresh, `up in 40 s` reuse, which would satisfy "at least 30% less" by a wide margin) but asserts nothing, and the figures are not recorded in the repo. For FR-004 and SC-001 it checks only a Postgres marker row, the daemon count and a non-empty `postgres/` directory. It never checks that `orchestrator/` or `daemon-0/` receive data or that a session or worktree survives. The authors state the client API cannot create sessions (`autopilot.md`). | `local-stack-kind-live.sh:70-80, 114`; `autopilot.md` follow-ups |
| F8 | MED | **`postgres.password` chart behavior is untested.** M2 added a precedence rule in `postgres.yaml` (value wins over `lookup`, then generated). The stub test checks only that the script passes `--set-file`. `chart-local.test.sh` has no `postgres.password` case. The live recreation step passes only if the rule works, but there is no offline test. | `deploy/helm/micold/templates/postgres.yaml`; `chart-local.test.sh` |
| F9 | MED | **Compound assertions, assertion roulette.** About 60 checks are written `a && b && c && pass || fail "dump"`; when one conjunct fails the output dumps the log, not which condition failed (for example `local-stack-kind.test.sh:134`, `:139`, `:178`, `:185`, with up to 6 conjuncts). Several also pin full argv and message strings (`:80`, `:85`). Those are justified for FR-001's printed command, but the argv one is implementation-coupled. | `local-stack-kind.test.sh` |
| F10 | MED | **Cycle log and ledger inaccuracies.** B10's green cites CI for something the CI job does not run (F2). M2 is absent from the log. `drift-M2.md` is untracked. T026 is ticked without the live results it asks to record. | `tdd/cycle-log.md`; `tasks.md` T026 |
| F11 | LOW | **Dead code, equivalent mutant.** `local-stack-kind.sh:89-92`: `$data = /` and `$data = $home` are already refused by the `case "$home/" in "$data"/*` on line 88. M3 (removing the `if`) survives with no behavior change. The test cases `/` and `$tmp` pass through line 88. Remove the redundant branch, or keep it and accept it as defense in depth. | `local-stack-kind.sh:89-92` |
| F12 | LOW | **No timeout inside the test file.** With the lock removed (M1) or the mount check inverted (M4), `local-stack-kind.test.sh` hangs and had to be killed after 45 s. A failing change shows up as a hang, not a FAIL line. CI's job timeout is the only bound. | `local-stack-kind.test.sh:49-60` |

Properties: the stub suites are fast (kind 2 s, local-stack 1 s), isolated (`env -i`, private `$tmp`, own `XDG_RUNTIME_DIR`) and deterministic across the 4 runs I made. They use bounded polling (`sleep 0.1` in `start_stack`), not a fixed sleep. Not independent of the PATH: without `/usr/bin` first the cycle log reports 8 baseline FAILs from the cloud's `rm` guard (not reproduced here). Conventions: plain bash counters in `scripts/tests/*.test.sh` match the profile's shell-test convention, and no recorded helper applies to bash scripts. Over-mocking: every external tool is a stub recording argv, so the tests prove what the script asks the tools to do, not what the tools do. That is inherent to this layer, which is why the live job matters and why F2, F5 and F7 are rated high.

## Mutation results

Tool: none. `cargo-mutants` (the profile's tool) mutates Rust only; no shell mutation tool exists in this environment. **No mutation score is reported.** Method: 16 deliberate single-line mutants on `scripts/local-stack-kind.sh`, `scripts/local-stack.sh` and `deploy/helm/micold/files/seed-catalog.sh`. Each was applied alone, the matching test file was run, the file was restored from a copy and compared byte for byte (`cmp`), and `git status` was clean afterwards. All five suites were green again after the last restore. A hung run counts as caught. Sampled: lock, keep-by-default, down/reset split, mount check, restart condition, password persistence, forward fd inheritance, container-rm fallback, stopped-node start, pass-through, seed overwrite, file modes, helm failure. **Not sampled for safety:** removing the `$HOME`-ancestor guard (`local-stack-kind.sh:88`), because on survival the test's `reset` of `dirname $tmp` would run a real `rm -rf` on a parent such as `/tmp`.

| Mutant | Behavior | Result | Judgment |
|---|---|---|---|
| M1 `flock -n 9 \|\|` to `true \|\|` | B2 lock | Caught (hang plus 2 FAIL) | Lock pinned |
| M2 `EPHEMERAL = 1` to `!= 1` | B2 keep-by-default | Caught (5 FAIL) | Pinned |
| M3 drop reset `if` on `/` and `$HOME` | B7 | Survived | Equivalent: line 88 covers it (F11) |
| M4 mount-check negation dropped | B2 | Caught (hang plus 6 FAIL) | Pinned |
| M5 `down` also resets data | B7 FR-010 | Caught | Pinned |
| M6 restart condition inverted | B2 FR-007 | Caught (3 FAIL) | Pinned |
| M7 data dir `chmod 700` to 755 | B2 | Survived | Real gap (F6) |
| M8 subdir `chmod 777` to 755 | B2 FR-004 | Survived | Real gap (F6); only live CI would notice |
| M9 password regenerated every run | B6 | Caught | Pinned |
| M10 web forward without `9>&-` | B3 | Caught (14 FAIL) | Pinned |
| M11 container `rm` fallback disabled | B8 FR-015 | Caught (2 FAIL) | Pinned |
| M12 helm failure no longer exits 1 | B2 edge case | Survived | Real gap (F5) |
| M13 stopped-node start skipped | B6 FR-008 | Caught (hang plus 3 FAIL) | Pinned |
| M14 `down\|reset` pass-through removed | B9 | Caught | Pinned |
| M15 seed always overwrites | B1 | Caught | Pinned |
| M16 password `chmod 600` to 644 | B2 | Caught | Pinned |

12 of 16 caught; 4 survived: M3 is equivalent (F11), M7 and M8 are real gaps (F6), M12 is a real gap (F5).

## Traceability

Real entry point here means `scripts/local-stack.sh` or `local-stack-kind.sh` run as a process. The offline suites do that with stub tools; "live" means CI's `local-stack-kind` job. Live passed on the heads of PR #2077, #2080 and #2086 and did not run on `main` (F1). Offline chart tests need helm, which this environment lacks, so `chart-local.test.sh` was not run here (it exited 0 with SKIP, a green that proves nothing).

| Criterion | Tests | End to end |
|---|---|---|
| US1 AC1, FR-001 (kept, message) | `local-stack-kind.test.sh:84-85`, live step 2 | Yes |
| US1 AC2, SC-001 (same projects, worktrees, sessions) | seed `local-stack.test.sh` (B1); live marker row and daemons | Partial (F7): no session or worktree is checked |
| US1 AC3, FR-007 (pod restart keeps data) | `:112-118`, live step 2 | Yes |
| US2 AC1, FR-008, SC-002 (recreate) | `:135-141`, live recreation | Yes |
| US2 AC2 (stopped node) | `:120-134`, live stopped-node step | Yes |
| US3 AC1, FR-006 down | `:176-180` stubs only | No (F2) |
| US3 AC2, FR-006, FR-010, FR-015, SC-004 reset | `:181-199` stubs only | No (F2) |
| US3 AC3, FR-002 | `:99-102`, live last run | Yes |
| US4 AC1, FR-012, SC-005 (docs) | none; no test reads `docs/user-guide/web-client.md` for these topics | No test |
| FR-003 (Postgres on host dir) | stub mount (`:95`), chart `PY2` (needs helm), live `ls postgres` | Yes (live) |
| FR-004 (daemon and orchestrator data) | chart `PY2` (needs helm); live checks only `postgres/` | Partial (F7) |
| FR-005 (data dir default, override) | `:86-87, 97-101` | Yes |
| FR-009 (mount check) | `:143-149` | Yes (stubs) |
| FR-011 (chart defaults unchanged) | `chart-local.test.sh:79-95` | No: skipped in PR CI, red on main (F1) |
| FR-013 (unwritable dir) | `:104-109` | Yes (stubs) |
| FR-014 (single run) | `:151-168` | Yes (stubs, real `flock`) |
| SC-003 (30% faster rerun) | live prints durations, asserts nothing | No (F7) |
| Edge: failed helm keeps data and prints diagnostics | none | No (F5) |
| Edge: port-forward drop keeps cluster and data | none | No (F5) |

Untested or only-partial criteria: US3 AC1 and AC2 (live), US4 AC1, FR-011, SC-003, helm-failure edge, port-forward-drop edge; partial US1 AC2, FR-004. Tests tracing to nothing: none found. No `traces` column exists to check, since there is no test list.

## What was not audited

- Chart behavior offline (`chart-local.test.sh`, `chart-check.sh`, `chart-conformance.test.sh`): helm and kubeconform are not installed. The chart templates and `values.schema.json` were read only as diffs. The CI log lines quoted in F1 are the only run evidence.
- Live behavior (`local-stack-kind-live.sh`): kind and a runtime daemon are absent. Evidence is the PR-head CI logs (green) and main CI logs (red at the earlier step).
- Rootless podman and rootful docker behavior of `reset` (FR-015) beyond stubs.
- Mutation testing by tool: none available. Only the 16 hand-picked mutants above; no mutants in the chart, `docs/`, `mise.toml`, `container-runtime.sh` or the live script.
- Coverage: no shell coverage tool.
- `scripts/tests/container-runtime.test.sh` and `e2e-kind.test.sh` (changed for #2074, outside this feature) were run green but their smells were not graded.
- Whether `chart-check.sh` or `chart-conformance.test.sh` still pins the PVC and emptyDir defaults (F3a).
- Performance and load: no criterion beyond SC-003.
- Run without `/usr/bin` first on `PATH` (the 8 baseline FAILs the cycle log mentions).
- The CI result of `6cae0880a` (M3 merge) is not yet concluded in the API output; its `local stack on kind` and chart jobs were `skipped`.
