# Autopilot ledger — #1729 enrollment-ca

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1729 "feat: built-in CA, enrollment tokens and CSR, short-lived certs, renewal, revocation" plus the web-part comment (Daemons settings token UI, en+pl, mock Playwright and stack/kind e2e); compatible with #1730 and #2142 (M11 pairing). labels: flow:feature, effort:high, in-progress
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1729
- **Worktree branch**: claude/project-thread-3g0bgq
- **Started**: 2026-12-04
- **Phase**: spec
- **Next step**: clarify unit: no open markers; then plan (buy-vs-build verdict first)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Build or buy the CA | Plan step evaluates step-ca, Teleport, headscale, NetBird, Nebula; spec fixes interface behaviour only | agent-resolved | spec.md#Clarifications |
| D2 | spec | Where enrollment runs | One server-TLS request outside the link (no cert yet); renewal over the link | agent-resolved | spec.md#Clarifications |
| D3 | spec | Token lifetime | Default 1 h, range 5 min to 24 h (covers #2142's 30 min) | agent-resolved | spec.md#Clarifications |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Review spec | 1 | spec.md | 35f343d129dec4f7a292fdc5f6df37931876132f | f91aaaaadd10a21dd3111a5e2e7a5d89ef9ec9f8:35f343d129dec4f7a292fdc5f6df37931876132f | NOT RUN: unit had no Agent tool; owed (opus, round 1) before plan |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Spec review (round 1, opus, rubrics/spec.md) not run: this unit had no Agent tool. Run it before the plan unit.
