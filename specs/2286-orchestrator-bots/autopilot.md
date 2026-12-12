# Autopilot ledger — #2286 orchestrator-bots (plan for coordinator and worker roles)

- **Input**: plan the coordinator/worker role design (docs/design/orchestrator-roles-orca-analysis.md, revision in PR #2407) as ordered milestones. Spec and plan only; no tasks.md, no code, no builds. labels: enhancement, in-progress, effort:high, flow:feature
- **Kind**: feature (amends the epic's plan; no spec.md exists in this dir)
  - **Supervised**: yes
- **Effort**: high
- **Issue**: #2286
- **Worktree branch**: docs/2286_implementation-plan-for-coordinator-and-worker-roles
- **Started**: 2026-12-12
- **Phase**: plan written, review round 1 fixed
- **Next step**: see Handover.

## Handover

Done: plan.md written (Decisions, M0..M25, dependency table, gap traceability for all 13 Orca gaps, open questions Q1-Q5, project selection M12a/M12b with `project_not_assigned`); review rounds 1 and 2 fixed and recorded. Last commit e36f366cd (gap coverage), snapshot 0530f537048ec91e5e631de0ab08b4127f475334:e36f366cd7fc32dcc326f70e04b0fce79f55744f, not yet reviewed.
Next: (1) dispatch round 3, autopilot-reviewer, model sonnet, on the fix diff `scripts/autopilot/review-snapshot.sh diff 6dc4656dd2984e8fa6bd4625cea9ed6dd45bdca5:b759d34caf1265ea886c1256156e367b0ef9e5ce` plus the new traceability and open-questions sections; check all 13 gaps of origin/main:docs/design/orca-agent-communication.md (PR #2410 merged) are traced; (2) fix, record verdict with record-verdict.sh (args: ledger review round scope snapshot head verdict); (3) `git fetch origin`, rebase if needed, push --force-with-lease, open PR (title `docs(2286): implementation plan for coordinator and worker roles (#2286)`, body ends `Refs #2286`, no gate needed: docs only), record PR number, return DONE. PR #2407 (analysis) still open; M22 to M25 are added by this plan and should be adopted by it.
## Findings (state at pause)

- Epic dir has only plan.md (86 lines: Goal, Model, gap table, M0..M7, open questions 1-5). Spec text lives in the #2286 issue body. M0 skill merged (#2287), M7 added (#2365), M1 depth design merged (#2328, sibling dir specs/2286-orchestrator-bots-m1-depth, tasks done, ledger "Next: M1"); no `max_depth`/`depth_limit` in main code yet, so M1 code is NOT built.
- Analysis (1187 lines, read from origin/docs/2404_...): 21 proposed milestones, gaps table, 26 prompt rules to move, decisions. Open-questions list in the file is stale versus the bot's scope: treat all as decided.
- Numbering: see the old-to-new mapping in plan.md (M1a..M25; M22 fencing, M23 refusal codes, M24 cross-project, M25 budgets).
- Decisions to record at top of plan.md: roles, runtime-owned list, one worktree per session, state repo (own repo, 60 s lease + epoch fence, user edits only latest memory.md/decisions.md), templates copied once, daemons invisible (orchestrator selects, 120 s reservation, target one pod per role event-driven via orchestrator, events wake coordinator promptly: design which events/batching/cost), merge rule, #2046 shared data model, opt-out new units only, state repo vs orchestrator DB precedence, operator override out of scope.
- Real modules to name (verified by ls/grep):
  - core: `crates/micold-core/src/mcp/policy.rs` (`Caller` has session, project, location, provider; `decide` pure, no role; add `role`), `mcp/errors.rs`, `mcp/tools.rs`, `mcp/jsonrpc.rs`, `session.rs` (`SessionLocation` line 442), `worktree.rs`, `worktree_parent.rs` (ParentLink, neighbourhood line 209), `depth.rs` (NEW from M1a), `daemon_config/*`, `daemon_resources.rs`, `work_order.rs`, `attention.rs`, `orchestrator/{store,registry,liveness,audit,route,record}.rs`, `kube/*` (#2046 runtime), `protocol/version.rs` (PROTOCOL_VERSION 110; bump by hand for wire changes), `protocol/messages.rs`.
  - daemon: `mcp/tools.rs` (neighbourhood line 2730, send_parent_input line 2186), `mcp/confirm.rs`, `ops.rs` (start_session line 390), `state.rs` (`DaemonState` line 120), `catalog.rs`, `supervisor.rs`/`supervision.rs` (PTY exit detection, restart policy: home for the restart ladder), `memory.rs` (cgroup sampling: input for the start gate), `idle.rs`, `hooks.rs`, `activity.rs`, `attention.rs`, `input_driver.rs` (pointer delivery), `work_orders.rs`, `git_credential.rs`, `orchestrator_link/{renew,dial,resend}.rs` (heartbeat, lease renewal), `orchestrator/{directory,hub,feed,watch,link,db/*,authz,ops}.rs` (registry of daemons, `SessionChanged`/`CatalogChanged` pushes = event source), `orchestrator/db/{registry,audit,handovers}.rs` (add coordinator/epic/unit tables).
  - scripts to retire: `scripts/autopilot/supervisor.sh` (cap: `(limit-reserve)/per_unit`, defaults 1536/1536 MiB), `runs-of-parent.sh`; skills `.claude/skills/orchestrator-bot/SKILL.md` (208 lines), `.claude/skills/autopilot-supervisor/SKILL.md` (121 lines).
  - related specs: 1857, 1945, 1727, 1734, 2046-paperclip-kagent-vision, 2061, 2126; docs `docs/user-guide/{agent-tools,daemon-configuration,orchestrator-storage,kubernetes-*}.md`; `deploy/helm`, `deploy/kind`.
  - tests: `crates/micold-daemon/tests/` (+ `mcp/` subdir, `every_test_file_is_wired.rs`), `crates/micold-e2e/tests/`, core table tests in `mcp/policy.rs`.
- Cost notes to carry: worktree ~270 MB, coordinator state repo few hundred KB, cap 3 live on 6 GiB, coordinator weight 1/3 worker (interim; parking later).
- Open points for the plan: M1a/M1b order vs depth merged design; wake-event design (which events wake, batching, cost of waking a parked coordinator) needs the #2409 doc; rollout via per-rule warn mode vs the decided scope; migration steps from prompt-level skills (shrink skill per milestone as rules move).
- Not yet done: no review rounds, no snapshot, no PR.

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Plan | 1 | design | b759d34caf1265ea886c1256156e367b0ef9e5ce | df9608054529ce4bc81784be2a0eb3293f1b0021:3e16d496b78d22696f27f169a6b85c5d305c6ca1 | CHANGES: 3 MAJOR, 3 MINOR (all fixed) |
| Plan | 2 | design | f90cc6690e4f25b7268a4465ac4f457ebef4170a | 6dc4656dd2984e8fa6bd4625cea9ed6dd45bdca5:b759d34caf1265ea886c1256156e367b0ef9e5ce | CHANGES: 1 MAJOR, 2 MINOR (fixed; test-plan wording only, no new behavior claim) |
