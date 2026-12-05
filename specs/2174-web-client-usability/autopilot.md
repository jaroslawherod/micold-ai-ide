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
- **Phase**: plan
- **Next step**: plan unit (clarify done: round 1 user-decided D8, D9; round 2 agent-resolved D10, D11; round 3 found no critical ambiguities)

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
| D5 | spec | B5 "collapse": hide the sidebar or collapse to a rail? | MD3 navigation rail ≤ 80 px holding the icon-only FAB, the Overview destination and an expand control; filter, tree and Add project via expand (revised after spec review round 1, F2) | agent-resolved | spec.md US7 scenario 3, FR-026; MD3 drawer/rail pattern |
| D6 | spec | Below 600 px, which list level, and how is the tree reached? (review 1 F1) | List level is the Overview; the top app bar's navigation icon, now shown at every width, opens an MD3 modal navigation drawer holding the tree | agent-resolved | spec.md US2 scenario 4, FR-005, FR-007; MD3 modal drawer pattern for compact windows |
| D7 | spec | Drawer contents and where Settings lives (review 1 F2) | Drawer: New session FAB, Overview destination, filter, tree, Add project at the tree's end; Settings in the top app bar only | agent-resolved | spec.md FR-021, FR-026, US7 scenario 3 |
| D8 | clarify | Q1: nest worktrees under their parent (protocol change) or list flat? | Nest under parent: client API Location carries parent location id, orchestrator fills it from the daemon's worktree_parents link; unparented worktrees under `default` as root | user | jaro 2026-12-05 decision card; spec.md US6.8, FR-022, A2, Out of Scope |
| D9 | clarify | Q2: which key opens New session (Ctrl+N is browser-reserved)? | Alt+N (Option+N on macOS), matched on KeyboardEvent.code KeyN | user | jaro 2026-12-05 decision card; spec.md US10.3, FR-033 |
| D10 | clarify | Round 2: does Alt+N fire with other modifiers (AltGr = Ctrl+Alt)? | No: Alt alone, as isSessionStepKey requires | agent-resolved | apps/client/src/features/navigation/keys.ts; spec.md FR-033 |
| D11 | clarify | Round 2: missing or unknown parent id on the wire? | Optional field (serde default); treated as no parent, under `default` | agent-resolved | crates/micold-core/src/protocol/messages.rs WorktreeSnapshot; spec.md FR-022, Edge Cases |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec review | 1 (superseded) | spec.md | ab1cbaca8a27b0e8fc1e198850e769949e180853 | 0f49285b8d811d44da43b9eec37a90618a00ba60:ab1cbaca8a27b0e8fc1e198850e769949e180853 | not run: `claude -p` in this container fails with "Authentication error · Claude Code isn't signed in" |
| Spec review | 1 | design | da68fe5c932a4164ee705f36270cbe38962f3739 | 65f3af4f29c8dbddeac64e8943e61214d41fb6ad:da68fe5c932a4164ee705f36270cbe38962f3739 | CHANGES (2 MAJOR, 3 MINOR); all fixed in 499a2dfddaa583c5ddf9c642f0b703733e3239a4 |
| Spec review | 2 | design | 499a2dfddaa583c5ddf9c642f0b703733e3239a4 | a8a69f63a34eea5df3e64240d8d3aadd1007b5ff:499a2dfddaa583c5ddf9c642f0b703733e3239a4 | CLEAN (2 MINOR: F1 modal-drawer focus order, F2 FAB under the scrim); both applied in the clarify commit (FR-005, FR-038, FR-043, US11 scenario 7) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

