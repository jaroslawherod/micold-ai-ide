# Autopilot ledger — #2341 per-project-issue-tracker

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: #2341 Make Jira and GitHub issues integration a per-project setting; labels: enhancement
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2341
- **Worktree branch**: feat/2341_make-jira-and-github-issues-integration-a
- **Started**: 2026-12-10
- **Phase**: clarify
- **Next step**: clarify unit, continued with the user's answer to Q1 (FR-001): apply it to FR-001, FR-012 and US2 scenario 8, then run the next clarify round

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | Jira API token: orchestrator hands it over per work, or copied to every placing daemon? | Orchestrator keeps it, hands it per piece of work like named GitHub tokens; a linked daemon never writes it to disk (FR-005) | agent-resolved | docs/user-guide/daemon-configuration.md#tokens-a-daemon-is-handed, #a-stateless-daemon-and-what-a-restart-does |
| D2 | clarify | Does a daemon in local mode (no orchestrator) need its own per-project tracker setting? | No: it keeps today's switches and Jira tokens; FR-008/US3 apply to linked daemons; FR-012 migrates it when it links | agent-resolved | docs/user-guide/daemon-configuration.md#a-stateless-daemon-and-what-a-restart-does; spec.md#assumptions (web client only UI) |

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec | 1 | spec | 4090d55c56de77b6aec25d2d0597f482c4c1cbc3 | 325f344cbff812fa79e18eef9175e3fddb451c16:15522af77bf928af2aaf5807d129207271e78a6a | CHANGES: 3 MAJOR, 3 MINOR (fixed) |
| Review spec | 2 | spec fix diff | 4090d55c56de77b6aec25d2d0597f482c4c1cbc3 | 6c882fca02a06d8508fd2656849328b75c68dbf0:b901e83b2bd20ad96706c680af64f17d2be4cf3f | CLEAN (1 MINOR fixed, prose only) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

- **Category**: 1 Product or scope decision the repo does not settle
- **Question**: Must a project be able to use GitHub issues and Jira at the same time, as a daemon with both switches on allows today?
- **Options**:
  1. Exactly one tracker per project (Recommended) — the setting is *GitHub issues*, *Jira* or *None*; on upgrade a project that had both gets *Jira* and its card says once that GitHub issues were turned off and can be chosen instead (FR-012, US2 scenario 8).
  2. Both at once — a project may enable GitHub issues and Jira together; *New worktree* offers both pickers; the upgrade keeps both for a project that had both.
- **Recommended**: Exactly one tracker per project — the issue states the choice as "Jira, GitHub issues, or none", and one choice keeps the setting, the picker and FR-010's readers simple; the spec already covers the upgrade loss with a notice.
- **Evidence**: gh issue view 2341 (Expected: "Each project has its own issue tracker configuration (Jira, GitHub issues, or none)"); spec.md FR-001, FR-012, US2 scenario 8 (both outcomes drafted, conditional on this answer); docs/user-guide/daemon-configuration.md (today both daemon switches can be on at once).
- **Banner**: sent 2026-12-10

## Follow-ups not done

None.
