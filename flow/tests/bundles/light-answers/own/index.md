## The flow of this task

Work through these actions in their order, one step at a time. The skill `micold-flow:run-flow` says how to ask for
the next step and how to report one. The flow was fixed when the task started: your branch does not change it.

| Column | Action | Steps |
|---|---|---|
| todo | `ready` | ready (prompt) |
| todo | `choose-flow` | nothing |
| todo | `prepare` | true (command) |
| plan | `write-plan` | write-plan (prompt) |
| plan | `review-plan` | security (review) |
| implement | `build` | build (prompt); then notes (prompt, when flow default) |
| implement | `check` | echo checked (command); then echo slow (command, when paths src/**) |
| implement | `review` | echo docs (command, when label docs); then review (review, when step 1 does not apply) |
| implement | `open-pr` | open-pr (prompt) |
| implement | `on-red` | on-red (prompt) |
| implement | `on-changes` | on-changes (prompt) |
| implement | `on-conflict` | on-conflict (prompt) |
| done | `hand-off` | hand-off (prompt) |
