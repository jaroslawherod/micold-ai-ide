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
- **Phase**: tasks
- **Next step**: tasks unit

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
| D3 | clarify | Can a project use GitHub issues and Jira at the same time? | No: exactly one tracker (GitHub issues, Jira or None); a project that had both migrates to Jira with a one-time notice on its card (FR-001, FR-012, US2 scenario 8) | decided by user | AskUserQuestion 2026-12-10 |
| D4 | clarify | Does a worktree from an issue of a tracker the project no longer uses keep a live status? | No: it keeps its link and last status read; that tracker is not read again (FR-010) | agent-resolved | spec.md FR-010, US1 scenario 1 |

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec | 1 | spec | 4090d55c56de77b6aec25d2d0597f482c4c1cbc3 | 325f344cbff812fa79e18eef9175e3fddb451c16:15522af77bf928af2aaf5807d129207271e78a6a | CHANGES: 3 MAJOR, 3 MINOR (fixed) |
| Review spec | 2 | spec fix diff | 4090d55c56de77b6aec25d2d0597f482c4c1cbc3 | 6c882fca02a06d8508fd2656849328b75c68dbf0:b901e83b2bd20ad96706c680af64f17d2be4cf3f | CLEAN (1 MINOR fixed, prose only) |
| Review plan | 1 | plan, research, data model, contracts | 6082ef879be4532272b05f1f75a29b65b607a2b9 | b7e86ee3b4f080309055893a15645b1236b85ea9:6082ef879be4532272b05f1f75a29b65b607a2b9 | CHANGES: 3 MAJOR, 3 MINOR (all fixed) |
| Review plan | 2 | plan fix diff | 81547ccd80bac7f076d9e4c35f441c1baf4c80d3 | b6fa1bd24962c830e56d44aae3852e724864fd40:81547ccd80bac7f076d9e4c35f441c1baf4c80d3 | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

None.
