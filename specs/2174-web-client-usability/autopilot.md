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
- **Phase**: clarify
- **Next step**: clarify round 1 escalated Q1 (worktree parent) and Q2 (New session shortcut); on the answers, record them as decided by user in spec.md Clarifications and Decisions, apply to US6.8/FR-022/A2/Out of Scope and US10.3/FR-033, run clarify round 2, then plan unit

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

- **Category**: 1 Product or scope decision the repo does not settle
- **Banner**: not sent yet (clarify unit returned ESCALATE 2026-12-05)

### Q1

- **Question**: Should the sidebar nest each worktree under the worktree it was created from, which needs a small protocol change, or list worktrees flat under their project for now?
- **Options**:
  1. Nest, carry the parent on the wire (Recommended) — add the parent's location id to the client API's Location; the orchestrator fills it from the link the daemon already keeps; worktrees without one nest under `default`. A small Rust change outside apps/client, shipped as its own milestone before the tree.
  2. Flat for now, follow-up issue — all worktrees list directly under their project, `default` first; parent nesting moves to a new issue. This feature stays inside apps/client and docs.
- **Recommended**: Nest, carry the parent on the wire — you asked for it (issue B2; your 2026-11-15 request recorded in project memory) and the daemon already records the link, so only the last hop is missing.
- **Evidence**: daemon keeps the link (spec 1857; `crates/micold-core/src/workspace.rs` `worktree_parents`; set at creation per spec 1945, `crates/micold-daemon/src/ops.rs`); daemon→orchestrator `WorktreeSnapshot.parent` (`crates/micold-core/src/protocol/messages.rs`) carries only a `ParentLabel` (display name + removed), not the parent's dir name; the client API `Location` (`crates/micold-core/src/client_api/messages.rs`, `packages/protocol/src/generated/client-api.ts`) has no parent field and `add_project` in `crates/micold-daemon/src/orchestrator/directory.rs` drops it. So the link exists on the daemon side but not on the wire the web client reads.

### Q2

- **Question**: Which key should open New session, given browsers do not let a page take Ctrl+N?
- **Options**:
  1. Alt+N (Recommended) — matched on the physical N key so macOS Option+N works too; shown in the "?" sheet and the FAB tooltip.
  2. N alone, outside text fields — like "?", one key, but easier to press by accident.
- **Recommended**: Alt+N — the client's app-level navigation shortcuts already use Alt (Alt+Up/Down), and a modifier avoids accidental presses.
- **Evidence**: issue #2174 B6 asks for Ctrl+N; Chromium and Firefox reserve Ctrl+N (new window) and Ctrl+Shift+N (private window) and do not deliver them to the page; precedent `apps/client/src/features/navigation/keys.ts` (Alt+Up/Down); macOS Option+N is a dead key, so match `KeyboardEvent.code` "KeyN", not `key`.

## Follow-ups not done

