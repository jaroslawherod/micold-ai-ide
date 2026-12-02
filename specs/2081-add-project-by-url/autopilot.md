# Autopilot ledger — #2081 add-project-by-url

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: "make it possible that I will simply pass the repository url at github and that will be automatically cloned by orchiestrator or daemon" (labels: enhancement, flow:feature, in-progress)
- **Kind**: feature
- **Effort**: default (user asked low effort, 2-3 milestones)
- **Supervised**: no
- **Issue**: #2081
- **Worktree branch**: claude/project-thread-3tweic
- **Started**: 2026-12-02
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2083 | Design | merged | e242951eb |
| #2088 | M1 | merged | e42259260 |
| #2090 | M2 | merged | 748b618b4 |
| #CLOSE | Close | open (draft) | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T019 | full | daemon, wire and API clone by URL | #2088 | merged |
| M2 | T020–T026 | full | web client, translations, user guide | #2090 | merged |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec | 1 | spec.md | 165f84b12 | 080793ce:5d0292a7 | CHANGES: 6 findings, all applied (F1-F6, coordinator decisions); round 1 fixes applied |
| Plan | 1 | plan.md, research.md, data-model.md, contracts | f3398dab6 | - | CHANGES: 5 findings, all applied |
| Spec | 2 | fix diff | 3d71f2627 | - | CHANGES (wording only), applied; approved after these fixes |
| Tasks | 1 | tasks.md | 9b46333ee | - | CHANGES: 6 findings (F1-F6), all applied |
| Diff A | 2 | 907b109..51f909c | 51f909c | - | APPROVE (sonnet); nit: insteadOf test near-vacuous, follow-up |
| Plan | 2 | plan wording fixes | c26281525 | - | APPROVE after wording fixes |
| Review A (M1 diff) | 1 | e242951eb..907b109 | 907b109 | - | CHANGES: 2 major, 3 minor, 1 test gap; all applied with tests |
| Review A (M2 diff) | 1 | e42259260..748b618b4 | - | - | APPROVE (fresh opus reviewer, 4 minors; follow-ups 1-4 fixed in close) |
| Close diff | 1 | 748b618b4..HEAD | - | - | SELF-REVIEW only: close unit had no Agent tool; orchestrator must dispatch a fresh-context reviewer, and run speckit-tdd-verify/converge (not run in cloud) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M2 | handover follow-up 5 | Forget dialog of a ready URL-added project should say the clone is deleted (wire field) | False premise: `project_clone::run` drops the ledger entry on success (project_clone.rs:384-385), so `project_clone::forget` finds no entry and a ready clone's files stay, as the dialog says. No wire field needed. |

## Handover

None.

## Open escalation

None. <or, one question:>

```
- **Category**: <number and name from rules/escalation.md>
- **Question**: <one sentence>
- **Options**:
  1. <label> (Recommended) — <description>
  2. <label> — <description>
- **Recommended**: <label> — <reason>
- **Evidence**: <paths, commands, results>
- **Banner**: sent <date>
```

<A batch: `### Q1`, `### Q2`... each holding Question, Options, Recommended and Evidence; Category and
Banner stay above them. `scripts/autopilot/run-status.sh` reads these fields.>

## Follow-ups not done

- M2: T026 browser e2e (`mise run client-e2e`, three browsers) not run in cloud: no mise, no Playwright browsers; Jest component tests cover the dialog and rows.
- M1: strengthen `a_github_clone_ignores_the_user_and_system_git_config` (repo_clone.rs) with a GIT_CONFIG_GLOBAL insteadOf fixture.


<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>

## Handover (2026-12-02)

Design PR #2083 squash-merged as e242951eb (jaro approved on a decision card). Branch claude/project-thread-v3xuxa has main merged in. Next: milestone M1 (T001-T019, daemon/wire/API, tier full) in a fresh thread via `/speckit-autopilot resume`. Cloud: units lack the Agent tool, so the orchestrator dispatches reviewers; skip branch-start.sh, never rebase/force-push; squash-merge via `gh api` after jaro's card. Open minors from tasks review round 2: kill_mid_clone_leaves_no_partial owned by both T013 and T017 (keep one); CloneInfo vs CloneStateWire type name (pick one).
- M1 gate (cloud, scripts/gate.sh without nextest; cargo test --workspace instead): fmt and clippy clean; test failures only root/environment ones unrelated to #2081: micold-core settings_refuses_save_over_failed_read, settings_write_is_logged, worktree_leftovers (2), daemon settings_service_write_refuses_failed_read, mutation_semantics::worktree_delete_blocked_by_an_unremovable_path (permission bits as root), session_extras a_signed_commit_succeeds_with_the_delivered_key (signing env), scripts/tests container-runtime and local-stack-kind (no runtime).

## Handover (2026-12-02, after M1)

M1 PR #2088 squash-merged as e42259260 (jaro approved on a card). Branch claude/project-thread-30eadb has main merged in. Next: milestone M2 (T020–T026: web client, translations, user guide; tier full) in a fresh thread via `/speckit-autopilot resume`, then close. Cloud: units lack Agent, orchestrator dispatches reviewers; never rebase/force-push; squash via gh api after jaro's card. Web diff coverage gate (80%) applies to packages/ and apps/ changes: test the mock too. structured_session::an_exit_mid_turn_ends_the_turn_with_a_note flaked once in CI (unrelated).

## Handover (2026-12-02, after M2)

M2 PR #2090 (T020-T025) approved by a fresh-context reviewer (opus, round 1, APPROVE, 4 minors) and merged on jaro's card. Real-stack e2e needed the path radio picked first (fixed). T026 three-browser visual pass not done in cloud (CI's three-browser e2e green). Next: close unit in a fresh thread via `/speckit-autopilot resume`. Follow-ups for close: (1) alias CloneReason/ProjectClone in packages/protocol/src/types.ts to generated client-api.ts types; (2) test unknown clone reason fallback in Sidebar.tsx; (3) Retry failure text should clear when clone state leaves `failed`; (4) projects.test.tsx Polish test should reset locale; (5) Forget dialog for a URL-added ready project says no files are removed though the daemon deletes the clone (needs a wire field).

## Handover (2026-12-02, close)

Close unit (cloud, no Agent tool): fixed M2 follow-ups 1-4 (CloneReason/ProjectClone alias the generated wire types; Retry refusal clears when the clone leaves `failed`; test for an unknown reason's fallback; locale reset after each projects test). Follow-up 5 declined (see Declined review findings). Not run in cloud: speckit-tdd-verify, speckit-converge, plan-drift, fresh-context review: the orchestrator must dispatch them on the close PR. Jest tests/projects 30/30, client and protocol tsc and eslint clean.
