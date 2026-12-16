# Autopilot ledger — #2630 mapped-upstreams-all-sessions

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: `/speckit-autopilot #2630` (orchestrator bot bot-2341, unit u2630, depth 1 of 3). Issue: "Mapped MCP upstreams do not reach sessions outside work orders; no restart that refreshes MCP config". labels: none at entry (issue.sh start added in-progress, flow:feature). Bot gave no expected flow; chose feature (new behaviour), recommended flow taken without asking (supervised).
- **Kind**: feature
- **Supervised**: yes
- **Effort**: default
- **Model**: opus (session model), effort high; subagents per agent definitions; flow chosen by the unit (bot gave none); checked against the diff: not yet
- **Issue**: #2630
- **Worktree branch**: feat/2630_mapped-mcp-upstreams-do-not-reach-sessions-outside
- **Started**: 2026-12-16
- **Phase**: spec
- **Next step**: clarify unit on specs/2630-mapped-upstreams-all-sessions/spec.md

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

Base: origin/main at 748336af413aabac49ca98abe6ce85ff32e7a12b (no previous PR).

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Tasks

| Task | Assignee (unit, session) | Model, effort | Executes | State | PR | Gates run | Gates excluded |
|---|---|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | What does issue item 3 "forget a session" mean (wording unconfirmed)? | The existing session delete; it must also release the new per-session upstream holdings (FR-012). No new control. | agent-resolved | specs/014-forget-project uses "forget" for projects only; state.rs `revoke_tool_credentials` and `end_task_asked` already cover binding file and location task |
| D2 | spec | Is "restart with refresh" a new control? | Extends the existing manual restart (`SessionRestart`, a non-respawn start); crash restart unchanged | agent-resolved | crates/micold-core/src/protocol/messages.rs `SessionRestart`; state.rs `tool_server_binding` respawn flag |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Tokens

## Follow-ups not done
