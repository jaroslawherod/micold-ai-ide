# Autopilot ledger — #1730 tls-websocket-resumable-link

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 1730 — issue #1730 "feat: daemon link over TLS WebSocket — reconnect, resumable streams"; labels: effort:high, flow:feature (in-progress added)
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1730
- **Worktree branch**: claude/project-thread-jjgqxi
- **Started**: 2026-12-04
- **Phase**: clarify
- **Next step**: clarify unit on spec.md
- **Environment note**: fell back from no-mise cloud (preflight failed: no mise, gh porcelain refused); proceed under cloud overrides: scripts/gate.sh instead of mise, only `gh api` REST works, merge main in never rebase/force-push, wipe target/ if disk is short.
- **Coordination**: #1729 (CA, enrollment) is built in a parallel thread; no 1729 spec on origin/main or any remote branch at 2026-12-04. This spec consumes only files (`[orchestrator]` of #1728, listener cert/key/client-CA) and a revocation trait; align names when 1729's spec lands. Aim for 3-4 milestones.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec | 1 | spec.md | 35f343d129dec4f7a292fdc5f6df37931876132f | e7e58eab18aa62d59f56d0684d371009b5e17d63:35f343d129dec4f7a292fdc5f6df37931876132f | CHANGES: 3 MAJOR, 3 MINOR; all fixed (F1-F6) |
| Review spec | 2 | spec.md | a3f3c72c8871388e8555e9046a9e07ca9b4f99de | b52a3897e571bf6f0e7d09d7148be0e0f57bdf56:2513eb093fb9961a9fe3c78309a04262c9fe066f | CLEAN: minor only, fixed |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

- Category: 2 (requirement choice). Phase: clarify, round 1.
- Q1: A daemon has both `[orchestrator]` (mTLS, #1728) and `[orchestrator_link] enabled = true` (reverse forward, #1725). Which carrier does it use?
  - (Recommended) `config check` rejects the combination; one daemon, one link (AlreadyLinked of #1724 would refuse the second anyway). Evidence: specs/1725-daemons-dial-orchestrator/spec.md Clarifications ("[orchestrator_link] ... independent of [orchestrator]"), FR-003 of 1725.
  - `[orchestrator]` wins; reverse forward ignored with a warning.
  - Both are dialed; the TLS link is primary and the forward a fallback.

## Follow-ups not done

