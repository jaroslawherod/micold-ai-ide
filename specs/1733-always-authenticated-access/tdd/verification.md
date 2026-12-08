---
feature: 1733-always-authenticated-access
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # resolved: no overrides dir, no presets
verified_at: 4382a7e79
behaviors: 22 # rows of tdd/test-list.md (M1 9, M2 13); M3 and M4 have no rows, see finding 2
proven: 0
likely: 0
test_after: 22
no_test: 0
high_smells: 0 # sampled pass, see "What was not audited"
criteria_total: 31 # acceptance scenarios US1-US7
criteria_covered: 31 # a named test exists for each; several only in suites not run here (see Traceability)
mutation_score: unmeasured # no cargo-mutants; 6 deliberate mutants instead, 6 of 6 caught
mutants_survived: 0
suite: "Rust subset run: core orchestrator:: 226 passed; daemon lib orchestrator:: 116 passed; daemon --test orchestrator (ws_auth ws_signin ws_users store_suite store_scan) 150 passed, 0 failed, 57 ignored (Postgres), ~7 s warm. Not run: jest, Playwright, kind, full workspace"
---

# TDD Verification: Always-authenticated access (#1733, M1-M4)

**Verdict: FAIL.** No behaviour has a recorded red phase: the cycle log says so for M1, M2 and M4,
and git shows test and source landing in one commit, so every listed behaviour is `TEST_AFTER`.
The tests themselves are good: no weakened existing test, no HIGH smell in the sampled files, and
6 of 6 deliberate mutants on auth-critical code were caught.

Feature directory: `specs/1733-always-authenticated-access` (given by the request). spec-kit's own
resolver pointed at `specs/2226-mcp-session-parameters` (`.specify/feature.json`), so the path was not
taken from it. The audit was done by a session that did not write these tests; the smell pass could not
be delegated to a fresh subagent (no subagent tool here), so it was done directly and is a sample.

## Test-first evidence

History: M1 = `7b2a87362` (tests and source in one commit, reachable only through `git log --all`; the
squash `26d0780f8` is on main). M2 = squash `d36a0c85b`, M3 = squash `9354fce31`, M4 = branch commit
`9148bd4d8` (tests and source in one commit). The cycle log agrees with the history everywhere it can be
checked; no log entry claims a red the history contradicts.

| Behaviour group (test-list rows) | Class | Evidence |
|---|---|---|
| M1 rows 1-9: first frame 4408/4401, link redeemed once, role change and removal, refresh rotation, fresh install, core units, config bind rule, `/auth/local` 404, `RealOrchestratorApi` | TEST_AFTER | cycle-log "no red phase was captured for any M1 behaviour"; `7b2a87362` adds `ws_auth.rs`, `token.rs`, `socketAuth.test.ts` etc. together with the code. "What the tests would have failed on" is reasoned, not observed |
| M2 rows 10-22: sign-in end to end, email rule, uninvited, FR-018, tampered state, provider timeout, 20-way races, throttle, bootstrap, `decide`, flow, idp | TEST_AFTER | cycle-log M2 "not test-first, so no red phase was observed"; squash `d36a0c85b` cannot show order anyway. One manual smoke of the real binaries is green evidence only |
| M3 (not on the list): `httpAuth.test.ts`, `signIn.test.tsx`, `AuthGate.test.tsx`, catalog, mock | LIKELY | cycle-log records a jest red (`5 failed, 2 passed`, 18 tests); history is squashed, order unverifiable |
| M3 `apps/client/e2e/stack/signin.spec.ts` (T029, 6 tests) | TEST_AFTER | log: "could not be run red here"; failure before M3 is reasoned only |
| M4 (not on the list): `ws_users.rs`, `ops.rs`, `users.rs` tests, `auth_check.rs`, `users.test.ts`, `secret_scan` | TEST_AFTER | cycle-log M4 "tests and code were written together"; `9148bd4d8` is one commit; "red by construction on origin/main" is reasoned |

### Changes to tests that already existed

Diffed `0b1bd121c^..HEAD` over test directories, e2e specs, `scripts/tests`, CI and `mise.toml`. No
weakened, skipped, renamed-away or excluded test; no threshold or scope lowered.

- `apps/client/tests/api/select.test.ts:26-45`: assertion kept, name widened, and two assertions added (no socket before sign-in; URL after). Stronger.
- `crates/micold-daemon/tests/orchestrator/ws_listener.rs:50-66`: connect-retry loop replaced by a wait on `o.sock`, then the same `pong` assertion plus a new 4401 case. Equal or stronger.
- `client_enroll_api.rs`, `github_tokens_authz.rs`, `ws_idle.rs`, `ws_upstreams.rs`, `tokens/support.rs`: `role` option replaced by `StaticAuthenticator`/signed-in link; assertions untouched.
- `scripts/tests/e2e-kind.test.sh:98`: expected image count 3 to 4 (new fake-idp image), plus two new checks. Matches a real change.
- `.github/workflows/ci.yml` and `mise.toml`: build commands gain `--features auth-test-control` and the fake IdP binary. No gate removed.

## Findings

| # | Severity | Finding | Evidence |
|---|---|---|---|
| 1 | HIGH | Every listed behaviour is `TEST_AFTER`: no red was observed for M1, M2, M4 (22 listed behaviours plus the M4 group), and the one M3 jest red cannot be corroborated. Rubric: any `TEST_AFTER` is `FAIL`. Cannot be repaired after the fact; remediation is to prove each test can fail (see mutants) and record it | `tdd/cycle-log.md:5-8, 28-30, 82-87`; `git show --stat 7b2a87362 9148bd4d8` |
| 2 | HIGH | `tdd/test-list.md` covers M1 and M2 only (title "#1733 M1"). M3 and M4 have no behaviour rows, no states, and no `traces`, so the lifecycle has no list to trust for 17 of 50 tasks. The list also has no state (`DONE`) column at all | `tdd/test-list.md:1-31`; `tasks.md` T029-T045 |
| 3 | HIGH | Completion ticks run ahead of evidence. The working tree ticks all 50 tasks (HEAD has 29 ticked, 21 not; the 21 ticks are uncommitted and were not made by this audit). T008, T019, T036, T048a, T048b, T044 (kind suite, 25 tests in `crates/micold-e2e/tests/auth/`) and T029 (Playwright, 3 browsers), plus every jest task, have no run on record: the cycle log says they were not run in the cloud, and checkpoints "T008 green", "T019 green", "T036 green", "T029 green in three browsers" are unobserved. They ran here only as far as the in-process Rust tests, 150 of which pass | `tasks.md:11-81` (working tree), `git diff --stat`, cycle-log lines 10-12, 47, 72-77, 85 |
| 4 | MED | The kind suite passes vacuously without a cluster: `cluster_or_skip` prints "skipped" and returns, so `cargo test --workspace` and `mise run gate` report those cases green. Repository-wide convention and CI sets the environment, so this is a standing risk to name, not a defect of the feature. Confirm the CI kind job actually reports non-skipped runs for `--test auth` | `crates/micold-e2e/src/env.rs:51-60`; `crates/micold-e2e/tests/auth/refresh.rs:38-40` |
| 5 | MED | Negative-only assertions: the role-change test proves "not forbidden" and never that the request succeeded, so a different error (for example `unknown_type`) passes. Assert the success `type`. | `ws_auth.rs:101, 106, 146-149` |
| 6 | MED | Refusal reason not pinned: a reused invite only has to land in any `Landed::Error(_)`, so a network failure would pass. Assert the refusal reason. | `ws_users.rs:227` |
| 7 | MED | Sleepy tests: fixed 3 s sleep to wait out a token expiry; the kind bind-rule test polls with 3 s sleeps and one fixed 10 s sleep. Slow suite and timing-sensitive. Use the injected clock or wait on a condition. | `ws_auth.rs:145`; `crates/micold-e2e/tests/auth/ops.rs:407, 410` |
| 8 | MED | Eager tests, several behaviours per test, so a failure does not say which broke: invite redeem + single use + audit + token not in audit; link redeemed + stranger token + link reuse. | `ws_users.rs:204-231`; `ws_auth.rs:220-247` |
| 9 | LOW | `a_valid_first_frame_signs_in_and_names_the_user_and_role` asserts the role a `StaticAuthenticator` was told to return (`operator`). It tests only that the socket layer forwards the principal's role; the real token-to-role path is covered by `removing_the_user_closes_the_real_socket...` and the core tests. | `ws_auth.rs:78-91` |
| 10 | LOW | Hand-rolled HTTP client `refresh` and repeated Set-Cookie extraction beside `ws_support::http_post`; the helper cannot send a Cookie header, so extend it instead of copying. | `ws_auth.rs:200-217, 269-283, 292-297` |
| 11 | LOW | The in-process listener tests never present a foreign or missing Origin to `/auth/refresh`; only the unit test in `auth_http.rs` and the unrun kind test `refresh.rs:38` pin it (mutant F below was caught by the unit test only). | `auth_http.rs:1049`; `ws_auth.rs:286-303` |

No credential was found in a test or fixture; secrets in tests are named placeholders (`ws_users.rs:38-39`).

Suite properties: the Rust subset is fast (about 7 s warm, one 3 s sleep) and deterministic across the
four runs made here. Not assessed: flakiness over many runs, jest and Playwright time.

## Mutation results

No mutation tool (`cargo-mutants` absent, `mise` absent). Deliberate mutants only: 6 sampled, not
exhaustive, all on auth-critical behaviour. One at a time; each restored with `git checkout --`, tree
verified clean, and the three Rust suites re-run green afterwards (226, 116, 150 passed).

| Mutant | Behaviour | Survived | Judgment |
|---|---|---|---|
| `token.rs:193` `now >= exp+leeway` to `>` | token expiry boundary (FR-006) | No | caught by `expiry_has_a_leeway_of_30_seconds` |
| `signin.rs:375` drop `identity.email_verified` from the invite email rule | FR-010 | No | caught by `an_addressed_invite_needs_the_verified_equal_email_and_stays_pending_otherwise` |
| `auth.rs:914` memory store `owners() < 2` to `< 1` in `set_role_keeping_owner` | last owner (FR-012) | No | caught by two `users::tests` |
| `flow.rs:100` `now < expiry` to `<=` | flow expiry (FR-005) | No | caught by `an_entry_is_taken_once_and_never_after_its_expiry` |
| `db/auth.rs:468` SQL last-owner guard on removal replaced by `1=1` | last owner on SQLite | No | caught by `store_suite::sqlite::the_last_owner_is_never_demoted_or_removed_and_a_removal_revokes_refresh` (a second test, `store_scan::key_scan::sqlite_holds_no_key_material`, also failed as collateral) |
| `auth_http.rs:358` skip Origin check on `/auth/refresh` and `/auth/logout` | US5-4 | No | caught by `refresh_and_logout_need_an_allowed_origin_and_a_cookie`; the listener-level tests stayed green (finding 11). A first attempt aimed at the wrong line applied no change and is not counted |

Strength is therefore corroborated for token, sign-in decision, flow and last-owner logic. Not
sampled: WebSocket per-message role revalidation (`authn.rs`), refresh-family revoke, rate limiter,
bootstrap, the TypeScript side.

Coverage: not run (`mise run coverage-diff` unavailable).

## Traceability

Claimed tests all exist: 21 names from the test list resolved with `git grep` at `4382a7e79`
(`an_unlinked_identity...` and `a_burst_is_throttled...` match in two files each, which is the
inner+outer pair the list describes). "Run" = executed here.

| Criterion | Tests | End to end |
|---|---|---|
| US1-1, US1-2 (first frame, token not in URL) | `ws_auth.rs` first-frame cases (run); kind `sockets.rs` | Yes (in process, run) |
| US1-3 (expiry closes, reconnect resumes by sequence) | `ws_auth.rs::a_socket_closes_when_its_token_expires` (run); `socketAuth.test.ts` (not run) | Close: yes. Resume: jest only, fake socket |
| US1-4 (role change on next message) | `ws_auth.rs::a_role_change_applies...` (run, finding 5); kind `sockets.rs` | Yes |
| US2-1 (exactly the configured buttons) | `signin.spec.ts:62`, `signIn.test.tsx`, `/auth/providers` in `ws_signin.rs` | Playwright, not run |
| US2-2, US2-3 (invited GitHub/Google, email rule) | `ws_signin.rs`, kind `signin.rs` (kind not run) | Yes (run, in process) |
| US2-4, US2-5 (unlisted redirect, tampered/replayed) | `ws_signin.rs`, `decide_tests`, `flow.rs` | Yes (run) |
| US2-6 (cancel, provider error) | `ws_signin.rs` timeout/malformed (run); `signin.spec.ts:118`, `signIn.test.tsx` (not run) | Server yes; client not run |
| US3-1..US3-5 (uninvited, invite once, expired, concurrent, existing user) | `ws_signin.rs`, `decide_tests`, `store_suite` (run) | Yes |
| US3-6 (removal revokes, closes, refuses next sign-in) | `ws_users.rs::a_role_change...removal...` (run), `ops.rs:127` (not run) | Yes |
| US4-1..US4-4 (Secret code, generated once, consume, no code with owner) | `ws_signin.rs` bootstrap cases (run), kind bootstrap cases | Yes (in process) |
| US4-5 (reset) | `users::tests::the_bootstrap_reset_matrix` (run), `ops.rs:258` (not run) | Core only here; CLI path unrun |
| US5-1..US5-3 (refresh, replay, removed user) | `ws_auth.rs::refresh_over_the_listener...`, `removing_the_user...` (run) | Yes |
| US5-4 (foreign Origin) | `auth_http.rs:1049` unit (run); `refresh.rs:38` kind (not run) | Unit only here (finding 11) |
| US5-5 (key rotation) | `token.rs` kid rotation unit tests (run) | Unit only |
| US6-1..US6-3 (link, one use, bind rule) | `ws_auth.rs`, `config.rs` tests (run), kind `fresh.rs` | Yes |
| US7-1, US7-2 (`config check`) | `auth_check.rs` unit (run), `ops.rs:314` (not run) | Unit only here; CLI path unrun |

Untested criteria: none. Tests tracing to nothing: none found in the sample. Gap: M3 and M4 tests
are not recorded in `test-list.md` (finding 2), so their trace is by name only.

## What was not audited

- No jest run (`node_modules` absent): `packages/protocol/tests/real/{socketAuth,httpAuth,users}.test.ts`, `apps/client/tests/{auth,app,i18n}`. Their content was not read, and no mutant touched TypeScript.
- No Playwright (`signin.spec.ts`), no kind suite (`crates/micold-e2e/tests/auth/*`: only grepped for names, sleeps and vacuous assertions; `ops.rs` and `signin.rs` bodies largely unread), no Postgres (57 ignored cases), no `mise run gate`, no clippy, no `scripts/tests/*.test.sh`, no `--workspace` run, no coverage.
- Smell pass is a sample: `ws_auth.rs` read in full, `ws_users.rs` lines 1-260, regex scans over the eight `ws_*`/kind test files, and the core test functions touched by mutants. Core units in `token.rs`, `ratelimit.rs`, `redact.rs`, `auth.rs`, `idp.rs`, `fake_idp.rs`, `http_min.rs`, `config.rs` were not read for smells. A clean `high_smells: 0` means none found in what was read.
- Mutation: six hand-picked mutants, no tool, no score. Per-message revalidation, family revoke, limiter, bootstrap and the TypeScript were not mutated.
- Performance, flakiness over repeated runs, and the quickstart section B visual pass: not assessed.
- Platform: Linux only (project profile); the profile's 35-target client gates were not run.
- The squash merges of M2 and M3 hide intra-PR ordering; only M1 and M4 had branch commits to inspect.
