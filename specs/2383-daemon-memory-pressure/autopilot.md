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
- **Next step**: M5a handover: continue at Handover step 1.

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

M5a in progress, unit handed over at ~100k context. Branch `fix/2383_daemon-host-6-gib-cgroup-is-oom-killed-when` is reset to origin/main (after M4 #2399 merged) with one local commit, not pushed, no PR yet. Previous PR #2399 merge SHA f685b6b7c0b0090ad9779ad3fff862b80a67b3dc.

Done (commit "feat(2383): resume plan, run record fields, WaitingForMemory lifecycle"): T028, T030, T032 ticked; T031 half.
- `crates/micold-core/src/resume.rs` (new, in lib.rs): `plan_resume(&[Session], Option<&MemorySnapshot>, oom_lost, max) -> ResumePlan`, `is_candidate`, `give_up_reason`; 9 tests pass (`scripts/build-lock.sh cargo test -p micold-core --lib resume`). Deviation: takes `&[Session]` (StoredSession fields are private), cap and threshold derived from the snapshot with the default reserve and per-unit; after an `oom_kill` admits at most one per plan (re-plan each sampler tick). Candidate = `was_running && !archived && lifecycle in {InterruptedResumable, WaitingForMemory}` (no recorded conversation means it stays Idle, shown lost).
- `Session` and `StoredSession` carry `was_running`, `resume_attempts`, `lost_to_oom` (serde default, skipped when false/0). `SessionLifecycle::WaitingForMemory` added (`start()` accepts it); `location_state.rs` and `catalog.rs::wire_lifecycle` map it like `InterruptedResumable` (the wire badge is M5b, so no client type regeneration in M5a).

Next (in order):
1. T031 daemon side: catalog setters (`set_was_running`, `set_resume_attempts`, `set_lost_to_oom`, pattern of `Catalog::set_conversation`, catalog.rs:1203). Set `was_running` where the process start succeeds (`start_session_gated`, state.rs ~8230, and supervision respawn), clear on user stop (`stop_session_gated`, state.rs:5561) and clean exit; keep on kill and on shutdown (`mark_interrupted_by_shutdown`, catalog.rs:2365). Clear `lost_to_oom` on normal end; reset `resume_attempts` per research D7 (stable for `RESTART_STABLE_AFTER` at catalog.rs ~2243/2275, clean exit, user start/stop/dismiss).
2. T033 `crates/micold-daemon/src/resume.rs`: sweep after `present_interrupted_resumable_at_startup` in server.rs:~390. Read `memory::read_last` (memory.rs:139) vs current `oom_kill` (MemoryHub snapshot, may need a direct `micold_core::memory::read`) to set `lost_to_oom`; `plan_resume`; give_up settles `Failed{reason: give_up_reason(max), attempts}`; for `start_now` bump `resume_attempts` durably before `start_session_gated(id, LaunchMode::Resume?, Additional::No)` on a blocking thread holding `hold_gate`. Durable write idea: mutate under lock, then outside the lock `catalog.pending_write()` `.write()` (local mode, `PendingWrite`) and `session_records().flush()` (stateless; the writer uses `owner_only::write` which fsyncs). For `wait`: set lifecycle `WaitingForMemory` and re-plan on every `Sampler::tick` (memory.rs:83; add a notify or call from the tick). Config switch `auto_resume_on_restart` (default on) and `resume_max_attempts` (default `MAX_RESTART_ATTEMPTS`=3) in the daemon config (`crates/micold-core/src/daemon_config/`, find how M3 added the sampler keys with grep `sample_secs`).
3. T027 + T029: re-baseline `tests/connection/version_recovery.rs:128` and `tests/idle_stop.rs:329` with `auto_resume_on_restart = false` plus a twin asserting the default; write `tests/auto_resume.rs` (register it per `every_test_file_is_wired.rs`); rewrite the doc comment at state.rs:8007 and server.rs:385 comment. Tick T027, T029, T031, T033.
4. T034b: docs/daemon.md restart paragraph rewrite and the SC-003 60 s result (cannot be measured on the 6 GiB host without risk: record it as run by the test, per the quickstart, or escalate).
5. Then: scoped gate (`mise run check`, `scripts/build-lock.sh cargo test -p micold-daemon --test auto_resume`, clippy on touched crates only; never `mise run gate`), review A (`high`) and B, PR per pr.md. Open findings: none yet. Review rounds counted: none for M5a.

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
