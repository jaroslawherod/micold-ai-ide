## The flow of this task

Work through these actions in their order, one step at a time. The skill `micold-flow:run-flow` says how to ask for
the next step and how to report one. The flow was fixed when the task started: your branch does not change it.

| Column | Action | Steps |
|---|---|---|
| todo | `ready` | ready (prompt) |
| todo | `choose-flow` | nothing |
| todo | `prepare` | nothing |
| plan | `write-plan` | write-plan (prompt) |
| plan | `review-plan` | nothing |
| implement | `build` | build (prompt) |
| implement | `check` | nothing |
| implement | `review` | review (review) |
| implement | `open-pr` | open-pr (prompt) |
| implement | `on-red` | on-red (prompt) |
| implement | `on-changes` | on-changes (prompt) |
| implement | `on-conflict` | on-conflict (prompt) |
| done | `hand-off` | hand-off (prompt) |
