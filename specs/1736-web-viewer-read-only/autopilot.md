# Autopilot ledger — #1736 web-viewer-read-only

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1736 "feat: web client — transcript read-only for viewers (hide composer and actions)" (triaged 2026-12-07; remaining scope: viewer sees no composer or changing action). labels: effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #1736
- **Worktree branch**: feat/1736_triage-web-live-transcript
- **Started**: 2026-12-08
- **Phase**: tasks (in progress)
- **Next step**: speckit-analyze, tasks review, checklists, design PR

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #… | Design | open / merged | … |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T013 | full | Server refuses viewer writes, pushes auth_ok/role_changed | - | pending |
| M2 | T014–T021 | full | Viewer's session view read only, role change live | - | pending |
| M3 | T022–T027 | light | No app-wide changing entry point for a viewer | - | pending |
| M4 | T028–T029 | light | viewer.spec.ts on the e2e stack | - | pending |

US1 (14 tasks) split along its scenarios: M2 session view (scenarios 1-5), M3 remaining FR-004 entry points. T030 (quickstart results, no code) left to the close unit. M4 is test-only: `docs-not-needed`.

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Viewer may watch terminal/setup? | No, refused; follow-up | agent-resolved | spec.md Assumptions |
| D2 | plan | How does a role change reach the client (SC-004)? | Typed `auth_ok` + new unsolicited `role_changed`, sent from `revalidate` (1 s tick, AuthEvent, per request) | agent-resolved | research.md R2 |
| D3 | plan | Viewer settings page | Whole Settings page replaced by read-only notice for viewers | agent-resolved | research.md R5 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec | - | de564ce4:b7a7f81b | CHANGES: 1 BLOCKER 2 MAJOR, fixed |
| Spec | 2 | fix diff | - | a9f9f1e9:b7a7f81b | CHANGES: 1 MAJOR (dismiss_env_notice), fixed; 2 MINOR wording, fixed prose only |
| Spec | 2 | spec | ed2889cebabaa716b639e25bb5b24971320c3b43 | cdaaa1c2f24ea03c738593d0555da8ab69718f39:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CLEAN |
| Plan | 1 | plan | - | 0086500f2a3ccddab459af5656dcf2b15b6f58e0:c6ce040d632095ae4e97970997c94a3dff416c76 | CHANGES: 1 MAJOR (SetupTag sends open_setup), fixed; 1 MINOR (R7 role mechanism), fixed |
| Plan | 2 | fix diff | - | 90c6e4c62b3ac1f5a966cd9ec8c82ad8336cb858:c6ce040d632095ae4e97970997c94a3dff416c76 | CHANGES: 1 MAJOR (control hook does publish AuthEvent; tick path untested), fixed |
| Plan | 3 | fix diff | - | df02c84b9e559a0569b60a278361159bc66647c9:7162579a0d1ef352ee82a5901b24b23c7811b37e | CLEAN; 1 MINOR (SNAPSHOT_TTL latency note), fixed prose only |
| Plan | 3 | design | d1caa743b4b798fdf9657bc48e843ea4d181466a | df02c84b9e559a0569b60a278361159bc66647c9:7162579a0d1ef352ee82a5901b24b23c7811b37e | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None. <or, when a unit handed over: what is done, the next step, open findings with their review
snapshots. The next unit sets it back to None.>

## Open escalation

None.

## Follow-ups not done

Read-only terminal/setup view for viewers (refused for now).
