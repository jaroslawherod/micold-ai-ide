# Research: 3072 fix failed checks and conflicts automatically

Paths: `core` = `crates/micold-core/src`, `orch` = `crates/micold-orchestrator/src`, `daemon` = `crates/micold-daemon/src`.

## R1. Where the hold is decided

- **Decision**: in the pure rules of `core/coordination/board.rs`, in a new submodule `board/trouble.rs`. `Facts` gains the value in force and the stored trouble record; `observe` returns the next record, the new block cause and what to tell. The orchestrator only loads, stores and tells.
- **Rationale**: `returning` and `judge` already decide every return on levels, inside one board transaction, so a restart or a replayed read changes nothing. Principle IX rule 3 asks for step functions in core.
- **Rejected**: holding the return in the orchestrator after `observe` (two places would decide a move; `gate`, `wait_cause` and `list_queue` would still see a return). An edge on `pr_transitions` (lost on a restart; no conflict event exists there).

## R2. What is remembered of trouble

- **Decision**: one JSON column on the task, the *trouble record* (data-model.md): a counter, an optional hold with its trouble and its state `unasked | asked | left | go_on`, and what the worker was last given (`returned`, `told`). What was handed over stays in `Evidence` (`return_evidence`), the existing key for "already returned for it".
- **Rationale**: "nothing changes while checks run again or GitHub is unreadable" needs a memory: the level alone would drop the mark. The names of the failed checks are kept for the same reason.
- **Identity**: a commit, plus the check names, plus the conflict. A rerun of the same check that fails again is the same trouble while the task is held. When GitHub named no check, the start of the newest failed run stands for the names. For trouble that was handed over, today's rule stays: a newer failing run on the same commit is new.
- **What was given is stored too**: a return can rest on remembered checks while GitHub shows them running, and a message told again after a crash must say the same. A live read knows neither those checks nor the go-ahead.
- **Rejected**: a table of its own (one row per task, always read with it). The run's start as identity while held: a rerun would ask again after **Leave it**, against FR-017.

## R3. A conflict that clears and returns (FR-011), and "behind"

- **Decision**: a read that says "no conflict" for a commit removes that commit from `PrEvidence.conflicts`. `PrEvidence` gets its own `behind` set; a removed commit whose pull request is behind its base moves there.
- **Rationale**: today a return for `Behind` writes the head into `conflicts`, so a later conflict of that commit looks known. Moving the entry keeps today's behaviour for "behind" exactly (FR-030), also for evidence stored before the upgrade.
- **Unknown is not clear**: `PrFacts` gets `conflict_unknown` (`Mergeable::Unknown`). `pr_monitor::apply` keeps the last answer for the same head, but a pull request watched anew starts at unknown.
- **Rejected**: an episode number in the evidence: more state for the same answer.

## R4. A conflict during IMPLEMENT (FR-009)

- **Decision**: `observe` reports an unhanded conflict of an open pull request while the task is in IMPLEMENT, the value is ON and no accepted report waits. The board transaction adds it to the evidence and yields one `returned` event with cause `conflict`; the task does not move. A failed check in IMPLEMENT is not told: the spec asks it only for conflicts.
- **Quiet cases**: on hold, or marked `bounce_limit`: nothing is recorded until that ends. In the transaction that ends it, `resumed` or the `returned` event of the answer names the conflict already, so the evidence is stored and no second event is sent.
- **A report that waits for room in CI**: the task goes on to CI and returns from there. The worker is not at work then, and a message would contradict the accepted report.
- **Rejected**: a new event type: worker instructions and tools know `returned`, which carries cause, pull requests and `next`.

## R5. A re-report with the same conflict (FR-010)

- **Decision**: `Judged` gets `StillConflicts`; `judge` compares the conflict of the reported head with the evidence, as `has_checks` does. `report_pr` refuses with `conflict_not_resolved`; both kinds at once use `checks_still_failed`, and the text names both. The later path (accepted unread, then read) sends `returned` with cause `conflict_not_resolved`, as `checks_still_failed` does.
- **Rejected**: accepting and returning again: the worker would loop without news.

## R6. The question

- **Decision**: a stored question message of event type `go_ahead`, asked by the runtime, escalated from the start, immutable. When the trouble changes, the same transaction closes it and stores the next one. Request id `go_ahead:<task>:<n>`, `n` from the record's counter.
- **Rationale**: an answer to an outdated question cannot take effect because that question is closed (`question_closed`); no version argument is needed. It keeps the message store's rule that a request id has one body.
- **Cost**: a second notification when a further check fails. Accepted: it is news the user has to decide about.
- **Asker**: the message names the task's unit, for the link in the client. `close_questions` (asker gone) skips this type: a held worker's session is parked, or stopped by a user, and the question must stay. Only the board closes it.
- **Rejected**: editing the body in place with a revision in the answer (a new wire field, and the message store has no update of a body). The proposal table of #2996 (values, evidence and withdrawal by the coordinator do not apply).

## R7. The answer

- **Decision**: the existing request `answer_question` with `option`. `answer_question::by_user` hands a `go_ahead` question to a new operation `operations/answer_go_ahead.rs`, one board transaction: it checks that the question is the one the record asks, sets the state, marks the message answered, and writes the audit entry; the same transaction then moves the task. Free text or another option is `invalid_answer`.
- **Rationale**: two users, or a user and a clearing read, meet at the board lock; the first wins and the late one gets `already_answered` or `question_closed`.
- **Rejected**: letting the board read the answer from the messages at its next run, as `let_go_in` does: up to a tick of delay, and an answer to trouble that changed in between would count.

## R8. Not counting returns after Go on (FR-020)

- **Decision**: the item carries `uncounted` while a **Go on** covers its return; `apply_to` then does not raise `bounces`, and `moved` adds nothing to the failure log. The move cause stays `checks_failed` or `conflict`.
- **Rejected**: new move causes: every reader of `checks_failed` (events, client, docs) would need them.

## R9. The value on its way to the instructions

- **Decision**: an optional field `auto_fix` on the location order and on `WorkspaceAccess`. The orchestrator fills it from the task that a start names (`InProcess::for_task`), else from the task of the unit at that location; the daemon keeps it in memory beside the held tracker and renders `{{fix_rule}}`. After a change of a value the orchestrator sends the order again with `Hold::Change`, best effort, so a respawn by the daemon also has it.
- **No capability**: neither struct denies unknown fields, so an older daemon ignores it, and absent means ON.
- **An order that carries nothing else**: both "is it empty" tests (`hold_location` in `orch/fleet/directory.rs` and in `daemon/coordination/work_orders.rs`) count the field, so the task is booked and held. Such an order does not point git at the task's socket, as one with only an author today.
- **The first start**: its order goes out before the unit is recorded (`Change::Started` needs the session id), so a lookup by unit alone would find nothing and give the instructions of ON.
- **Rejected**: recording the unit before the session exists (the unit's life would begin without a session). A new daemon message (the order is sent at every start, resume and reconnect already). Rendering the prompt in the orchestrator: the project's extension file is in the daemon's workspace.

## R10. Storage of the two values

- **Decision**: `coordinators.auto_fix` (default 1) and `queue_tasks.auto_fix` (null, `on`, `off`). `facts_in` reads both in the board's transaction and derives the value in force.
- **Rejected**: a field of `CoordinatorChoices`: that request replaces all four values and is about the next start, while this one holds at the next look; two users would overwrite each other.

## R11. Client controls and SC-004

- **Decision**: a `Switch` row in the coordinator's header, saved on change (one press; on a phone the same row). It stays visible when `CoordinatorModels` is hidden. The task override is `ui/ChoiceGroup.tsx`, inline on the board card with three choices, not a dropdown: on a phone menu, board, choice are three presses, a dropdown would be four.
- **Rejected**: the "Edit coordinator" dialog (four presses, and it saves other values with it). `SelectField` (four presses on a phone).

## R12. The base branch

- **Decision**: `read_query` also asks for `baseRefName`; it is stored with the monitor and named in every conflict message and question. Unknown (before the first read after the upgrade): "its base branch".
- **Rejected**: naming the project's default branch: a stacked pull request has another base.
