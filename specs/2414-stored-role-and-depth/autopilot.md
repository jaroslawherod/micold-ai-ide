# Autopilot ledger — #2414 stored-role-and-depth

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2414, "M1b: stored role and depth (coordinator|worker) (#2286)". labels: none. The orchestrator (bot-2341, unit u2414) chose the feature flow as the recommended flow because the run is supervised.
- **Kind**: feature
- **Effort**: default
- **Model**: opus, effort high; subagents opus (round 1 reviews), sonnet (re-reviews); flow confirmed; checked against the diff no (spec unit, no code)
- **Supervised**: yes
- **Issue**: #2414
- **Worktree branch**: feat/2414_m1b-stored-role-and-depth-coordinator-worker-2286
- **Started**: 2026-12-16
- **Phase**: milestone M1 (verify)
- **Next step**: M1 scoped gate and reviews A and B, then PR

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2641 | Design | merged | b867c63d169492b640440c3daace81885db18948 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001-T017 | full | Daemon stores a coordinator or worker role and a depth at creation (always worker for now), `neighbourhood` reports the stored values, `Role::of` removed from code, tool descriptions, user guide and skill. Starts from main after PR #2605 merges. | none yet | in progress |

## Tasks

| Task | Assignee (unit, session) | Model, effort | Executes | State | PR | Gates run | Gates excluded |
|---|---|---|---|---|---|---|---|
| T001-T017 | M1 unit (u2414 milestone unit) | sonnet-5-5, high | self | running | | scoped-gate.sh (fmt, clippy, tests of micold-core and micold-daemon); targeted tests mcp_stored_role, mcp_depth_limit, mcp_worktree_parent_neighbourhood, tokens mcp_depth; scripts/check-doc-set-complete.sh for docs | full gate, workspace test run, sandbox suite, client e2e (no UI; CI runs the rest) |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| 1 | clarify | FR-004: role of user-created sessions and worktrees | worker | agent-resolved | specs/2286-orchestrator-bots/plan.md#Decisions, M3, M12a |
| 2 | clarify | FR-007: role of records stored before this feature | worker | agent-resolved | specs/2286-orchestrator-bots/plan.md#Rollout and migration |
| 3 | plan | Design: role-only `worktree_roles` map for link-less worktrees (not a link to `default`); `Standing` type with a worker-only constructor; builds on #2605 | agent-resolved | research.md R3, R4 |
| 4 | tasks | One milestone for US1-US3: T002 removes `Role::of`, which the report uses, so the stories cannot ship apart without a red main | agent-resolved | tasks.md, Implementation Strategy |
| 5 | implement | tdd/test-list.md was written late (after the core batch); behaviors batched per source file, not one cycle each | accepted deviation | agent-resolved | tdd/cycle-log.md |
| 6 | implement | `Session.standing` is `Option<Standing>`; the catalog fills a missing one at load (worker, depth of location) | agent-resolved | catalog.rs `fill_session_standings` |
| 7 | implement | T008: standings exposed by `standings`/`standing_of` beside `ParentView`, not on it; `caller_standing` is a daemon method | agent-resolved (deviation from T008 wording) | worktree_parent.rs, mcp/tools.rs |
| 8 | implement | `neighbourhood` session rows carry depth and role; `list_sessions` rows do not | agent-resolved | contracts/mcp-role.md |
| 9 | implement | plan D6 was wrong: `parse_operation` rejects unknown arguments. Added behavior U13 and a `STANDING_ARGUMENTS` drop-list (role, depth, coordinator) so FR-003 holds | agent-resolved | core mcp/tools.rs, tdd/cycle-log.md |
| 10 | implement | The unknown-worktree `neighbourhood` answer now carries `session` too | agent-resolved | mcp_stored_role.rs |
| 11 | implement | No difference from #2605 found when merging origin/main | agent-resolved | 71d578242 |
| 12 | implement | `git_credential::tests::get_without_a_file_prints_nothing_and_exits_zero` fails on this host (environment token); unrelated, not fixed | noted | daemon lib tests |
| 13 | implement | e2e `tokens/mcp_depth` only compile-checked (needs a cluster) | noted | workspace check |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | f4f4824bde6b0c12f0d7c3b9ad84ab78617b67df | a513491217be4fbc6f0c2a586309b78fd26e4514:f4f4824bde6b0c12f0d7c3b9ad84ab78617b67df | CHANGES (3 MAJOR, 2 MINOR; fixed) |
| Spec | 2 | spec.md | 78ddbc34fee06480c6429ef60b530d9b6f7c2195 | f6ce033e55d09b7e00d3ef2920e47054ac887935:7e721fa909c018c14e7a0386c0fc77406a75497f | CLEAN |
| Plan | 1 | plan.md, research.md, data-model.md, contracts/, quickstart.md | 38742bf1ca8b2fe00e0ea5ba932db1b197e90f49 | 6caccc489310e2c9e7aba0d4991f7f27e91b62bc:38742bf1ca8b2fe00e0ea5ba932db1b197e90f49 | CHANGES (2 MAJOR, 2 MINOR; fixed) |
| Plan | 2 | fix diff | 364f8fda73624c5d77b528be06c9eed564140790 | 5cad35148d44589934da8fb4e46864178500fbaa:364f8fda73624c5d77b528be06c9eed564140790 | CLEAN |
| Tasks | 1 | design | 8618054839e0cc8adb269067a9a81c9eae99b028 | 84ccb81595abf54175d2a1929bccf5e43be11792:65d4e080a2b682894798d38fa4f942a73a1d0ca2 | CLEAN (3 MINOR; fixed) |
| Spec | 2 | design | 78ddbc34fee06480c6429ef60b530d9b6f7c2195 | f6ce033e55d09b7e00d3ef2920e47054ac887935:7e721fa909c018c14e7a0386c0fc77406a75497f | CLEAN |
| Plan | 2 | design | 364f8fda73624c5d77b528be06c9eed564140790 | 5cad35148d44589934da8fb4e46864178500fbaa:364f8fda73624c5d77b528be06c9eed564140790 | CLEAN |
| Spec | 3 | design | aaabe753f4e3bee4a9543b06204aa461d9803fbe | cd39b3b8ca7e796e370550dbf956f23ae05ce842:aaabe753f4e3bee4a9543b06204aa461d9803fbe | CLEAN (carried from round 2: artifacts unchanged) |
| Plan | 3 | design | aaabe753f4e3bee4a9543b06204aa461d9803fbe | cd39b3b8ca7e796e370550dbf956f23ae05ce842:aaabe753f4e3bee4a9543b06204aa461d9803fbe | CLEAN (carried from round 2: artifacts unchanged) |
| Tasks | 2 | design | aaabe753f4e3bee4a9543b06204aa461d9803fbe | cd39b3b8ca7e796e370550dbf956f23ae05ce842:aaabe753f4e3bee4a9543b06204aa461d9803fbe | CLEAN (carried from round 1: artifacts unchanged) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Tokens

| Phase | Kind | Unit | Model | Effort | Executes | Input | Cache read | Cache write | Output | Cost eq | Wall s | Tool calls | Rebuilds | Review rounds |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| spec | unit | orchestrator | opus-5-5 | high | self | 14 | 294297 | 41789 | 2530 | 125672 | 36 | 7 | 0 | - |
| spec | unit | Review spec 2414 round 1 [a0f6d6] | opus-5-5 | high | unit | 18 | 313558 | 48989 | 5734 | 121280 | 54 | 10 | 0 | - |
| spec | unit | Spec 2414 [a8f74c] | sonnet-5-5 | high | unit | 66 | 1410868 | 219278 | 22614 | 528320 | 339 | 38 | 3 | - |
| spec | unit | Review spec 2414 round 2 [ad76c3] | sonnet-5-5 | high | unit | 4 | 26030 | 41031 | 1512 | 61456 | 12 | 3 | 0 | - |
| spec | total | run | - | - | - | 102 | 2044753 | 351087 | 32390 | 836728 | 441 | 58 | 3 | 2 |
| spec | model | model:opus-5-5 | opus-5-5 | - | - | 32 | 607855 | 90778 | 8264 | 246952 | 90 | 17 | 0 | - |
| spec | model | model:sonnet-5-5 | sonnet-5-5 | - | - | 70 | 1436898 | 260309 | 24126 | 589776 | 351 | 41 | 3 | - |

## Follow-ups not done

None.
