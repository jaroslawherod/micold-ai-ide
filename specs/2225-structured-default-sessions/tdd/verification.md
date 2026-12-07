---
feature: 2225-structured-default-sessions
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # no override or preset present
verified_at: 15f003c79 # tree identical to a2265901 (#2230); range audited a59c24a5d..a2265901 (#2229, #2230), #2226 excluded
behaviors: 10 # no test-list.md: the 10 test tasks of tasks.md stand in (T001 T003 T007 T008 T010 T014 T015 T018 T019a T020)
proven: 0
likely: 4
test_after: 5
no_test: 0
not_applicable: 1
high_smells: 0
criteria_total: 19 # US1 s1-4, US2 s1-8, US3 s1-2, US4 s1-2, plus FR-007a
criteria_covered: 19 # 2 only partly end to end, see Traceability
mutation_score: unmeasured # no cargo-mutants, no mise in this cloud session; 5 deliberate mutants instead
mutants_survived: 0 # of 5 deliberate mutants
suite: targeted only, 0 failed (daemon 8 binaries, core 2 filters), about 3 min; full workspace not run
---

# TDD Verification: Structured is the default session kind

**Verdict: FAIL.** The tests are sound and caught every deliberate mutant, but the feature has no
`tdd/test-list.md` or `cycle-log.md`, no red is recorded for the M1 behaviors (T001, T003, T007,
T008), and the history is squashed, so test-first cannot be shown and fails closed.

The audit was not independent of the repository's own process record: the only red evidence is the
self-reported ledger in `autopilot.md`. I did not write these tests.

## Test-first evidence

No `tdd/` directory existed, so the feature was not planned through this extension. Git shows only
squash merges (`bea1c2581` #2229, `a2265901` #2230), so ordering inside a PR is not verifiable.
Rows use `tasks.md` test tasks; the evidence is the ledger (`autopilot.md`), never a command log.

| Behavior | Class | Evidence |
| --- | --- | --- |
| T001 `resolve_new_kind` table | TEST_AFTER | no red recorded for M1; squashed |
| T003 daemon default + Auto (`structured_default.rs`) | TEST_AFTER | no red recorded for M1 |
| T007 non-Claude CLI, plain shell | TEST_AFTER | no red recorded; D17 moved it from `codex_opencode_start.rs` |
| T008 client API create (`ws_structured.rs`) | TEST_AFTER | no red recorded for M1 |
| T010 web FAB, shortcut, `pl` e2e | LIKELY | D18: 3 failed on pre-change daemon; no command or output kept |
| T014 MCP create_session / create_worktree | LIKELY | "M2 red runs" row names failing tests; no output kept |
| T015 work order | LIKELY | same row: `a_work_order_creates...` kind Terminal before |
| T019a structured send/read/interrupt | LIKELY | "M2 D23 red runs" row, two tests named |
| T018 kind-cluster e2e `mcp_structured.rs` | TEST_AFTER | "red/green left to CI"; never observed red |
| T020 restore guard | NOT_APPLICABLE | declared a green-by-design regression guard |

Existing tests changed by the diff (checked, none weakened):

- `apps/client/tests/session/NewSessionDialog.test.tsx:47-62`: the checkbox, "unchecked starts a terminal" and the Polish label assertion are removed because the feature removes the control. They are replaced by `queryByRole("checkbox") === null` in all three kinds and an exact `{ permissionMode: "auto" }` payload. Behavior change, not a loosening.
- `promptPrefill.test.tsx:69,82,119,129`, `pseudo.spec.ts:83`, `stack/structured.spec.ts:32`: `structured: true` / `toBeChecked()` become absence checks, same reason.
- `mcp_create_session.rs`, `mcp_cross_session.rs`, `mcp_default_prompt.rs`, `catalog_adoption.rs`, `settings_default_ai_cli.rs`, `unread_state.rs`: callers pass `call_*_terminal` or `Some(false)` so old terminal-based assertions stay as they were. Behavior kept; it does mean those suites no longer exercise the new default (the new tests do).
- `mcp_session_parameters.rs:428`: `no_parameter_and_confirm_bypass_alone_change_nothing` is renamed and its assertions flipped to Structured/Auto (`:456-460`) on purpose (its own comment said #2225 owns the change).
- No test added `#[ignore]`, `skip`, a config exclusion, or a lowered threshold. No assertion was removed without a replacement.

`tasks.md` against reality: T021 is correctly unticked. Every other task is `[x]`. Four ticked tasks name
files that do not exist (see finding 2).

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH (process) | No test list, cycle log or red output for the feature; M1 behaviors have no red at all; PR history squashed. Test-first is unproven for every behavior | `specs/2225-structured-default-sessions/` has no `tdd/`; `autopilot.md` "M1 diff" row lists a gate, not reds |
| 2 | MED | Ticked tasks name files that were never created; the deviations are only in `autopilot.md` (D17, D20), so `tasks.md` and `/speckit.implement` would redo them | T007 `codex_opencode_start.rs` (exists, untouched; tests are in `structured_default.rs:95`), T014 `mcp_create_session.rs` "(new)" (exists, old; tests in `mcp_session_parameters.rs:465,512`), T015 `work_order_session.rs` (absent), T010 `apps/client/e2e/structured-default.spec.ts` (is `stack/structured-default.spec.ts`) |
| 3 | MED | FR-002 (8) work order has no test of its own: two assertions appended to `a_work_order_creates_the_worktree_for_its_issue_and_branch_with_a_session`, an eager test; SC-001 and FR-009 ask for one test per entry point. T015's "restarting a saved Terminal session keeps Terminal" has no test | `crates/micold-daemon/tests/one_session_per_worktree.rs:598-607` |
| 4 | MED | FR-002 (4) worktree-from-issue and (1) dialog are covered only by a component test against a mock orchestrator, not the real stack; e2e covers FAB, shortcut and `pl` | `apps/client/tests/projects/promptPrefill.test.tsx:69`; `apps/client/e2e/stack/structured-default.spec.ts` header comment |
| 5 | MED | `tokens::mcp_structured` (the only real-stack MCP check, and the only one of `send/read/interrupt` end to end) self-skips without a kind cluster, and was never run red or green by the author. Not run here either | `crates/micold-e2e/tests/tokens/mcp_structured.rs:108` (`cluster_or_skip`) |
| 6 | MED | Restore (US3, SC-002) is tested by reloading `Catalog` from a file, not by a daemon restart or `restore` path of `DaemonState`; the guard passed before and after by design, so it cannot show the default does not leak | `crates/micold-daemon/tests/restore_keeps_kind.rs:49-77` |
| 7 | LOW | `KindRefusal::PlainShell` and `resolve_new_kind(None, ..)` have no production caller (both callers pass `Some(provider)`); only the core unit test reaches them. T007's plain-shell daemon test is absent | `session.rs:128` callers `catalog.rs:101`, `directory.rs:1183` |
| 8 | LOW | Assertion roulette: ten unlabelled `assert_eq!` in one table test | `crates/micold-core/src/session.rs` `a_new_session_resolves_its_kind_from_the_table` |
| 9 | LOW | `restore_keeps_kind` is eager (three behaviors) and its JSON-stripping helper silently `continue`s past unparsable files | `restore_keeps_kind.rs:87-91` |
| 10 | LOW | `session.new.structured` removal leaves the `pl` test asserting only absence, so FR-006's translation clause is vacuous (the feature adds no string, so this is fine, just note it) | `NewSessionDialog.test.tsx:137-142` |

No HIGH test smell: no assertion-free, tautological, vacuous or conditional-assertion test found in the new tests.
Doubles follow the profile (real `DaemonState`, `Catalog`, stand-in CLI via `structured::stream_script`); no hand-rolled fakes.
The polling loops (`mcp_session_parameters.rs` `for _ in 0..200`, 20 s deadline loop) wait on a condition with a bounded deadline, not a fixed sleep.

Properties: the daemon test binaries ran in 0 to 36 s each (`mcp_create_session` 36 s, `structured_permission_mode` 10 s, `ws_structured` 11 s); all green and repeatable in this session. Flakiness evidence: `autopilot.md` records two CI reds on #2230 from shared state in `tokens` (fixed with a lock and a `Drop` guard).

## Mutation results

Tool: none (`cargo-mutants` and `mise` are absent in this cloud session). Score: unmeasured.
Deliberate mutants: 5 sampled of the feature's source behaviors, one at a time, each restored with `git checkout` and the tree confirmed clean; the touched suites re-run green afterwards.

| Mutant | Behavior | Survived | Judgment |
| --- | --- | --- | --- |
| `catalog.rs:103` default structured mode `Auto` to `Bypass` | FR-008, SC-005 | No | `structured_default` failed `a_claude_session_with_structured_omitted_is_structured_in_auto` |
| `directory.rs:1183` client API ignores explicit `structured` (`structured` to `None`) | FR-003, concurrency | No | 3 `ws_structured` tests failed |
| `ops.rs` MCP drops its `structured` flag (`None`) | FR-007 | No | `structured_false_is_terminal_and_omitted_is_structured_for_both_tools` failed |
| `state.rs:4716` review send `Some(false)` to `None` | D19 carry-over | No | 6 `review_send` tests failed (the `--lib` run also showed one failure, `session_extras::...signed_commit`, which is the root-only test the ledger lists, not this mutant) |
| `session.rs` non-Claude CLI omitted resolves Structured | FR-005 | No | `resolve_new_kind` table test failed |

Not sampled: the web dialog (no `node_modules`), the work-order entry on its own (finding 3), `follow_reported_mode` fallback, the FR-007a structured send/read/interrupt paths.
Five of five caught is a sample, not a score; it does not clear the unmeasured mutation gap.

## Traceability

| Criterion | Tests | End to end |
| --- | --- | --- |
| US1 s1 dialog | `NewSessionDialog.test.tsx` (mock); FAB e2e opens the same dialog | Yes, via FAB e2e (not run here) |
| US1 s2 FAB | `stack/structured-default.spec.ts` | Yes (not run here) |
| US1 s3 shortcut | `stack/structured-default.spec.ts` | Yes (not run here) |
| US1 s4 issue worktree | `promptPrefill.test.tsx` | Partial: component only (finding 4) |
| US2 s1-s3 MCP | `mcp_session_parameters.rs`, core `structured_flag`, `tokens::mcp_structured` | Yes (kind e2e not run) |
| US2 s4-s5 client API | `ws_structured.rs` (omitted, false, bad type, concurrency) | Yes, ran green |
| US2 s6 orchestrator / work order | `ws_structured.rs`, `one_session_per_worktree.rs:598` | Yes, work order eager (finding 3) |
| US2 s7-s8 Auto, terminal | `structured_default.rs`, `ws_structured.rs` | Yes |
| US3 s1-s2 restore | `restore_keeps_kind.rs` | Partial: catalog reload (finding 6) |
| US4 s1-s2 dialog, locale | `NewSessionDialog.test.tsx`, e2e `pl`, `pseudo.spec.ts` | Yes (e2e not run) |
| FR-005 | `structured_default.rs:95`, core table test | Yes |
| FR-007a | `mcp_session_parameters.rs` (2), core `plain.rs` (3), `mcp_structured.rs` | Yes (kind e2e not run) |

Untested criteria: none. Tests tracing to nothing: none found.

## What was not audited

- Web and Playwright suites (`apps/client`): `node_modules` absent, nothing run; reviewed by reading only.
- `crates/micold-e2e` kind-cluster suite: compile and skip behavior not exercised; no cluster here.
- Full `cargo test --workspace` and `scripts/tests/*.test.sh`: not run (heavy); only the feature's test binaries and two core filters ran. The root-only failures the ledger lists were not re-checked.
- Mutation: tool-based mutation unmeasured; only 5 hand mutants, none on the web code or FR-007a.
- Coverage (`mise run coverage-diff`): `mise` absent, not run.
- Git ordering: PR history is squashed, so within-PR test-before-code order was not checkable; the `autopilot.md` ledger is self-reported.
- #2226 test files (`a59c24a5d`) were out of scope except where #2225 edited them.
- Performance and load behavior: no criterion, not assessed. Docs and JSON schema generation (`api-types --check`) not verified.
