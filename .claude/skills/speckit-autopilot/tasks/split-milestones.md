# Task: split the plan into milestones (plan unit)

When: the plan's goal, scope and decisions are written ([plan-epic.md](plan-epic.md)).

Cut the work with the rules of [milestones.md](milestones.md) (rules 1 to 3 and 5 to 7 apply; there
are no `tasks.md` phases, so read "story" as "an observable slice of the epic") and write each
milestone in the shape of [milestone-format.md](milestone-format.md), with these changes: the plan
template's fields replace the bullets, and a milestone is a tracker task instead of a `tasks.md` range.

Each `milestones` entry of the `plan` template has `id`, `title`, `goal` (the deliverable: what is
observable on `main` after it merges), `acceptance`, `tests`, `depends` (earlier ids only), `flow`
and `effort`.

- **Small enough for one unit:** one PR within the flow's cap ([../flows/switch.md](../flows/switch.md)
  *Effort caps*). Past it, split along an acceptance criterion.
- **Flow** is the one the task will run, chosen with [../flows/choose.md](../flows/choose.md) from what
  the milestone changes: never `plan`. **Effort** follows [../flows/cost.md](../flows/cost.md);
  `default` sets no `effort:*` label.
- **Tests travel with the code:** `tests` names the suite or command that proves each acceptance
  criterion.
- **Dependencies point backwards only**, so the order in the list is a valid dependency order and has
  no cycle. `dependency_order` says it in words, naming what can run in parallel.
- **Independently buildable:** a milestone builds and tests green on `main` with only its `depends`
  merged. When it needs something later, move that work forward or merge the two.
- **Fewer, larger milestones (#2607).** One milestone is one PR and one CI run, so cut as few as the
  cap allows: merge slices that are not independently observable, and split only along an acceptance
  criterion when the cap forces it.
- **One issue per milestone:** each milestone is exactly one tracker task, and no task covers two
  milestones. Slices of one milestone are corrected in the plan, never listed as `M1..Mn`.

The Review unit checks exactly this: each milestone independently buildable, `depends` earlier ids
only, no cycle, flow and effort fit the change, goal and acceptance observable.

Next: back to [plan-epic.md](plan-epic.md) step 6.
