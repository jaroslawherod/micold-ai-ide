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
- **Next step**: M5a PR #2408: red-CI fix (diff coverage 71% < 80%) pushed (891df923a); waiting on CI; mutants timed out at 30 min (advisory, no mutant tested).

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
| M5a | T027–T034b | full | Auto-resume after daemon restart, OOM flag (daemon side) | #2408 | in review |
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
| Review A M5a | 2 | M5a | 660b24d35f8b5f885b369b12a291f70de2bb677f | 8ce07a1b7b19fdd2c702d38e0b72927044ea588c:660b24d35f8b5f885b369b12a291f70de2bb677f | CLEAN (R1 CHANGES: 1 MAJOR fsync fixed, F2 fixed, F3/F4 MINOR declined) |
| Review B M5a | 1 | M5a | 660b24d35f8b5f885b369b12a291f70de2bb677f | 8ce07a1b7b19fdd2c702d38e0b72927044ea588c:660b24d35f8b5f885b369b12a291f70de2bb677f | CHANGES fixed (drift-M5a.md, T034b unticked; records only, F3 limit stated in PR) |
| Review A M5a | 3 | 2408 | 660b24d35f8b5f885b369b12a291f70de2bb677f | 8ce07a1b7b19fdd2c702d38e0b72927044ea588c:660b24d35f8b5f885b369b12a291f70de2bb677f | CLEAN (carried from round 2) |
| Review B M5a | 2 | 2408 | 660b24d35f8b5f885b369b12a291f70de2bb677f | 8ce07a1b7b19fdd2c702d38e0b72927044ea588c:660b24d35f8b5f885b369b12a291f70de2bb677f | CLEAN (carried; round 1 findings were records only) |
| Review A M5a | 4 | 2408 | 660b24d35f8b5f885b369b12a291f70de2bb677f | 8ce07a1b7b19fdd2c702d38e0b72927044ea588c:660b24d35f8b5f885b369b12a291f70de2bb677f | CLEAN (carried; 891df923a adds tests only, red-CI coverage fix) |
| Review B M5a | 3 | 2408 | 660b24d35f8b5f885b369b12a291f70de2bb677f | 8ce07a1b7b19fdd2c702d38e0b72927044ea588c:660b24d35f8b5f885b369b12a291f70de2bb677f | CLEAN (carried; 891df923a adds tests only, red-CI coverage fix) |
| Review A M5a | 3 | M5a | 541ee39d3c5c1576ec19ae2d547fdb1b6ee8e152 | 02f9aa3833fee57d8f21113607e6f1c5aed8c833:541ee39d3c5c1576ec19ae2d547fdb1b6ee8e152 | MINOR-ONLY (sonnet review of 660b24d35..541ee39d3, tests only; 3 MINOR test-assert gaps, declined) |
| Review B M5a | 2 | M5a | 541ee39d3c5c1576ec19ae2d547fdb1b6ee8e152 | 02f9aa3833fee57d8f21113607e6f1c5aed8c833:541ee39d3c5c1576ec19ae2d547fdb1b6ee8e152 | MINOR-ONLY (sonnet review of 660b24d35..541ee39d3, tests only; 3 MINOR test-assert gaps, declined) |
| Review A M5a | 5 | 2408 | 541ee39d3c5c1576ec19ae2d547fdb1b6ee8e152 | 02f9aa3833fee57d8f21113607e6f1c5aed8c833:541ee39d3c5c1576ec19ae2d547fdb1b6ee8e152 | MINOR-ONLY (sonnet review of 660b24d35..541ee39d3, tests only; 3 MINOR test-assert gaps, declined) |
| Review B M5a | 4 | 2408 | 541ee39d3c5c1576ec19ae2d547fdb1b6ee8e152 | 02f9aa3833fee57d8f21113607e6f1c5aed8c833:541ee39d3c5c1576ec19ae2d547fdb1b6ee8e152 | MINOR-ONLY (sonnet review of 660b24d35..541ee39d3, tests only; 3 MINOR test-assert gaps, declined) |
| Review A M5a | 4 | M5a | 6f65aae402e33f5672ffffdd4871e06b4da3a4df | 02f9aa3833fee57d8f21113607e6f1c5aed8c833:6f65aae402e33f5672ffffdd4871e06b4da3a4df | MINOR-ONLY (opus re-review of 6f65aae40, fsync split; 4 MINOR declined: save_issued durable overtaken write, per-project sync in save_with, weak durable test, no test that begin_resume_attempt takes the durable path) |
| Review B M5a | 3 | M5a | 6f65aae402e33f5672ffffdd4871e06b4da3a4df | 02f9aa3833fee57d8f21113607e6f1c5aed8c833:6f65aae402e33f5672ffffdd4871e06b4da3a4df | MINOR-ONLY (opus re-review of 6f65aae40, fsync split; 4 MINOR declined: save_issued durable overtaken write, per-project sync in save_with, weak durable test, no test that begin_resume_attempt takes the durable path) |
| Review A M5a | 6 | 2408 | 6f65aae402e33f5672ffffdd4871e06b4da3a4df | 02f9aa3833fee57d8f21113607e6f1c5aed8c833:6f65aae402e33f5672ffffdd4871e06b4da3a4df | MINOR-ONLY (opus re-review of 6f65aae40, fsync split; 4 MINOR declined: save_issued durable overtaken write, per-project sync in save_with, weak durable test, no test that begin_resume_attempt takes the durable path) |
| Review B M5a | 5 | 2408 | 6f65aae402e33f5672ffffdd4871e06b4da3a4df | 02f9aa3833fee57d8f21113607e6f1c5aed8c833:6f65aae402e33f5672ffffdd4871e06b4da3a4df | MINOR-ONLY (opus re-review of 6f65aae40, fsync split; 4 MINOR declined: save_issued durable overtaken write, per-project sync in save_with, weak durable test, no test that begin_resume_attempt takes the durable path) |

## Declined review findings

- M5a A-F3 (counter reset while Restarting) and A-F4 (sort by uuid; spec T028 says by session id): MINOR, declined. B-F3 (planner ignores overridden reserve/per-unit): known limit, state in the PR. T034b left unticked (SC-003 not measured).

- M4 review A F1 (MINOR): compare raw `current_mib`/`limit_mib` instead of `percent_used`: declined; T024 and the contract define the rule on `percent_used`, the daemon floors it. Review A F2 / B F2 (N polls): offline skip fixed; one poll per daemon row kept (few daemons).

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M5b (T035-T036b) in progress on branch `fix/2383_daemon-host-6-gib-cgroup-is-oom-killed-when`, based on origin/main 840d274d4 (M5a #2408 merged). Local `branch-start.sh` was the old rebase version and conflicted; aborted and reset to origin/main by hand (the merged script is now on main). Uncommitted work (committed in the handover commit, NOT pushed, no PR yet):

Done:
- Daemon wire: `SessionSummary.lost_to_oom`, `WireLifecycle::WaitingForMemory` (last variant), `ClientMsg::SessionDismissLostToOom`, PROTOCOL_VERSION 110 -> 111 (version.rs, schema_hash.rs, protocol_roundtrip.rs). Catalog `dismiss_lost_to_oom`, `DaemonState::dismiss_lost_to_oom`, server handler, `wire_lifecycle` maps WaitingForMemory, mcp `lifecycle_name`.
- Client API: `Session.lost_to_oom`, `Session.waiting_for_memory`, `RequestBody::DismissLostToOom` (messages.rs, classify.rs Write + name list, ws.rs, directory.rs trait + impl `dismiss_oom` send+ping). api-types.sh was run (schema + client-api.ts regenerated).
- `cargo test -p micold-daemon --test auto_resume`: 16 pass (T036 daemon tests added: dismiss, snapshot carries marker + waiting).
- Client: types.ts `lostToOom`/`waitingForMemory`, wire.ts mapping, api.ts `dismissLostToOom`, Real + mock (mock control `setSessionMemoryState`), tree.ts `SessionTreeRow.daemon`, LocationRow.tsx marker + dismiss IconAction + badge + `sessionRowLabel`, Sidebar.tsx wiring, i18n en/pl keys `session.lostToOom`, `session.waitingForMemory`, `session.lostToOom.dismiss`, new test `apps/client/tests/sidebar/lostToOom.test.tsx` (T035, written, NOT yet run).

Next:
1. `export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"` (pnpm/cargo not on PATH otherwise; try `mise exec -- pnpm ...`). In `apps/client`: typecheck, lint, then jest for `tests/sidebar` and `tests/session` (a fake OrchestratorApi elsewhere may need `dismissLostToOom`; tsc will say). `packages/protocol` typecheck/tests too.
2. T036b: user-guide text in `docs/user-guide/` (marker, dismiss, waiting badge; check which file lists the sidebar, e.g. web-client.md); CI's user-guide gate fires on feat. Mark T035, T036, T036a, T036b in tasks.md.
3. Scoped gate: `cargo fmt --check`, clippy -D warnings on micold-core and micold-daemon, targeted tests (`schema_hash`, `protocol_roundtrip`, `client_api_schema`, `client_api_vectors` in micold-core; `codex_resume` and `auto_resume` in micold-daemon; orchestrator ws tests such as `ws_drive`), `scripts/api-types.sh --check`. No `mise run gate`, one cargo at a time.
4. Reviews A (code-review high) and B (conformance, sonnet), then PR per pr.md; body says "Local gate: scoped only, full gate left to CI" and defers Playwright/e2e to CI. Check the push hook (#2428 is on main; if it still blocks, ESCALATE with HEAD and tree hash). Verdict rows A and B for scope M5b after the push, ledger-only commit.
5. Drift file `specs/2383-daemon-memory-pressure/drift-M5b.md`: protocol bump 111, ClientMsg `SessionDismissLostToOom`, client `RequestBody::DismissLostToOom`, `SessionTreeRow.daemon`, mock `setSessionMemoryState`.

## Open escalation

None. Resolved by the user: gate-ok marker for tree bc883aa97 approved, M5a pushed as #2408 (scoped gate only, CI runs the full gate). T026 earlier deferred to CI or a later visual pass.

## Follow-ups not done

- Red CI run 48999849159 (`codex_resume two_sessions_in_one_directory_never_resume_each_others_conversation`) was this PR's: the fsync added to `write_atomic` (review R1 MAJOR) slowed every catalog write, so session 1's conversation bind ran before session 2 started and bound it. Failed 10 of 10 locally, passed with the fsync removed and after the fix (3 of 3). Fix: `write_atomic` is fast again; `ProjectStore::save_durable` / `PendingWrite::write_durable` fsync only `begin_resume_attempt`'s write. No flaky issue filed: not a flake.

- Confirm on main whether `core process::tests::terminate_also_ends_a_descendant_in_its_own_process_group` and `a_child_exiting_between_the_look_and_the_reap_still_loses_its_tree` fail there too (they fail in the unit's sandbox; `process.rs` untouched by M5a). T034b (SC-003 60 s run) is still open.

- M3 review MINORs: `memory::read` returns Unavailable without `memory.current` where memory.sh falls back to MemAvailable (add a fixture row or document); the orchestrator keeps a daemon's last memory snapshot after it goes offline or is forgotten (clear it before M4's banner relies on it).

- T012a: measure the `mise run gate` peak on a 12 GiB+ host (tasks.md).
- Measure the real `mise run gate` peak RSS on a host with 12 GiB or more and replace the lower bound in `docs/development/shared-build.md` (SC-005 asks for a measured number; M2 has a lower bound only).

## Plan decisions (unit plan)

- Resume counter reset (deferred item): persisted `resume_attempts`, reset on RESTART_STABLE_AFTER uptime, clean exit or user action; never on daemon restart; exactly 3 launches (research D7).
- Daemon, not orchestrator, owns resume, run record fields and OOM flag; spec Part D, FR-010, FR-011 amended (plan Complexity Tracking).
- Memory state served over the daemon wire protocol, not the orchestrator ops listener (research D8).
- Tasks unit: US4 split into M5a (daemon) and M5b (client) because 11 tasks and wire, persistence and client changes exceed one PR; M3 and M5b each regenerate client types. M1/M2/M3/M6 touch no user-guide path (docs-not-needed label); M4 and M5b carry guide tasks.
- Reverses 010 FR-006b behind `auto_resume_on_restart` (default on); existing tests listed in plan.md.
