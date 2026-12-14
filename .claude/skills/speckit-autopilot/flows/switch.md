# Switching flow, and the effort caps

Read when a unit returns `NEXT: bug | bugfix | feature | chore | plan`, or a bug or chore unit hands over.

## Switching

- **The user named the flow** (in the command or with a `flow:*` label) and the unit wants a
  costlier one: ask, as in [choose.md](choose.md) *When to ask*, with the unit's reason.
- **Otherwise follow it** when the unit names a hard reason: a spec requirement is wrong → bugfix;
  new behaviour → feature; no spec involved → bug; no behaviour changes → chore; an epic that needs a plan and tasks → plan (a
  plan unit that finds one deliverable returns the flow that fits). Unsure: ask.

The issue stays the same. Move its label with
`scripts/autopilot/issue.sh flow <n> <new-flow> [high|low]`, then start the new flow's first unit
with what the old unit found as its scope. The new unit creates its own ledger; the old unit
closed its own before it returned.

A docs task whose diff touches code, or a path a script or test reads, switches before the PR: to
chore (CI or scripts) when nothing a user sees changes, else as above. A switch to a heavier flow
re-applies the model table: new subagents use the heavier model at once; the session only through
a fresh one.

## Effort caps

| Flow | Cap |
|---|---|
| bug, chore | one PR, and the size its task file gives; a `HANDOVER` limit in [../tasks/dispatch.md](../tasks/dispatch.md) |
| bugfix | the patch adds at most 10 tasks, one milestone, one PR |
| feature | none; a milestone splits at about 15 tasks or 800 changed lines |
| plan | at most 12 milestones, each within the cap of the flow it will run; no code |

Past its cap a unit returns `NEXT:` with the flow that fits. A bug past its cap with no spec to
change fits no lighter flow: the unit escalates (category 1), and you ask.
