# Autopilot ledger — #1742 health-metrics-limits-shutdown

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 1742: feat: health, readiness and metrics endpoints, rate limits, bandwidth caps, graceful shutdown (#1742); labels: flow:feature, effort:low
- **Kind**: feature
- **Effort**: low
- **Supervised**: yes
- **Issue**: #1742
- **Worktree branch**: feat/1742_triage-health-metrics
- **Started**: 2026-12-08
- **Phase**: M2
- **Next step**: M2: continue from Handover

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2358 | Design | merged | 7b222c32a92daa24ea680f617b8217018c7f3b71 |
| #2516 | M1 | merged | 58bf03a0bfee4cb99d9df4d44bbda5650611ad99 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T014 | full | Metrics on the ops listener | #2516 | merged |
| M2 | T015–T025 | full | Per-session request limit (rate_limited) | — | in progress |
| M3 | T026–T037 | full | Upgrade limit (4429) and link bandwidth cap | — | pending |
| M4 | T038–T050 | full | Graceful shutdown on SIGTERM | — | pending |

US2 split along its scenarios (2.1–2.4/2.6 vs 2.5/2.7): ~23 tasks. US3 kept whole (13 tasks): its scenarios share one drain sequence and the client/daemon reconnect handling must ship with the 1012 notice. Polish T051 (quickstart §B, no code) is left to the close unit.

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | Over-limit client on request-rate limits: delay, refuse, or per request kind? | Refuse with a reason the client can show; never delay (FR-004, US2.1) | user | AskUserQuestion 2026-12-10 |
| D2 | clarify | Bandwidth cap: both directions together or each separately? | Each direction separately; one configured value applies to each (FR-005, US2.7, SC-005) | user | AskUserQuestion 2026-12-10 |
| D3 | M1 | T006: test `/metrics` absent on link and enrollment ports in the `orchestrator` suite? | Only the client API port is probed in process; the link and enrollment listeners are mTLS servers in the `orchestrator_tls` harness and take no `Metrics` render path (served by construction); the kind ops suite has no API port, so T008 checks the ops port only | unit | crates/micold-daemon/tests/orchestrator/metrics.rs |
| D4 | M1 | Run a 4th M1 unit (CI mutant survivor at metrics.rs:137, `+` -> `*` in `bytes_index`)? | Yes: add a test pinning each (Channel, Direction) pair to its own index; shards 1-3 cancelled by the 45 min timeout, mutants job advisory | user/supervisor | owner decision "resume 1", 2026-12-13; CI run 49162141967 on #2516 |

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

## Declined review findings

- Review A M1 F3 (MINOR): an expired-but-open link keeps its `linked_daemons` count until the transport ends (a writer send times out or TCP gives up), not one liveness period as round 1 said (corrected after round 2 F1); the gauge counts open transports, as the guide documents it ("daemon links open now"), so the count is right by its definition.
- Review A M1 F5 (MINOR): the guide documents `shutting_down` and the session/upgrade refusals before M2–M4 set them; the feature ships as one release and the series already render (0), so the guide stays as the finished feature describes it.

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
- Review A M1 round 2 F3 (MINOR): drop the unused `rt` feature of `tokio-util`. T001 adds it for M4's `TaskTracker` (research R7) and is in M1's range; dropping it left T001 ticked and undone (Review B F2).
- Review B M1 F6 (MINOR): client bytes in are counted per whole `Message` (`frame.len()`); contracts/metrics.md counts payload bytes of the frames read, and a text or binary message's `len()` is its payload, so the count is as specified.
- Review A M1 round 3 F1 (MINOR): also assert the bytes indices against render order; `a_fresh_render_is_the_contract_text` (GOLDEN) already pins render order, and the new test pins each index, so a lockstep change still breaks one of them.

## Handover

M2 unit 1 hit the 150k context cap. Done and committed: T015/T019 (`crates/micold-core/src/orchestrator/limits.rs`, `Limit`, `RawLimit`, integer `TokenBucket`; 5 tests green; red/green in tdd/cycle-log.md *M2*). Left **uncommitted in the worktree** (tests red by design, do not discard):

- T021: `ErrorCode::RateLimited` added; `ServerMessage::rate_limited(id, reason, message)` in `messages.rs` is an `unimplemented!()` stub whose test `a_rate_limited_refusal_is_the_contract_frame` was observed red (logged). Next: implement it (share the body with `refused`), then run `scripts/api-types.sh` to regenerate `packages/protocol/schema/client-api.schema.json` and `packages/protocol/src/generated/client-api.ts`.
- T016/T020: `daemon_config::Limits` (`[limits]`, `session_requests_per_second: Option<RawLimit>`, `session_request_burst: Option<i64>`), `FileSettings.limits` -> `OrchestratorArgs.limits_file` -> `OrchestratorConfig.limits` wired; `LimitSettings::from_file` in `crates/micold-daemon/src/orchestrator/config.rs` is an `unimplemented!()` stub; its 3 tests (`without_a_limits_table_...`, `the_session_limit_can_be_turned_off_explicitly`, `a_zero_session_rate_or_burst_fails_startup_naming_the_key`) are written but their red was NOT yet observed (the daemon lib did not compile: FileSettings lacked `limits`, now fixed). Next: run `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::config::tests`, record the `not implemented` red, implement (use `Limit::parse("limits.session_requests_per_second", ..)`; burst via `u32::try_from` + `NonZeroU32`, error naming `limits.session_request_burst`). Check `micold_core::daemon_config` validate.rs/tests.rs and `config check` do not need the new table.
- T017/T022: `crates/micold-daemon/tests/orchestrator/ws_rate_limit.rs` (6 tests, registered in main.rs) written, red not yet observed. `ApiOptions.limits: LimitSettings` added (default 20/100) and set from config in `orchestrator/mod.rs`; enforcement NOT written. Next: observe red, then in `ws.rs` give `Connection` the limits, build `Option<TokenBucket>` per connection after auth in `serve()` (clock: `Instant` at auth, `elapsed().as_millis()`), and in `request()` after `parse` refuse every body except `TerminalInput`/`TerminalResize` with `ServerMessage::rate_limited(id, "session_rate", format!("session request limit: {rate}/s, burst {burst}"))` plus `metrics.refused(RefusalKind::SessionRate)`. Watch that the default 20/100 does not break existing ws tests that send many requests.
- T024/T025: written by an autopilot-worker, uncommitted: `deploy/helm/micold/values.yaml` (`orchestrator.limits.sessionRequestsPerSecond: 20`, `sessionRequestBurst: 100`), `values.schema.json` (needed: `additionalProperties: false`; rate int >= 1 or `"off"`, burst int >= 1), `templates/orchestrator-config.yaml` (`[limits]` before `[link_listener]`; the config is rendered there, not in deployment.yaml), `README.md`, new cases in `scripts/tests/chart-defaults.test.sh`, and a `[limits]` section in `docs/user-guide/orchestrator-mode.md` before "Health and metrics". **Not run:** helm is not installed here, so the chart test SKIPs and the new cases, the schema and its `rejects` patterns have never run (CI's `kube-chart` runs them); `mise run test-scripts` timed out. Caveat: `[limits]` renders only when the `micold.orchestratorConfig` helper already renders the config (postgres, `auth.config`, `signingKey.secret` or `link.enabled`); a default install gets no daemon.toml and uses the built-in 20/100. Golden fixture unchanged. Review the diff, then tick T024/T025.
- T018/T023 not started: `apps/client/tests/session/errors.test.ts` already exists (extend it); map `rate_limited` in `KEYS` of `apps/client/src/features/session/errors.ts` (a `Record<ApiErrorCode, ...>`, so it fails the type check until regenerated types are in), add `error.rateLimited` to `apps/client/src/i18n/en.json` and `pl.json`; Playwright `apps/client/e2e/rate-limit.spec.ts`.
- Then: tick T015–T025, verify.md (scoped gate + review A high, review B), kill mutants on the diff locally (`mise run mutants-diff`), pr.md. Scratch logs were in /tmp/claude-1742.

## Open escalation

None.

## Follow-ups not done

- speckit-analyze F6: plan.md now states unix-socket links get the socket close as their reconnect notice (no 1012); spec unchanged.

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
