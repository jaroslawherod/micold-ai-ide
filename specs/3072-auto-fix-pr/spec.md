# Feature Specification: Workers fix failed checks and merge conflicts automatically

**Feature Branch**: `task-d96d1dbc`

**Created**: 2026-12-27

**Status**: Draft

**Input**: Issue #3072 "Workers fix CI failures and merge conflicts automatically (coordinator setting, per-task override)"

## Terms

- **Trouble**: a failed check on a task's reported pull request, or a conflict of that pull request with its base branch. Requested review changes and a branch that is only behind its base are not trouble.
- **The setting**: "fix failed checks and conflicts automatically". ON or OFF. A coordinator has a value, a task can override it. **The value in force** for a task is its override, else its coordinator's value, else ON.
- **Return**: the task goes back to IMPLEMENT and its worker is told why, as today.
- **Handed over**: trouble the worker was given to fix: it returned the task, or the worker was told of it while at work (FR-009). Trouble belongs to one commit: a new commit that fails or conflicts has new trouble.
- **Held for the go-ahead**: the setting is OFF and the task has trouble that was neither handed over nor answered with **Go on**. A **Go on** also covers further trouble of the same commit that appears before the return. This is a blocked mark. It is not the user's "Put on hold".

## Clarifications

### Session 2026-12-27

- Q: How does a user who picked **Leave it** let the worker fix the trouble later? → A: By setting the task's override to on; the trouble then goes to the worker. Setting it back to default afterwards does not take that fix away. No third control is added. _(agent-resolved: issue #3072#Scope names two answers and the override as the user's control; FR-028, FR-029)_
- Q: Do returns after **Go on** count toward the limit of failed attempts? → A: No. The limit exists to bring in the user, who has decided here each time, and the issue applies it with the setting ON. _(agent-resolved: issue #3072#Acceptance; specs/2814-kanban-phase-capacity/spec.md#FR-035)_
- Q: Does a branch that is only behind its base return a task while it is held? → A: No; otherwise the rule for such branches stays. Such a return would start the worker without the go-ahead. _(agent-resolved: issue #3072#Acceptance "not returned until the user answers go on"; specs/2814-kanban-phase-capacity/spec.md#FR-044)_
- Q: Can the owner approve a held task, and what happens to an approval given before? → A: A new approval is refused with the reason, as for a task on hold. An earlier one is kept while the task is held, as for every blocked task, and becomes void when the task returns or a new commit arrives. _(agent-resolved: specs/2814-kanban-phase-capacity/spec.md#FR-036, FR-042; crates/micold-orchestrator/src/coordination/decisions_store.rs#DecideRefusal::OnHold)_
- Q: Does the go-ahead question take free text, as the question about too many failed checks does? → A: No, exactly the two answers. There any text means "go on"; here a text could mean either, so it cannot be a go-ahead. A worker proposal is answered the same way, by its own buttons only. _(agent-resolved: issue #3072#Scope; crates/micold-orchestrator/src/coordination/operations/answer_question.rs#by_user)_
- Q: Does **Go on** also cover trouble of the same commit that appears after the answer and before the return? → A: Yes, the return names all trouble of that moment; a new commit is asked about anew. A return today already takes everything it finds on the commit, so that nothing of it returns the task twice. _(agent-resolved: specs/2814-kanban-phase-capacity/spec.md#FR-018; crates/micold-core/src/coordination/board.rs#returning)_
- Q: Are changes of the two values and the user's answers recorded in the audit log? → A: Yes, as every other user-only setting and decision about a task. _(agent-resolved: specs/2814-kanban-phase-capacity/spec.md#FR-048; specs/2811-coordinator-model-effort/spec.md#FR-010; specs/2996-coordinator-worker-tuning/spec.md#FR-033)_
- Q: Does a held task keep its place in CI or REVIEW/SHIP? → A: Yes, as every blocked task. _(agent-resolved: specs/2814-kanban-phase-capacity/spec.md#FR-036)_
- Q: Does the reminder about a task that waits long in REVIEW/SHIP count the time it is held? → A: No. The reminder asks for a decision on the pull request, which cannot be approved while held, and it would stand beside the go-ahead question or repeat one the user left. Time in which a task cannot be decided does not count today either. _(agent-resolved: specs/2814-kanban-phase-capacity/spec.md#FR-046; FR-014, FR-017)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Trouble is fixed without anyone asking (Priority: P1)

A user who changes nothing gets a worker that fixes its own pull request. When a check fails or a conflict appears, the task returns to its worker, which is told what happened, fixes it, pushes and reports again. This also holds for conflicts that today leave a task standing: one reported again with the same conflict, and one that appears while the worker is at work.

**Why this priority**: It is the default, and every task runs under it. Failed checks already return a task; a conflict must do so in every case.

**Independent Test**: With no setting touched, report a pull request, let its base gain a conflicting change, and see the task return and its worker receive the conflict with the method to resolve it.

**Acceptance Scenarios**:

1. **Given** the setting is ON and a task is in CI or REVIEW/SHIP, **When** a check of its pull request fails, **Then** the task returns, its worker gets one message naming the failed checks, and the failure counts toward the project's limit of failed attempts as today.
2. **Given** the setting is ON and a task is in CI or REVIEW/SHIP, **When** its pull request conflicts with its base, **Then** the task returns, its worker gets one message naming the pull request and its base, and the count of failed attempts does not change.
3. **Given** the setting is ON and the worker of a task is at work in IMPLEMENT, **When** its reported pull request begins to conflict, **Then** the task stays in IMPLEMENT and the worker gets one message about the conflict.
4. **Given** the worker of a task in IMPLEMENT was handed a conflict, by a return or by a message, **When** it reports the pull request without a new commit and the conflict is still there, **Then** the report is refused, saying that the conflict remains, and the task stays in IMPLEMENT.
5. **Given** the setting is ON and the failed attempts reach the project's limit, **When** the check fails that last time, **Then** the user is asked the existing question about too many failed checks, and no go-ahead question.
6. **Given** the setting is ON and the worker was handed a conflict, **When** it pushes a new commit that still conflicts and reports before it was told of that commit's conflict, **Then** the report is accepted and the task returns again with the conflict.

---

### User Story 2 - The user decides before a worker fixes anything (Priority: P1)

A user who wants to decide first turns the setting OFF. Trouble then leaves the task where it is and raises one question under "Needs you" that names the failed checks or the conflict, with **Go on** and **Leave it**. The worker does nothing until the user picks **Go on**.

**Why this priority**: This is what cannot be done today and the reason for the feature.

**Independent Test**: Turn the setting OFF, let a check of a reported pull request fail, and see that the task does not move and the worker is not told. Answer **Go on** and see the task return with that failure.

**Acceptance Scenarios**:

1. **Given** the setting is OFF and a task is in CI or REVIEW/SHIP, **When** a check fails or a conflict appears, **Then** the task stays in its phase, is marked blocked because it waits for the user's go-ahead, takes no place in IMPLEMENT, its worker gets no message, and one question under "Needs you" names the task, the pull request, and the failed checks with their links or the conflict.
2. **Given** that question is open, **When** the user picks **Go on**, **Then** the question closes, the mark goes, and the task returns with the trouble as in User Story 1, waiting for room in IMPLEMENT as any return does.
3. **Given** that question is open, **When** the user picks **Leave it**, **Then** the question closes, the task stays where it is with its mark, and the same trouble does not ask again while the task stays held.
4. **Given** a task is held for the go-ahead, answered or not, **When** its trouble clears, **Then** the mark goes, an open question closes by itself, and the task goes on.
5. **Given** the user picked **Leave it**, or the trouble cleared, **When** new trouble appears, **Then** a new question is raised.
6. **Given** a question about one failure is open, **When** a second check fails or a conflict appears as well, **Then** the task still has exactly one open question, and it names all of the current trouble.
7. **Given** a task returned after **Go on**, **When** its worker pushes and reports again and checks fail or a conflict exists, **Then** the user is asked again before the task returns.
8. **Given** a go-ahead question is open, **When** the coordinator or a worker tries to answer it with any of its tools, **Then** the attempt is refused as one only the user can answer, and the question stays open.
9. **Given** the setting is OFF, **When** a reviewer or the owner requests changes, **Then** the task returns at once as today.

---

### User Story 3 - The user sets it for a coordinator and for one task (Priority: P1)

The user turns the setting ON or OFF for a coordinator, and for a single task chooses default, on or off. The task's choice wins. Both are in the app only.

**Why this priority**: Without the control the setting is always ON.

**Independent Test**: Turn a coordinator's value OFF, set one of its tasks to on, cause the same failure on two of its tasks, and see one return and the other ask. Restart the orchestrator and the daemon and see both values unchanged.

**Acceptance Scenarios**:

1. **Given** a coordinator that never had a value, new or from before this feature, **When** the user looks at the setting, **Then** it shows ON.
2. **Given** the coordinator is OFF and a task's override is on, **When** that task has trouble, **Then** it returns without a question; with the values swapped, it is held and the user is asked.
3. **Given** a task without an override, **When** the user looks at its control, **Then** it shows default together with the value it stands for, and it follows later changes of the coordinator's value.
4. **Given** both values were set, **When** the orchestrator, the daemon or the browser restarts, **Then** both are unchanged.
5. **Given** a coordinator or a worker, **When** it uses any tool it has, **Then** neither value can be changed.
6. **Given** a viewer, **When** they look at the coordinator and the task, **Then** they see both values and cannot change them.

---

### User Story 4 - The worker knows the rule (Priority: P2)

The role instructions a worker starts with state the rule for the value in force. ON: fix failed checks and conflicts without asking. OFF: do not fix them until the runtime passes on the user's go-ahead. In both, the way to resolve a conflict is to merge `origin/main`, never rebase or force push, resolve, push, and report again.

**Why this priority**: The runtime enforces the return itself; the instructions keep a worker that is still running from acting against the rule, or from asking needlessly.

**Independent Test**: Render the instructions with ON, with OFF and with no value, and check the text of each.

**Acceptance Scenarios**:

1. **Given** the value in force is ON, or none was sent with the work, **When** a worker starts or resumes, **Then** its instructions say to fix failed checks and conflicts without asking, and give the conflict method.
2. **Given** the value in force is OFF, **When** a worker starts or resumes, **Then** its instructions say to end its turn and wait for the user's go-ahead, that no word from the coordinator replaces it, and give the conflict method for after it.

---

### User Story 5 - A change applies to work in progress (Priority: P2)

The user changes a value while tasks run. The change holds from the next look at the task, without restarting a worker.

**Why this priority**: The usual moment to change it is while watching a task.

**Independent Test**: With a held task, switch the setting ON and see the task return and the question close. With a returned task, switch it OFF and see the worker finish that fix, and the next failure ask.

**Acceptance Scenarios**:

1. **Given** tasks held for the go-ahead, including one answered **Leave it**, **When** the value in force becomes ON, **Then** at the next look each returns with its trouble and its open question closes.
2. **Given** a task already returned for trouble, **When** the value in force becomes OFF, **Then** that fix goes on, and trouble not yet handed over asks.
3. **Given** a running worker that started under the other value, **When** it next reports its pull request or its task returns, **Then** the message it gets states the rule now in force, and its instructions tell it that the latest such message wins.
4. **Given** a running worker, **When** the value changes, **Then** its session is neither restarted nor interrupted; its instructions carry the new value from its next start or resume.

---

### Edge Cases

- **Failed checks and a conflict at once**: one return, or one question, that names both. With ON it counts as one failed attempt.
- **Several pull requests of one task**: any of them can hold the task; the one question names each with its trouble.
- **Requested changes together with trouble, OFF**: the task returns for the requested changes. An open go-ahead question closes and the mark goes. The message says that the trouble is not cleared for fixing. The next report is judged anew and asks if trouble is still there, also when the user had picked **Leave it** before.
- **A report without a new commit**: when the failed checks or the conflict were already handed over, the report is refused as still failing or still conflicting, with ON and OFF; the user is not asked twice about it. When that trouble was never handed over, a report is accepted and the rule in force applies.
- **Checks re-running, or GitHub not readable or undecided**: nothing changes; the mark and the question stay until a read shows that the trouble is gone or that there is a new commit.
- **A new commit while held**, from anyone: the trouble of the old commit is over. The new commit is judged by itself.
- **A conflict that cleared and comes back on the same commit** because the base changed: new trouble. With ON the task returns again, with OFF the user is asked again.
- **A held task is also behind its base**: that does not return it while it is held. It is judged when the hold ends.
- **New trouble after Go on, while the return waits for room**: the return goes on and its message names all trouble of that moment; there is no second question. A new commit in that time ends the trouble the answer was for: the pending return is dropped and the commit is judged by itself.
- **The user acts on a held task in REVIEW/SHIP another way**: asking for changes returns it, rejecting it ends or re-queues it; both close the question. An approval is refused, saying what the task waits for. Nothing merges while the task is held. When the trouble clears without a new commit, an earlier approval still stands.
- **The task ends or its pull request is merged or closed on GitHub** while a question is open: the question closes.
- **The user put the task on hold**: trouble is neither returned nor asked about until the task is resumed. A question already open stays and can be answered; the return waits for the resume.
- **The task is back in PLAN with a reported pull request**: its plan comes first. A conflict is told to the worker with ON when the task enters IMPLEMENT; with OFF it is judged at the next report.
- **OFF, and trouble appears while the worker is at work in IMPLEMENT**: no question and no message; the next report is judged.
- **The question about too many failed checks is open** when the value becomes OFF: it stays and is answered as today; no second question is raised.
- **Returns after Go on with OFF** do not add to the count of failed attempts, so they never raise the question about too many failed checks. The count from before stays.
- **Two users answer, or one answers as the setting changes or the trouble clears**: the first to take effect wins, the task returns at most once for the trouble, and the late one is told what happened.
- **The coordinator is stopped or failed**: the question still reaches the user and an answer still works. Nothing depends on the coordinator acting.
- **An override on a task not yet started** is kept and applies once it runs. An ended task offers no control. A task rejected back to TODO keeps its override.
- **A daemon older than this feature**: its workers get the instructions of ON; the runtime still holds their tasks with OFF, and its messages state the rule.
- **Saving fails** (no connection): the control goes back to the stored value and says why.
- **Browsers and phones**: both controls and the question work by keyboard and touch in every supported browser and on a narrow screen.

## Requirements *(mandatory)*

### Functional Requirements

**The setting**

- **FR-001**: Every coordinator MUST have one setting that covers failed checks and conflicts together, ON unless the user turned it OFF, also for coordinators that exist already.
- **FR-002**: Every unfinished task MUST have an override with the values default, on and off; default means the coordinator's value at that moment. The value in force MUST be the override when it is on or off, else the coordinator's.
- **FR-003**: Both values MUST be changeable in the app by an owner or operator, and visible and unchangeable for a viewer. The task's control MUST show what default stands for.
- **FR-004**: No tool of a coordinator or worker may change either value. A tool that creates or changes a task MUST NOT accept one.
- **FR-005**: Both values MUST survive a restart of the orchestrator and of any daemon.
- **FR-006**: There MUST be no project-level or installation-level value.
- **FR-007**: A coordinator MUST be able to read the value in force of each of its tasks where it reads its queue.

**ON**

- **FR-008**: With ON, a failed check or a conflict on a reported pull request of a task in CI or REVIEW/SHIP MUST return the task and tell its worker once per trouble, with the failed checks and their links or the conflict and its base.
- **FR-009**: With ON, a conflict that appears on a reported pull request while its task is in IMPLEMENT MUST be told to the worker once, without moving the task.
- **FR-010**: A report of a pull request without a new commit, whose conflict was already handed over and still exists, MUST be refused with the reason and the way to resolve it, as is done for failed checks. "Without a new commit" means that the reported commit is the one whose conflict was handed over. A new commit that still conflicts is new trouble; once the worker was told of it (FR-009), it is handed over too.
- **FR-011**: A conflict that cleared and reappeared MUST be treated as new, also on the same commit.
- **FR-012**: With ON, the project's limit of failed attempts MUST apply to failed checks as today. A conflict alone MUST NOT count.

**OFF**

- **FR-013**: With OFF, trouble MUST NOT return the task. It MUST stay in its phase, blocked with a cause of its own ("waits for your go-ahead"), keep the place it has there and take none in IMPLEMENT, and its worker MUST NOT be sent the trouble. Such a task MUST NOT be merged and MUST NOT be reported as stuck, and the time it is held MUST NOT count toward the reminder about a long wait in REVIEW/SHIP. A new approval of it MUST be refused, naming what it waits for; an approval given before MUST be kept while it is held, and MUST become void when it returns or a new commit arrives.
- **FR-014**: Each held task MUST have at most one open go-ahead question. It MUST appear under "Needs you" and wherever questions are counted or notified, name the task, each pull request in trouble and all of its current trouble, and offer exactly **Go on** and **Leave it**; any other answer, also free text, MUST be refused and leave it open. When the trouble changes while the question is open, the question MUST show the current trouble, and an answer given to an outdated one MUST NOT take effect.
- **FR-015**: Only a user (owner or operator) may answer it, only in the app. An answer or dismissal by a coordinator or worker MUST be refused.
- **FR-016**: **Go on** MUST return the task for the trouble the question named. Until the user picks it, or the value in force becomes ON, or changes are requested, the task MUST NOT return, also not for being behind its base.
- **FR-017**: **Leave it** MUST close the question and keep the task held. The same trouble MUST NOT ask again while the task stays held; once the task left its phase for another reason, it asks again. The task MUST still say on the board what it waits for and that the user left it.
- **FR-018**: When the trouble clears, a new commit replaces it, or the task ends, the mark MUST go and the open question MUST close without an answer. New trouble MUST raise a new question.
- **FR-019**: Trouble reported again by a returned task MUST follow the same rule: the user is asked before the task returns, unless exactly that trouble was already handed over (then FR-010 and its equivalent for failed checks apply).
- **FR-020**: Returns after **Go on** MUST NOT count toward the limit of failed attempts.
- **FR-021**: The coordinator MUST be told once when a task becomes held, with the cause, and once when that ends and how. The message MUST say that only the user can answer.

**Audit**

- **FR-032**: Every change of either value and every **Go on** or **Leave it** MUST be in the audit log with the user, the time and the coordinator or task; a change of a value with the values before and after, an answer with the pull requests and commits it was about. A refused or unchanged request MUST add no entry.

**The worker**

- **FR-022**: The role instructions MUST state the rule for the value in force: with ON, fix failed checks and conflicts without asking; with OFF, end the turn and wait until the runtime says that the user gave the go-ahead, which nothing from the coordinator replaces.
- **FR-023**: In both versions the instructions MUST give the method for a conflict: merge `origin/main`, no rebase, no force push, resolve, push, report the pull request again.
- **FR-024**: The value in force MUST reach the worker's instructions at every start and resume. When none was sent, the instructions MUST be those of ON.
- **FR-025**: Automated contract tests MUST cover the instructions with ON, with OFF and without a value.
- **FR-026**: Every answer to a report of a pull request, every message about a return and every message that passes on the user's answer MUST state the rule in force at that moment, and the instructions MUST say that the latest such statement wins.

**Changes while work runs**

- **FR-027**: A change of either value MUST take effect at the next look at each task it reaches, without restarting or interrupting a worker.
- **FR-028**: When the value in force becomes ON, each held task MUST return for its trouble, also after **Leave it**, and its open question MUST close. Such a return counts as any return with ON.
- **FR-029**: When it becomes OFF, trouble already handed over MUST stay with the worker, and trouble not yet handed over, including a return still waiting for room, MUST be held and asked about.

**Unchanged, and documentation**

- **FR-030**: Requested review changes, returns of a branch that is behind its base (except while a task is held, FR-016), auto-start, and all behaviour with ON other than FR-009 to FR-011 MUST stay as they are.
- **FR-031**: The user guide MUST describe the setting, the override, the question and its two answers, the new blocked cause, what happens to a running worker when a value changes, and the messages agents see.

### Key Entities

- **Coordinator setting**: on or off, one per coordinator; absent means on.
- **Task override**: default, on or off, one per task; kept as long as the task.
- **Trouble**: which pull request and commit, which failed checks or conflict; tells the same trouble from new trouble.
- **Go-ahead question**: belongs to one task and one state of its trouble; open, answered (Go on, Leave it) or closed by itself.
- **Go-ahead mark**: the blocked cause of a held task, with whether the user left it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With no setting touched, 100% of the tested failed checks and conflicts on reported pull requests reach the worker without a user action, and no task is left standing with a conflict nobody was told about.
- **SC-002**: With the setting OFF, 0 tasks return for trouble in the tests before the user picks **Go on**, and every held task has at most one open question.
- **SC-003**: From the question under "Needs you" a user can let a task go on with one press, without opening another page.
- **SC-004**: A user can change the coordinator's value or a task's override in at most three presses from the coordinator's page.
- **SC-005**: A change of a value shows its effect on held tasks within one minute.
- **SC-006**: 0 of the tools offered to coordinators and workers can change a value or answer the question.

## Assumptions

- After **Leave it** a user who changes their mind sets the task's override to on; no further button is added. Once the task returned they can set it back to default, so that the next trouble asks again. The user guide says so.
- The go-ahead question takes no free text. To steer the worker the user writes to the coordinator or in the worker's chat, which gives no go-ahead.
- Owner and operator are the roles that already change a coordinator's projects, models and effort; the setting joins them.
- A branch that is behind its base without a conflict keeps its present rule, since the issue names only failed checks and conflicts.
- The instructions name `origin/main` as the issue does. Messages about a conflict name the pull request's real base, and the worker merges that one when it differs.
- A held task's worker session is stopped while it waits, as for other tasks in CI or REVIEW/SHIP.
- The existing pull request monitoring, questions, blocked marks and return messages are extended, not replaced.

## Out of Scope

- Requested review changes and auto-start.
- A project-level or installation-level value, and separate values for failed checks and conflicts.
- Any way for a coordinator or worker to propose or request a change of the setting.
- Changing the limit of failed attempts or its question.
