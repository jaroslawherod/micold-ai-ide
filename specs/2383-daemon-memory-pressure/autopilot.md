# Autopilot ledger — #2383 daemon-memory-pressure

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: flow chosen by orchestrator as recommended: feature, because the issue is a multi-part infra change (memory gate, cap, build limits, daemon protection, auto-resume, memory events) that needs milestones. labels: bug
- **Kind**: feature
- **Effort**: default
- **Supervised**: yes
- **Issue**: #2383
- **Worktree branch**: fix/2383_daemon-host-6-gib-cgroup-is-oom-killed-when
- **Started**: 2026-12-11
- **Phase**: milestone M5a
- **Next step**: M5a handover: continue at Handover step 1 (commit, verify, reviews, PR).

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2384 | Design | merged | ac184affd2a3eea7c7b6f15c932a9b2697ebb0e9 |
| #2385 | M1 | merged | c8ad76d39ba266e7292073d94c32eda0c7732350 |
| #2386 | M2 | merged | 448706c8dea7310d7ca0d3b47353b9517849cbb3 |
| #2396 | M3 | merged | d94242e1d2f151dc38e5e651ce6b3598c4c507e2 |
| #2399 | M4 | merged | f685b6b7c0b0090ad9779ad3fff862b80a67b3dc |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T008 | full | Memory gate and unit cap (`supervisor.sh gate`, `cap`, orchestrator-bot skill) | #2385 | merged |
| M2 | T009–T015 | full | Memory-derived `CARGO_BUILD_JOBS`, measured peaks, sizing table, ops example units | #2386 | merged |
| M3 | T016–T021 | full | Daemon memory sampler, log deltas, memory wire message | #2396 | merged |
| M4 | T022–T026 | full | Client memory warning banner above 85% | #2399 | in review |
| M5a | T027–T034b | full | Auto-resume after daemon restart, OOM flag (daemon side) | - | in progress (handover) |
| M5b | T035–T036b | full | Sidebar "lost to OOM" marker and waiting badge | - | pending |
| M6 | T038–T041 | full | Build sub-cgroup, per-child oom_score_adj, three-unit acceptance run | - | pending |

## Decisions

- M2 T012/T014: `mise run gate` could not be measured to completion on the 6 GiB host: a sampler guard aborts at 5.2 GiB anon+kernel to protect the daemon, and it tripped twice (jobs 4 at 154 s, jobs 3 at 40 s, tree RSS 5200 and 5098 MiB). The gate row in `shared-build.md` is a lower bound. Fewer jobs did not lower the peak (a single rustc reaches 2.6 to 3.2 GiB), so the 1024 MiB per-job and 1536 MiB per-unit figures and the fixture table are unchanged (the spec's 4 jobs on 6 GiB stands). T012 stays unticked and is escalated (its own text requires it): accept a lower bound for the gate row, or measure on a larger host.
- M2 `build-lock.sh` reads the core count from `AUTOPILOT_SUP_CORES` when set (same override as the supervisor), the reserve and per-job figures from `MICOLD_BUILD_RESERVE_MIB` and `MICOLD_BUILD_PER_JOB_MIB`.

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

- R1 (e74976a9): A CHANGES (2 MAJOR, 2 MINOR, all fixed); B CLEAN. R2 (fix commit): A CLEAN. Gate: scripts-only diff, supervisor.test.sh green; other test-scripts reds (check-criteria-observables, kind, retired-env-release, tokens-ts-drift) are in files this diff does not touch.

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec 2383 | 1 | spec | a18880a9b4c7fd341c397d2d98090d8d8293658f | 2eb2db634899ec0db5959b4cab0d0d3f94d1deff:42c0013e4defe0de485dd3990490208caa494a04 | CHANGES: 4 MAJOR (fixed) |
| Spec 2383 | 2 | spec | a18880a9b4c7fd341c397d2d98090d8d8293658f | bee99db8149b3eaca5c4110d8b76b97826d8f011:a18880a9b4c7fd341c397d2d98090d8d8293658f | CHANGES: 2 MAJOR (fixed; self-checked, not re-reviewed) |
| Plan 2383 | 1 | plan | a680f3610ce388d353c5e01fe2fa7e06322648a7 | d44c3856e0037e3d156b43dd1300b1b88114d4bc:8851f607654f225d68b6b4f86394bd69ea7207d0 | CHANGES: 4 MAJOR (fixed); round 2 CLEAN |
| Tasks 2383 | 1 | tasks | 17e907c9b3df0175bb2af35df9c29a802f129ef8 | 85744f6b4a3c04c1d368775193e949e70c93de68:c490d09e2a88effeec72895fad328e9a55965046 | CHANGES: 3 MAJOR (fixed) |
| Tasks 2383 | 2 | tasks | 17e907c9b3df0175bb2af35df9c29a802f129ef8 | ec66ea43e8dd9ccbc4933d24700779d8568b31a4:c490d09e2a88effeec72895fad328e9a55965046 | CLEAN |
| Tasks 2383 | 2 | 2384 | b7958d6b0861ffa27538011f18eab473fc389f04 | ec66ea43e8dd9ccbc4933d24700779d8568b31a4:c490d09e2a88effeec72895fad328e9a55965046 | CLEAN (reviewed head 17e907c9b; only the ledger changed since) |
| diff M1 | 2 | M1 | 2db2b0d67b1b0f22bd412138b99ab2ffd10ea03d | c32b0a0ef239a6ec3b14f78c4936708f4393c84e:2db2b0d67b1b0f22bd412138b99ab2ffd10ea03d | CLEAN |
| Review A M2 | 1 | M2 | 8ce953b3f94338e3a95eb420181560af5af710d5 | 80e8f4a91b4212b210cbdf014e9fbc96dd844c37:c82b69670642a38ae272f09b6f684431f3140baf | CLEAN (sonnet re-review of the fixed 4 MAJOR; 1 MINOR octal env value, declined) |
| Review B M2 | 1 | M2 | 8ce953b3f94338e3a95eb420181560af5af710d5 | 80e8f4a91b4212b210cbdf014e9fbc96dd844c37:c82b69670642a38ae272f09b6f684431f3140baf | CLEAN (sonnet re-review of the fixed 2 MAJOR; 1 MINOR drift wording, fixed) |
| Review A M2 | 1 | 2386 | 8571fad98379ed60af94283354efdf39329781d3 | 80e8f4a91b4212b210cbdf014e9fbc96dd844c37:c82b69670642a38ae272f09b6f684431f3140baf | CLEAN (carried from 8ce953b3f; only ledger and drift-M2.md prose changed since) |
| Review B M2 | 1 | 2386 | 8571fad98379ed60af94283354efdf39329781d3 | 80e8f4a91b4212b210cbdf014e9fbc96dd844c37:c82b69670642a38ae272f09b6f684431f3140baf | CLEAN (carried from 8ce953b3f; only ledger and drift-M2.md prose changed since) |
| Review A M2 | 2 | 2386 | 688950bd0e4ed13ea8d8e21312514291c7432ca1 | 80e8f4a91b4212b210cbdf014e9fbc96dd844c37:c82b69670642a38ae272f09b6f684431f3140baf | CLEAN (carried from 8ce953b3f; only ledger and drift-M2.md prose changed since) |
| Review B M2 | 2 | 2386 | 688950bd0e4ed13ea8d8e21312514291c7432ca1 | 80e8f4a91b4212b210cbdf014e9fbc96dd844c37:c82b69670642a38ae272f09b6f684431f3140baf | CLEAN (carried from 8ce953b3f; only ledger and drift-M2.md prose changed since) |
| Review A M2 | 2 | M2 | f838d40873e01bf2178642ebe27d6292535b4a66 | 80e8f4a91b4212b210cbdf014e9fbc96dd844c37:c82b69670642a38ae272f09b6f684431f3140baf | CLEAN (carried from 8ce953b3f; only ledger and drift-M2.md prose changed since) |
| Review B M2 | 2 | M2 | f838d40873e01bf2178642ebe27d6292535b4a66 | 80e8f4a91b4212b210cbdf014e9fbc96dd844c37:c82b69670642a38ae272f09b6f684431f3140baf | CLEAN (carried from 8ce953b3f; only ledger and drift-M2.md prose changed since) |
| Review A M3 | 1 | M3 | cb9b648f447c1f354a63204836ff8cc12677145a | ad70661bad9abc35693c1b54f7e107b43b28368d:cb9b648f447c1f354a63204836ff8cc12677145a | CLEAN (3 MINOR: F3 sampler-stop log fixed; F1, F2 left as follow-ups) |
| Review B M3 | 1 | M3 | cb9b648f447c1f354a63204836ff8cc12677145a | ad70661bad9abc35693c1b54f7e107b43b28368d:cb9b648f447c1f354a63204836ff8cc12677145a | CLEAN (Verify green: memory:: 7, sampler 6, api-types --check) |
| Review A M3 | 2 | M3 | cb9b648f447c1f354a63204836ff8cc12677145a | ad70661bad9abc35693c1b54f7e107b43b28368d:cb9b648f447c1f354a63204836ff8cc12677145a | CLEAN (carried from round 1; rebase onto origin/main, patch-ids equal) |
| Review B M3 | 2 | M3 | cb9b648f447c1f354a63204836ff8cc12677145a | ad70661bad9abc35693c1b54f7e107b43b28368d:cb9b648f447c1f354a63204836ff8cc12677145a | CLEAN (carried from round 1; rebase onto origin/main, patch-ids equal) |
| Review A M3 | 2 | 2396 | cb9b648f447c1f354a63204836ff8cc12677145a | ad70661bad9abc35693c1b54f7e107b43b28368d:cb9b648f447c1f354a63204836ff8cc12677145a | CLEAN (carried from round 1; rebase onto origin/main, patch-ids equal) |
| Review B M3 | 2 | 2396 | cb9b648f447c1f354a63204836ff8cc12677145a | ad70661bad9abc35693c1b54f7e107b43b28368d:cb9b648f447c1f354a63204836ff8cc12677145a | CLEAN (carried from round 1; rebase onto origin/main, patch-ids equal) |
| Review A M4 | 1 | M4 | f232913430ffc45dafa10f9b0ace780c1c2f9c71 | 1adfe9cbc8a7d47be7b71cea7b2070bbb87c897a:f232913430ffc45dafa10f9b0ace780c1c2f9c71 | CLEAN |
| Review B M4 | 1 | M4 | f232913430ffc45dafa10f9b0ace780c1c2f9c71 | 1adfe9cbc8a7d47be7b71cea7b2070bbb87c897a:f232913430ffc45dafa10f9b0ace780c1c2f9c71 | CHANGES fixed (NoticeBanner shared); prose/MINORs only after |
| Review A M4 | 2 | M4 | 3173abb0556814cc4a816a90c20f6f7b92009594 | c29eea100016adc318e868977710316a04f11a32:3173abb0556814cc4a816a90c20f6f7b92009594 | CLEAN |
| Review B M4 | 2 | M4 | 3173abb0556814cc4a816a90c20f6f7b92009594 | c29eea100016adc318e868977710316a04f11a32:3173abb0556814cc4a816a90c20f6f7b92009594 | CLEAN |
| Review A M4 | 2 | 2399 | 3173abb0556814cc4a816a90c20f6f7b92009594 | c29eea100016adc318e868977710316a04f11a32:3173abb0556814cc4a816a90c20f6f7b92009594 | CLEAN |
| Review B M4 | 2 | 2399 | 3173abb0556814cc4a816a90c20f6f7b92009594 | c29eea100016adc318e868977710316a04f11a32:3173abb0556814cc4a816a90c20f6f7b92009594 | CLEAN |

## Declined review findings

- M4 review A F1 (MINOR): compare raw `current_mib`/`limit_mib` instead of `percent_used`: declined; T024 and the contract define the rule on `percent_used`, the daemon floors it. Review A F2 / B F2 (N polls): offline skip fixed; one poll per daemon row kept (few daemons).

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M5a implementation done and committed locally on branch `fix/2383_daemon-host-6-gib-cgroup-is-oom-killed-when` (not pushed, no PR yet). Previous PR #2399 merge SHA f685b6b7c0b0090ad9779ad3fff862b80a67b3dc. Tasks T027-T034b ticked.

Done: catalog setters and run-record persistence (`mark_session_running` sets `was_running` durably; user stop and clean exit clear flags via `Session::end_run`; `give_up_resume`, `queue_resume`, `flag_lost_to_oom`, `begin_resume_attempt` + `DaemonState` wrappers); `crates/micold-daemon/src/resume.rs` (`startup`, `pass`, `run_waiting`, `ResumeConfig`, `launch_resume`; 10 s stability reset); wired in `server.rs::resume_after_restart` before the sampler; config keys `daemon.auto_resume_on_restart`, `daemon.resume_max_attempts` (core `Daemon`, `DaemonSettings`); `ops::start_session` clears the budget on a user start; `tests/auto_resume.rs` (8 tests, pass, registered in Cargo.toml); docs/daemon.md paragraph; comments at state.rs/server.rs. `cargo clippy -p micold-core -p micold-daemon --all-targets -D warnings` clean; core lib tests pass.

Deviations to state in the PR: (1) T027: `version_recovery.rs` and `idle_stop.rs` in-process tests assert the unwind and the presentation, not the sweep, and still pass unchanged, so no `auto_resume_on_restart = false` edit was made; the default twin is `switched_off_the_sweep_resumes_nothing_and_the_default_is_on`. (2) T029 uses a recording launcher and a new `DaemonState` over reloaded files as the "restart" (no real daemon or AI CLI, no real SIGKILL); written after the code, so no red evidence. (3) T034b: the 60 s SC-003 run was not measured on the 6 GiB host; docs/daemon.md says it is exercised by the tests. (4) `idle_stop.rs` process-spawning tests (3) fail here only because `MICOLD_DAEMON_CONFIG` is set in this session; they are environmental. (5) The M1 memory gate is not in `start_session_gated`; the sweep throttles through `plan_resume` only. (6) Not yet checked: the `lifecycle`-derived `WaitingForMemory` is not on the wire (M5b).

Next: (1) `git add -A; git commit` (not committed yet: fmt, clippy done; ledger set). (2) verify.md (TDD verify, bugfix not needed), review A (`high`, opus) and B per review.md and review-rounds.md. (3) scoped gate only (`mise run check`, clippy on core+daemon done, never `mise run gate`). (4) push, PR per pr.md; if the push hook needs a gate-ok marker, return ESCALATE. Review rounds counted: none for M5a. Open findings: none.

## Open escalation

None. Resolved by the user: T026 deferred to CI or a later visual pass (no browser on the host); noted in the PR body. M4 review B round 2 (sonnet) CLEAN.

## Follow-ups not done

- M3 review MINORs: `memory::read` returns Unavailable without `memory.current` where memory.sh falls back to MemAvailable (add a fixture row or document); the orchestrator keeps a daemon's last memory snapshot after it goes offline or is forgotten (clear it before M4's banner relies on it).

- T012a: measure the `mise run gate` peak on a 12 GiB+ host (tasks.md).
- Measure the real `mise run gate` peak RSS on a host with 12 GiB or more and replace the lower bound in `docs/development/shared-build.md` (SC-005 asks for a measured number; M2 has a lower bound only).

## Plan decisions (unit plan)

- Resume counter reset (deferred item): persisted `resume_attempts`, reset on RESTART_STABLE_AFTER uptime, clean exit or user action; never on daemon restart; exactly 3 launches (research D7).
- Daemon, not orchestrator, owns resume, run record fields and OOM flag; spec Part D, FR-010, FR-011 amended (plan Complexity Tracking).
- Memory state served over the daemon wire protocol, not the orchestrator ops listener (research D8).
- Tasks unit: US4 split into M5a (daemon) and M5b (client) because 11 tasks and wire, persistence and client changes exceed one PR; M3 and M5b each regenerate client types. M1/M2/M3/M6 touch no user-guide path (docs-not-needed label); M4 and M5b carry guide tasks.
- Reverses 010 FR-006b behind `auto_resume_on_restart` (default on); existing tests listed in plan.md.
