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
- **Next step**: orchestrator runs round 3 spec re-review (sonnet, fix diff of round 2 fixes), then creates sub-epic issues A, B, C under #2126 (see spec.md *Milestone sizing*), then clarify unit

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| none | Design | not opened | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

- Q5 (FR-023): everything at once. The orchestrator owns all project config incl. Jira and review settings; daemon stateless outside local mode; `projects.json` retired outside local mode; no Epic B follow-up; e2e and image smoke test inside the feature's milestones, the feature is not done until they pass (jaro 06:32).
- Sizing: 10 milestones in 3 sub-epics (A tokens and reads M1-M3, B registry and work orders M4-M7, C stateless daemon M8-M10), each a GitHub issue under #2126, e2e inside each. Proposed to the orchestrator; issues not yet created.
- Q1 (FR-006): explicit mapping wins, then repo-owner match, else no token; no default (jaro 2026-12-04 06:28).
- Q2 (FR-009): daemon holds a token per session/task, deletes at end, sweeps on restart (06:29).
- Q3 (FR-012): auto-import the per-daemon token and map it to that daemon's projects, remove the daemon file (06:29). Widened by 06:30 into FR-024 (migrate projects plus token into the registry).
- Q4: daemon image ships `gh` for sessions only; the gh shim gives the session's per-task token; the daemon never runs `gh` (06:29). FR-018 narrowed to web-client reads done by the orchestrator.
- Widening (06:28): reads move to the orchestrator; worktree creation by request; e2e on kind with fake GitHub; image smoke test of every external binary (US6, US7, FR-018 to FR-022).
- Widening (06:30): orchestrator owns the project registry and config; daemon receives work orders (FR-023, FR-024); scope Q5 escalated.
- `KubeSettings.github_tokens` is dead (desktop app removed #2048, only its serde round trip remains): out of scope, deletion a separate chore.

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

- Spec review round 1 (opus, run by the orchestrator), snapshot 9951c67d:5e761038: CHANGES. F1-F5 MAJOR, F6-F7 MINOR, all fixed in spec.md (F1 FR-017/US5, F2 FR-011 gh shim, F3 FR-001/US1-6, F4 FR-013/US4-3, F5 Out of Scope, F6 FR-004/US1-7, F7 US6/FR-018). 
- Spec review round 2 (sonnet, run by the orchestrator): CHANGES. F1 MAJOR e2e and smoke test inside the feature (FR-021 text, sizing); F2 MAJOR FR-012/FR-024 unified, one migration message, FR-024 governs; F3 US1 scenarios renumbered; F4 FR-022 moved in order; F5 checklist marker note fixed. All fixed in spec.md with Q5 applied. Round 3 re-review not run: this unit has no Agent tool; the orchestrator must run it.

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- "could not read GitHub issues: gh: command not found" is a separate bug, handled elsewhere.
