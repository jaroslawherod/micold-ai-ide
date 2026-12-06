# Autopilot ledger — #2226 mcp-session-parameters

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: allow also mcp to select other session parameters like model, effort and permission mode; labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #2226
- **Worktree branch**: claude/project-thread-kkz7cd
- **Started**: 2026-12-06
- **Phase**: implemented, awaiting reviews A/B (orchestrator-run)
- **Next step**: orchestrator runs reviews A and B on #2227, then merges

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2227 | design + M1 (one PR, orchestrator decision) | ready for review | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T009 | full | MCP session parameters end to end | #2227 | implemented, reviews pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Bypass over MCP | Refused unless `confirm_bypass: true` (coordinator's safer option) | user (coordinator) | spec.md Clarifications |
| D2 | spec | Kind when params given | Structured; #2225 owns the no-param kind default only | agent-resolved | spec.md FR-006, FR-012 |
| D3 | spec | Mode when structured and none given | Auto (existing structured default), whether structured by #2225 or by a parameter | orchestrator | spec.md FR-011 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Review A (diff) | 1 | #2227 M1 | 5e8ed3a58 | - | orchestrator-run: 2 MEDIUM + 4 LOW + 1 info. Fixed: (1) FR-007 scoped to refusals; the "worktree created, no session" outcome and that rollback is `delete_session` (archives) documented in spec + docs; (2) the rollback path (pick store fails after the record exists) is NOT testable: the catalog fails a pick only on a failed write, which fails creation first, and there is no failure hook; adding a production hook was declined; (3) worktree test drops dir noise and script, asserts `--model haiku`/`--effort max`; (4) kind asserted as Terminal; (5) one case rule, lowercase exact for effort, permission_mode (model `default` exact), tests added; (6) audit test selects by `op=create_session` + `target=`, `s.store` line dropped; (7) `confirm_bypass` = agent acknowledgement, in spec Assumptions + docs. Round 2 not needed for prose; code fixes covered by green targeted tests |
| Tasks review | 1 | tasks | - | - | orchestrator-run: T003 assertions spelled out (five modes argv+stored, model/effort once, refusals leave nothing, confirm_bypass alone), SC-001..004 cited in M1 and T009, file paths on T002/T004/T005/T007, never-started-session test added to T004, story labels, T001 [P] dropped; all fixed in tasks.md, prose/test-list only |
| Plan review | 1 | plan | - | - | orchestrator-run: 1 MEDIUM + 2 LOW, all fixed in plan.md (keep_model/keep_effort made pub(crate), no control request on never-started session; structured_args().is_some(); rollback is delete_session with origin-event broadcast). Fixes prose/design-wording only: plan CLEAN |
| Spec review | 2 | spec | - | - | CLEAN after the round-2 finding: structure-forcing/audited set = model, effort, permission_mode; confirm_bypass alone triggers none of FR-006/010/013 (FR-013 still marks Bypass); fixed in spec.md |
| Clarify | 1 | spec | - | - | CLEAN, no open questions |
| Spec review | 1 | spec | - | c4334116948f02a08fc1ead6c444d360af2101a5:4b5a7ef8ec88fee8e94b58364a4bb7c99e597b63 | orchestrator-run (opus): 1 HIGH + 3 MEDIUM + 2 LOW, all fixed in spec.md (kind default vs Auto mode, terminal refusal dropped, FR-008/009 observable, create_worktree `start`, MCP-only edge, SC-001/004); effort levels verified against structured/effort.rs; round 2 by orchestrator |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| #2227 | design | draft | - |

## Handover

None. <or, when a unit handed over: what is done, the next step, open findings with their review
snapshots. The next unit sets it back to None.>

## Open escalation

None.

## Follow-ups not done

#2225 re-checked before implement (2026-12-06, after git fetch + merge): not on main. Re-check before tasks/implement; if landed, only the no-parameter branch of `ops::create_session_with_prompt` is the merge point.

## Plan

One implementation milestone (M1: core parser, daemon create path, reply, audit, docs, e2e `mcp_session_parameters.rs`) plus close. Plan written in plan.md; plan review pending.

## Implementation notes (M1)

Local gate (cloud, no mise, no nextest): `cargo fmt --check`, `clippy -p micold-core -p micold-daemon --all-targets -D warnings`, `cargo check --workspace --all-targets`, core `--test main mcp`, daemon `mcp_audit_log mcp_create_session mcp_cross_session mcp_default_prompt mcp_session_parameters` all green; full gate left to CI. `create_worktree` parameters are top-level and define the session (spec edge case updated). Core tests live in `crates/micold-core/tests/mcp_tools_catalog.rs`; the never-started-session pick test is in the e2e file.
