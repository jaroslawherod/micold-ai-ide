# Autopilot ledger — #2206 structured-auto-permission-mode

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: "Run structured Claude Code sessions in auto permission mode by default" (issue #2206, jaro: "the claude should run in automode"); labels: enhancement, flow:feature
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2206
- **Worktree branch**: claude/project-thread-gikhsm
- **Started**: 2026-12-06
- **Phase**: spec
- **Next step**: act on the spec review (round 1), then commit and push; next unit is clarify (one open marker: stored mode after a fallback from Auto)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Existing sessions persisted as Default | Keep Default; no migration | agent-resolved | spec.md#clarifications |
| D2 | spec | Where the Auto default lives | In creators (web client etc.); wire's absent value stays Default | agent-resolved | spec.md FR-005 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec 2206 | 1 | spec.md | 3b64344aee37720722fa19968f9b427f23e13976 | 5cdfba2dad85a6e33d5bbc176f9be2e0088711cf:3b64344aee37720722fa19968f9b427f23e13976 | pending |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Facts for plan: `PermissionMode` (crates/micold-core/src/session.rs) gets `Auto` last (postcard indices); `launch_args` in crates/micold-core/src/structured/permission/mod.rs; report mapping in crates/micold-daemon/src/state.rs (~8074); web create path crates/micold-daemon/src/orchestrator/directory.rs:1109 passes `PermissionMode::default()`; the web client (apps/client) has no mode control yet; e2e suite `ui` is a placeholder blocked on #1954, so the kind assertion likely extends scripts/local-stack-session-probe.sh (stand-in claude records argv).
