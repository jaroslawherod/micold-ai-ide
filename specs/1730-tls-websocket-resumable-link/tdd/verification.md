---
feature: 1730-tls-websocket-resumable-link
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # no override or preset found; extension copy graded against
verified_at: 72ac7ec32 # HEAD; working tree dirty (2 uncommitted test files, see Scope)
behaviors: 19 # test-bearing tasks of tasks.md; there is no tdd/test-list.md
proven: 0
likely: 0
test_after: 19 # no red recorded anywhere; fail closed
no_test: 0
high_smells: 0
criteria_total: 5 # SC-001..SC-005
criteria_covered: 3 # SC-001, SC-003, SC-004 fully; SC-002 and SC-005 partial
mutation_score: unmeasured # cargo-mutants not installed; 5 deliberate mutants run instead (4 killed, 1 survived)
mutants_survived: 1
suite: "orchestrator_resume 13 passed 0 failed 4 ignored (65s); orchestrator_tls 14 passed (15s); micold-core 2438 passed 2 failed (env, root-run permission tests) before cargo stopped"
---

# TDD Verification: Daemon link over TLS WebSocket, with reconnect and resumable streams

**Verdict: FAIL.** The feature ran without the tdd skills (no `tdd/` dir, no test list, no cycle log), so no
behavior has a recorded red, and the history cannot supply one: every milestone landed as one squashed commit
with tests and source together. Fail-closed per the rubric: all 19 behaviors are `TEST_AFTER`.

The tests themselves are better than the process. No HIGH smell, the suite is green, four deliberate mutants
gave three kills, and the one survivor is a real gap (resume-window expiry). Nothing here says the feature is
broken; it says nobody can show the tests were written first, and two success criteria are not fully proven.

Independence: this audit was run by a fresh subagent session, not the session that wrote the tests. Every file
cited below was opened from disk.

> Sections below are the audit as run at 72ac7ec32, on a tree with uncommitted edits; the *Close-out resolution* at the end says what changed since.

## Scope and state of the tree

- Audited commit `72ac7ec32` (HEAD). Feature commits: #2158 `e5d705f52` (M1), #2162 `e5537478` (M2), #2167
  `37c0fc6f7` (M3). Base before M1: `1f1b423ca`.
- **The working tree is dirty**: uncommitted edits to `crates/micold-daemon/tests/orchestrator_resume/main.rs` and
  `rig.rs` add a structured-event source (`Rig::events`, `Output::events`, test
  `structured_events_survive_a_cut_once_and_in_order`) and extend the soak with events. The same diff sets
  `RUNS` from 20 to 1 in `twenty_60_s_cuts_lose_and_repeat_nothing` (`main.rs:296`). The suite numbers above ran
  on this dirty tree. I did not touch these edits. See finding 3: `RUNS = 1` must not be committed.
- Tooling: `cargo-mutants` and `mise` are not installed in this cloud session. Run with
  `scripts/build-lock.sh cargo test`.

## Test-first evidence

No `tdd/test-list.md` or `cycle-log.md` exists (confirmed in `autopilot.md`: "this feature ran without the tdd
skills"). Behaviors below are the test-bearing tasks of `tasks.md`; the class is the same for all of them.

| Behavior (task) | Class | Evidence |
| --- | --- | --- |
| T002 Backlog/Receiver units, T004 serde round-trips, T006 version bump | TEST_AFTER | No red recorded. #2158 is one squash; its PR branch `2258c47e1 feat(1730): resume routed conns...` carries tests and source together. |
| T008, T009 resume integration (Unix) | TEST_AFTER | Same. Review A needed 3 rounds of fixes after the feat commit; none recorded as test-first. |
| T016, T018-T021, T026, T029 TLS units | TEST_AFTER | #2162 PR branch first commit `995ae0ffa` adds `cert_identity.rs`, `link_listener.rs` and `orchestrator_tls/main.rs` in one commit (31 files). Order unobservable. |
| T023-T025 TLS integration (US1-US4, SC-004) | TEST_AFTER | Same commit. |
| T032-T035 both-carrier proof, SC-001/002/003 | TEST_AFTER | PR branch `aad80c0f3` is tests only, but lands after all source: these tests were written against finished code, so they were green on first run by construction. Not a red. |
| T007, T022 harnesses | NOT_APPLICABLE | Scaffolding, no behavior. |
| T036 SC-005 confirmation | NOT_APPLICABLE | A gate run, not a test. |

`tasks.md` states "Each test task precedes the code it covers and must fail first". The record does not support it.
Ticked `[x]` tasks: all 36, with no `DONE` evidence behind any of them (HIGH, finding 1).

### Existing tests changed by the feature

Reported with before and after; none is a clear weakening, but two lose a guarantee.

| File:line | Before | After | Judgment |
| --- | --- | --- | --- |
| `crates/micold-daemon/tests/orchestrator_route/link_drop.rs` `the_client_reattaches_after_the_daemon_links_again` (~line 123) | `expect_ended(DaemonOffline)` asserted right after `drop_link()` | assertion moved to after the relink | Behavior change from FR-008 (route parked, not ended). Legitimate, but no test now asserts the route ends at expiry (finding 2). |
| `link_drop.rs` `a_request_in_flight_across_a_link_drop...`, `an_answered_request_is_not_reported_unknown` | ended on drop | a "new daemon" relinks first (`relink` helper) | Same reason. |
| `crates/micold-daemon/tests/orchestrator/ws_terminal.rs` `input_after_the_daemon_link_went_is_refused_as_ended` | refused after `drop_link()` | refused after drop and a relink without the conn | Same reason. |
| `crates/micold-core/src/daemon_config/tests.rs` (M2) | `[orchestrator_link]\nenabled = true` beside `[orchestrator]` accepted | changed to `socket = "/run/o.sock"` | Needed by the new rule L2; L2 has its own new test. Fine. |
| `tests/protocol_roundtrip.rs`, `tests/schema_hash.rs` | `PROTOCOL_VERSION == 97` | 98 at M1 (101 at HEAD through later features) | Mechanical. |

No skips, ignores, filter renames, coverage or mutation threshold changes were added in the feature range other than
the two deliberate `#[ignore]` tests (SC-002 soak, SC-003 outage), which the tasks name. SC-005 says existing suites
pass **unchanged**; three existing tests were changed in M1, so the criterion as written is not literally met
(finding 6).

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH | No test-first evidence for any behavior: no test list, no cycle log, no red output, squashed history. Tasks are all ticked with no `DONE` behind them. | `specs/1730-.../` has no `tdd/`; `autopilot.md` Handover; commits above |
| 2 | HIGH | RESUME_WINDOW expiry is untested on both sides. A deliberate mutant that makes `Hub::expire` return immediately was not killed by any resume, route or dial test. The daemon-side mirror (`parked_since.elapsed() >= RESUME_WINDOW`) has no test either. The spec's bound on how long routes are held is therefore unverified. | `crates/micold-daemon/src/orchestrator/hub.rs:195`, `orchestrator/link.rs:635-646`, `orchestrator_link/mod.rs:373-380`; `grep` finds no test naming `expire` or `RESUME_WINDOW` |
| 3 | HIGH (uncommitted) | `const RUNS: u32 = 1` in the dirty working tree turns the SC-002 "20 consecutive runs" soak into one run while its name, doc and `quickstart.md` still say 20. Looks like a local speed-up. | `crates/micold-daemon/tests/orchestrator_resume/main.rs:296` (working tree only) |
| 4 | MED | SC-002 at HEAD proves only the terminal-output half: no event source, so "10 structured events/s" is unproven (spec.md carries the note). The dirty tree starts to fix this; not committed. The 20x60 s soak is `#[ignore]` and its results are self-reported in `quickstart.md`; this audit did not reproduce them (about 40 min). | `spec.md` SC-002 note; `quickstart.md:43` |
| 5 | MED | Wrong-CA and expired client-certificate tests assert only `TlsFailed(_)` (any variant), so a wrong reason would pass. The no-certificate test accepts either a handshake error or a silent close. | `orchestrator_tls/main.rs:243`, `:254`, `:226-231` |
| 6 | MED | SC-005 has no test of its own; it is "the gate passed". M1 edited three pre-existing tests (table above), so "unchanged" does not hold. | `tasks.md` T036; `quickstart.md:46` |
| 7 | MED | US4.1 "backs off per RetryPolicy" is asserted on the TLS carrier only as "still `NotLinked` after 4 s" with a real `sleep`; the backoff bound itself is asserted only in the ignored SC-003 test. | `orchestrator_tls/main.rs:325-328` (sleepy test) |
| 8 | MED | Daemon-side integration cannot see the replay boundary: mutant `>` to `>=` in `Backlog::replay_from` survived all 13 resume integration tests (the receiver drops the duplicate), and was killed only by the core unit test. Fine as double-loop coverage, but no integration test pins the "no duplicate on the wire" half of SC-002 independently of receiver dedup. | `crates/micold-core/src/orchestrator/resume.rs:196` |
| 9 | LOW | `an_overflowed_backlog_gives_one_gap_notice...` asserts `output.lines.len() < 1000` and "in order" as the loss check; it does not pin the gap count against the number of missing lines, which the spec calls exact. | `orchestrator_resume/main.rs:125-126` |
| 10 | LOW | `us1_1_...routed` asserts only `last() >= 1`; SC-001 asserts `record["id"]`. Adequate, thin. | `orchestrator_tls/main.rs:132`, `:103` |
| 11 | LOW | `sc001_...non_loopback` returns silently with a passing result when the host has no route. It ran here (no skip printed); on a sandbox without one it is vacuous. Spec allows this ("skipped with a reason"). | `orchestrator_tls/main.rs:84-87` |
| 12 | INFO | In both runs with mutant 3 (expire no-op) the unrelated `ws_terminal::an_evicted_position_starts_with_a_gap` failed, and it passed on the clean tree twice and in isolation. Not attributed to the mutant; possibly a load-sensitive test (5 MB through a PTY). Worth a separate look. | `tests/orchestrator/ws_terminal.rs:~320` |

Smell pass summary (files: `orchestrator_resume/{main,rig}.rs`, `orchestrator_tls/{main,tls_support}.rs`, new unit
modules in `resume.rs`, `cert_identity.rs`, `revocation.rs`, `ws_stream.rs`, `tls.rs`, `config.rs`): no assertion-free,
tautological, doubled-subject, vacuous-only or conditional-logic tests found. The cut-proxy rig exercises the real
orchestrator and real daemon over a stalled socket, so over-mocking does not apply. Repository fit: the integration
tests reuse `orchestrator/support.rs` and `support/linked_daemon.rs` through `#[path]` and rcgen helpers are
local to `tls_support.rs` (no profile helper covers PKI). Determinism: the resume suite uses real PTYs and real
sleeps (65 s for 13 tests); the five-minute test uses a paused clock (0.13 s). The soak depends on real wall time.

## Mutation results

`cargo-mutants` is not installed here (`mutation: mise run mutants-diff` in the profile needs it and `mise`). Per the
rubric, four deliberate mutants on the highest-risk behaviors, one at a time, each restored with `git checkout --`
and verified by `git status`. Four behaviors sampled; this is not exhaustive.

| # | Mutant | Behavior | Result |
| --- | --- | --- | --- |
| 1 | `cert_identity.rs:191` revocation check disabled (`if false &&`) | FR-009, SC-004 revoked | Killed: `sc004_a_revoked_serial_is_refused_and_shown_as_revoked` |
| 2 | `cert_identity.rs:184` tenant check disabled | SC-004 tenant | Killed: unit `the_link_checks_refuse_each_case...` and `sc004_a_mismatched_announced_tenant_is_refused` |
| 3 | `resume.rs:196` `*s > last_seq` to `>=` (replay duplicates one frame) | US3.1 no duplicate | Killed by core unit `replay_sends_what_follows_the_receivers_last_seq`; **survived** the 13 integration tests (receiver dedup masks it; finding 8) |
| 4 | `hub.rs:195` `Hub::expire` returns at once | FR-008 resume window | **Survived** for any behavior test (finding 2); see finding 12 for the unrelated failure |

Score: 3 of 4 killed (75%), unmeasured as a score because four mutants are a sample, not a tool run. Survivors inside a `DONE` behavior: the expiry mutant lies in FR-008, so it counts as a HIGH finding (2).

## Traceability

| Criterion | Tests | End to end |
| --- | --- | --- |
| SC-001 | `orchestrator_tls::sc001_a_daemon_links_over_a_non_loopback_address` | Yes (real listener and dialer, host address). Not a separate network namespace, as the spec allows. |
| SC-002 | `a_cut_loses_and_repeats_nothing` (3 s-equivalent cut, both carriers); `twenty_60_s_cuts...` (`#[ignore]`, 20 runs, 60 s) | Partial: terminal-output half only at HEAD; events half only in the uncommitted tree; soak not reproduced here. |
| SC-003 | `a_five_minute_outage_ends_no_session_and_dials_no_faster_than_the_cap` (both carriers, `#[ignore]`) | Yes. Ran with `--ignored`: 2 passed, 0.13 s (paused clock). |
| SC-004 | six `sc004_*` tests plus `us1_2` | Yes, one per case. Reasons pinned for revoked, id, tenant; not for wrong CA or expired (finding 5). |
| SC-005 | none dedicated; the gate | Partial (finding 6). |

Also covered with tests: FR-001/002 (no-cert, `sc004_no_client_certificate...`), FR-010 (two `fr010_*`), FR-011
(`us1_3_*`), FR-012 (existing `version_mismatch` suite plus schema hash), FR-013 (core and `config_check.rs`), FR-007/008
(both-carrier resume). Not covered: the resume-window bound of FR-008 (finding 2).

Untested criteria: none outright. Tests tracing to nothing: none found; `an_orchestrator_restart_closes_the_parked_conns`
traces to the Decision 4 edge case and is Unix-only (noted in the file).

## What was not audited

- Test-first order: impossible without a cycle log; PR-branch commits other than `995ae0ffa` and `aad80c0f3` were
  listed through the GitHub API but not diffed (their objects are not in the local clone).
- `cargo-mutants` score: tool absent; only four deliberate mutants.
- Coverage (`mise run coverage-diff`): `mise` and `cargo-llvm-cov` absent.
- The 20 x 60 s soak: self-reported in `quickstart.md`, not re-run (about 40 minutes).
- `cargo test -p micold-core` stopped at the first failing binary: two environment-only failures
  (`settings_refuses_save_over_failed_read`, `settings_write_is_logged`; root-run permission tests), so later core test
  binaries did not run. The `orchestrator::resume`, `cert_identity` unit tests ran in the mutant loop.
- The whole `--workspace` suite, `scripts/gate.sh`, clippy, and `scripts/tests`.
- The web client (`RealOrchestratorApi.ts`) handling of `stream_gap`; no test exists and it is a recorded follow-up.
- Performance and load behavior beyond the two ignored tests.

## Close-out resolution

The verdict stays FAIL on finding 1: the feature ran without the tdd skills, so no red was recorded and none can be reconstructed. The close-out fixed what test changes can fix; nothing was claimed test-first.

| Finding | Resolution |
| --- | --- |
| 2 | Fixed: `a_parked_route_ends_when_the_resume_window_is_over` (both carriers) fails with `Hub::expire` a no-op (re-run as the mutant, red on both). The daemon-side `parked_since` clear is still unpinned. |
| 3 | Fixed: `RUNS` is 20. |
| 4 | Fixed: `Rig::events` broadcasts 10 `SessionTitleChanged`/s; the soak and the short `structured_events_survive_a_cut_once_and_in_order` assert them once and in order. Soak results in `quickstart.md`. |
| 5 | Fixed: expired is pinned to `Expired`; wrong CA to `Other("...DecryptError")` (the orchestrator's alert, not `UnknownCa`). No-certificate test unchanged. |
| 6 | Fixed in `spec.md` SC-005: names the five edited tests. |
| 7, 8, 9, 10, 11, 12 | Open, recorded as follow-ups in the ledger (T042-T044 for 8, 7, 12). |
