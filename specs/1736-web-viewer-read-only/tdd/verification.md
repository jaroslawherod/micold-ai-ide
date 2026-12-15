---
feature: 1736-web-viewer-read-only
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: 8f67f8d9c # short SHA audited (M1-M3 merged: be316f946, bb50a566c, 612d99a28)
behaviors: 17 # task pairs in tdd/cycle-log.md; there is no tdd/test-list.md
proven: 8
likely: 5
test_after: 4
no_test: 0
high_smells: 0
criteria_total: 10 # US1 AC1-5, US2 AC1-3, US3 AC1-2 (FR-001..010 and SC-001..004 mapped below)
criteria_covered: 10
mutation_score: unmeasured # no tool run; 7 deliberate mutants sampled: 6 caught, 1 survived
mutants_survived: 1
suite: targeted only. protocol caller/mock/api 107 passed; client readOnly+ConfirmationHost 59 passed (3 suites); ws_viewer 8 passed; core classify 23 passed; daemon authz 15 passed. Workspace-wide run not done, by instruction.
---

# TDD Verification: Web client, transcript read-only for viewers (#1736)

**Verdict: FAIL.** M2 (T016, T017, T018 -> T020-T023) has no recorded red and its tests landed in the same commit as the source (`98650dff5`, `5c93f2d73`), so four behaviors are `TEST_AFTER`. Nothing else is blocking: no weakened existing test, no `HIGH` smell, and every acceptance criterion reaches a test.

The audit was not independent of the repository's own process (the cycle log is self-reported), but it was run from cold context: every test file cited below was re-read.

## Test-first evidence

No `tdd/test-list.md` exists. `tasks.md` and `tdd/cycle-log.md` stand in, one row per test/implementation task pair. PRs were squash-merged to `main`, but the branch commits are still in the merge ancestry, so ordering is checkable.

| Behavior (tasks) | Class | Evidence |
| --- | --- | --- |
| T001 -> T003 typed `auth_ok`/`role_changed` | PROVEN | red recorded (`unknown variant auth_ok`); `cdedc287e` "M1 tests first (red, not compiling)" precedes `131e66ea6` |
| T002 -> T004, T005 role push, 3 paths | PROVEN | 4 reds recorded (no push in 5 s, pong first); same commit order |
| T007 -> T012 `Access::Follow` set | PROVEN | red recorded with an empty `Follow` (left `{}`) |
| T008 -> T013 `may_change` | LIKELY | red "not observed" (build lock compiled it only after T013); log is honest about it; test commit precedes source |
| T009 -> T014 viewer refused every write | PROVEN | 2 reds recorded; the owner/operator test is a labelled characterization |
| T011 -> T014 e2e refusal | LIKELY | "not observed", no Playwright browsers on the host; later replaced by T019 as T019 itself specifies |
| T016 -> T020 `caller` role | TEST_AFTER | "not observed"; tests and source in one commit `98650dff5` |
| T016 (review A M2 F1) sign-out forgets role | TEST_AFTER | "not observed (written with the fix)" |
| T017 -> T021 mock `setRole` | TEST_AFTER | "not observed"; same commit `98650dff5` |
| T018 -> T022, T023 read-only session view | TEST_AFTER | "not observed"; tests in `5c93f2d73` with the source |
| T019 e2e session view | LIKELY | CI only; cannot be observed on this host |
| T025 -> T027 sidebar | PROVEN | 3 reds recorded; `559b3f364` "M3 tests first" precedes `a22323ded`; red produced by reverting `apps/client/src` and `app` with the tests in place |
| T025 -> T028 shell/FAB/Alt+N | PROVEN | 3 reds recorded, same method |
| T025 -> T029 changes view | PROVEN | 2 reds recorded, same method |
| T025 -> T030 Settings | PROVEN | 3 reds recorded, same method |
| T026 e2e app-wide | LIKELY | CI only |
| M3 review round 1 fixes | LIKELY | log claims 7 reds on the unfixed source; test and fix are one commit `616eabc61`, so order is not verifiable |

Log against history: no discrepancy. M2's log says it recorded no red, and the history agrees. M3's log names `559b3f364` then `a22323ded`, and the history agrees. The M3 red-by-revert method is the right way to recover a red and M2 did not do it.

### Existing tests

No weakened, skipped, loosened or excluded existing test in the three merge diffs.

- `crates/micold-core/src/client_api/classify.rs`: the old `fn sample` moved out of `mod tests` to a `pub` fn behind `cfg(any(test, feature = "test-support"))`; the old test bodies are unchanged and `FOLLOW` adds one branch to the existing exhaustive-kinds test. No assertion removed.
- `crates/micold-daemon/tests/orchestrator/ws_auth.rs`: `Real`, `real`, `redeem` widened to `pub(crate)` for reuse. No assertion change.
- `apps/client/e2e/stack/signin.spec.ts`: `post`, `invite`, `asIdentity` moved to `fixtures.ts`, imported back. Behaviour unchanged.
- `apps/client/tests/session/ConfirmationHost.test.tsx`, `packages/protocol/tests/mock.test.ts`: tests added only. `api.test.ts`: one stub field added (`caller`).
- No threshold or filter changed.

`tasks.md` against the log: T001-T031 are ticked and each has a log row. T032 (quickstart in three browsers) is unticked and has no code, so correct. No task ticked without evidence, no behavioral task left unticked.

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH | Four M2 behaviors are `TEST_AFTER`: no red recorded, tests and source landed together. The log says so itself. FAIL condition. | `tdd/cycle-log.md` M2 table; commits `98650dff5`, `5c93f2d73` |
| 2 | MED | Surviving mutant in a `DONE` behavior (T029): removing `!mayChange \|\|` from the editor control gate is not caught. Likely defense in depth behind the `tools` gate that hides `diff-comment-line`, but not proven equivalent. | `apps/client/src/features/changes/ChangesView.tsx:236` |
| 3 | MED | Conditional logic and weak negative assertions in the table-driven viewer test: `match access`, `if access != Write { continue }`, and the provisioning branch decide what is asserted. The Read/Follow arm only asserts `code != "forbidden"`, so a request that fails for another reason still passes. Nothing checks that the Write set is non-empty. Each branch does assert something, so not rated HIGH. | `crates/micold-daemon/tests/orchestrator/ws_viewer.rs:~128-146, 150-166` |
| 4 | MED | Sleepy test: fixed 2500 ms sleep to prove no second `role_changed`. Slow, and passes if the push were merely delayed past it. | `ws_viewer.rs` `a_role_change_is_pushed_once_not_on_every_tick` |
| 5 | MED | Eager e2e: one 300 s test with 9 steps covering US1-US3, FR-004 and SC-004. The reason (invites are one-shot) is documented, but one failure hides the later steps. | `apps/client/e2e/stack/viewer.spec.ts` (single `test(...)`) |
| 6 | LOW | e2e owner contrast for the changes view checks only `review-send`; operator is not exercised end to end (covered by `ws_viewer.rs` and the jest CHANGERS cases). | `viewer.spec.ts` `REVIEW = ["review-send"]` |
| 7 | LOW | No `tdd/test-list.md`: no behavior ids, so `traces` cannot be checked mechanically and the cycle log carries the per-behavior evidence. | `specs/1736-web-viewer-read-only/tdd/` |
| 8 | LOW | Magic literals `5` s / `2500` ms / `1280x900` in tests, partly named (`PUSHED_WITHIN`). | `ws_viewer.rs`, `readOnly.test.tsx` |

Other smell checks, none found: assertion free, tautological, re-implemented expectation (the Follow set is an explicit literal `FOLLOW`, not derived from `classify`), doubled subject, over-mocked (the jest tests use the repo's `createMockApi` and `renderWithApi` helpers, and the Rust tests the real server over a socket), self-approving snapshot, skipped tests, foreign style, bypassed helper. `caller.test.ts` reuses `FakeTransport`/`FakeClock` from `tests/fakes`. `readOnly.test.tsx` stubs `openTerminal` and `openSetup` with a spy that wraps the real call, which is appropriate (it asserts a stream is never opened).

Suite properties: the jest suites are fast (client targeted 11 s, protocol 4 s) and deterministic. The Rust `ws_viewer` suite is 2.6 s of test time but needed a 3 min cold compile. The 2.5 s sleep is the only timing dependence.

## Mutation results

No mutation tool was run (`mise run mutants-diff` is minutes and opt-in; skipped by instruction). Seven deliberate mutants, one at a time, each restored and re-verified (`git status` clean for the touched files; `ws_viewer` re-run green, 8 passed). This is a sample of 7, not exhaustive.

| Mutant | Behavior | Survived | Judgment |
| --- | --- | --- | --- |
| `packages/protocol/src/api.ts` `mayChange` -> `role !== "unknown"` | T020 | No | 23 tests failed across 3 suites |
| `AppShell.tsx:87` `newSession` handler always registered | T028 | No | 2 failed |
| `ChangesView.tsx:236` drop `!mayChange \|\|` | T029 | **Yes** | see finding 2 |
| `SettingsPage.tsx:182` notice shown for every non-owner role | T030 | No | 1 failed (the unknown-role test) |
| `useMayChange.ts` `useChangingState` no reset on demotion | review fix | No | 2 failed |
| `ws.rs:760` viewer guard disabled (`false &&`) | T014 | No | 2 failed in `ws_viewer` |
| `authz.rs` `may_change` -> `true` | T013 | No | 2 failed in `ws_viewer`. The `authz` unit test also pins it. |

Coverage was not run (`mise run coverage-diff` needs the nextest and llvm-cov stack).

## Traceability

| Criterion | Tests | End to end |
| --- | --- | --- |
| US1-1 live transcript, no composer (FR-001, FR-003) | `transcript/readOnly.test.tsx` viewer transcript; `caller.test.ts` | e2e `viewer.spec.ts` US1-1 step (CI only) |
| US1-2 no chips, end, rename, terminal (FR-004) | `readOnly.test.tsx` session view; `sidebar/readOnly.test.tsx` | e2e `expectNoChangingControl` (CI only) |
| US1-3 permission card has no allow/deny | `readOnly.test.tsx` permission card | e2e US1-3 step (CI only) |
| US1-4 owner/operator unchanged (FR-005, SC-003) | CHANGERS contrasts in all three jest files | e2e owner contrast (CI only) |
| US1-5 role change in place within 5 s (SC-004) | jest "without a remount" cases; `ws_viewer` push tests; `caller.test.ts` | e2e `setRole` step, `timeout: 5000`, no reload (CI only) |
| US2-1 viewer writes refused (FR-006, FR-008, SC-002) | `ws_viewer` `a_viewer_is_refused_every_write...`, `a_demoted_operator...`; `classify` tests; `authz` | real socket on the real server: Yes |
| US2-2 reads and follows served (FR-007) | same table test | Yes (weak negative assertion, finding 3) |
| US2-3 owner/operator unchanged (FR-009) | `an_operator_and_an_owner_reach_the_daemon_check_on_every_write` | Yes |
| US3-1, US3-2 browser test (FR-010, SC-001) | `viewer.spec.ts` | CI only, not run here |
| FR-002 unknown behaves as viewer | `caller.test.ts`, READERS cases | jest only |

Untested criteria: none. Tests tracing to nothing: none. The e2e behaviors (US1, US3, SC-001, SC-004 in a real browser) rest on CI `client-e2e-stack`; they were not run in this audit.

## What was not audited

- Playwright e2e (`viewer.spec.ts`, `signin.spec.ts`): the host cannot launch browsers. Not run; their red and green rest on the cycle log and CI.
- The workspace-wide suite, by instruction. Only the targeted suites listed in the frontmatter ran.
- Mutation testing with a tool (`mutants-diff`), coverage, and `mise run gate`. Only 7 hand mutants.
- Performance, load, and the reconnect behavior of the role push beyond what the tests assert.
- Docs changes (`orchestrator-mode.md`, `web-client.md`) and generated protocol types (`api-types --check` not re-run).
- T032 (manual quickstart in Chromium, Firefox, WebKit) is still open, as the task list says.
- The three `ws_review*` and `restart` failures the M1 log reports as host-wide were not re-run.

## Remediation (close unit)

T033 (blocking, finding 1: M2 red recovered, in cycle-log.md), T034 (finding 2: redundant gate deleted) and T035 (finding 3) are done. T036 and T037 stay as follow-ups in the ledger. The FAIL above is the audit as run, before these fixes.
