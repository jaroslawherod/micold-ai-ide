# Autopilot ledger — #2126 orchestrator-github-tokens

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: "do youy have on road map to support multiple github tokens / it should work in way that tokens are owned by orchiestrator and it can pass it do daemon bsed on projects / the daemon is kind of worker and can get a task from diffrent projects" (jaro 2026-12-04); extra: "daemon can list github tokens". labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2126
- **Worktree branch**: claude/project-thread-btae6m
- **Started**: 2026-12-04
- **Phase**: spec
- **Next step**: answer escalation (FR-006, FR-009, FR-012), then clarify unit

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| none | Design | not opened | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

Review of spec.md not run: this unit has no Agent tool (cloud thread); the orchestrator must dispatch the round 1 spec review (opus) before clarify.

### Q1
- **Category**: 1 Product or scope decision
- **Question**: When a project has no explicit token mapping, how is its token chosen (FR-006)?
- **Options**:
  1. Explicit mapping wins, then repo-owner match, then no token (Recommended) — predictable, owner match is a convenience default
  2. Owner match wins over explicit mapping — less to configure but surprising overrides
  3. Explicit mapping only, plus an optional default token — simplest, but the default may reach unrelated projects
- **Recommended**: 1 — explicit choice is never silently overridden; no default avoids sending a token to an unrelated project.
- **Evidence**: spec.md FR-006, FR-008.

### Q2
- **Category**: 1 Product or scope decision
- **Question**: How long does a daemon hold a project's token (FR-009)?
- **Options**:
  1. Per session/task, in memory or a 0600 file removed at end, and swept on daemon restart (Recommended) — never reusable for another project
  2. Per daemon connection, revoked on change — fewer hand-overs, but a daemon holds tokens across tasks
- **Recommended**: 1 — matches "must not keep or reuse one project's token for another".
- **Evidence**: spec.md FR-009, SC-004; today's file is crates/micold-core github_tokens (<data_dir>/github/token).

### Q3
- **Category**: 1 Product or scope decision
- **Question**: What happens to an existing per-daemon token (FR-012)?
- **Options**:
  1. Offer import into the orchestrator as a named, unmapped token, then delete the daemon file after the user confirms (Recommended) — nothing lost, one store, no silent reuse
  2. Auto-import and map to that daemon's projects — convenient but may widen reach
  3. Keep as legacy fallback for unmapped projects — two systems, token may reach unrelated projects
  4. Ignore and remove — loses working setups
- **Recommended**: 1 — the daemon must not hold a standing token (the daemon never sends its value back today, so import needs the daemon to upload it once over the authenticated link).
- **Evidence**: spec.md FR-012, US4; plan.md M5d2 design.
- **Banner**: not sent


## Follow-ups not done

- "could not read GitHub issues: gh: command not found" is a separate bug, handled elsewhere.
