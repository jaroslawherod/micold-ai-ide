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

## Units kind e2e: where it stands (2026-12-23, PR #2844)

Script: `scripts/e2e-kind-units.sh`, step A runs inside the `coordinator` shard (`"units": "1"` in `scripts/ci-kube-shards.json`). B (stuck) and C (cleanup refusals) are not wired.

- The kind CLI has no conversation to resume, so one kill makes the daemon's ladder run for real: resume after 10 s, after 30 s, give-up (daemon log, checked by timestamp in the script).
- **Fixed in #2844:** the orchestrator read a daemon's sessions through the feed's watches (`watch.rs`), which ran only while a client was subscribed, so the ladder and `escalated` did nothing on an unattended orchestrator. `keep_units_watched` (directory.rs) now keeps a watch on every live unit's daemon; the e2e subscribes nobody.
- **Fixed in #2844:** a unit row made by `create_session` had no `session_id`, and `UnitSupervisor` matches on it; `record_unit` now stores the session's id.
- The daemon applies the give-up when the third crash's deferred respawn is due (~30 s later), not at the crash.
- Follow-ups already in this ledger: real shutdown signal for rollouts, daemon kill message for the stuck second window, `context_tokens`/`context_full`.

## Retiring the script supervisor: what the runtime covers (2026-12-23)

Checked against `scripts/autopilot/supervisor*.sh` and the coordinator skill's *Recover*, *Route questions*, *Watcher* and "Wake and recover". Nothing was deleted: the table says why.

| Script supervisor does | Built replacement | Covered |
|---|---|---|
| Restart a dead run, cap, escalate (`recover` restart rung, dead-cap) | Daemon ladder, backoff 10/30/90/270/600 s, 3-failure breaker, one `escalated` event (kind e2e step A) | yes |
| Watch run status and wake on a change (`supervisor-watch.sh`) | Watches on every live unit's daemon, `stuck`/`escalated` events to the inbox | yes |
| Nudge a stalled run (`nudge`) | `stuck` event after `stuck_after`; no nudge sent | event only |
| Interrupt and resume a stuck run (`interrupt-resume`) | Second silent window: the orchestrator stops the session and starts it again at the ladder's backoff (PR #2875; in-process e2e) | yes |
| Context cap: `/clear` then resume (`clear-resume`) | `context_full` event from the daemon's structured usage (PR #2875); no `/clear` and resume is sent | event only |
| Route a run's questions up, answers down (`supervisor-route.sh`) | Coordinator question inbox (`messages`); the skill's script-mode rows (`R<n>.Q<k>`, banners, `AskUserQuestion`) are not replaced | partly |
| Queue, touches, overlap, retry, owner (`supervisor.sh`, ledger) | Runtime task queue and `start_task` (M5, #2778) when the tool list has them; script mode has no other source | partly |
| Close-out report, follow-ups, `safe-to-remove.sh`, `runs-of-parent.sh` | M10 cleanup/reset covers one unit's removal; the report, follow-up ledger and auto-remove rows have none | **no** |

Update 2026-12-23 (PR #2875 merged): `context_full` and the stuck stop and restart are built. Retiring the scripts is **decided as a follow-up for the M20 and M5 work (coordinator, 2026-12-23), not part of M9 and M10**. Still without a replacement: question routing for script-mode rows (`supervisor-route.sh`, `R<n>.Q<k>` rows), queue/touches/overlap/retry/owner/ledger (M5 runtime queue tools), the close-out report, follow-up, `safe-to-remove.sh` and `runs-of-parent.sh`, `/clear` and resume on `context_full`, and the skill's script-mode text (M20). Delete `supervisor-recover.sh` and `supervisor-watch.sh` only together with that rewrite: the skill and `supervisor.sh` still call them.

Before that update: a deletion would strand script mode ("supervise these issues") and the close-out report. To retire the scripts: build `context_full` (structured usage), the stuck second-window kill, and the skill rewrite that makes runtime mode the only one (M20), then delete.

