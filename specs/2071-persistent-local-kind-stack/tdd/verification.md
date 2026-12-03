---
feature: 2071-persistent-local-kind-stack
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # resolved: no override, no preset
verified_at: 959c9f7 # short SHA audited; M4 merge f4002a381; base for history 6b8cc665a. N1 edits since committed in PR #2096 (T040)
behaviors: 17 # no tdd/test-list.md exists: B1-B10 from the first audit, R1-R7 from the M4 cycle-log rows
proven: 0
likely: 2
test_after: 15
no_test: 0
high_smells: 0 # no HIGH smell found; the FAIL comes from test-first evidence (rubric: any TEST_AFTER fails)
criteria_total: 19 # rows of the Traceability table
criteria_covered: 14 # end to end by a test that exists; 6 of those rest on helm/kind runs with no evidence here
mutation_score: unmeasured # no mutation tool for shell; 6 deliberate mutants in this run, 6 caught, 0 survived. Not a score.
mutants_survived: 0
suite: "local-stack-kind 53 ok / 0 FAIL (2s); local-stack 16 ok; local-stack-tools 3 ok; local-stack-docs 4 ok; e2e-kind 40 ok; container-runtime 11 ok; chart-local SKIPPED (helm absent, exits 0)"
---

# TDD Verification: Persistent local kind stack (#2071), re-run after M4

**Verdict: FAIL.** The M4 tests are real and every F1-F12 gap that can be checked offline is closed (6 of 6 deliberate mutants caught, 0 survivors), but 15 of 17 behaviors are `TEST_AFTER` (history is squashed and cannot be repaired), and the chart and live-kind tests that closed the original HIGH findings (F1, F2, F7, F8) have never been executed anywhere I can see.

Independent: this session did not write the tests. It re-read every file cited. No `helm`, `kind`, `kubectl`, `shellcheck` or mutation tool is available; chart-local exited 0 with SKIP. CI results for `f4002a381` could not be read (the check-runs API returns `total_count: 0`), so CI is treated as unverified, not green.

## Test-first evidence

No `tdd/test-list.md`. M4 (`c3eba18`, `819ff9f`, `5b861be`) landed as one squash commit `f4002a381` (single parent), so ordering is not provable for anything. `PROVEN` is unreachable; `LIKELY` is the ceiling. M4 tests characterize behavior whose source already existed, so a test-first red cannot exist for them; the cycle log honestly records a mutant as the red. The rubric still counts that as `TEST_AFTER`.

| # | Behavior | Class | Evidence |
|---|---|---|---|
| B1 | Seed keeps `projects.json` | LIKELY | Unchanged since the first audit |
| B2-B7, B9 | M1-M3 behaviors | TEST_AFTER | Unchanged. M2 rows were added to the cycle log (T031, F4); they are labelled after-the-fact |
| B8 | Reset container fallback, `$HOME` refusal | LIKELY | Unchanged |
| B10 | Live `down`/`reset` | TEST_AFTER | Now exists (`local-stack-kind-live.sh:127-138`), no run evidence. Was `NO_TEST` |
| R1 | Modes 0700 / 0777 (T033) | TEST_AFTER | Mutants `chmod 700` to 755 and `chmod 777` to 755 both fail the new case (re-run here) |
| R2 | Helm failure and exited forward (T030) | TEST_AFTER | Mutants `exit 1` replaced by `true` and diagnostics dropped both fail (re-run here) |
| R3 | `timeout 60` on synchronous runs (T037) | TEST_AFTER | `flock` removed: 3 FAIL, no hang (re-run here) |
| R4 | Missing tool: only the runtime probe runs (T032) | TEST_AFTER | In-file self-check `only_probe rejects a kubectl call`; `e2e-kind.test.sh:64-68` the same |
| R5 | Guide names the variables and commands (T038) | TEST_AFTER | `local-stack-reset` replaced in a copy of the page via `LOCAL_STACK_DOCS_PAGE`: FAIL (re-run here) |
| R6 | Chart: empty `hostData.path`, PVCs, `postgres.password` (T027, T028, T035) | TEST_AFTER | Cycle log: "not run here (no helm)". Not executable here |
| R7 | Live down/reset, files, SC-003 (T029, T034) | TEST_AFTER | Cycle log: "not run here (no kind)". Not executable here |

### Pre-existing tests changed by M4

| Where | Before | After | Judgment |
|---|---|---|---|
| `chart-local.test.sh:77-101` | `merge-base HEAD origin/main` comparison with a silent `skip` | assertions on the render itself | Strengthened; the broken conditional is gone. Not run here |
| `local-stack-kind.test.sh:80-83, 247` | `! grep -qv "^docker --version"` | `only_probe`, an exact-empty check with a self-test | Strengthened (F3b closed) |
| `e2e-kind.test.sh:64-68` | `! grep -v docker --version \| grep -q "^kubectl\|^helm\|^docker"` | exact-empty beside `docker --version` and `uname -s/-m`, with a self-test | Strengthened. The `uname` exemption is new but those calls were never matched by the old grep either |

No test was skipped, excluded, renamed out of a filter, or had a threshold lowered. No weakened existing test.

## Prior findings F1-F12

| # | Status | Basis |
|---|---|---|
| F1 chart test skipped / red on main | Resolved in code, unverified | No `origin/main` dependency left (`chart-local.test.sh:77-101`). Needs `kube-chart` green on a push to `main` |
| F2 down/reset never run live | Resolved in code, unverified | `local-stack-kind-live.sh:127-138` runs `down`, `reset`, `reset` again. Needs the CI `local stack on kind` log |
| F3a PVC assertion removed | Resolved offline-unverifiable | PY3 asserts `volumeClaimTemplates`, the PVC and `emptyDir` variants, no `hostPath` |
| F3b loosened missing-tool asserts | Resolved | `only_probe` / `only_probes`, each with a self-check, run green |
| F4 TEST_AFTER | Not resolvable | History cannot be rewritten. M2 rows added; `drift-M2.md` is tracked (`git ls-files` count 1) |
| F5 helm failure untested | Resolved | Cases at `local-stack-kind.test.sh:152-165`; mutants M3 and M6 below caught |
| F6 mode bits | Resolved | `:100-102`; both mutants caught |
| F7 SC-003 and FR-004 data | Partly resolved | SC-003 asserted (`live.sh:87-89`), figures in `drift-M3.md`, `daemon-0/` file check added. The orchestrator check became a volume-path check (it writes nothing in postgres mode; reasonable). Sessions and worktrees are still not checked |
| F8 `postgres.password` | Resolved in code, unverified | `chart-local.test.sh:114-120`; needs helm |
| F9 compound assertions | Resolved for the cited lines | `all()` gives one FAIL per conjunct. About 20 shorter `a && b && pass \|\| fail` chains remain (`:88-97, 107, 110, 124, 130`), 2-3 conjuncts each, acceptable |
| F10 cycle-log inaccuracies | Resolved | B10 corrected, M2 rows added, `drift-M2.md` tracked. T026 still ticked; `drift-M3.md` now records the figures |
| F11 dead branch | Resolved | Comment at `local-stack-kind.sh:89`. Accurate for `/` (the `case` pattern is `"//"*`); the `$data = $home` half is still redundant |
| F12 hang on mutant | Resolved | `timeout 60` on each synchronous run; with `flock` removed the file ends with 3 FAIL, no hang |

## Findings

| # | Sev | Finding | Evidence |
|---|---|---|---|
| N1 | MED | **Uncommitted edits in the working tree.** `git status` shows `chart-local.test.sh` (a new PY4 default-render case), `local-stack-kind.test.sh` (removes a doubled `timeout 60 timeout 60` at `:154`, `:162`) and `tasks.md` (T034 note) modified. The audited commit has the doubled `timeout`; PY4 exists only locally. Not part of any PR | `git diff --stat` |
| N2 | MED | **The two HIGH-finding fixes F1/F2 and F7/F8 have no execution evidence.** Chart and live tests need helm and kind; the cycle log says "not run here", and the CI results could not be read. Under the fail-closed rule the criteria they cover (FR-006 live, FR-011, FR-015, SC-003, SC-004) are written but not shown to pass | `tdd/cycle-log.md` M4 rows 6-7 |
| N3 | MED | **Docs test is a presence check.** `local-stack-docs.test.sh:9` greps four strings anywhere on the page, so a mention in prose or a heading passes. FR-012/SC-005 are about a runnable how-to (start, URLs, location, reset, opt-out). Assert the commands in a code block, for example `mise run local-stack-reset` | `scripts/tests/local-stack-docs.test.sh:9-13` |
| N4 | MED | **Exited-forward case is nearly vacuous on the exit code.** It asserts `[ "$rc" != 124 ]` (not a timeout), so any exit code passes; the message grep carries the case. Pin the code the script should return | `local-stack-kind.test.sh:164` |
| N5 | LOW | **Brittle text munging in the chart test.** `grep -v "hostData" ... \| grep -v "path: /var/micold-local"` rewrites `ci/local.yaml`. A new `hostData`-named key or a second `path:` line there silently changes what is tested. Prefer `--set hostData.path=` | `chart-local.test.sh:80` |
| N6 | LOW | **FR-004 data still unchecked live.** No session or worktree is created and re-read; the client API is read-only (`autopilot.md`). This remains the F7 residue | `local-stack-kind-live.sh:96-102` |
| N7 | LOW | **Doubled `timeout 60 timeout 60`** in the helm-failure and forward-exit cases in the audited commit (works, noise) | `local-stack-kind.test.sh:154, 162` at `959c9f7` |

Properties: the stub suites are fast (kind 2 s, whole set under 10 s), isolated (`env -i`, private `$tmp`) and deterministic across two runs. The new `timeout 60` wraps turn a hang into a FAIL. The per-conjunct `all()` helper and the self-checked probe helpers are good practice. Foreign style: none; plain bash counters match `scripts/tests/*.test.sh`, and no recorded helper applies to bash. Over-mocking is inherent to the stub layer, which is why N2 matters.

## Mutation results

Tool: none (`cargo-mutants` covers Rust only). **No score.** Six deliberate single-line mutants on `scripts/local-stack-kind.sh`, each applied alone, run against `local-stack-kind.test.sh`, the file restored from a copy and `cmp`-verified, then the suite re-run green (53 ok). Sampled behaviors: R1 (2), R2 (2), R3 (1), forward exit (1). Not sampled: the `$HOME`/`/` refusal (a surviving mutant would run a real `rm -rf`), and everything in the chart and the live script.

| Mutant | Behavior | Result | Judgment |
|---|---|---|---|
| M1 `:112` `chmod 700` to 755 | R1 | Caught (1 FAIL) | Pinned |
| M2 `:115` `chmod 777` to 755 | R1 | Caught (3 FAIL) | Pinned |
| M3 `:214` `exit 1` to `true` after helm diagnostics | R2 | Caught (2 FAIL) | Pinned. F5 closed |
| M4 `:50` `flock -n 9 \|\|` to `true \|\|` | R3, lock | Caught (3 FAIL, no hang) | Pinned. F12 closed |
| M5 `:232` message `a port-forward exited; stopping` changed | R2 | Caught (1 FAIL) | Pinned, but by the message text, so it is coupled to the log string (N4) |
| M6 `:211` `kubectl get pods` diagnostics dropped | R2 | Caught (1 FAIL) | Pinned |
| docs: `local-stack-reset` removed from a page copy | R5 | Caught | Pinned, with the presence-only caveat (N3) |

## Traceability

"End to end" means a process run of `scripts/local-stack.sh` or `local-stack-kind.sh`. Stub runs are offline; live is CI's `local-stack-kind` job (no evidence here).

| Criterion | Tests | End to end |
|---|---|---|
| US1 AC1, FR-001 | `local-stack-kind.test.sh:96-97`, live | Yes |
| US1 AC2, SC-001 | seed test (B1); live marker row, daemons | Partial (N6) |
| US1 AC3, FR-007 | `:126-133`, live | Yes |
| US2 AC1, FR-008, SC-002 | `:166-171`, live recreation | Yes |
| US2 AC2 | `:135-151`, live stopped-node | Yes |
| US3 AC1, FR-006 down | `:211-215` stubs; live `:129-133` (unrun) | Written, unexecuted (N2) |
| US3 AC2, FR-006, FR-010, FR-015, SC-004 reset | `:216-236` stubs; live `:134-138` (unrun) | Written, unexecuted (N2) |
| US3 AC3, FR-002 | `:114-117`, live last run | Yes |
| US4 AC1, FR-012, SC-005 | `local-stack-docs.test.sh` | Weak: presence only (N3) |
| FR-003 | stub mount, chart PY2 (helm), live `ls` | Yes (live unrun) |
| FR-004 | chart PY2 (helm); live `daemon-0` files and orchestrator volume path | Partial (N6) |
| FR-005 | `:98-102` | Yes |
| FR-009 | `:175-183` | Yes (stubs) |
| FR-011 | `chart-local.test.sh:77-101` | Written, unexecuted (N2) |
| FR-013 | `:119-124` | Yes (stubs) |
| FR-014 | `:185-202` | Yes (stubs, real `flock`) |
| SC-003 | `live.sh:87-89` asserts 70 percent | Written, unexecuted (N2) |
| Edge: failed helm | `:152-159` | Yes (stubs) |
| Edge: port-forward drop | `:160-165` | Yes (stubs), N4 |

Untested criteria: none. Criteria with only unexecuted tests: US3 AC1/AC2, FR-011, SC-003. Tests tracing to nothing: none. No `traces` column exists.

## What was not audited

- Chart behavior offline (`chart-local.test.sh`, `chart-check.sh`, `chart-conformance.test.sh`, the PY3/PY4 assertions, `postgres.password`): helm absent.
- Live behavior (`local-stack-kind-live.sh`), including the SC-003 and `reset` steps: kind absent; CI results unreadable (check-runs empty).
- `classify-change.test.sh` and the `.gitattributes` / `ci.yml` gating changes in M4: read as diffs only, not run or graded.
- Rootless podman versus docker `reset` beyond stubs.
- Mutation by tool: none. Only the 6 mutants above, all in `local-stack-kind.sh`; none in the chart, live script, docs, `mise.toml` or `container-runtime.sh`.
- Coverage: no shell coverage tool.
- Performance and load: no criterion beyond SC-003.
- Run without `/usr/bin` first on `PATH` (the 8 baseline FAILs from the cloud's `rm` guard).
- The PY4 case (N1, committed in #2096): read, not run.
