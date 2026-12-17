# Flow: plan (an epic's plan and its tasks)

An epic goes in; a reviewed plan and one tracker task per milestone come out. The tasks are
implemented later, each by its own unit in its own flow. The plan is the unit's whole job: it plans,
creates the tasks, hands off and ends. It never closes the epic, never keeps a worktree or a session
for later changes (a change to a plan is a new plan unit on the same epic), and never implements.

Columns: [phases](../rules/phases.md). The plan itself uses the real Spec Kit skills where they fit
(`speckit-specify`, `speckit-clarify` for open questions, `speckit-plan`), never an imitation.

| Phase (unit) | Executes | Model | Effort | Task files, in order |
|---|---|---|---|---|
| Plan | unit | omit (session model) | high | [plan-epic](../tasks/plan-epic.md), [split-milestones](../tasks/split-milestones.md), then [pr](../tasks/pr.md) in `file` mode only |
| Review | unit | round 1 `"opus"`, re-review `"sonnet"` | session's | [review](../tasks/review.md) with the [epic-plan](../rubrics/epic-plan.md) rubric and the checks in [split-milestones](../tasks/split-milestones.md) |
| Tasks | unit | `"sonnet"` | low | [create-tasks](../tasks/create-tasks.md) |
| Dispatch, merge, handoff | self | session | session | the orchestrator's merge (`file` mode) and handoff |

**Where the plan lives**, from the epic's label or the command (`plan:issue`, `plan:file`), default
`issue`:

- **issue**: a marked section of the epic body (`<!-- plan:start -->` to `<!-- plan:end -->`), edited
  with `gh issue edit`; text outside the markers is untouched. No PR, no CI, no `specs/` files. The
  Review unit reads the issue text. Tasks are created once the review is clean.
- **file**: `specs/<epic>-<slug>/plan.md` in a PR (for plans other specs reference, or when the user
  asks for it); the issue body carries a short summary and a link. The PR merges before any task is
  created.

Either way the epic ends with the milestone task list (`<!-- plan:tasks:start -->` items and
sub-issues), each task linking back to it, and `gh issue view` re-reads the whole plan.

**Requires:** a plan in the `plan` template ([formats](../schemas/formats.md)), milestones in the shape
of [milestone-format](../tasks/milestone-format.md), a clean review (every milestone independently
buildable, no dependency cycle), one task per milestone. No code, no tests, no TDD artifacts.

- **Keeps:** the issue, the review, `scripts/autopilot/plan-tasks.sh` (dry run first, idempotent).
- **Skips:** the feature flow's design PR, milestone units, the close unit, every gate except
  `scripts/check-doc-set-complete.sh origin/main HEAD` in `file` mode.
- **Ledger:** `specs/quick/<YYYY-MM-DD>-<epic>-<slug>.autopilot.md` (gitignored, never committed),
  **Kind** `plan`. One *Milestones* row per milestone whose **Tasks** cell reads `task <n>` (no `#`:
  `handoff-check.sh` reads `#<n>` there as a PR). It records the mode and the tracker used.
- **Tracker:** GitHub issues. Jira only where the epic names a Jira project and the Jira tools are
  connected; the unit never guesses a project and says in the ledger which tracker it used. Jira task
  creation is not supported by the scripts: `plan-tasks.sh` only prints the list and exits 3 (`PLAN_TASKS_JIRA`),
  and no unit creates Jira tasks until a Jira project is named for it. A Jira key goes in the ledger's
  **Tasks** cell as `task ABC-123`.
- **Ends with:** the epic carrying the plan section, the milestone table and the task list, the status
  line `plan: done, milestones: 0/<n>` (`scripts/autopilot/issue.sh plan <epic> <n>`), and
  `handoff-check.sh` green: the epic open and a task for every milestone, no PR or SHA in `issue` mode.
  The orchestrator then sends `DONE <unit>: plan complete in issue #<e>, <n> tasks created, epic stays
  open` (the `plan-done` message, [messages](../schemas/messages.md)), skipping [issue](../tasks/issue.md) *Done*.
  Or `NEXT:` when the epic is not a plan task (one deliverable: its flow, [switch](switch.md)).
- **Fewer, larger milestones, one issue each (#2607):** cut as few milestones as the cap allows (each is one
  PR and one CI run), and give each exactly one task issue ([split-milestones](../tasks/split-milestones.md)).
- **Cap:** a plan has at most 12 milestones; more is a plan for each half, split by the epic's own
  seams. Each milestone fits one unit's cap ([switch](switch.md) *Effort caps*).

Tokens: the unit appends its `## Tokens` rows and returns the `Tokens:` line in `DONE`.
