---
feature: 1952-claude-credentials-per-daemon
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: 0301ad0a7 # short SHA audited
behaviors: 10 # the test tasks of tasks.md; the feature has no tdd/test-list.md
proven: 2
likely: 0
test_after: 8
no_test: 0
high_smells: 1
criteria_total: 13 # US1 x5, US2 x5, US3 x2, plus FR-010 read as its own check
criteria_covered: 10
mutation_score: unmeasured # no mutation tool installed; 6 deliberate mutants, scope: changed files only
mutants_survived: 4 # 3 daemon (D1-D3), 1 client (C3)
suite: targeted only. client 59 passed, 0 failed, 6s. rust (micold-core claude and daemon_config, micold-daemon claude, config_check) all passed, 0 failed
---

# TDD Verification: Claude credentials per daemon

**Verdict: FAIL.** Eight of ten behaviors have no recorded red and their tests landed in the same
commit as the code (M1 and M2 ran without the tdd skills), one test asserts nothing (finding 1),
and three deliberate mutants in behaviors marked done survived (findings 2 to 4).

Audit independence: the audit session did not write these tests. It re-read every file cited here.
The smell pass was done directly, not by a subagent.

## Setup notes

- `check-prerequisites.sh` resolved `specs/2657-local-stack-prod-chart` from a stale
  `.specify/feature.json`. The audit followed the explicit feature directory in the request,
  `specs/1952-claude-credentials-per-daemon`. Nothing was written under 2657.
- The feature has no `tdd/test-list.md` (M3's cycle log says so). Behaviors are the test tasks of
  `tasks.md`. The rubric lists a missing test list under `BLOCKED`; the audit ran anyway as the
  skill allows, and the verdict is `FAIL` on the evidence found.
- The full workspace suite was not run (`CLAUDE.md`: leave `--workspace` to CI). The suites that
  cover the feature were run, all green.

## Test-first evidence

History is the PR branch's own commits (`git log --no-merges --grep 1952`); the merged squash
commits were not used for ordering.

| Behavior (task) | Class | Evidence |
| --- | --- | --- |
| T002 core config tests | TEST_AFTER | `189b6089c` adds `daemon_config/tests.rs` and its source in one WIP commit; no red recorded; ledger declined the cycle log ("tdd skills were not run") |
| T004 `provider_env` tests | TEST_AFTER | same commit `189b6089c`, inline tests in `ai_cli.rs`; no red |
| T006 daemon provider env | TEST_AFTER | `claude_provider_env.rs` and `state.rs` both in `189b6089c`; the file was then rewritten in `161911f4b`; no red |
| T008a `config check` | TEST_AFTER | `config_check.rs` +26 lines in `189b6089c` with the source; no red |
| T011 daemon probe and single-flight | TEST_AFTER | `claude_state.rs` source and its test module both new in `bdf7957b7`, titled "wip ... (uncompiled)"; no red |
| T013/T014a wire types, classify | TEST_AFTER | `bdf7957b7` adds types and tests together; no red |
| T015a relay | TEST_AFTER | `claude_state_relay.rs` added in `bdf7957b7` with `list.rs`/`directory.rs`; no red |
| (red-CI fixes `45e147675`, `4c0bc1775`) | TEST_AFTER | on-connect and refresh-barrier behavior changed with no test change at all |
| T016 settings row | PROVEN | cycle log M3 cycle 2 has the command and `6 failed, 6 total`; `b3f99c5d1` adds test and source together with the log |
| T018a sign-in notice link | PROVEN | cycle log M3 cycle 1 has the red message; same commit |

Totals above count behaviors as 10 (T002, T004, T006, T008a, T011, T013+T014a, T015a, T016, T018a,
and T012's trigger counted under T011): proven 2, test_after 8, likely 0.

Existing tests, what the change did to them: no assertion removed or loosened, none skipped, no
filter or threshold changed. The only edits to pre-existing assertions are the protocol version
pins (`protocol_roundtrip.rs`, `schema_hash.rs`: 112, then 113, then the current value), each a
required bump for the new messages. The removals seen in `161911f4b`, `4536585ad` and `58c6291e8`
are rewrites of tests this feature itself had just added (a fixture refactor, a `cargo fmt`
re-wrap, an `openExternalLink` mock replacing `Linking.openURL`), not weakening.

`tasks.md` against the evidence: no `[X]` task points at a missing test. Two deviations: T010 is
ticked `[X]` but is "(not built)" (ledger D3: `documentation_is_not_read.rs` forbids a test reading
`docs/`), and T016/T018a name test paths that were not used (`src/features/settings/`,
`signInNeeded.test.tsx`; the tests are `apps/client/tests/settings/claudeState.test.tsx` and
`tests/transcript/TranscriptView.test.tsx`).

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH | Vacuous assertion. `claude_state_a_ring_does_not_wait_for_a_check_in_flight` calls `notify_one()` then asserts `hub.current().is_none()`, which is true of a fresh hub whatever the code does. It proves nothing about "no session start waits on a check" (FR-005). Should drive a start while a probe is in flight (a stand-in that sleeps) and assert the start returns before the probe ends | `crates/micold-daemon/src/claude_state.rs:395-401` |
| 2 | HIGH | Surviving mutant D3 in a DONE behavior (T011/T012: a check runs after an `authentication_failed` start). Removing `claude_check.notify_one()` leaves every test green. The only test covers the predicate `asks_for_check`, not the wiring | `crates/micold-daemon/src/state.rs:9054`; test `claude_state.rs:379-393` |
| 3 | HIGH | Surviving mutant D2 in a DONE behavior (T015: connect sends the state only once a check has ended). Replacing the guard with `true`, so an unchecked daemon pushes "not checked" on connect, passes. That behavior was changed by a red-CI fix (`45e147675`) with no test added | `crates/micold-daemon/src/server.rs:1125` |
| 4 | HIGH | Surviving mutant D1 in a DONE behavior (T011: "not installed" reads as not installed even with a provider configured). Dropping the `reason != NotInstalled` guard passes: `claude_state_timeout_and_missing_binary_are_unknown` builds its probe with `configured: None`, and the provider test uses garbage output, so the combination is never run | `crates/micold-daemon/src/claude_state.rs:119-125`; tests `:307-337` |
| 5 | HIGH | Acceptance criteria with no test: US3 scenarios 1 and 2 (FR-009, SC-001) have no test. T010 was dropped on purpose (ledger D3, `documentation_is_not_read.rs`). The reason is recorded; a decision, not an oversight, but the rubric counts it as untested and the owner has to accept it explicitly | `tasks.md` T010; `autopilot.yml:131` |
| 6 | MED | Whole behaviors with no test found: the daemon's start-time check and trigger loop (`claude_state::run`, `claude_state.rs:229`), and `claude_probe()` building the provider launch env for the check (`state.rs:2960-2967`; only `check_claude_state_with` is called by tests). `claude_state_check_gets_the_provider_launch_env` feeds `Probe.env` by hand, so it does not show the daemon passes the provider env | `crates/micold-daemon/src/claude_state.rs:229-236`, `state.rs:2960-2974`, test `claude_state.rs:339-349` |
| 7 | MED | Boundary unpinned, mutant C3 survived: `now - checkedAt > FRESH` to `>=` passes. FR-011 says "at most 5 minutes old"; tests use 1 and 10 minutes only | `apps/client/src/features/settings/ClaudeStateLine.tsx:59`; tests `apps/client/tests/settings/claudeState.test.tsx:60-71` |
| 8 | MED | Non-deterministic and sleepy: single-flight uses a real `sleep 0.4` to overlap two calls; the timeout test runs a real 5 s sleep script against a 200 ms real timeout | `claude_state.rs:356-358`, `:310-311` |
| 9 | MED | Eager tests: `claude_state_parse_reads_signed_in_and_out` (two behaviors), `claude_state_report_round_trips_without_account_fields` (five behaviors: request, response, unknown, detail, extra-field drop, older daemon), `the_content_reaches_only_foundrys_key_and_every_variable_it_sets_is_reserved` (two) | `claude_state.rs:260-271`; `client_api/messages.rs:3993-4023`; `daemon_config/ai_cli.rs:595-615` |
| 10 | MED | Weak assertion on an exact rule: `an_unknown_or_empty_provider_is_refused_naming_the_allowed_values` checks `format!("{all:?}").contains(..)`, so it does not name the rule or key, and any error mentioning the three words passes | `crates/micold-core/src/daemon_config/tests.rs:1892-1903` |
| 11 | MED | FR-010 "no operation carries a Claude credential" is checked by name (`!kind.contains("claude_login")`), so a credential-carrying operation named otherwise passes | `crates/micold-core/src/client_api/classify.rs:419-427` |
| 12 | LOW | Duplicated setup: the `#!/bin/sh` stand-in plus `chmod 0o755` is written out three times (`claude_state.rs:247`, `claude_state_relay.rs:20`, `claude_provider_env.rs:37`) | listed |
| 13 | LOW | Task paths in `tasks.md` T016/T018a do not match the files used | `tasks.md` |
| 14 | LOW | Tests of other features (`structured_*`) leave `argv-record`, `cwd-record`, `env-record`, `forward-record`, `pid-record`, `starts-record` in `crates/micold-daemon/` (untracked). Not this feature; the audit removed the files it caused | `crates/micold-daemon/tests/structured_switch.rs` and siblings |

No credential value appears in any test or fixture: the daemon tests use `SECRET` and
`foundry-secret-value`, which are placeholders, not credentials.

Properties: tests are isolated (temp dirs, stand-in binaries on a scoped PATH); the Rust targets run
in under 12 s each once built; failure messages name the rule (good, matches the profile's
convention). No flake seen in one run; the single-flight and timeout tests are the likely sources.

## Mutation results

No mutation tool is installed (`cargo-mutants` absent; the profile's `mutants-diff` needs it).
Deliberate mutants, one at a time, each restored with `git checkout` and the suite re-run green
(daemon `claude_state` filter, client settings suite). Six mutants on the two stacks, chosen on the
behaviors an acceptance criterion depends on. This is a sample, not an exhaustive result.

| Mutant | Behavior | Survived | Judgment |
| --- | --- | --- | --- |
| C1 client: freshness bound times 100 (`ClaudeStateLine.tsx:59`) | T016 stale check | No | Caught, 2 tests failed |
| C2 client: refresh offered only when stale (`:60`) | T016 refresh after signed out | No | Caught, 1 test failed |
| C3 client: `>` to `>=` at the five-minute bound (`:59`) | T016 / FR-011 | Yes | Real gap: boundary unpinned (finding 7) |
| D1 daemon: drop `reason != NotInstalled` guard (`claude_state.rs:119`) | T011 not installed | Yes | Real gap (finding 4) |
| D2 daemon: on-connect guard to `true` (`server.rs:1125`) | T015 on connect | Yes | Real gap (finding 3) |
| D3 daemon: remove `notify_one()` after `authentication_failed` (`state.rs:9054`) | T011/T012 trigger | Yes | Real gap (finding 2) |

Mutation score: unmeasured. 6 mutants run, 4 survived (C3, D1, D2, D3), all judged real gaps, none
equivalent. Coverage: `mise run coverage-diff` was not run.

## Traceability

| Criterion | Tests | End to end |
| --- | --- | --- |
| US1.1, US1.2 provider selected, credential passed | `claude_provider_env.rs` bedrock/vertex, foundry; `provider_env_maps_each_provider_to_its_variables` | Yes (real `start_session`, stand-in `claude`) |
| US1.3 nothing logs or relays the content | `claude_provider_env` log checks; core `...never_the_content`; `config_check` resolved view | Yes |
| US1.4 missing, unreadable, empty refused | core `a_missing_unreadable_or_empty_provider_file...`; daemon `a_missing_or_empty_provider_file_refuses_the_start...` | Yes |
| US1.5 mutually exclusive | core `a_provider_excludes_every_other_claude_credential_route` | Yes (config load) |
| US2.1 signed in with method | daemon `claude_state_parse_*`; relay test; client `shows a signed-in daemon's method` | Partly: client over the mock API, wire over a fake transport; no real daemon to client run |
| US2.2 not signed in with docs link | client test | Client only |
| US2.3 unknown with reason, timeout | daemon timeout/garbage tests; client unknown test | Yes for the daemon probe; start-time check not tested (finding 6) |
| US2.4 stale shows time and refresh | client tests (not the boundary) | Client only |
| US2.5 sign-in notice has the link | `TranscriptView.test.tsx` "links the sign-in notice" | Yes |
| FR-005 single check, no session waits | `claude_state_checks_are_single_flight`; "does not wait" test is vacuous | Single-flight yes; no-wait not verified (finding 1) |
| FR-006 only state, method, reason | `drops_extra_account_fields`; relay no-email check | Yes |
| FR-010 no login flow, no credential carried | `classify.rs` name check | Weak (finding 11) |
| US3.1, US3.2 docs | none | No (finding 5) |

Untested criteria: US3.1, US3.2. Tests tracing to nothing: none found.

## What was not audited

- The full workspace suite and the sandbox real-runtime acceptance suite were not run.
- No coverage run (`mise run coverage-diff`) and no tool-driven mutation: `cargo-mutants` is not installed. The six deliberate mutants are a sample across two stacks.
- The orchestrator relay code (`list.rs` memory-request barrier, `4c0bc1775`) and the core wire types were not mutated.
- `docs/user-guide/daemon-configuration.md` content: read by no test by design; not reviewed for accuracy.
- Git ordering of M1 and M2 cannot be improved on: the commits are WIP commits holding tests and code together, so there is no red to find; the verdict does not depend on squash loss.
- Quickstart sections A to C (manual) were not executed.
