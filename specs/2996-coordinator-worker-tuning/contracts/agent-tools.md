# Contract: agent tools (coordinator only)

A worker or a plain session that calls one is refused as with the other coordinator tools. No tool confirms, declines or reverts (FR-008). Names of pods and daemons never appear.

| Tool | Arguments | Answer |
|---|---|---|
| `get_worker_diagnostics` | `unit` | `status` (#2995), `last_failure?` `{reason, exit_code?, cause?, at}`, `restarts`, `memory` `{now, peak, peak_at, limit, at}`, `cpu` `{use, limit, at}`, `disk_free`, `startup_script?`, `settings[]` `{setting, value, source, waiting_value?, mark?, allowed?}`, `resize_memory?` and `resize_cpu?` (the pod that it is getting), `waiting_for_room?` `{memory, cpu}` (in their place while that pod finds no room), `resume_held?` `{because}`. `status.state` is `starting` while its session waits for a pod or an answer, and `waiting_for_room` while the pod does. A value never measured is `"unknown"`. A unit of another coordinator: `not_found` |
| `propose_worker_setting` | `project`, `setting`, `value` or `remove: true`, `reason` (1 to 2,000), `evidence?` (record ids), `user_asked?` | `{proposal, state: "open", above_limit?, replaced?, already_open?}` or a refusal |
| `withdraw_worker_proposal` | `proposal` | `{state}`; only its own, else `not_found`; `question_closed` when it is not open |
| `list_worker_settings` | `project`, `before?` | values in force with source and mark, limits, open proposals, evidence records, changes (newest first, 50 per page) |

`source`: `template`, `default`, `chosen_at_start`, `project`, `cluster`. `mark`: `cut_to_limit`, `above_limit`, `not_in_effect` (with `because`). `mark` is about the project's value now, which is `waiting_value` when there is one. `chosen_at_start` is what the start named or the worker default of its coordinator (#2811) or of Settings (#2992). `source` is absent when it is not known: of a size that the pod was made with and that neither the template now nor a confirmed change has, or that both have, unless the project never had a value, then `template`. A size that is `"unknown"` has `allowed` only.

`get_worker_diagnostics`: `unit` is the unit's id, `project / worktree` or its session. `status` is `worker` of `list_queue`. `over` says how a unit ended whose pod is still there. `last_failure.cause` is in plain words; a worker that is away for no known reason has the reason `unknown`. `cause` of a start is that of the attempt under way, or of the last one; where only the start knows it, its `at` is `"unknown"`. A start that ended without a worker has the state `stopped` until its pod is released. Times are Unix seconds. A value that nobody can tell here (no worker pods, or a worker on a shared daemon) is `"unavailable"`; there `source` and `allowed` are absent, as when the cluster does not answer.
`list_worker_settings`: `evidence[]` `{id, kind, measured, value_in_force, exit_code?, task, count, first_at, last_at, unit?}`, the newest 50, with `older_evidence` as the count of the rest; `unit` only for the reader's own workers (FR-040). A model or effort without a project value is `default`; the defaults of a coordinator and of Settings do not show there. A worker that calls either tool is refused `worker_queue`.

Refusal codes: `out_of_range` (with the allowed range), `needs_evidence`, `declined_before`, `unknown_value`, `not_changeable`, `not_supported_yet`, `secret_refused` (the value is not repeated), `too_large` (with the size in use), `no_change`,
`no_worker_pods`, `busy` (a confirmation is being stored for 10 seconds already, or the template or the values cannot be read now).

`propose_worker_setting`: the same value, reason and evidence as the coordinator's own open proposal is no refusal: the answer names that one, with `already_open`. A size is stored in one form (`12288Mi` is `12Gi`). `remove` of a size is
judged as the change to the template's size, but for the smallest and the largest limit, which are the administrator's own. Double the value in force can be less than the smallest limit (a small template); then nothing can be proposed, and
the refusal says so. Evidence speaks for a raise as FR-013 has it, also after a decline: then one record is newer than it and under the value in force. A model is one of `sonnet`, `opus` and `haiku`, else `unknown_value` names it. A project that is not registered any more is `not_found`, and a coordinator that is being removed `removed`. `user_asked` is dropped when named evidence is enough; without it, and where none is needed, it is refused unless a user wrote (FR-014).
`proposals[]` of `list_worker_settings`: `{proposal, setting, old_value, new_value, above_limit, reason, own, created_at}`, the open ones.

`create_session` and `create_worktree` for a worker: when the project has a value for the model or effort and the call asks for another, the refusal `project_value` names it and `propose_worker_setting`; no unit is made (FR-020).
`model: "default"` is another one too. A start that names none, `start_task` too, gets the project's value, and its diagnostics say `project` for it. A terminal session (`structured: false`) takes none and is not refused. `create_session` for a worker that runs is refused alike, and without a model or effort it changes none.
While the values cannot be read from the cluster nothing starts: the refusal is `no_capacity`, and a queued task stays in its queue.

`startup_script` and `env:<name>` are taken as they are, blanks too, up to 64 KiB. `secret_refused` is also for a name that the product sets, for a reason that holds a credential, and for a value with a secret that the runtime knows; `unknown_value` for an empty script, a name that no variable has, and a NUL. `settings[]` of `list_worker_settings` has the script and each variable that the project has, or that was removed in the cluster, then with the value `none`. A value written in the cluster that a proposal could not have is `none` and `not_in_effect`, with the reason and without the value; no worker gets it. Messages, questions and reasons name a script by its number of lines.

`changes[]` of `list_worker_settings` are the rows of `worker_settings` in [client-api.md](client-api.md), with `before` and `more_changes`. The efforts that can be proposed are those that a start takes.
A call that names none gets the project value, before the worker default of the coordinator (#2811) and that of Settings (#2992), which count only without a project value. A session that takes no model or effort (#2811 FR-004a) skips both and is not refused.

## Messages to the coordinator (stored, once)

| Event | When |
|---|---|
| `worker_failed` | FR-005: `{unit, task, reason, limit?, exit_code?}`, and that `get_worker_diagnostics` has more. Also `ref`, `cause` and `next`, as every worker event. Not sent where a message of #2915 or #2995 for the same event carries the reason: a start that fails (`worker_start_failed`), a failure seen in the look that tells `worker_unreachable`, and the end of a container in a turn, whose `worker_interrupted` of #2995 has `reason`, `at` (when that was), `limit?` and `exit_code?` when it goes out within 50 s of that end, for which it waits up to 50 s while the listener has not told how the container ended; else `worker_failed` goes out then and the later `worker_interrupted` has no reason. One seen earlier is told at once, and the later `worker_unreachable` names it too. No repeat of the same reason while unread |
| `worker_proposal_answered` | confirmed, declined (with the note), outdated (with `why`), or replaced by another coordinator's (FR-015) |
| `worker_waiting_for_room` | FR-030, once, instead of `worker_unreachable`: `{task, ref, cause, next}`, the size in `cause`. The mark of the item has the cause `waiting_for_room` and the size as its `detail` |
| `worker_back` | exists; also after a resize (FR-029) |
| `worker_script_failed` | once per change of the script (FR-021), delivery 2 |
