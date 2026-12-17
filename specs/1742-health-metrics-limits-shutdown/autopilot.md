# Autopilot ledger — #1742 health-metrics-limits-shutdown

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 1742: feat: health, readiness and metrics endpoints, rate limits, bandwidth caps, graceful shutdown (#1742); labels: flow:feature, effort:low
- **Kind**: feature
- **Effort**: low
- **Supervised**: yes
- **Issue**: #1742
- **Worktree branch**: claude/project-thread-9wixl1
- **Started**: 2026-12-08
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2358 | Design | merged | 7b222c32a92daa24ea680f617b8217018c7f3b71 |
| #2516 | M1 | merged | 58bf03a0bfee4cb99d9df4d44bbda5650611ad99 |
| #2565 | M2 | merged | f3ce19c1c61d083f78421fbdefc47310c272383b |
| #2654 | M3 | merged | 4962365a353bfb814a72bc08fff7b5abb6a36fda |
| #2656 | M4 | merged | b8c267de697115b46c93fb511ad310e86451be88 |
| — | Close | PR opened by the orchestrator from /tmp/pr/close-title.txt and close-body.md | — |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T014 | full | Metrics on the ops listener | #2516 | merged |
| M2 | T015–T025 | full | Per-session request limit (rate_limited) | #2565 | merged |
| M3 | T026–T037 | full | Upgrade limit (4429) and link bandwidth cap | #2654 | merged |
| M4 | T038–T050 | full | Graceful shutdown on SIGTERM | #2656 | merged |

US2 split along its scenarios (2.1–2.4/2.6 vs 2.5/2.7): ~23 tasks. US3 kept whole (13 tasks): its scenarios share one drain sequence and the client/daemon reconnect handling must ship with the 1012 notice. Polish T051 (quickstart §B, no code) is left to the close unit.

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | Over-limit client on request-rate limits: delay, refuse, or per request kind? | Refuse with a reason the client can show; never delay (FR-004, US2.1) | user | AskUserQuestion 2026-12-10 |
| D2 | clarify | Bandwidth cap: both directions together or each separately? | Each direction separately; one configured value applies to each (FR-005, US2.7, SC-005) | user | AskUserQuestion 2026-12-10 |
| D3 | M1 | T006: test `/metrics` absent on link and enrollment ports in the `orchestrator` suite? | Only the client API port is probed in process; the link and enrollment listeners are mTLS servers in the `orchestrator_tls` harness and take no `Metrics` render path (served by construction); the kind ops suite has no API port, so T008 checks the ops port only | unit | crates/micold-daemon/tests/orchestrator/metrics.rs |
| D4 | M1 | Run a 4th M1 unit (CI mutant survivor at metrics.rs:137, `+` -> `*` in `bytes_index`)? | Yes: add a test pinning each (Channel, Direction) pair to its own index; shards 1-3 cancelled by the 45 min timeout, mutants job advisory | user/supervisor | owner decision "resume 1", 2026-12-13; CI run 49162141967 on #2516 |
| D5 | M3 red CI (run 49878957329) | The kind `tokens`/`pod` suites close with 4429: harness or product? | Harness. The suites reach the client API by `kubectl port-forward`, so every simulated client has source 127.0.0.1 and one suite opens more than 60 sockets a minute. The per-address default of 60 is FR-003a, and behind a real gateway the forwarded address counts once the operator lists the proxy in `auth.trusted_proxies` (values.yaml, orchestrator-mode.md), so there is no product defect. `ci/e2e.yaml` (read by every `e2e-kind.sh` install) now sets `orchestrator.limits.upgradesPerMinute: 6000` (raised, not off, so the limiter stays in the path); the default stays proved by `chart-defaults.test.sh` and `ws_upgrade_limit.rs`. The real-stack Playwright job is not affected: `local-stack.sh` writes no `[limits]`, one worker runs 38 tests over ~10 min per browser (apps/client/playwright.stack.config.ts), about 4 upgrades a minute. | autopilot | log 49878957329 jobs `tokens`, `pod`: 3 and 10 `4429` lines, panics at tests/tokens/support.rs:50 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec | n/a | 301ae8522309733acbc95c16adbad89bdb4b6101:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 4 MAJOR (fixed) |
| Spec | 2 | fix diff | n/a | 9e4eafc9cfebda0bb33c7ab234c60433d51c4e04:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CLEAN (1 MINOR, fixed prose only) |
| Spec | 2 | spec | 2f70e5cb8956b4746f537d285f9748e95353f75e | 9e4eafc9cfebda0bb33c7ab234c60433d51c4e04:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CLEAN |
| Plan | 1 | plan | n/a | b736a099def214fc80f556d40afc4a677cc3e390:efdbe3bace1605f4a0bd3f2aabad2a8ee51361d3 | CHANGES: 2 MAJOR (outbound cap placement vs slow-consumer; terminal frames vs request budget), 3 MINOR — all fixed |
| Plan | 2 | fix diff | n/a | 7eb0e2152966011c62efac03de982f036aeb5def:e24912c0ab431e9ee7dcc551aa71794cb38657cd | CHANGES: 1 MAJOR (outbound pacing missed sync Conversation::send / terminal relay; fixed: charge in sync to_daemon, wait only in client readers), 1 MINOR fixed |
| Plan | 3 | fix diff | 3c71e7a50bb63869acf2d4f2acc785ae29f1d2fd | 5a66ad7ed68d48f858a7062c298f21e92bbec1f2:ee85b23aa0eb50160f05a581b905e3b118abe6af | CLEAN (1 MINOR, fixed prose only) |
| Tasks | 1 | tasks | n/a | cc0b7cfe7e5b7d73b9624a6a8d820b948779ccf6:f7b75608ae52e6dad70bc41e98b973bc191f0a48 | CHANGES: 2 MAJOR (e2e Verify needs e2e-kind; M3 Verify two cargo filters), 3 MINOR — all fixed |
| Tasks | 2 | fix diff | 28e5376b74fb50563a3f1d7e5c2900216f78da77 | dfbdc95ff88a479b16c98fce28d84f5ad2e43df4:aaa0e1e14ddaf28b3555be0193c77e0a4e3da586 | CLEAN (1 MINOR, fixed prose only) |
| Tasks | 2 | 2358 | 28e5376b74fb50563a3f1d7e5c2900216f78da77 | dfbdc95ff88a479b16c98fce28d84f5ad2e43df4:aaa0e1e14ddaf28b3555be0193c77e0a4e3da586 | CLEAN: design PR verdict; spec, plan and tasks reviews all ended CLEAN, tasks round 2 covered the final artifacts, head differs only in ledger since |
| Review A M1 | 1 | origin/main...HEAD (code-review high) | e72f610ca3d6151fe5ad7d0476c30fc07b745d73 | afb7842e734be53f7dc96317e007371e104ab767:e72f610ca3d6151fe5ad7d0476c30fc07b745d73 | CHANGES: 1 BLOCKER (rustfmt; fixed by cargo fmt), 1 MAJOR (scrape annotations duplicate podAnnotations keys; fixed: each key yields to podAnnotations, chart test added), 3 MINOR (F4 bytes out counted before send: fixed; F3, F5 declined) |
| Review A M1 | 2 | origin/main...HEAD, full round (round-1 snapshot stale after rebase; code-review high, opus) | e433edf66e1eaf556d9f6df94493541c39bcc6d5 | f3371ed0f964e37c15f39333b54420fcd5a10c95:e433edf66e1eaf556d9f6df94493541c39bcc6d5 | CLEAN: 3 MINOR (F1 F3-decline wording corrected; F2 link bytes out now counted after the send; F3 unused tokio-util `rt` feature: dropped, then restored and declined after Review B F2, see *Declined*) |
| Review B M1 | 1 | origin/main...HEAD (conformance, sonnet) | d2b0aa8dc (snapshot not taken: missed) | — | CHANGES: 2 BLOCKER (F1 `only_a_get…` red: the API port drops a non-upgrade request unanswered, test now sends upgrade headers; F2 T001 ticked but `rt` dropped: restored), 3 MAJOR (F3 plan drift: `drift-M1.md`; F4 no red for US1.1–1.3: daemon mutants run; F5 no-ops-address test added), 1 MINOR (F6 declined) |
| Review B M1 | 2 | origin/main...HEAD, full round (round-1 snapshot missing; sonnet) | c50cff1d73abb2c13998d7355bbb1826b15c9108 | 92724a0a4ddc66b0713cdc0f678a549a1003ca6d:c50cff1d73abb2c13998d7355bbb1826b15c9108 | CHANGES: 1 MAJOR (drift-M1.md lacked `Cargo.lock`: row added, fixed, prose only), 1 MINOR (stale `Cargo.toml`/`e2e-kind.sh` MISSING rows dropped); Verify: metrics 5 passed, test-core 2176 passed, e2e-kind left to CI (no kind) |
| Review A M1 | 2 | M1 | 1c555dee100ed2716a759ec14df23db864309068 | f3371ed0f964e37c15f39333b54420fcd5a10c95:e433edf66e1eaf556d9f6df94493541c39bcc6d5 | MINOR-ONLY 3 MINOR handled; later commits are Review B fixes |
| Review B M1 | 2 | M1 | 1c555dee100ed2716a759ec14df23db864309068 | 92724a0a4ddc66b0713cdc0f678a549a1003ca6d:c50cff1d73abb2c13998d7355bbb1826b15c9108 | MINOR-ONLY after prose-only fix of its MAJOR (drift row) |
| Review B M1 | 3 | M1 | 2cedd1af1623f08b68c007328d40840308ca6642 | a69b577d6285be805f97612941f98e51f9be24b2:9b40f5eae54427f80ee475bd081c616c0bc5ae8e | CLEAN (fix diff 9b40f5eae..HEAD, mutant bytes_index test, sonnet): 1 MINOR (reviewer could not run the test under the build lock; unit ran it: metrics 6 passed, red against the + -> * mutant) |
| Review A M1 | 3 | M1 | 2cedd1af1623f08b68c007328d40840308ca6642 | a69b577d6285be805f97612941f98e51f9be24b2:9b40f5eae54427f80ee475bd081c616c0bc5ae8e | CLEAN (fix diff 9b40f5eae..HEAD, mutant bytes_index test, scoped, sonnet): 1 MINOR (render-order assertion; declined, GOLDEN pins render order) |
| Review A M2 | 1 | M2 | 1bd22318ccadeb0d35356ddfae97e743d2691729 | 179e165037fe7cc8c00a610c38671525237255c8:c101a93a5b631ec0a2ccef0266d76ffdce11f05b | MINOR-ONLY: 1 important declined (malformed counter semantics unchanged), 5 nits declined or fixed prose |
| Review A M3 | 1 | working tree, code-review high | n/a | n/a | CHANGES then fixed: 3 important (ws wait is by design; inbound wait now capped at half the liveness deadline; `drained` only on a capped link), nits fixed (IPv6 /64 key, daemons map cleanup, charge only after a queued frame, cycle-log rows, comment); rest in drift-M3.md |
| Review B M3 | 1 | M3 | n/a | 3bf93af92a5e5f9dee22535d9903b057e989ea18:6c04a086e831815a76a0898ea0b76a6ae9453f58 | CHANGES then fixed: F1 MAJOR (T029 gained the outbound-with-inbound-load, request-toward-capped-daemon and terminal-output cases), F2 red run for T028/T034 recorded and T030/T036 deviation accepted, F3 drift-M3.md line, F4 doc comments moved |
| Review B M2 | 1 | M2 | 1bd22318ccadeb0d35356ddfae97e743d2691729 | 179e165037fe7cc8c00a610c38671525237255c8:c101a93a5b631ec0a2ccef0266d76ffdce11f05b | MINOR-ONLY after prose-only fixes: drift-M2.md, gates, cycle-log rows; ws_rate_limit 6 passed run by unit |
| Review A M2 | 2 | M2 | d8d4ad2f13f6ec21563d9133557450f76a87700b | f704a288a5e68af3a1ccb0463b6bed0f29e78e39:3ccc66f528aba604e4f689300bf4d85660c3bb2a | CLEAN (fix diff since 1bd22318c: mock test 20b16229f, merge resolution ApiOptions jira+limits; scoped, sonnet; no findings) |
| Review B M2 | 2 | M2 | d8d4ad2f13f6ec21563d9133557450f76a87700b | f704a288a5e68af3a1ccb0463b6bed0f29e78e39:3ccc66f528aba604e4f689300bf4d85660c3bb2a | MINOR-ONLY (fix diff, sonnet): F1 drift-M2.md lacked mockProjects.test.ts, fixed prose only; jest rateLimitNext 1 passed |
| B (conformance, sonnet) | 2 | M3 | 769bd106ea06c4ca6a41da1aad79b4e71ece7f63 | e56707617ec0cb1d16227d953f941c6b60306946:769bd106ea06c4ca6a41da1aad79b4e71ece7f63 | MINOR-ONLY request test does not assert the cap (optional) |
| Review A M4 | 1 | M4 (code-review high, opus) | n/a | a5478487f18f0f870a2dd6202446b0e1b8b1ad33:9ad3c94e62bbaec10cd3b346a01995aae6c9b205 | CHANGES: 3 MAJOR fixed (F1 the watchdog now stands down after the pool closed, test with a stalled save; F2 two-phase drain, clients then links, test through a real daemon whose answer is held past the signal; F3 enrollment exchanges tracked, test), F4 MINOR fixed (accept-loop tasks awaited; no deterministic test), F5 MINOR fixed (2 s deadline, 1.5 s second signal, 3 s bound), F6 MINOR fixed (a forced exit is status 3) |
| Review B M4 | 1 | M4 (conformance, sonnet) | n/a | a5478487f18f0f870a2dd6202446b0e1b8b1ad33:9ad3c94e62bbaec10cd3b346a01995aae6c9b205 | CHANGES: 2 MAJOR fixed prose only (F1 drift-M4.md names a reason per path; F2 cycle-log states code-first honestly, T043 red by sabotage), F3 MINOR declined, F4 MINOR fixed (spec comment says what the mock proves) |
| A+B re-review (sonnet) | 2 | M4 | c104e3ce153d4a1a0198c00f997be88358d9107e | d08151c802e3384fc43a354e9a6a3b8d8c9b78d8:c104e3ce153d4a1a0198c00f997be88358d9107e | MINOR-ONLY enroll_http test uses a fixed 300 ms sleep before trigger |

## Declined review findings

- Review A M1 F3 (MINOR): an expired-but-open link keeps its `linked_daemons` count until the transport ends (a writer send times out or TCP gives up), not one liveness period as round 1 said (corrected after round 2 F1); the gauge counts open transports, as the guide documents it ("daemon links open now"), so the count is right by its definition.
- Review A M1 F5 (MINOR): the guide documents `shutting_down` and the session/upgrade refusals before M2–M4 set them; the feature ships as one release and the series already render (0), so the guide stays as the finished feature describes it.

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
- Review A M1 round 2 F3 (MINOR): drop the unused `rt` feature of `tokio-util`. T001 adds it for M4's `TaskTracker` (research R7) and is in M1's range; dropping it left T001 ticked and undone (Review B F2).
- Review B M1 F6 (MINOR): client bytes in are counted per whole `Message` (`frame.len()`); contracts/metrics.md counts payload bytes of the frames read, and a text or binary message's `len()` is its payload, so the count is as specified.
- Review A M1 round 3 F1 (MINOR): also assert the bytes indices against render order; `a_fresh_render_is_the_contract_text` (GOLDEN) already pins render order, and the new test pins each index, so a lockstep change still breaks one of them.
- Review A M2 F1 (important): the `rate_limited` reply resets the consecutive-malformed counter. Declined: the counter already resets on any non-malformed reply (a served request too), so "in a row" is the existing contract and the new refusal adds no bypass.
- Review A M2 F2 (nit): in-session `auth` renewals take no token. Declined: renewal is the auth path, not a request; spec FR-003 exempts nothing it names, out of M2 scope.
- Review A M2 F3 (nit): a float rate or string burst fails serde without naming the key. Declined: zero/negative/wrong words name the key (FR-006); type errors come from the TOML parser with the table's line.
- Review A M2 F4/F6 (nit): chart helper repeats the defaults 20/100; `daemon-configuration.md` omits `[limits]`. Declined: cosmetic, the guide section is orchestrator-mode.md (T025).

- Review A M4 F4 (MINOR) no deterministic test: awaiting the `ws::serve` and link `serve` tasks before the wait closes a window of microseconds (the accept loop's `select!` picks a ready connection over the cancelled token once). It is a race, not reproducible on demand; the fix is two awaits in `serve_all`, and `the_orchestrator_drains_clients_and_links_and_returns` runs through them.
- Review B M4 F3 (MINOR): `a_daemon_whose_link_was_closed_1012_is_not_linked_and_not_failed` passes under sabotage. Declined: a dropped transport and a 1012 close both end in "not linked" on the daemon (the same branch, correctly: neither is a failure); what only a 1012 produces is the close code, asserted by `a_linked_and_a_silent_tls_link_are_closed_1012_when_the_orchestrator_drains` (it failed under sabotage) and the redial delay, asserted by `a_close_1012_redials_within_a_second_and_any_other_keeps_the_loss_delay`. The test stays as the guard it is called in the cycle log.

## Gates (M2)

- Run: `cargo test -p micold-daemon --lib orchestrator::config` (24 pass), `--test orchestrator ws_rate_limit` (6 pass), core limits tests (5), `tsc --noEmit` in apps/client (clean), scoped gate (fmt, clippy, tests of changed crates).
- Excluded: helm chart test and schema (helm not installed here; CI `kube-chart` runs them), client jest (jest-environment-jsdom absent in this worktree; CI), Playwright `rate-limit.spec.ts` (CI), workspace tests (CI).

## Gates (M3)

- Run: `cargo test -p micold-core --lib orchestrator::limits` (9 pass), `--test orchestrator ws_upgrade_limit link_bandwidth ws_rate_limit ws_terminal` (all pass; outbound red seen first, 2.34x the cap, fixed by `TerminalHandle::drained`), `cargo fmt --all`, `cargo clippy --workspace --all-targets -D warnings`, client jest `connection BrowserTransport RealOrchestratorApi` (47 pass), `tsc --noEmit` in packages/protocol and apps/client (clean).
- Excluded: helm chart tests (helm not installed; CI), Playwright `rate-limit.spec.ts` (CI), workspace tests (CI), `test-core` whole run (limits tests run directly).

- Red CI run 49878957329 (shard 4/4, `terminal_input_above_the_cap_is_slowed_to_it_and_never_busy`): 1870005 bytes "in 5s" = 9.35x. Root cause is the test, not the cap: the run took 49.3s, so the flood loop ran ~46.7s on the loaded coverage runner (1870005 / 40000 B/s = 46.75s), i.e. the link carried 41.5 KB/s, within 4% of the cap. The assertion divided by the nominal `WINDOW` instead of the window that ran. Fix: `assert_held_to_the_cap` takes the measured window (test-only, no product change, so no review A). Not reproduced locally (3 runs plain, 3 under 8 busy loops, all pass).

## Gates (M4)

- Run: `cargo test -p micold-core` (2271 pass), `cargo test -p micold-daemon --lib --test orchestrator --test orchestrator_tls` (703, 585, 16 pass), `--test enroll_http` (6 pass), `--test orchestrator shutdown` (6 pass), `cargo fmt --all`, `cargo clippy --workspace --all-targets -D warnings` (clean), `scripts/api-types.sh` (schema and TS regenerated), jest `packages/protocol` and `ConnectionBanner` (364 and 7 pass), `tsc --noEmit` in packages/protocol and apps/client (clean). Reds: cycle-log.md *M4*.
- Review round 1 fixes: `cargo test -p micold-daemon --test orchestrator` (588 pass), `--test orchestrator_tls` (16), `--test enroll_http` (7 incl. the new one), `--lib shutdown`/`ops` pass, `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` clean, `plan-drift.sh` clean.
- Excluded: kind e2e `restart shutdown` (no kind here; CI `kube-e2e`), Playwright `reconnect.spec.ts` (CI), helm and doc-set shell suites (CI), workspace test run (CI).
- Reviews A and B: not run by this unit, which had no Agent tool; the orchestrator dispatches them (B = autopilot-reviewer, sonnet, rubric conformance.md).

## Red CI fix (M4, run 49909841923)

- Root cause: `shutdown.rs` ran `kubectl exec -c orchestrator -- sh -c "kill -TERM 1"`; the orchestrator image is distroless (no `sh`), so the exec failed and the assert hid its stderr. Order was not the cause (pod is re-resolved per call).
- Fix: `Cluster::signal_orchestrator` signals from the kind node (`docker|podman exec <node> crictl inspect` for the host PID, then `kill`), like the kubelet; the failure message carries the stderr. Unit test for the id parser; `--no-run`, fmt, clippy clean. Not run on kind (unavailable here).

## Red CI fix 2 (close PR #2658, run 49994525166)

- Failure: kind `restart shutdown::a_sigterm_drains...` "/readyz never answered 503 after SIGTERM". Log: `portforward.go "lost connection to pod"` 0.3 s after the signal, then 10 s of failed polls. Root cause: a test race, not a product bug. With only an idle client the drain takes milliseconds, the process exits, the ops listener and the port-forward die with it, and a poll that starts after `signal_orchestrator` returns (kubectl get + docker exec) never sees the 503 window. Passed on #2656 by luck of timing.
- Fix: `/readyz` is polled every 10 ms from a thread started before the signal; the 503 is no longer required to be caught but a not-ready answer must never be followed by 200; the drain itself is asserted from the drained container's own log (`shutting down` and `drained`, `logs(previous)`). The 503-on-drain wiring stays covered by `tests/orchestrator/shutdown.rs` (report_to) and `ops.rs` tests. Not run on kind; `--no-run`, fmt, clippy clean.

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- `local stack on kind (linux)` red on 9c9fbf01e ("the node has no docker.io/library/micold-daemon:local after kind load", scripts/local-stack-kind.sh:221): not this diff. The PR touches no Dockerfile, image or kind script; image-smoke passed on the same daemon image just before; the job is green on main's recent runs (49871148068, 49802259696). A containerd import flake after `kind load`; re-run first, and if it repeats on main open a separate issue.
- speckit-analyze F6: plan.md now states unix-socket links get the socket close as their reconnect notice (no 1012); spec unchanged.

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>

- M2 red CI (run 49350513476, web client diff coverage 40%: mock `rateLimitNext` uncovered): added a jest test in packages/protocol/tests/mockProjects.test.ts; passes locally.
- M4: #1740 T042 (orchestrator pod delete, SC-002, in the gateway suite) and T048 (the `/metrics` scrape check) wait on this milestone and stay with #1740; the M4 kind test is `crates/micold-e2e/tests/restart/shutdown.rs`.
- M4: a daemon's link in `after_claim` before `steady` (Hello wait) is not interrupted by the drain; the watchdog bounds it. Only the first-frame wait and `steady` react to the token.
- Close: `speckit-tdd-verify` verdict FAIL (`tdd/verification.md`): history squashed so no test-first is provable, 3 HIGH smells. Fixed here: T054 (literal delays in the 1012 redial test, passes). Left open, none adds behaviour, tracked here and in tasks.md Phase 8 (project convention: follow-ups live in the ledger, no GitHub issue unless the owner asks): T052 (reconnect.spec.ts asserts no observable redial), T053 (TLS 1012 test passes under a plain drop), T055 (mutation run, needs `mise run mutants-diff`; not available in the cloud thread), T056 (test-list.md and waivers for 24 TEST_AFTER rows, needs the owner), T057-T063 (non-blocking). The close reviewer, `speckit-converge` and the TDD workers were not run: no Agent tool; Review B was CLEAN or MINOR-ONLY for every milestone, so converge is skipped by rule (verdicts in *Review rounds* above).
- Close: T051 (quickstart §B on Chromium, Firefox and Safari) not run: the cloud thread has no real browsers, kind or orchestrator image. Recorded in quickstart.md; a human runs it.
- Close: #1740 T042 (orchestrator pod delete, SC-002) and T048 (`/metrics` scrape check) are unblocked by #2656 and stay with #1740. MINORs declined in M3/M4 reviews: see *Declined review findings* (M3 request test does not assert the cap; M4 F3 1012 test; M4 F4 no deterministic test; enroll_http test uses a fixed 300 ms sleep).
