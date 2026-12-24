# Task: plan (plan unit)

When: clarify returned `CLEAN`.

1. `speckit-plan`. When the spec has a visual change (`scripts/autopilot/visual-change.sh` exits 0 on
   the planned paths, or the spec names a screen), first invoke the `ui-design` skill with the spec
   path and the change in one line, and quote its rule ids and section anchors from
   `docs/development/ui-design-rules.md` in the plan. A deviation it lists needs the user's approval
   ([ask.md](ask.md)).
2. A fresh reviewer checks it: [review.md](review.md) with [../rubrics/plan.md](../rubrics/plan.md).
3. Commit plan, research, data model and contracts. Open no PR: they ship in the design PR. Set the
   ledger's `next_step` to `tasks unit`.

Hands on: return `DONE` with `PR: none`. Next unit: tasks.
