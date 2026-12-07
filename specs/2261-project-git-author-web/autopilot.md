# Autopilot ledger — #2261 project-git-author-web

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Set a project's git author from the web client (#2261); labels: none at entry (orchestrator set in-progress, flow:feature, enhancement)
- **Kind**: feature
- **Effort**: default
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #2261
- **Worktree branch**: claude/project-thread-ue8aem
- **Started**: 2026-12-07
- **Phase**: implement
- **Next step**: orchestrator reviews the M1 diff on PR #2263 (T013 gate and quickstart §B left to CI / orchestrator)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2263 | Design | open (draft) | … |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T013 | full | Git author form in Settings and a kind e2e proving sessions commit as it | #2263 | implemented (T001–T012 done; T013 pending: cloud has no mise, kind e2e runs in CI `kube-e2e`) |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |
| D2 | implement | One PR or two? | Cloud run: M1 is built on the same branch and PR #2263 as the design (one PR) | orchestrator | prompt of this unit |
| D3 | implement | `formatGitAuthor` (T003)? | Dropped: the status line uses the catalog `current` key; only `validateGitAuthor` exists | agent-resolved | tasks.md T003 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec | 1 | spec.md | 0ca13089368ed9ab80c5d19953e5ee51ccc3956a | 2f9081527d7606867f9dd7acef28fe6b4c4abbc9:0ca13089368ed9ab80c5d19953e5ee51ccc3956a | self-review only: no Agent tool and no autopilot-reviewer type available to this unit, so no fresh-context review ran; 2 MINOR fixed (vague scenario, confusing edge case), prose only |
| Spec | 2 | spec.md | (see commit) | n/a | orchestrator opus round 1 (fresh context): CHANGES, F1,F2 MAJOR, F3-F5 MINOR, all fixed in spec.md (F1 via e2e MISSING assertion in US3/FR-008). Sonnet re-review not run: no Agent tool in this unit; orchestrator to run it |
| Spec | 3 | spec.md | 2f1330d | n/a | orchestrator sonnet re-review of round-1 fixes: CLEAN |
| Clarify | 1 | spec.md | n/a | n/a | CLEAN: coverage scan found no question the repo leaves open; remaining choices (inline vs dialog form, how e2e reads the commit) are plan matters already deferred in Assumptions |
| Plan | 1 | plan.md, research.md, data-model.md, quickstart.md, contracts/ | n/a | n/a | orchestrator opus round 1: CHANGES (M1 MAJOR stale /tmp files, m2 drop guard shape, m3 IDENTITY key, m4 git -C precondition, m5 status-line task and draft-reset effect), all applied to plan.md and contracts/e2e-git-author.md; Sonnet re-review left to the orchestrator |
| Tasks | 1 | tasks.md | n/a | n/a | not run: unit has no Agent tool; orchestrator reviews tasks.md |
| Diff A | 1 | M1 diff | 51f2e0f | n/a | orchestrator opus round 1: CHANGES (B1 BLOCKER refused-commit stderr before rc=, m2 first-@ rule, m3 reset after save, m4 diagnostics), all fixed; re-review left to the orchestrator |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

None yet.
