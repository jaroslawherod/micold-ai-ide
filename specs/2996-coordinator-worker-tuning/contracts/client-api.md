# Contract: client API

Generated types (`docs/development/api-types.md`); additive.

- A question in the coordinator feed gets `proposal?`: `{id, project, setting, old_value?, new_value?, diff? (the protocol's FileDiff), reason, evidence[], user_asked, above_limit?, replaces_value?, affects: {workers, restarts}, coordinator, created_at, state, note?}`. `diff?` comes with the texts of delivery 2. `id` is the question's `request_id` too. `affects` is 0 once it
  is not open; `restarts` counts the workers that ran out of memory under less than the new value. `replaces_value` is `default` when the replaced one removed the value. A replaced or withdrawn one has the question's status `dismissed`.
- `answer_worker_proposal {proposal, answer: "confirm" | "decline", note?}`: owner or operator. Outcomes: `confirmed`; `declined`; `outdated {why}`; `already_answered {by, answer}`; `replaced {by_proposal}` (the newest of those that took its place); `withdrawn` (its coordinator took it back, was removed, or lost the project); `not_written {why}` (stays open);
  `settling` (the write is unclear; it shows as being stored until settled).
  Answered `worker_proposal_answered {outcome, question}`. Refused `not_found`, or `invalid_answer` for a note over 2,000 characters or one beside `confirm`: only a decline takes a note.
  While a confirmation is being stored, a second one waits for it and is told what came of it: `already_answered` with who was first, or its own turn when nothing was written. A decline meanwhile gets `settling` at once,
  and so does every answer while the write is unclear; none of them is taken. An `outdated` proposal has its `why` in the place of the note, and the question's status `dismissed`.
- `answer_question` on a proposal: refused with `use_the_proposal`.
- `worker_settings {project}`: values, sources, marks, limits, changes (paged). Every role.
- `revert_worker_change {change}`: owner or operator. Also for a change that removed a value. Outcomes: `reverted`, `not_in_force`, `not_written`, `settling`.
- The feed carries every change of these, so other windows follow without a reload.

Each request is classified in `micold-core/src/platform/client_api/classify.rs` and `permission.rs`: both writes need the operator role; `worker_settings` is a read.
