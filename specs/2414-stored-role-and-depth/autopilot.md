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
- **Phase**: milestone M1 (open the PR)
- **Next step**: `scripts/check-doc-set-complete.sh origin/main HEAD`, then push and open the M1 PR (see Handover)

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
| T001-T017 | M1 unit (u2414 milestone unit) | sonnet-5-5, high | self | implemented, reviewed, not pushed | | scoped-gate scope was the workspace (core changed); run by hand as `fmt`, `clippy -p micold-core`, `clippy --workspace --all-targets` (green after allowing 8 arguments on `create_session_in_mode`), `test -p micold-core --all-targets` and `test -p micold-daemon` (no workspace test run); mcp_stored_role 10 passed, mcp_depth_limit 17, mcp_worktree_parent_neighbourhood 14, mcp_create_session targeted tests ok; `clippy -p micold-daemon -p micold-e2e --all-targets` green at the head (e2e compiled); check-doc-set-complete.sh not yet run. Host-only failures, unrelated: core `terminal_history_store unix::the_directory_is_0700_and_the_file_0600` (setgid dir mode), daemon `git_credential` lib test, `gh_shim`, `git_credential_config`, `history_damaged`, `orchestrator` (not_hosted, ws_stateless_restart) and `structured_session a_structured_launch_forwards_subagent_text` (environment: a session-level MICOLD_* and token setup, no login shell); autospawn, client_restart_input, idle_race, spawn_fd_hygiene and version_mismatch_resolves pass with the session environment cleared | full gate, workspace test run, sandbox suite, client e2e (no UI; CI runs the rest) |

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
| Code A (M1) | 1 | origin/main...HEAD | 4345cd9db23a1a811b5c0e185444cb9ed2315b7d | b62d4bd0daf0a9e078744b7e04421d7f806eb04f:4345cd9db23a1a811b5c0e185444cb9ed2315b7d | CLEAN (6 nits, none a BLOCKER or MAJOR; declined, see below) |
| Conformance B (M1) | 1 | M1 | db2acae8d1f185b3459487dc43b72cd2764db246 | 215b32a93e1e04fdc61d39cf2e928dc8d981e836:db2acae8d1f185b3459487dc43b72cd2764db246 | CHANGES (1 MAJOR, 3 MINOR; fixed) |
| Conformance B (M1) | 2 | fix diff | ffd59b70115ed7c10251240d6361cb45cdd795f2 | 435d3c326a228b561198ef3fb2d6bc43f7ca1245:ffd59b70115ed7c10251240d6361cb45cdd795f2 | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1 | A | `Standing` derives public `Deserialize`, so storage can hold a coordinator | By design: storage is trusted and tests mint a stored coordinator this way; no daemon path creates one (`Standing::worker` is the only public constructor). Coordinator creation is M12a. |
| M1 | A | `parse_operation` silently drops `role`, `depth`, `coordinator` | FR-003 and contracts/mcp-role.md require a drop with no error. |
| M1 | A | `fill_session_standings` recomputes every project's standings at each adoption; the depth fallback is written twice | Nit, cheap at this size; left. Candidate follow-up. |
| M1 | A | The filled standing of an old session is in memory only, not persisted at once | The next save writes it; FR-007 only requires `worker` at the location's depth. Left. |
| M1 | A | A worktree placed under itself is stored as worker at depth 1, not the admitted depth | Unreachable edge with the same depth as the old derived code; left. |
| M1 | A | orchestrator-bot SKILL.md tells the bot its role is `worker` | Accurate: the limit, not the role, governs delegation this milestone (the skill says so). |

## Handover

Unit u2414 (M1) passed 150k context after the reviews. Done and committed (head `ffd59b70115ed7c10251240d6361cb45cdd795f2` plus this ledger commit): T001-T017 implemented and ticked, tdd/test-list.md and cycle-log.md, drift-M1.md, Review A (CLEAN, nits declined above), Review B round 1 (1 MAJOR fixed) and round 2 (CLEAN), gate results in the Tasks row. Not done, in order:
1. `scripts/check-doc-set-complete.sh origin/main HEAD` (docs and skill changed); fix any report.
2. Fill the Tokens rows if the tooling asks (the M1 unit rows are not written).
3. `git push -u origin HEAD` (fast-forward, never force), then `gh pr create --base main --title "feat(2414): store coordinator|worker role and depth at creation, neighbourhood reports them (#2414)"` with the milestone body of tasks/pr.md: Deliverable and Verify from `brief.py milestone`, Review A and B lines from the rows above, Local checks from the Tasks row (full gate: CI; the host-only failures listed there are expected to pass in CI), ending `Refs #2414` and the attribution line.
4. Record the PR number in the Pull requests and Milestones tables at once, verify `#2414` in title and body, return `STATUS: DONE`.
`record-verdict.sh` cannot append to this Markdown ledger (it wants YAML), so the review rows were written by hand.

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
