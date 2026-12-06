---
feature: 2126-orchestrator-github-tokens
scope: sub-epic E only (T101-T122, M15-M17, #2185 #2195 #2202, plus the uncommitted close diff)
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # no preset or override found
verified_at: 4e402c12c # plus the uncommitted close diff in directory.rs and ws_upstreams.rs
behaviors: 15 # no tdd/test-list.md exists; units taken from cycle-log M15/M16/M17 entries and tasks.md
proven: 0
likely: 4
test_after: 11
no_test: 0 # structured spawn site has no direct test, see E-2
high_smells: 1
criteria_total: 14 # US12 scenarios 1-6, US13 scenarios 1-5, SC-018 to SC-020
criteria_covered: 12 # two partial: US13-1 and SC-020 for the structured spawn
mutation_score: unmeasured # cargo mutants not run (over the 10 minute budget); 7 deliberate mutants, 3 survived
mutants_survived: 3 # none equivalent
suite: targeted only, all green, 391+15+1+29+17 tests, about 70 s; workspace suite not run
---

# TDD Verification, sub-epic E: credential relay and environment allowlist

**Verdict: FAIL.** Eleven of fifteen behaviors were written after their code (cycle log says so), and three deliberate mutants in DONE behaviors survived: the structured-session spawn still inherits the daemon's whole environment unnoticed, a redirect to a dead port passes the "redirect refused" test, and lease expiry is untested.

This audit was independent of the code authors (cold read of the files at the SHA above). It is scoped to sub-epic E; other sub-epics were not graded.

Stage failures by rubric question: Q1 (tests first) fails, Q2 mostly holds with one vacuous assertion, Q3 (would they catch a bug) fails on three of seven mutants, Q4 holds except two partial criteria, Q5 holds with MED notes.

## Test-first evidence

The three PRs were squash-merged, so git history cannot show ordering inside a milestone. No class can be `PROVEN`.

| Behavior | Class | Evidence |
| --- | --- | --- |
| 1 T101/T102 `session_env::build`, reserved names | TEST_AFTER | cycle-log.md:249-251 "written with the code; seen green only" |
| 2 T103/T104 spawn sites, `startup_script.rs` rewrite | TEST_AFTER | cycle-log.md:252-255; old expectation rewritten, never seen failing |
| 3 T104a/T105 reserved refusals, migration, `env_received` | TEST_AFTER | cycle-log.md:256-259 |
| 4 T106/T107 notice files and messages | TEST_AFTER | cycle-log.md:260-261 |
| 5 T107a/T108 client allowlist, notice, e2e spec | TEST_AFTER | cycle-log.md:262-264; Playwright not run |
| 6 A-F1 notice survives orchestrator restart | LIKELY | red output at cycle-log.md:270; squashed |
| 7 M6-merge `a_locations_allowlist_lasts_as_long_as_its_task` | LIKELY | red at cycle-log.md:316-318; the core half "no red run" is TEST_AFTER |
| 8 T110/T111 `upstream_credentials` | TEST_AFTER | cycle-log.md:296-300 "written with the code, not before it" |
| 9 T112/T112a orchestrator `ws_upstreams.rs` | TEST_AFTER | cycle-log.md:305-308 |
| 10 T113/T115a holdings, `plan_relay` | TEST_AFTER | cycle-log.md:303-304 |
| 11 T114/T115 relay `mcp_relay.rs` | TEST_AFTER | cycle-log.md:301-302 |
| 12 T116a/T117 client upstream credentials | TEST_AFTER | cycle-log.md:309-311 |
| 13 T120-T122 kind e2e `tokens/relay.rs` | TEST_AFTER | cycle-log.md:326 "run in CI only"; not runnable here |
| 14 M17 location holds upstreams | LIKELY | red `left: []`, `right: ["metrics"]` (cycle-log.md:324); squashed |
| 15 Close: worktree order requires relay before token | LIKELY | red claimed only in drift-M17.md (new section), not in cycle-log.md; uncommitted. Independently confirmed: deleting the fix line fails the new test (mutant A) |

Existing tests changed by E, checked for weakening: none weakened.
- `crates/micold-daemon/tests/startup_script.rs` (3c57cab): `environments()` gained an `allow` argument; each old positive assertion is kept and a negative one added (for example "an export is not passed on unless allowlisted"). A deliberate behavior change, recorded in drift-M15.md. Stronger, not weaker. The stand-in child re-implements the allowlist filter (`startup_script.rs:326-335`), see E-6.
- `protocol_roundtrip.rs` and `schema_hash.rs` version pins bumped 104 to 105 and 106 to 107 with the schema; these are pins, not weakened.
- `tokens/flow.rs` (dea1998): helpers `ok`, `IDENTITY`, `cloned_project`, `online_daemon` moved to `support.rs`; assertions unchanged.
- No `#[ignore]`, skip, filter rename, or lowered threshold found in E's files. The `cluster_or_skip` guard in `relay.rs:239` skips when no cluster exists (see E-5).

tasks.md against evidence: T101-T122 all `[x]`; no test list to compare. The deferred items (`upstream.used` audit, `HeldTokens.kind`, `RelayUnavailable` session notice) are annotated on T112a/T113/T115a rather than dropped, which is honest; the `RelayUnavailable` notice test named in T115a is therefore not delivered (see Traceability).

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| E-1 | HIGH | Eleven behaviors have no recorded red; the log states tests and code were written together. Test-after is a FAIL condition. | cycle-log.md:245-265, 296-311 |
| E-2 | HIGH | Surviving mutant: removing `apply_session_base(&mut cmd)` from the structured spawn leaves every test green. The structured session then inherits the daemon's whole environment, contradicting FR-044/US13-1/SC-020 ("every provider, terminal and structured"). The cycle log admits there is no test (cycle-log.md:290-292). The `tests/session_env.rs:76-78` check cannot catch it, see E-3. | mutant G below; `structured.rs:593` |
| E-3 | HIGH | Vacuous assertion: `structured.get_envs().all(\|(k,_)\| k != PROBE)` after `apply_session_base`. `Command::get_envs` lists only variables set explicitly, never inherited ones, so it passes even if `env_clear` is a no-op (and passes without `apply_session_base` at the real spawn). It should spawn the structured `Command` (as `run_env` does) or assert through the real `structured.rs` spawn. | `crates/micold-daemon/tests/session_env.rs:76-78` |
| E-4 | HIGH | Surviving mutant: `max_redirects(0)` changed to `max_redirects(5)` passes all 10 relay tests. The fake's `/mcp/redirect` sends `Location: http://127.0.0.1:1/x` (a dead port), so following it gives a connect error that the relay also turns into the same `502` naming `metrics`; the "redirect target was never called" counter cannot see a call to port 1. FR-040 ("other host and redirect refused") is not pinned. Fix: point `Location` at a second live fake and assert it received 0 requests. | `crates/micold-daemon/tests/mcp_relay.rs:85-90, 319-336`; `mcp_relay.rs:599` |
| E-5 | HIGH | Surviving mutant: dropping the lease-expiry arm in `HeldUpstreams::resolve` (`Some(_) if Instant::now() > held.lease_until`) leaves relay and holdings tests green. `upstream_holdings.rs:125` tests renewal only; nothing shows an expired lease stops the relay ("the daemon lost its orchestrator"), the T115a "lease" behavior. | `crates/micold-daemon/src/mcp_relay.rs:281`; `tests/upstream_holdings.rs:125` |
| E-6 | MED | `startup_script.rs` stand-in child re-implements the allowlist filter (`allow.contains(k)`) instead of calling `DaemonState::allowlisted_env_for`, so the real allowlisting is not under that test; the e2e and `session_env.rs` cover it elsewhere. | `crates/micold-daemon/tests/startup_script.rs:326-335` |
| E-7 | MED | Eager test with process-global state: one test covers setup run, absent name, daemon-set vars, `end_task`, PTY and structured bases, and calls `std::env::set_var`. Only safe while it is the file's sole test (comment says so). | `crates/micold-daemon/tests/session_env.rs:31-80` |
| E-8 | MED | Eager and roulette: `a_daemon_is_handed_only_the_credentials_mapped_to_its_project` asserts about eight things (first order hands none, mapped project, other daemon, audit row, no value in audit text, order over). `let _ = LIB;` at line 286 is leftover. | `crates/micold-daemon/tests/orchestrator/ws_upstreams.rs:239-287` |
| E-9 | MED | The only end-to-end proof of SC-018, SC-019 and SC-020 is one 320-line kind test (`a_real_session_reaches_the_upstream_through_the_relay_and_sees_only_its_environment`, `relay.rs:238-555`) that skips silently without a cluster (`cluster_or_skip`) and "runs in CI only". It could not be run or graded here. Same for Playwright specs (`settings-allowlist.spec.ts`, `settings-upstreams.spec.ts`: chromium only locally). | `crates/micold-e2e/tests/tokens/relay.rs:238-240`; cycle-log.md:264, 311, 326 |
| E-10 | MED | Sleep-based waits: 700 ms fixed sleep before a slot-free assertion, 3 s sleep in the silent fake, 150 ms event cadence. Deterministic enough locally (3.6 s file), but timing dependent. | `crates/micold-daemon/tests/mcp_relay.rs:98, 104, 508` |
| E-11 | MED | Drift record contradicts the log on where the close red is written: drift-M17.md says "seen red", cycle-log.md has no entry for the close. Add the red command and output to the cycle log. | `drift-M17.md` close section; cycle-log.md (absent) |
| E-12 | LOW | Close test reaches `require_relay` only through `d1.state.task_tokens().held().is_empty()` and the audit scan; it does not assert the worktree directory is absent (the sibling test does at line 379). | `ws_upstreams.rs:429-441` |

No credential or secret was found in the tests read (fixtures use `V1`/`V2` and `fake-*` constants).

Properties: the targeted suites ran in about 70 s, all green and deterministic across two runs. No test depends on another's order. Failure messages carry the reply or the rows, which is specific.

## Mutation results

Tool: `mise run mutants-diff` (cargo mutants) exists in the profile but was **not run**: a diff-scoped run over about 8,600 changed lines of E (relay 703, upstreams 318, session_env 327, directory, state) would exceed the 10 minute budget. Score unmeasured. Instead seven deliberate mutants, one at a time, each restored and verified with `cmp` against a saved copy and a green re-run.

| Mutant | Behavior | Survived | Judgment |
| --- | --- | --- | --- |
| A `directory.rs` delete the `require_relay` call in `work_order` (the close fix) | 15 | No | `a_refused_worktree_order_hands_over_no_token_first` failed; the close test pins the ordering |
| B `mcp_relay.rs:272` drop the upstream-name check in `resolve` | 11, SC-019 | No | `another_token_name_or_an_ended_task_gets_403...` failed |
| C `mcp_relay.rs:599` `max_redirects(0)` to `(5)` | 11, FR-040 | **Yes** | Not equivalent, see E-4 |
| D `session_env.rs:47` drop `GIT_TERMINAL_PROMPT` from `ALSO_RESERVED` | 1 | No | `reserved_names_cover_...` failed |
| E `mcp_relay.rs:281` drop the lease-expiry arm | 10, 11 | **Yes** | Not equivalent, see E-5 |
| F `supervisor.rs:270` `Command::env_clear` made a no-op (setup path) | 2 | No | `session_env` and `setup::tests::a_setup_run_gets_only_...` failed |
| G `structured.rs:593` remove `apply_session_base(&mut cmd)` | 2, SC-020 | **Yes** | Not equivalent, see E-2 and E-3 (compiles with an unused-import warning only) |

Seven mutants sampled across behaviors 1, 2, 10, 11, 15; not exhaustive. All files restored (`git diff --stat` back to the pre-audit four files, 73 insertions).

## Traceability

| Criterion | Tests | End to end |
| --- | --- | --- |
| US12-1 session reaches upstream with the real header | `mcp_relay::the_real_header_is_added...`, `ws_session_token::a_session_holds_its_projects_upstream_credentials...`, kind `relay.rs` | Yes (kind test CI only, not run here) |
| US12-2 value in no reply, audit, file | `ws_upstreams::no_value_in_any_reply_and_every_change_is_audited`, `mcp_relay::no_relay_reply_and_no_holding_row_carries_the_value` | Yes |
| US12-3 only the project's upstream handed over | `ws_upstreams::a_daemon_is_handed_only_the_credentials_mapped_to_its_project` | Yes |
| US12-4 replace and revoke take effect | `ws_upstreams::a_task_holding_a_credential_sees_its_replacement_and_removal`, `mcp_relay::a_replaced_value_is_used_at_once...` | Yes |
| US12-5 older daemon refused, none mapped works | `ws_upstreams::a_daemon_without_the_relay_is_refused...`, close test (worktree path) | Yes |
| US12-6 / SC-019 other session or after end gets 403 | `mcp_relay::another_token_name_or_an_ended_task_gets_403...` | Daemon-level relay only; kind test CI only |
| US13-1 / SC-020 variable not on allowlist absent | `session_env.rs`, `setup::tests`, `startup_script.rs`, kind probe | **Partial**: structured spawn untested (E-2) |
| US13-2 allowlisted value present, names only | `session_env.rs`, `session_env::tests`, `ws_env_notice.rs` | Yes |
| US13-3 basics and daemon-set variables kept | `session_env.rs:62-65`, `session_env::tests` | Yes |
| US13-4 reserved name refused with message | `session_env::tests`, `project_registry.rs`, `ws_env_notice::the_daemon_wide_allowlist...` | Yes |
| US13-5 / FR-046 upgrade notice once, names only | `env_notice::tests`, `ws_env_notice::a_notice_not_yet_seen_survives...` | Yes |
| SC-018 100% of allowed calls, 0 value hits | `mcp_relay` scan, kind `relay.rs` | Kind CI only |
| FR-040 other host and redirect refused | `mcp_relay::an_upstream_401_...redirect_is_refused` | **Partial**: redirect half does not discriminate (E-4) |
| FR-048 en/pl keys | `catalog.test.ts`, client jest | Not run in this audit |

Untested or deferred: the `RelayUnavailable` session notice (T115a, deferred, drift-M16.md), the `upstream.used` audit row (T112a, deferred), lease expiry (E-5), the structured spawn site (E-2). Tests tracing to nothing: none found. No `traces` column exists because there is no test list.

## What was not audited

- No `tdd/test-list.md` exists for the feature; behaviors are reconstructed from the cycle log and tasks.md, so per-behavior `traces` could not be checked.
- Mutation testing with `cargo mutants` was skipped (over 10 minutes); only seven deliberate mutants ran. No mutation score.
- The kind e2e (`crates/micold-e2e/tests/tokens/relay.rs`, `fake_upstream.rs`) and all Playwright specs were read at a glance, not run; no cluster or browsers here.
- TypeScript client and protocol tests (jest) were not run or smell-graded; Rust tests were graded by sampling (`session_env.rs`, `ws_upstreams.rs`, `mcp_relay.rs`, `upstream_holdings.rs` in part, startup_script diff), not every file in E's 18,000 changed lines (`db/upstreams.rs`, `upstreams.rs`, `ws_env_notice.rs` internals, `env_allowlist_edit.rs` unit tests only skimmed).
- The full workspace suite and coverage (`mise run coverage-diff`) were not run; only the targeted suites listed in the frontmatter.
- Performance, load, and the 8 concurrent-stream limit under real contention were not assessed.
- Remediation tasks were not appended to `tasks.md`, per the request to write only this file. Suggested order: E-3 and E-2 (add a spawn-level structured test), E-4, E-5, then E-1 as a process note (it cannot be fixed retroactively; record in the constitution check or accept with a waiver).
