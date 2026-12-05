# Autopilot ledger — #2174 web-client-usability

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 2174 — issue #2174 "Web client: usability improvements from the layout review" (Q1–Q14, B1–B6), plus jaro 2026-12-05: "move language selection to settings"; labels: none (orchestrator added enhancement, flow:feature, in-progress)
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2174
- **Worktree branch**: claude/project-thread-zdmqzt
- **Started**: 2026-12-05
- **Phase**: spec
- **Next step**: dispatch spec review round 1 (Opus) on spec.md from a context that can run a subagent (the unit's `claude -p` was unauthenticated); act on it, then clarify unit: resolve the two [NEEDS CLARIFICATION] markers in spec.md (worktree parent, New session shortcut)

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

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec review | 1 | spec.md | ab1cbaca8a27b0e8fc1e198850e769949e180853 | 0f49285b8d811d44da43b9eec37a90618a00ba60:ab1cbaca8a27b0e8fc1e198850e769949e180853 | not run: `claude -p` in this container fails with "Authentication error · Claude Code isn't signed in" |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

