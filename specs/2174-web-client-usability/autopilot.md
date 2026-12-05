# Autopilot ledger — #2174 web-client-usability

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 2174 — issue #2174 "Web client: usability improvements from the layout review" (Q1–Q14, B1–B6), plus jaro 2026-12-05: "move language selection to settings"; plus jaro 2026-12-05: "I would also like to rebuild the layout abit to make more space and make it look like real material design" (User Story 11); labels: none (orchestrator added enhancement, flow:feature, in-progress)
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2174
- **Worktree branch**: claude/project-thread-zdmqzt
- **Started**: 2026-12-05
- **Phase**: spec
- **Next step**: orchestrator dispatches spec review round 1 (Opus, autopilot-reviewer) with /tmp/scratch-2174/review1-prompt.txt; a unit acts on the findings (review-rounds.md), then clarify unit: resolve the two [NEEDS CLARIFICATION] markers in spec.md (worktree parent, New session shortcut)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Q2: rename the waiting state or count both? | Count both: needs you = waiting or attention-flagged, minus the open session | agent-resolved | spec.md#Assumptions A1; issue #2174 Q2 offers either |
| D2 | spec | Where does language selection live? | Settings › Appearance only | user | jaro 2026-12-05 in thread; spec.md FR-014 |
| D3 | spec | Add the MD3 layout rebuild to this feature? | Yes, as User Story 11 (P2), FR-038–FR-043, SC-011–SC-014 | user | jaro 2026-12-05 in thread; issue #2174 body |
| D4 | spec | Q7's 48 px top bar or MD3's 64 px top app bar? | 48 px (Q7 and "more space" both ask for it) | agent-resolved | spec.md A8 |
| D5 | spec | B5 "collapse": hide the sidebar or collapse to a rail? | MD3 navigation rail ≤ 80 px keeping the FAB, Overview and Settings | agent-resolved | spec.md US7 scenario 3, FR-026; MD3 drawer/rail pattern |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec review | 1 (superseded) | spec.md | ab1cbaca8a27b0e8fc1e198850e769949e180853 | 0f49285b8d811d44da43b9eec37a90618a00ba60:ab1cbaca8a27b0e8fc1e198850e769949e180853 | not run: `claude -p` in this container fails with "Authentication error · Claude Code isn't signed in" |
| Spec review | 1 | spec.md (with User Story 11) | da68fe5c932a4164ee705f36270cbe38962f3739 | 65f3af4f29c8dbddeac64e8943e61214d41fb6ad:da68fe5c932a4164ee705f36270cbe38962f3739 | pending: orchestrator dispatches with /tmp/scratch-2174/review1-prompt.txt |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

