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
- `worker_settings {project, before?}`: every role. Answered `worker_settings {settings: {project, settings[], proposals[], changes[], more_changes}}`; an unknown project is `not_found`.
  - `settings[]`, one of each setting: `{setting, value, source, mark?, allowed?, ...}` as `list_worker_settings` has them. `proposals[]`: the open ones and those that are being stored, as `proposal?` above.
  - `changes[]`, the newest first, 50 per page: `{id, setting, old_value?, old_above_limit?, new_value?, new_above_limit?, coordinator?, reverts?, by, reason, at, in_force}`. `before` is the id of the last change of the page before;
    `more_changes` says that there are older ones. `in_force` is true where `revert_worker_change` would find the change in force. It is false while the cluster cannot be read.
- `revert_worker_change {change}`: owner or operator. Also for a change that removed a value. Answered `worker_change_reverted {outcome}`: `reverted`, `not_in_force`, `not_written {why}`, `settling` (a write of this setting is under way or unclear). An unknown change is `not_found`.
  The value is put back with its `aboveLimit` mark and held to the limits of now: over them it is cut, as any other value, and not refused. The revert is a change with `reverts`, no `coordinator` and the reason `Takes back the change from X to Y.` Its coordinators get no message;
  a proposal that no longer holds after it does (`outdated`).
- The feed carries `worker_settings: [{project, revision}]`, the entity `worker_settings` keyed by the project: `revision` is another one after a change, a revert, and once the runtime saw another value, limit or template in the cluster (it looks every 30 seconds). A window that shows the settings asks for them again then, so it follows without a reload.

Each request is classified in `micold-core/src/platform/client_api/classify.rs` and `permission.rs`: both writes need the operator role; `worker_settings` is a read.
