# Autopilot ledger — #2286 coordinator (plan for coordinator and worker roles)

- **Input**: plan the coordinator/worker role design (docs/design/orchestrator-roles-orca-analysis.md, revision in PR #2407) as ordered milestones. Spec and plan only; no tasks.md, no code, no builds. labels: enhancement, in-progress, effort:high, flow:feature
- **Kind**: feature (amends the epic's plan; no spec.md exists in this dir)
  - **Supervised**: yes
- **Effort**: high
- **Issue**: #2286
- **Worktree branch**: docs/2286_implementation-plan-for-coordinator-and-worker-roles
- **Started**: 2026-12-12
- **PR**: #2411 (docs, plan; open, not merged)
- **Phase**: plan reviewed (3 rounds), open questions decided, docs PR open
- **Next step**: orchestrator: merge the docs PR (the user chose to merge after the prose fixes, no round 4); then tasks unit for the first wave (M1a, M1b, M2, M3, M23).

## Handover

None.

## Findings (state at pause)

- Epic dir has only plan.md (86 lines: Goal, Model, gap table, M0..M7, open questions 1-5). Spec text lives in the #2286 issue body. M0 skill merged (#2287), M7 added (#2365), M1 depth design merged (#2328, sibling dir specs/2286-coordinator-m1-depth, tasks done, ledger "Next: M1"); no `max_depth`/`depth_limit` in main code yet, so M1 code is NOT built.
- Analysis (1187 lines, read from origin/docs/2404_...): 21 proposed milestones, gaps table, 26 prompt rules to move, decisions. Open-questions list in the file is stale versus the bot's scope: treat all as decided.
- Numbering: see the old-to-new mapping in plan.md (M1a..M25; M22 fencing, M23 refusal codes, M24 cross-project, M25 budgets).
- Decisions to record at top of plan.md: roles, runtime-owned list, one worktree per session, state repo (own repo, 60 s lease + epoch fence, user edits only latest memory.md/decisions.md), templates copied once, daemons invisible (orchestrator selects, 120 s reservation, target one pod per role event-driven via orchestrator, events wake coordinator promptly: design which events/batching/cost), merge rule, #2046 shared data model, opt-out new units only, state repo vs orchestrator DB precedence, operator override out of scope.
- Real modules to name (verified by ls/grep):
  - core: `crates/micold-core/src/mcp/policy.rs` (`Caller` has session, project, location, provider; `decide` pure, no role; add `role`), `mcp/errors.rs`, `mcp/tools.rs`, `mcp/jsonrpc.rs`, `session.rs` (`SessionLocation` line 442), `worktree.rs`, `worktree_parent.rs` (ParentLink, neighbourhood line 209), `depth.rs` (NEW from M1a), `daemon_config/*`, `daemon_resources.rs`, `work_order.rs`, `attention.rs`, `orchestrator/{store,registry,liveness,audit,route,record}.rs`, `kube/*` (#2046 runtime), `protocol/version.rs` (PROTOCOL_VERSION 110; bump by hand for wire changes), `protocol/messages.rs`.
  - daemon: `mcp/tools.rs` (neighbourhood line 2730, send_parent_input line 2186), `mcp/confirm.rs`, `ops.rs` (start_session line 390), `state.rs` (`DaemonState` line 120), `catalog.rs`, `supervisor.rs`/`supervision.rs` (PTY exit detection, restart policy: home for the restart ladder), `memory.rs` (cgroup sampling: input for the start gate), `idle.rs`, `hooks.rs`, `activity.rs`, `attention.rs`, `input_driver.rs` (pointer delivery), `work_orders.rs`, `git_credential.rs`, `orchestrator_link/{renew,dial,resend}.rs` (heartbeat, lease renewal), `orchestrator/{directory,hub,feed,watch,link,db/*,authz,ops}.rs` (registry of daemons, `SessionChanged`/`CatalogChanged` pushes = event source), `orchestrator/db/{registry,audit,handovers}.rs` (add coordinator/epic/unit tables).
  - scripts to retire: `scripts/autopilot/supervisor.sh` (cap: `(limit-reserve)/per_unit`, defaults 1536/1536 MiB), `runs-of-parent.sh`; skills `.claude/skills/coordinator/SKILL.md` (208 lines), `.claude/skills/autopilot-supervisor/SKILL.md` (121 lines).
  - related specs: 1857, 1945, 1727, 1734, 2046-paperclip-kagent-vision, 2061, 2126; docs `docs/user-guide/{agent-tools,daemon-configuration,orchestrator-storage,kubernetes-*}.md`; `deploy/helm`, `deploy/kind`.
  - tests: `crates/micold-daemon/tests/` (+ `mcp/` subdir, `every_test_file_is_wired.rs`), `crates/micold-e2e/tests/`, core table tests in `mcp/policy.rs`.
- Cost notes to carry: worktree ~270 MB, coordinator state repo few hundred KB, cap 3 live on 6 GiB, coordinator weight 1/3 worker (interim; parking later).
- Open points for the plan: M1a/M1b order vs depth merged design; wake-event design (which events wake, batching, cost of waking a parked coordinator) needs the #2409 doc; rollout via per-rule warn mode vs the decided scope; migration steps from prompt-level skills (shrink skill per milestone as rules move).
- Round 3 (sonnet) fixed prose only. PR #2407 checked at e77e74310: numbering matches except the M1a/M1b and M12a/M12b splits and creation moved from 21 to M12a; noted in plan.md Gap traceability. Not rebased: main (3 commits ahead) does not touch this dir, merge-tree clean, so the verdict head stays valid.

- Part 3 (2026-12-12): the user decided Q1 to Q5 (Q1 a, Q2 a, Q3, Q4 yes, Q5); recorded verbatim as plan.md Decisions item 9, open-questions section now "None", M5/M6/M7/M9/M11 and the gap table updated. No round 4 review: the user chose to merge after the prose fixes.

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Plan | 1 | design | b759d34caf1265ea886c1256156e367b0ef9e5ce | df9608054529ce4bc81784be2a0eb3293f1b0021:3e16d496b78d22696f27f169a6b85c5d305c6ca1 | CHANGES: 3 MAJOR, 3 MINOR (all fixed) |
| Plan | 2 | design | f90cc6690e4f25b7268a4465ac4f457ebef4170a | 6dc4656dd2984e8fa6bd4625cea9ed6dd45bdca5:b759d34caf1265ea886c1256156e367b0ef9e5ce | CHANGES: 1 MAJOR, 2 MINOR (fixed; test-plan wording only, no new behavior claim) |
| Plan | 3 | design | b1ea88d3c324aa0360f1be416e79b89ab2f7ec48 | c9f76ecc54a75589c722445eaf13e7e2887e4678:996e35a721c64d341e5c221ae32f6b72cd2d1233 | CHANGES: 1 MAJOR, 2 MINOR (all fixed, prose only: Layer column and test cases added to plan text, no behavior claim changed) |
| Plan | 4 | design | - | - | SKIPPED: the user chose to merge after the prose fixes (2026-12-12); decisions Q1 to Q5 recorded verbatim, no review run |

## Follow-ups (M9/M10, 2026-12-21)

- Real daemon shutdown/rollout signal instead of treating every SIGTERM exit as a rollout (`supervision.rs`).
- Daemon kill message so a stuck unit's second window kills the session (KillAndResume has no channel).
- `context_tokens` / `context_full`: the daemon gets no structured usage today; stuck detection is idle-time only.
- Units e2e has never run on kind; template-patch step not covered.
- PR2: retire `scripts/autopilot/supervisor*.sh` and the coordinator skill "Wake and recover".

## Units kind e2e: where it stands (2026-12-22, PR #2812)

Script: `scripts/e2e-kind-units.sh`, run inside the `coordinator` shard under `MICOLD_E2E_UNITS=1` (own CI shard `units`). Never green yet.

- Kill 1 (SIGKILL of the unit's `claude` in its pod): works. Respawn after about 10 s, attempt stays 1.
- Kill 2: the daemon logs show the 30 s backoff (job 157386281257: crash 2 at :13.7, new `claude` at :43). The e2e still measured about 10 s from the new `claude`'s own start (`un_claude_age`, jobs run 50982869514), so the "after the 30 s backoff" check fails. Suspect the measured process is not the respawn: `pgrep -x claude` can also match another process named claude (a sandbox wrapper or helper), or the kill hits only one of several claude processes.
- Kill 3: the unit row stays `running` attempt 1 and no `escalated` event is stored. Give-up reaches `UnitSupervisor` in-process (tests `restarts_then_a_give_up_fail_the_unit...`, `respawn_backoff_ladder.rs`), but on kind the daemon's `Failed` lifecycle may not reach `watch.rs` (CatalogChanged path added in 496d1415e): check the orchestrator log for the unit id (`un_dump` prints daemon log and `ps`).
- Gotchas found: `set -e` kills the script on a non-zero `pgrep`; a killed `claude` stays a zombie (named claude) until reaped, so skip State Z; `un_dump` and an ERR trap print the failing command; pods are found by label `micold.dev/daemon=<daemon id>`.
- Coordinator shard C7/C8/C9 flake ("c2 failed on ''") also fails on main after 2819, and makes both shards run past the timeout (cancelled): triage that first, or the units run cannot finish.
- Follow-ups already in this ledger: real shutdown signal for rollouts, daemon kill message for the stuck second window, `context_tokens`/`context_full`.
