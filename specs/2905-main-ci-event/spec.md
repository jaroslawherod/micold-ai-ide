# Feature Specification: The coordinator is told when CI on main fails

**Feature Branch**: `task-7b8c3845`

**Created**: 2026-12-28

**Status**: Draft

**Input**: Issue #2905: "A failing CI on main goes unnoticed until someone looks, and blocks every merge. In: a runtime event to the coordinator when CI on main fails (and when it recovers). Acceptance: a failed run on main raises one event to the coordinator naming the run; a repeat of the same failure does not raise it again."

## Terms

- **Main**: the default branch of a GitHub repository, whatever its name.
- **Watched repository**: a GitHub repository of a project that a running coordinator has selected. A project can have several.
- **CI workflow**: a workflow of the repository that runs when commits are pushed to main.
- **Main run**: one run of a CI workflow for a commit of main, started by a push, by a schedule or by hand. A run for a pull request or a merge queue is none, and neither is one for another branch or a tag. A run that is started again (a re-run) stays the same run.
- **Result**: how a main run ended: *failed* when GitHub reports a failure, a timeout or a failure to start, *passed* when it reports success. A run that is waiting or in progress, or that was cancelled, skipped or ended in any other way, has no result.
- **Known result**: for one coordinator, one watched repository and one CI workflow, the result that the runtime last took into account, and its run. It is kept by the orchestrator.
- **Broken job**: a job of a CI workflow that failed in a run the runtime took into account and has not passed since in the same run started again or in a newer one that it took into account. A job that is skipped in a run, or is not in it, stays as it was.
- **Proven pass**: a run that passed, after which no job of the workflow is broken any more.
- **Newer run**: of two runs of one workflow, the one that GitHub created later.
- **Failure event**, **recovery event**: the two new events of this feature, `main_ci_failed` and `main_ci_recovered`.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The coordinator learns of a failure on main (Priority: P1)

A pull request merges and the CI run of main for that commit fails. Within a minute the coordinator has an event that names the run, its commit and the jobs that failed, with a link. It can look into the failure before the next merge is blocked, without anybody asking.

**Why this priority**: this is the whole problem of the issue: today nobody is told.

**Independent Test**: let a run on main of a watched repository end as failed, and read the coordinator's inbox within 60 seconds.

**Acceptance Scenarios**:

1. **Given** a running coordinator and a watched repository whose CI workflow passed last on main, **When** a newer main run of it fails, **Then** within 60 seconds the coordinator's inbox holds one `main_ci_failed` event that names the project, the repository, the workflow, the run with its page, the commit and the failed jobs, and the coordinator is woken as for a failed check of a watched pull request.
2. **Given** a coordinator that starts while the newest main run with a result is a failed one, **When** the runtime first reads the repository, **Then** scenario 1 holds for that run.
3. **Given** two CI workflows of one repository, **When** both fail on one commit, **Then** the coordinator gets one failure event for each, as each is a run of its own.
4. **Given** a main run that passes, waits, is in progress or was cancelled, **When** the runtime reads it, **Then** no failure event comes.
5. **Given** a pull request whose checks fail, **When** the runtime reads the repository, **Then** no failure event comes, and the events of the pull request come as today.
6. **Given** two running coordinators that have the repository's project selected and a third that has not, **When** a main run fails, **Then** each of the two gets one failure event and the third gets none.
7. **Given** a coordinator that is stopped, **When** a main run fails, **Then** it gets no event while it is stopped, and one within 60 seconds after it runs again if main still fails then.

---

### User Story 2 - The same failure is told once (Priority: P1)

Main stays red. The runtime reads the same failed run again and again, somebody starts it again and it fails again, or the orchestrator restarts. The coordinator is not told again.

**Why this priority**: it is the second acceptance criterion of the issue. The state is read all the time, so without this the coordinator would be woken for nothing all the time.

**Independent Test**: raise the failure event, then read the same state several times, restart the orchestrator, let the run fail again as a re-run, and count the events.

**Acceptance Scenarios**:

1. **Given** the coordinator was told of a failed run, **When** the runtime reads the repository any number of times while nothing changed, **Then** no further event comes.
2. **Given** the same, **When** the orchestrator restarts, **Then** no further event comes for that run.
3. **Given** the same, **When** the run is started again and fails again, **Then** no further event comes, and none comes while it is in progress.
4. **Given** the same, **When** a newer commit reaches main and its run fails in the same jobs, or in some of them, **Then** no further event comes.
5. **Given** the same, **When** GitHub cannot be read for a while and then shows the same failure, **Then** no further event comes.

---

### User Story 3 - The coordinator learns that main is well again (Priority: P2)

A fix merges and the next run of main passes, or the failed run is started again and passes. The coordinator gets one event that says so, and can go on with what waited for it.

**Why this priority**: without it the coordinator must keep looking at main, or keeps holding work back. The failure event alone is already of use.

**Independent Test**: raise a failure event, let a newer run or the re-run pass, and read the inbox. Then let a later run fail and see a new failure event.

**Acceptance Scenarios**:

1. **Given** the coordinator was told that a workflow fails on main, **When** a newer main run of that workflow passes, **Then** within 60 seconds its inbox holds one `main_ci_recovered` event that names the project, the repository, the workflow, the run that passed with its page and its commit.
2. **Given** the same, **When** the failed run itself is started again and passes, **Then** scenario 1 holds for it.
3. **Given** the same, **When** only a run of another workflow passes, or a newer run is waiting, in progress or cancelled, **Then** no recovery event comes.
4. **Given** the same and an older run that had passed, **When** the failed run is started again and is in progress, **Then** no recovery event comes.
5. **Given** the same, **When** a newer run passes in which a job that had failed was skipped, as after a change to the documentation only, **Then** no recovery event comes, and one comes with the next run that passes and in which that job passes.
6. **Given** the coordinator was told of the recovery, **When** a later run of the workflow fails, **Then** a new failure event comes.
7. **Given** a workflow the coordinator was never told of as failing, **When** its runs pass, **Then** no event comes.

### Edge Cases

- **A newer run is cancelled or still waits**: with quick merges GitHub drops the waiting runs in between, so the newest commit often has no result. The newest run with a result counts, also when its commit is not the newest one of main.
- **An older run ends after a newer one**: it changes nothing. Main is judged by the newest result.
- **The run of the known result is started again**: while it is in progress it has no result, and the known result stays. An older run does not take its place.
- **A run failed and a newer one passed between two reads**, as while the orchestrator was down: only the newest result counts. A coordinator that was not told of the failure gets no event.
- **A job failed but its run is still in progress**: the event waits for the end of the run. The 60 seconds count from there.
- **A cancelled run in which a job had failed**: no result. An accepted limit.
- **A workflow that does not run on pushes** (a nightly job of its own, dependency updates): not watched, as it does not say that main is broken. A scheduled run of a CI workflow counts.
- **A CI workflow that was removed or switched off while it failed**: no recovery event comes, as none of its runs passes. Its last failure can still be told once to a coordinator that starts later.
- **No run at all, or no workflow**: no event.
- **A later run passes without having run the broken jobs**: a workflow can skip jobs by the paths a push touches, as this repository's does. Such a run is no recovery, and the workflow stays told as failing.
- **A run passed while a job is broken, and its jobs cannot be read**: this counts as GitHub that cannot be read. The runtime tries again and says nothing until it knows.
- **A broken job was renamed or removed**: no later run proves that it passes, so no recovery event comes for that failure. An accepted limit: a job that is missing cannot be told from one that was skipped.
- **CI outside GitHub Actions** that reports only a commit status: not watched.
- **GitHub cannot be read** (no token for the repository, no access, a refused token, the request limit, an outage): no event of this feature comes, the known result stays, and the runtime tries again. A failure that is still there after that is told then.
- **The failed jobs cannot be read, or there are none** (a run that failed to start): the event comes all the same and says that no job is named, and the next run that passes is a recovery.
- **Very many failed jobs or very long names**: the event names the first 20 jobs and says how many more there are; the event keeps the size limit of messages, and a cut never breaks a character.
- **Several coordinators have the repository**: each gets its own events, and what one was told does not count for another.
- **A repository that belongs to several selected projects of one coordinator**: one event, naming one of those projects.
- **A coordinator that does not run** (stopped, failed or being recovered): it gets no event. When it runs again it is told what then differs from what it was told before.
- **A project the coordinator no longer has selected**: no event, also no recovery. When it is selected again, what the coordinator was told before still counts.
- **The coordinator is in a turn**: the event waits in its inbox, and it is told of it as of other events.
- **The orchestrator stops between storing an event and noting it as told**: after the start the event is not stored a second time.
- **The default branch is renamed or another one is chosen**: from then on the runs of the new default branch count, and the known results begin anew, so a failure that is still there on it is told once more.
- **Clients**: the feature has no screen, so browsers do not differ.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The runtime MUST watch the main runs of every watched repository, without anybody asking for it, as long as a coordinator that has it selected runs.
- **FR-002**: When the newest main run with a result of a CI workflow has *failed*, and this is not the same failure as the one the coordinator was last told of and that has not recovered (FR-006), the runtime MUST store one `main_ci_failed` event for the coordinator.
- **FR-003**: When the newest main run with a result of a CI workflow is a proven pass, and the coordinator was last told that this workflow fails, the runtime MUST store one `main_ci_recovered` event for the coordinator.
- **FR-004**: The event MUST be stored within 60 seconds of the end of the run while GitHub can be read. After an outage of GitHub, a start of the coordinator or a start of the orchestrator, the 60 seconds count from its end.
- **FR-005**: Each event MUST name the project, the repository, the workflow, the run with its number and page, and the full commit. The failure event MUST also name the failed jobs, at most 20, with the number of the others.
- **FR-006**: The runtime MUST NOT store a second failure event for the same failure. These are the same failure: the same run read again, the same run started again and failed again, and a newer run of the workflow in which only jobs fail that were broken already. A failure whose jobs cannot be read, or that has none, is the same failure as any other of its workflow until a proven pass. [NEEDS CLARIFICATION: main is already told as failing, and a newer run of the same workflow fails in a job that did not fail before. Is that a new failure that raises a second event, or does it stay silent until main recovers?]
- **FR-007**: FR-002, FR-003 and FR-006 MUST hold over a restart of the orchestrator, also one between the storing of an event and the noting of it.
- **FR-008**: A run without a result, and a run older than the run of the known result, also while that run is in progress again, MUST change nothing. A run that passed without being a proven pass MUST raise no event, and the workflow stays told as failing. When another branch becomes the default branch, the known results of the repository MUST begin anew.
- **FR-009**: When GitHub cannot be read, the runtime MUST store no event of this feature, keep the known result, try again, and write the kind of the reason to its log, without a secret.
- **FR-010**: Each coordinator MUST have its own known results, and MUST get events only for repositories of projects it has selected, and only while it runs.
- **FR-011**: Both events MUST wake the coordinator in the way the `ci_failed` notice of a watched pull request does, and MUST go to the coordinator only, not to a worker.
- **FR-012**: Each event MUST say in its own text what it means and that the runtime starts no fix by itself, so that the coordinator can act on it without further instructions.
- **FR-013**: The watching MUST make at most 300 requests to GitHub in an hour for one repository and one token, however many coordinators have it selected, and MUST use the project's own token as the reading of pull requests does.
- **FR-014**: The events and states of watched pull requests, the board and the merge rules MUST stay as they are.
- **FR-015**: The user guide MUST name both events, when they come and when not, and what the project's token must be allowed to read for them.

### Out of scope

- Starting a fix, holding merges back or changing a task because main fails: the coordinator decides.
- Showing the state of main in the client, also in the coordinator view (#2890).
- A tool with which the coordinator asks for the state of main, or chooses workflows to watch or to leave out.
- Role-context prompts (#2894): the coordinator's prompt stays as it is, which is why FR-012 asks for events that explain themselves.
- Counts of full contexts (#2892), automatic compaction (#2891) and the GitHub access of sessions (#2816).
- Other branches than main, and CI outside GitHub Actions.
- Telling the coordinator that main's CI cannot be read.

### Key Entities

- **Known result**: what one coordinator was last told or, when nothing had to be told, what was last read, for one CI workflow of one repository: passed or failed, the run and its commit, and the broken jobs.
- **Main CI event**: a message of the runtime to one coordinator about one main run: failed or recovered, the project, the repository, the workflow, the run, the commit and, for a failure, the failed jobs.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 100% of the tested failures of main the coordinator has the event within 60 seconds of the end of the run, where before it had none.
- **SC-002**: However long a tested failure lasts, and over at least one restart of the orchestrator and one re-run, its coordinator gets exactly one failure event for it.
- **SC-003**: In 100% of the tested recoveries the coordinator gets exactly one recovery event within 60 seconds of the end of the run that passed.
- **SC-004**: In 0 of the tested cases does a cancelled, waiting or running run, a run of another workflow or a run of a pull request raise a failure or a recovery event.
- **SC-005**: From every tested event alone, without another lookup, a reader can open the page of the run and tell the commit and, for a failure whose jobs could be read, the failed jobs.

## Assumptions

- "CI on main" in the issue means GitHub Actions runs, as its acceptance speaks of a run. The newest commit's overall check state is not enough: in this repository a newer push replaces the waiting CI run, and then the commit shows only the green checks of another workflow, which would read as a recovery.
- Every workflow that runs on a push to main counts, also one that releases or deploys: its failure on main goes just as unnoticed, no setting says which workflows block merges, and the event names the workflow so that the coordinator can judge.
- A run counts when it ended. In this repository a run takes one to two hours, and a failure is known at its end.
- The project's token that reads pull requests today can also be allowed to read workflow runs. A token that is not allowed to is treated as "cannot be read".
- A coordinator is told of a failure that is older than the coordinator itself, because main is still broken then.
