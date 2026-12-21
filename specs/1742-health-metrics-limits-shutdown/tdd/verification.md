---
feature: 1742-health-metrics-limits-shutdown
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: b8c267de6 # short SHA audited (range 7b222c32a..b8c267de6, M1-M4)
behaviors: 44 # rows of tdd/cycle-log.md (no tdd/test-list.md exists), see "Test-first evidence"
proven: 0
likely: 16
test_after: 24
no_test: 1
not_applicable: 3
high_smells: 3
criteria_total: 31 # US1 4, US2 7, US3 4 scenarios; SC-001..005; FR-001..010 incl. 003a (11)
criteria_covered: 28 # 3 only partly (US1.4, US3.1, US3.3): see Traceability
mutation_score: unmeasured # skipped by instruction (cloud, no mise); no deliberate mutants run
mutants_survived: 1 # not measured here: the cycle log's own sabotage run shows one test passing under sabotage (finding 2)
suite: "targeted only, not the workspace: core orchestrator lib 277 passed; daemon orchestrator lib 199 passed; daemon `--test orchestrator` metrics/ws_rate_limit/ws_upgrade_limit/link_bandwidth/shutdown 26 passed (8 s); enroll_http + orchestrator_tls shutdown 4 passed; 0 failed. jest and Playwright not run."
---

# TDD Verification: Metrics, rate limits, bandwidth caps and graceful shutdown (#1742)

**Resolved at close**: finding 3 (T054, literal delays in the 1012 redial test). Findings 1 and 2 stay open as T052 and T053.

**Verdict: FAIL.** 24 of 44 behaviors have no red recorded before the code (M1 and M4 were written code-first and "red" is a later sabotage of finished code, or the test is CI-only), no behavior can be `PROVEN` because history is squashed, and three HIGH smells stand (finding 1 to 3).

This audit was static: read the cycle log, the three squashed commits, and the test files as they stand, plus a targeted green run (counts above). It was run by a session that did not write the tests. The delegated smell pass was not used: no subagent tool in this session, so every finding below was read directly.

Stage that failed (rubric question order): **1, did the tests come first?** Questions 2 to 5 were still graded and are reported, but read them knowing the evidence for question 1 is weak.

## Inputs and their limits

- **No `tdd/test-list.md`.** The cycle log says so ("as in #2309, the tasks' test entries are the list"). The 44 behaviors below are the cycle log's own rows (M3 rows sit under the `## M2` heading; there is no M3 heading). Per-behavior ids and a `traces` column do not exist, so traceability is rebuilt from `spec.md` and the log.
- **History cannot show ordering.** In `7b222c32a..b8c267de6` the milestones are four squash commits: `f3ce19c1c` (M2), `4962365a3` (M3), `b8c267de6` (M4), and M1 (`metrics.rs`, `/metrics` route, `tests/orchestrator/metrics.rs`) inside `90e1b2d68`, whose subject is "ci: bump playwright ..." and which also adds `.claude/`, `.cargo/` and other features. Test and source change in the same commit in every case. Nothing can be `PROVEN`; the best class is `LIKELY`, and only where the log records a red command.
- **Mutation: not run** (instructed). No deliberate mutants. Test strength is unmeasured by this audit; the only strength evidence is the cycle log's own sabotage runs, which are self-reported.

## Test-first evidence

Classes follow the rubric. A red obtained by sabotaging finished code, or a red not recorded at all, is `TEST_AFTER`: the log records that the test could fail, not that it failed first. "CI only" rows have no observed red or green in the log.

| # | Behavior (task) | Class | Evidence |
|---|---|---|---|
| 1 | Fresh `Metrics` renders contract text (T003/4) | TEST_AFTER | log: "same cycle", red by `render` mutant (unit 3) |
| 2 | Label sets closed, values rendered (T003/4) | TEST_AFTER | red by mutants only |
| 3 | Guard counts until dropped, through panic | TEST_AFTER | red by `drop` mutant |
| 4 | 8-thread counts exact | TEST_AFTER | red by `n / 2` and `drop` mutants |
| 5 | Ops `GET /metrics` 200, `POST` 405 (T007/9) | LIKELY | old assertion (`ops.rs:211`, 404) was the red; replaced test is legitimate (spec reversal), no command recorded |
| 6 | One link, two clients read 1 and 2 (US1.1) | TEST_AFTER | "written after the code", red by `ws.rs` mutant |
| 7 | Byte series grow, never go back (US1.2) | TEST_AFTER | "written after the code", mutant red |
| 8 | Sign-in 429 counted `sign_in_rate` (US1.3) | TEST_AFTER | "written after the code", mutant red |
| 9 | Client API port does not serve `/metrics` (US1.4) | NOT_APPLICABLE | guard over unchanged behavior, green by definition |
| 10 | No ops address, nothing serves `/metrics` | NOT_APPLICABLE | guard, added after review B F5 |
| 11 | Kind e2e scrape (T008) | TEST_AFTER | CI only, nothing observed |
| 12 | Chart scrape annotations (T013) | TEST_AFTER | CI only (helm absent) |
| 13 | `Limit` parses integer / `"off"` (T015/19) | LIKELY | `limits.rs:34 not implemented`, 5 failed |
| 14 | Zero, negative, > u32, words fail naming key | LIKELY | same run |
| 15 | Full bucket admits burst, refuses next (US2.1) | LIKELY | same run |
| 16 | One token refills after 1/rate (US2.3) | LIKELY | same run |
| 17 | Burst back after window, never more | LIKELY | same run |
| 18 | `rate_limited` frame is the contract frame (T021) | LIKELY | `messages.rs:1697 not implemented` |
| 19 | `[limits]` defaults, off, zero fails (T016/20) | LIKELY | `config.rs:308 not implemented`, 18 failed |
| 20 | `ws_rate_limit::*` (6 tests, US2.1-2.4, FR-009) | LIKELY | "red observed before `request()` enforced"; no command or output recorded |
| 21 | Client copy, Playwright, chart `[limits]` (T018/23/24) | TEST_AFTER | CI only; jest env and helm absent |
| 22 | `ByteBucket` hold within 10% (T026/31) | LIKELY | compile error (no type) |
| 23 | `KeyedLimiter` refuses one key, admits another | LIKELY | compile error (no trait) |
| 24 | Upgrade and link defaults, zero fails (T027/32) | LIKELY | compile error (fields absent) |
| 25 | `ws_upgrade_limit::*` (3, US2.5, FR-003a) | TEST_AFTER | passed first run with limiter in place; red only by later sabotage |
| 26 | `link_bandwidth::*` (2, SC-005, US2.7) | LIKELY | outbound red recorded (2.34x the cap); inbound red not recorded |
| 27 | 4429 handling in protocol jest (T030/36) | TEST_AFTER | "jest run after the code"; "No red run kept: accepted deviation" |
| 28 | Chart and guide keys (T037) | TEST_AFTER | CI only |
| 29 | `going_away` is the unsolicited frame (T044) | LIKELY | compile error, no variant |
| 30 | Signal task, second trigger, watchdog (T038/42) | TEST_AFTER | "code first", red by sabotage |
| 31 | `/readyz` 503 while draining (T043) | TEST_AFTER | code first, red by sabotage |
| 32 | Client drain, racing socket, request in hand, stuck request (T038/45) | TEST_AFTER | code first, sabotage red (5 of 6) |
| 33 | Orchestrator drains clients and links, `run` returns Ok (T046/47) | TEST_AFTER | code first, sabotage red |
| 34 | TLS links closed 1012; daemon reads "not linked" | TEST_AFTER | sabotage red for the first test; the second passed under sabotage (finding 2) |
| 35 | Enrollment stops accepting | TEST_AFTER | code first, sabotage red |
| 36 | Daemon redials after 0..=1 s on 1012 (T039/48) | LIKELY | stub returning loss delay: `left: 1s right: 0ns` |
| 37 | Client `going_away` / 1012 jest (T040/49) | LIKELY | `expect(clock.pending()).toEqual([250])` got `[125]` |
| 38 | Playwright `reconnect.spec.ts` (T040) | TEST_AFTER | CI only (and see finding 1) |
| 39 | Kind SIGTERM e2e (T041) | TEST_AFTER | CI only |
| 40 | F1: watchdog stands down after saving thread | TEST_AFTER | sabotage red |
| 41 | F2: forwarded request answered after signal; two-phase drain | TEST_AFTER | sabotage red |
| 42 | F3: drain waits for enrollment exchange | TEST_AFTER | log: "code and test written together; not red-checked" |
| 43 | F4: accept loops awaited before tracker waits | NO_TEST | declined: microsecond window, no deterministic test |
| 44 | F5/F6: deadline margin, forced exit status 3 | NOT_APPLICABLE | const assert and constants only |

Counts: `PROVEN` 0, `LIKELY` 16, `TEST_AFTER` 24, `NO_TEST` 1, `NOT_APPLICABLE` 3.

### Tests that already existed

Compared the feature's diff for removed or loosened assertions, skips, exclusions and lowered thresholds in test files (`git show` of `f3ce19c1c`, `4962365a3`, `b8c267de6`, plus `7b222c32a` against HEAD for `ops.rs`).

- No assertion was weakened, no test skipped, `#[ignore]`d, or excluded, and no threshold or mutation scope was lowered by this feature.
- One existing assertion was replaced: `ops.rs:211` (at `7b222c32a`) `get(addr, "/metrics")` starts with `HTTP/1.1 404` became a 200-with-rendered-text test. This is the spec's own reversal (T007, FR-001) and is strengthened (status, content type, body, `POST` 405), so it is not a weakening.
- `BrowserTransport.test.ts` retryable close codes widened from `[1001, 1006, 1011]` to add `1012, 4429` (a strengthening).
- `ws_support.rs` `start_with` was split into `start_with` + `start_on` (test helper refactor, behavior unchanged); `enroll_rig.rs` gained a `stop` field. Harness changes only.
- `crates/micold-e2e/tests/restart/pod_recovery.rs`: the `#[path]` module was replaced by `crate::support` (a module move, no assertion change).

### `tasks.md` against the evidence

No `test-list.md`, so checked against the cycle log:

- `[x]` with green **never observed** (cycle log says "CI"): T008, T013, T018 (Playwright half), T024, T037, T040 (Playwright half), T041. Merged PRs imply required CI passed, but nothing here records the run, so these are completion claims without evidence in the artifacts (finding 9).
- `T051` correctly unticked (manual).
- Case inconsistency `[x]` / `[X]` between phases (cosmetic).
- No behavioral task is unticked with its behavior done.

## Findings

Ordered by severity. Each cites what the test asserts today and what it should assert.

### HIGH

| # | Smell | Finding | Evidence |
|---|---|---|---|
| 1 | Vacuous assertion | `reconnect.spec.ts` asserts only that `connection-banner` has count 0 (twice, around a 600 ms wait) and that the overview is visible. It passes if `__micoldMock.goingAway()` does nothing at all: no reconnect, no redial, no state change is asserted. The file header concedes it does not test the client's handling of the frame or the code, and that jest does. T040 asked for "asserts a reconnect and no error banner". Should assert an observable redial (a reconnect count or state transition from the mock) as well as the absent banner. | `apps/client/e2e/reconnect.spec.ts:13-18` |
| 2 | Test that cannot fail for its subject (survivor in a DONE behavior) | `a_daemon_whose_link_was_closed_1012_is_not_linked_and_not_failed` ends with `matches!(later, NotLinked \| Linking)` after `status == NotLinked`. The cycle log itself records it "passed anyway" with the 1012 drain arms sabotaged, because a dropped transport also reads "not linked". It does not distinguish "closed 1012" from "connection dropped", so the claim "1012 is not a TLS failure" is unproven by it. Should assert the close code reached the daemon's dial loop (or the redial inside 0..=1 s) so the sabotaged build fails it. Behavior #34 is marked done; this counts as a surviving mutant per the rubric, from the author's own run, not re-run here. | `crates/micold-daemon/tests/orchestrator_tls/shutdown.rs:78-107`; `cycle-log.md` M4 row 66 |
| 3 | Re-implemented expectation | For a 1012 close the test expects `Duration::from_secs(1).mul_f64(unit)`, the same expression the code evaluates (`mul_f64(unit.clamp(0.0, 1.0))`). A wrong scaling would be wrong in both. Mitigated by the `<= 1 s` bound and the fixed-value branch for other codes, but the rubric fixes the severity. Should assert literals: `0 -> 0 ms`, `0.25 -> 250 ms`, `0.5 -> 500 ms`, `1.0 -> 1 s`. | `crates/micold-daemon/src/orchestrator_link/mod.rs:604-606` (impl `:359-366`) |

### MED

| # | Smell | Finding | Evidence |
|---|---|---|---|
| 4 | Sleepy / non-deterministic | Fixed sleeps and wall-clock thresholds: 1.1 s refill sleep; 100 ms "accepted not yet handshaken" sleep; 200 ms, 400 ms, 1.5 s, 2 s and 300 ms "nothing happened" sleeps; Playwright `waitForTimeout(600)`. The bandwidth tests measure real 5 s windows with a +-10% band while the bucket's initial credit (`rate / 4`) is already about 5% of a 5 s window, leaving a thin margin. The log records one red CI from exactly this (run 49878957329, 9.35x on a loaded runner), fixed by measuring the real window; the tolerance remains tight. Prefer condition waits and an injected clock where the unit allows. | `ws_rate_limit.rs:101`; `shutdown.rs:172,214,256,400,500,506,545`; `orchestrator_tls/shutdown.rs:100`; `enroll_http.rs` new tests (300 ms x2); `link_bandwidth.rs:42-49,65,101`; `shutdown.rs` (lib) `:331`; `reconnect.spec.ts:15` |
| 5 | Bypassed test utility | `Gated` hand-writes `list`, `read_session`, `changed` that `Scripted` (`ws_support.rs:292`) already provides, and `ws_resume.rs:212` shows the repository's way: wrap `Scripted` and override one method. `Stalling` is a second blocking `RegistryStore` next to `ParkedStore` (`store_slow.rs:147`). | `tests/orchestrator/shutdown.rs:30-72,316-343` |
| 6 | Weak assertion / cannot tell the feature from its absence | (a) `a_request_toward_a_daemon_with_a_saturated_link...` asserts only "answered, not error, not busy"; it passes with no cap at all, so "slowed" is untested here (test 2 pins the rate). (b) "another daemon unaffected" is `elapsed < 2 s` for one request, not its throughput (T029 says throughput). (c) `next["type"] == "daemon_details" \|\| is_rate_limited(next)` accepts both outcomes. (d) `noisy_replies.iter().any(is_rate_limited)` does not pin how many. | `link_bandwidth.rs:73,176-201`; `ws_rate_limit.rs:85,115` |
| 7 | Eager test | `terminal_input_above_the_cap_is_slowed_to_it_and_never_busy` asserts outbound cap, inbound cap and output liveness (`>= 5` frames, unexplained literal) in one test; the watchdog unit test checks forced-at-deadline and stood-down in one test. | `link_bandwidth.rs:139-171`; `shutdown.rs` (lib) `:316-337` |
| 8 | Foreign style | The profile requires a message on every assertion explaining the rule. Many new bare assertions: `assert!(get(addr, ...).await.starts_with("HTTP/1.1 200 "))` and siblings; `assert!(is_served(&mut ws).await)`; `assert_eq!(close_of(...).await.map(\|c\| c.0), Some(4429))`. | `shutdown.rs:129-135`; `ops.rs:259-263`; `ws_upgrade_limit.rs:115,118,132,135` |
| 9 | Completion claims without evidence | T008, T013, T018, T024, T037, T040, T041 are `[x]` with green recorded as "CI" and no run id in the log. | `tasks.md`; `cycle-log.md` rows M1 25-26, M2 43/50, M4 70-71 |
| 10 | Coverage gaps inside claimed tests | T006 promises "client API, link and enrollment ports" do not serve `/metrics`: only the client API port is tested. US3.1 "no new link accepted" has no assertion (the TLS test only comments it, `orchestrator_tls/shutdown.rs:98`). T047's `pool.close()` has no test. US3.3's "database write already begun completes before exit" has no test: the request in hand is a directory call, and the stuck-write test checks the cut-off, not completion. | `metrics.rs:199-210`; `orchestrator_tls/shutdown.rs:98-105`; `shutdown.rs:190-228,359-414` |
| 11 | Wiring tested only off the real path | Every `/metrics` integration test starts the ops listener by hand (`metrics.rs:21`, `shutdown.rs:127`) and passes it the same `Arc<Metrics>` as `ApiOptions`. The shared `Arc` built in `mod.rs` (`:418-422`) is covered only by the kind e2e (CI only). A `run` that gave ops its own `Metrics` would pass every local test. | `tests/orchestrator/metrics.rs:21-30,99-108` |
| 12 | Implementation coupled / traces to nothing | `each_byte_counter_has_its_own_slot` asserts the private `bytes_index` mapping; it is in no cycle-log row and no requirement. `every_label_value_is_rendered` is subsumed by the byte-for-byte golden test. | `metrics.rs:300-315,318-350` |
| 13 | Declined without a test | F4 (accept loops awaited before the tracker waits): `NO_TEST`, justified and documented in the review log, but unproven behavior. Acceptable only with an explicit waiver in `spec.md` or the log. | `cycle-log.md` M4 row 75 |

### LOW

| # | Smell | Finding | Evidence |
|---|---|---|---|
| 14 | Duplicated setup | Three near-identical `ApiOptions { limits: LimitSettings { .. }, metrics, ..fast() }` builders (`limited`, `with_limit`, `capped`); three HTTP get helpers (`request`, `get`, `get` in `ops.rs`). | `ws_rate_limit.rs:23-40`; `ws_upgrade_limit.rs:23-36`; `link_bandwidth.rs:27-39`; `metrics.rs:42`; `shutdown.rs:92` |
| 15 | Conditional logic (benign) | `if key.ends_with("minute")` selects the field to zero; both branches run and the assertion always runs, so not a HIGH. A table of `(key, file)` would do. | `config.rs:1129-1138` |
| 16 | Unclear comment / names | `is_served` is documented as "answers a ping request" but sends `auth`. Cycle-log M3 rows sit under `## M2`; M1 log says metrics "5 tests", the file has 6. | `ws_upgrade_limit.rs:77-82`; `cycle-log.md:6,28` |

Smells checked and not found: assertion-free tests, tautological doubles, self-approving snapshots, skipped or empty tests, `#[ignore]`, over-mocked subjects (the integration tests drive the real `run_with_api` with real links and sockets), secrets (none seen in the audited files).

### Suite properties

- **Isolation / determinism:** loopback sockets and temp dirs; no shared state. Real wall-clock windows in findings 4 (one known CI flake).
- **Speed:** the five 1742 integration modules and 26 selected tests ran in 8 s test time; `link_bandwidth` and the 2 s deadline tests are the long ones.
- **Specificity:** good in the Rust integration tests (messages carry the rule and the reply); weaker in finding 8.
- **Refactor insensitivity:** mostly through the wire; finding 12 and the `Shutdown` tests in `shutdown.rs` (integration) call `tracker()`, `links_tracker()`, `links_token()` directly, which couples them to the two-phase drain's structure.

## Mutation results

Not run (instructed: cloud, no `mise`). No tool score, no deliberate mutants. The profile names `mise run mutants-diff` (`cargo-mutants --in-diff`) for this; it was not available. Strength evidence is limited to the author's sabotage runs in `cycle-log.md`, which I did not re-run:

| Mutant (author's) | Behavior | Result in log | Judgment |
|---|---|---|---|
| `render` returns after first family | 1, 2 | caught (3 tests) | consistent with the tests read |
| `add_bytes` adds `n / 2`; `drop` does nothing | 2, 3, 4 | caught | consistent |
| `UpgradeLimit::hit` returns `None` | 25 | 3 of 3 failed | consistent |
| drain arms off in `ws.rs` / `link.rs` / `enroll_http` | 32, 33, 35 | caught | consistent |
| TLS drain arms off | 34 | first test caught, second passed | **survivor** (finding 2) |
| `shutdown.finished()` right after `wait_for_tasks()` | 40 | caught | consistent |
| link tasks back on client token | 41 | caught | consistent |
| F3: not red-checked | 42 | no mutant run | unmeasured |

Unmeasured, and worth a mutation run: `hub.rs` bucket charging (T035), `ws.rs` request-token exemption for `terminal_input`/`terminal_resize`, `auth_http.rs` shared forwarded-address function (T033), `db/mod.rs` `pool.close()`.

## Traceability

"End to end" means a test through a real listener and the real `run`/`ws::serve`, not a unit with doubles at every boundary.

| Criterion | Tests | End to end |
|---|---|---|
| US1.1 one link, two clients (SC-001) | #6 | Yes for counting; the ops listener is hand-started (finding 11); exact byte figures not pinned (only `> 0`, `>=`) |
| US1.2 monotonic bytes | #7 | Yes |
| US1.3 refusal counter by reason | #8, #20, #25, #32 | Yes (sign_in, session, upgrade, shutting_down); no `/metrics` scrape for session/upgrade, read through `Metrics` directly |
| US1.4 not on a gateway port | #9, #10 | Partial: client API port only (finding 10) |
| US2.1 refused, reason named | #20, #15, #18 | Yes |
| US2.2 other client unaffected | #20 | Yes |
| US2.3 served after window | #20, #16 | Yes (real 1.1 s sleep) |
| US2.4 same user, two sessions | #20 | Yes |
| US2.5 upgrade limit per address | #25 | Yes |
| US2.6 web client shows reason | #21, #27, #37 | Mock Playwright (CI) and jest; no real browser run here |
| US2.7 link cap, per direction, others unaffected | #26 | Yes; "others unaffected" weak (finding 6) |
| US3.1 `/readyz` 503, no new connections | #31, #32, #35 | Partial: link-accept not asserted (finding 10) |
| US3.2 reconnect notice | #32, #33, #34, #37 | Yes; kind e2e CI only |
| US3.3 write in flight completes | #32, #41 | Partial: no DB-write completion test (finding 10) |
| US3.4 exit by 25 s | #32, #40 | Yes (short deadline); real 25 s only in kind e2e (CI) |
| FR-001..FR-010 | as above | FR-006 chart keys CI-only; FR-010 by closed enums, no negative test |
| SC-002, SC-003, SC-005 | #20, #32/#39, #22/#26 | Yes (SC-003 real SIGTERM is CI) |
| SC-004 | #32, #33, #34 | Yes |

Untested or only partly tested criteria: US1.4 (two ports), US3.1 (link accept), US3.3 (DB write completion) - counted as not covered, so `criteria_covered` is 28 of 31. Tests tracing to nothing: `each_byte_counter_has_its_own_slot`; `the_links_are_told_to_go_only_after_the_clients_are_done` traces to review finding A-F2 (an undocumented requirement derived from FR-008, worth recording in `spec.md`).

## What was not audited

- **Mutation testing and deliberate mutants:** not run (instructed). Test strength is unmeasured.
- **Coverage:** `mise run coverage-diff` not available; no coverage corroboration.
- **Full suite:** the workspace suite was not run (heavy; CI's job). Only the targeted tests listed in the frontmatter were run, all green. The jest suites (`packages/protocol`, `apps/client`), Playwright specs (`rate-limit`, `reconnect`), `scripts/tests/chart-defaults.test.sh`, and the kind e2e (`ops/endpoints.rs`, `restart/shutdown.rs`) were read but not run.
- **CI results** for the merged PRs were not fetched; "green in CI" is not independently confirmed.
- **Docs tasks** (T014, T025, T050) and the manual quickstart (T051): no tests, not assessed.
- **Source correctness** beyond what the tests read exercise: this is a test audit, not a code review.
- **Performance and load** beyond the spec's SC-005 band: no separate assessment.
- **Smell pass was not delegated** to a fresh-context subagent (none available); the audit was by direct reading.
