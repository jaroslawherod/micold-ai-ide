# Flow: feature (full)

New behaviour. The whole Spec Kit flow, shipped as reviewed milestones.

Order, by the real skills (a unit invokes them, never imitates them): `speckit-specify`,
`speckit-clarify` until it reports no open doubt, `speckit-plan`, `speckit-tasks`, then
`speckit-implement` per milestone. Columns: [phases](../rules/phases.md).

| Phase (unit) | Executes | Model | Effort | Task files, in order | Ends with |
|---|---|---|---|---|---|
| Spec | unit | `"opus"` | high | [spec](../tasks/spec.md), [review](../tasks/review.md), [review-rounds](../tasks/review-rounds.md) | reviewed spec, committed; no PR |
| Clarify | unit | `"opus"`; `"sonnet"` when continuing a handover | medium | [clarify](../tasks/clarify.md) | `CLEAN`; no PR. Returned without it: dispatch another |
| Plan | unit | `"opus"` | high | [plan](../tasks/plan.md), review, review-rounds | reviewed plan, committed; no PR |
| Tasks | unit | `"sonnet"` | medium | [tasks](../tasks/tasks.md), [milestones](../tasks/milestones.md), [milestone-format](../tasks/milestone-format.md), review, review-rounds, [gate](../tasks/gate.md), [pr](../tasks/pr.md) | the **design PR** |
| Milestone K, one at a time | unit | `"sonnet"`, every **Tier** | `full` high, `light` medium, `docs` low | [implement](../tasks/implement.md), [verify](../tasks/verify.md), review, review-rounds, gate, pr | one PR per milestone |
| Re-review, round 2+ | unit | `"sonnet"` | medium | review-rounds | the verdict |
| Close | unit | `"sonnet"` | medium | [close](../tasks/close.md), review, review-rounds, gate, pr | the close PR with the ledger finished, or `NEW MILESTONES` (run them, then a new close unit). It reads milestones and milestone-format only when it finds unbuilt behaviour |
| Dispatch, merge, handoff | self | session | session | dispatch, merge and handoff (the orchestrator's own tasks) | the issue closed |

Opus is for planning, implementation runs on Sonnet: pass the Model column on every dispatch, whatever the
session runs on (dispatch). Never `haiku`. Continued with a red CI log, a unit also reads
[red-ci](../tasks/red-ci.md).

**Requires:** the full chain: tests and TDD artifacts per milestone, a fresh reviewer on spec, plan and
tasks, reviews A and B, `speckit-tdd-verify` at the close.

- **Keeps everything:** a fresh reviewer on spec, plan and tasks; reviews A (`high`) and B on
  every milestone; cheap local checks between rounds, CI as the full gate;
  `speckit-tdd-verify` at the close.
- **Effort labels** do not change this flow: each milestone's **Tier** picks its effort.
- **Ledger:** `specs/<issue>-<slug>/autopilot.yml`, `flow: feature`. The issue number is the
  spec's number.
- **Ends with:** the close PR merged, then the handoff. A unit never returns `NEXT:` here; a spec
  unit that finds the work is not new behaviour escalates (category 1).
- A ledger from an older run has **Docs-only** instead of **Tier**: `yes` is `docs`, `no` is `full`.

**Milestones (#2607):** the Tasks unit cuts fewer, larger milestones ([milestones](../tasks/milestones.md)
rules 9 to 11), because one milestone is one PR and one CI run. All of a feature's milestones belong to its
one issue. A ledger whose `M1..Mn` are slices of one plan milestone is corrected, not extended.
