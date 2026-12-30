# Feature Specification: The coordinator is told when CI on main fails

**Feature Branch**: `task-7b8c3845`

**Created**: 2026-12-28

**Status**: Implemented

**Input**: Issue #2905: "A failing CI on main goes unnoticed until someone looks, and blocks every merge. In: a runtime event to the coordinator when CI on main fails (and when it recovers). Acceptance: a failed run on main raises one event to the coordinator naming the run; a repeat of the same failure does not raise it again."

## Terms

- **Main**: the default branch of a GitHub repository, whatever its name.
- **Watched repository**: a GitHub repository of a project that a running coordinator has selected. A project can have several.
- **CI workflow**: a workflow of the repository that runs when commits are pushed to main.
- **Main run**: one run of a CI workflow for a commit of main, started by a push, by a schedule or by hand. A run for a pull request or a merge queue is none, and neither is one for another branch or a tag. A run that is started again (a re-run) stays the same run.
- **Result**: how a main run ended: *failed* when GitHub reports a failure, a timeout or a failure to start, and also when it reports a cancelled run in which it reports a job as failed or timed out; *passed* when it reports success. A run that is waiting or in progress, or that was cancelled without such a job, was skipped or ended in any other way, has no result.
- **Job result**: in a *failed* run, a job that failed, ran out of time or was cut off has failed, and a job that passed has passed. In a *passed* run, every job that ran has passed, also one whose failure the workflow tolerates. A job that was skipped, or is not in the run, has no result there. A failed run in which no job failed, as one that could not start, counts as one failed job without a name, which passes when that run, started again, or a newer run passes.
- **Broken job**: a job of a CI workflow whose newest job result is *failed*. The newest is the one from the newest run that gives the job a result, whichever run ended first.
- **Main fails** (for a workflow): at least one of its jobs is broken. **Main is well**: none is.
- **Told as failing**: for one coordinator, one watched repository and one CI workflow, a failure event was stored and no recovery event after it.
- **Told job**: for the same three, a job that was broken when a failure event was stored, also when the event did not name it for want of room. A recovery event ends this for all jobs of the workflow; the passing of one job alone does not.
- **Newer run**: of two runs of one workflow, the one that GitHub created later.
- **Failure event**, **recovery event**: the two new events of this feature, `main_ci_failed` and `main_ci_recovered`.

## Clarifications

### Session 2026-12-28

- Q: While the coordinator is told of a workflow as failing, a run of it fails in a job that had not failed before. Is that a new failure that raises a second event, or is it silent until main recovers? → A: A new failure: one more failure event, once for each such job, which says which jobs are new. The issue wants an event for a failed run and exempts only "a repeat of the same failure"; the events of pull requests are silent only on the same failing state too. _(agent-resolved: issue #2905#Acceptance; specs/2778-coordinator-web/spec.md#FR-073)_

### Session 2026-12-29

- Q: A job of a main run hits its time limit. GitHub ends the job, and with it the whole run, as cancelled and not as timed out. Is the coordinator told? → A: Yes, by the jobs: a cancelled run counts as failed when a job in it ended as failed or timed out, as the summary job of this repository's CI does then. Any other cancelled run still has no result. _(user, the escalation of review A)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The coordinator learns of a failure on main (Priority: P1)

A pull request merges and the CI run of main for that commit fails. Within a minute the coordinator has an event that names the run, its commit and the jobs that failed, with a link. It can look into the failure before the next merge is blocked, without anybody asking.

**Why this priority**: this is the whole problem of the issue: today nobody is told.

**Independent Test**: let a run on main of a watched repository end as failed, and read the coordinator's inbox within 60 seconds.

**Acceptance Scenarios**:

1. **Given** a running coordinator, a watched repository and a CI workflow that is well on main, **When** a newer main run of it fails, **Then** within 60 seconds the coordinator's inbox holds one `main_ci_failed` event that names the project, the repository, the workflow, the run with its page, the commit and the failed jobs, and the coordinator is woken as for a failed check of a watched pull request.
2. **Given** a coordinator that starts while the newest main run with a result is a failed one, **When** the runtime first reads the repository, **Then** scenario 1 holds for that run.
3. **Given** two CI workflows of one repository, **When** both fail on one commit, **Then** the coordinator gets one failure event for each, as each is a run of its own.
4. **Given** a main run that passes, waits, is in progress or was cancelled without a failed job, **When** the runtime reads it, **Then** no failure event comes.
5. **Given** a pull request whose checks fail, **When** the runtime reads the repository, **Then** no failure event comes, and the events of the pull request come as today.
6. **Given** two running coordinators that have the repository's project selected and a third that has not, **When** a main run fails, **Then** each of the two gets one failure event and the third gets none.
7. **Given** a coordinator that is stopped, **When** a main run fails, **Then** it gets no event while it is stopped, and one within 60 seconds after it runs again if main still fails then.
8. **Given** a nightly run in progress and a newer run that passed but skipped the nightly's job "e2e", **When** the nightly fails in "e2e", **Then** scenario 1 holds for the nightly run.
9. **Given** a job of a main run that hits its time limit, so that GitHub cancels the job and the run, and a job after it that fails for that, **When** the run ends, **Then** scenario 1 holds for it, and the event names both jobs.

---

### User Story 2 - The same failure is told once (Priority: P1)

Main stays red. The runtime reads the same failed run again and again, somebody starts it again and it fails again, or the orchestrator restarts. The coordinator is not told again.

**Why this priority**: it is the second acceptance criterion of the issue. The state is read all the time, so without this the coordinator would be woken for nothing all the time.

**Independent Test**: raise the failure event, then read the same state several times, restart the orchestrator, let the run fail again as a re-run, and count the events.

**Acceptance Scenarios**:

1. **Given** the coordinator was told of a failed run, **When** the runtime reads the repository any number of times while nothing changed, **Then** no further event comes.
2. **Given** the same, **When** the orchestrator restarts, **Then** no further event comes for that run.
3. **Given** the same, **When** the run is started again and fails again in the same jobs, or in some of them, **Then** no further event comes, and none comes while it is in progress.
4. **Given** the same, **When** a newer commit reaches main and its run fails in the same jobs, or in some of them, **Then** no further event comes.
5. **Given** the same, **When** GitHub cannot be read for a while and then shows the same failure, **Then** no further event comes.
6. **Given** the coordinator was told of a failure in the job "lint", **When** a newer run fails in "lint" and "e2e", or in "e2e" alone, **Then** one further `main_ci_failed` event comes within 60 seconds that names that run and the broken jobs and says that "e2e" is new, and none comes when "e2e" fails again.
7. **Given** the coordinator was told of failures in "lint" and "e2e", **When** "e2e" passes and later fails again while "lint" stayed broken, **Then** no further event comes.

---

### User Story 3 - The coordinator learns that main is well again (Priority: P2)

A fix merges and the next run of main passes, or the failed run is started again and passes. The coordinator gets one event that says so, and can go on with what waited for it.

**Why this priority**: without it the coordinator must keep looking at main, or keeps holding work back. The failure event alone is already of use.

**Independent Test**: raise a failure event, let a newer run or the re-run pass, and read the inbox. Then let a later run fail and see a new failure event.

**Acceptance Scenarios**:

1. **Given** the coordinator was told that a workflow fails on main, **When** a newer main run of that workflow passes, **Then** within 60 seconds its inbox holds one `main_ci_recovered` event that names the project, the repository, the workflow, the run that passed with its page and its commit.
2. **Given** the same, **When** the failed run itself is started again and passes, **Then** scenario 1 holds for it.
3. **Given** the same, **When** only a run of another workflow passes, or a newer run is waiting, in progress or was cancelled without a failed job, **Then** no recovery event comes.
4. **Given** the same and an older run that had passed, **When** the failed run is started again and is in progress, **Then** no recovery event comes.
5. **Given** the same, **When** a newer run passes in which a broken job was skipped, as after a change to the documentation only, **Then** no recovery event comes, and one comes with the next run in which that job passes and after which no job is broken.
6. **Given** the coordinator was told of the recovery, **When** a later run of the workflow fails, **Then** a new failure event comes.
7. **Given** a workflow the coordinator was never told of as failing, **When** its runs pass, **Then** no event comes.

### Edge Cases

- **A newer run is cancelled or still waits**: with quick merges GitHub drops the waiting runs in between, so the newest commit often has no result. The runs with a result count, also when their commit is not the newest one of main.
- **An older run ends after a newer one**, as a nightly run beside the runs of pushes: it counts for the jobs that the newer one did not run. A job that failed in the older run and passed in the newer one is not broken.
- **A run is started again**: while it is in progress, its earlier job results stand.
- **A job failed and passed in a newer run between two reads**, as while the orchestrator was down: it is not broken when the runtime looks, so a coordinator that was not told of the failure gets no event.
- **Several runs of one workflow fail between two reads**: one failure event comes. It names the newest of them in which a broken job failed that the coordinator was not told of, and all broken jobs.
- **A job failed but its run is still in progress**: the event waits for the end of the run. The 60 seconds count from there.
- **A cancelled run in which a job had failed**: a failed run, as one with a job that hit its time limit. Its jobs count as those of any failed run, so the jobs that were cut off are broken and those that passed have passed.
- **A cancelled run in which no job had failed**, as one that was replaced while it waited, and has no jobs: no result. This is also so when a job hit its time limit in a workflow that has no job that fails for that: GitHub reports only cancelled jobs, which look like a stop by hand. An accepted limit.
- **A run that somebody stops by hand while a job fails for it**, as a summary job that always runs: it counts as failed and is told. An accepted limit, as GitHub reports it like a time limit.
- **A workflow that does not run on pushes** (a nightly job of its own, dependency updates): not watched, as it does not say that main is broken. A scheduled run of a CI workflow counts.
- **A CI workflow that was removed or switched off while it failed**: no recovery event comes, as none of its runs passes. Its last failure can still be told once to a coordinator that starts later.
- **An older failure at the first read**: a job that failed more than 24 hours before, and that every run since then skipped, is not known as broken, so it is not told. An accepted limit: the runtime does not search the history of a repository.
- **No run at all, or no workflow**: no event.
- **A later run passes without having run the broken jobs**: a workflow can skip jobs by the paths a push touches, as this repository's does. Such a run is no recovery.
- **The jobs of a run cannot be read**: this counts as GitHub that cannot be read. The run counts when its jobs are known, and nothing is said of it before.
- **A broken job was renamed or removed**: no later run proves that it passes, so no recovery event comes for that failure. An accepted limit: a job that is missing cannot be told from one that was skipped.
- **CI outside GitHub Actions** that reports only a commit status: not watched.
- **GitHub cannot be read** (no token for the repository, no access, a refused token, the request limit, an outage): no event of this feature comes, what is known stays, and the runtime tries again. A failure that is still there after that is told then.
- **A run failed and no job of it did**, as a run that could not start: the event comes all the same and says that no job is named. For one workflow these failures are all the same job without a name, so a second one is a repeat.
- **Very many failed jobs or very long names**: the event names 20 jobs, the new ones first, and says how many more there are; the event keeps the size limit of messages, and a cut never breaks a character.
- **Several coordinators have the repository**: each gets its own events, and what one was told does not count for another.
- **A repository that belongs to several selected projects of one coordinator**: one event, naming one of those projects.
- **A coordinator that does not run** (stopped, failed or being recovered): it gets no event. When it runs again it is told what then differs from what it was told before.
- **A project the coordinator no longer has selected**: no event, also no recovery. When it is selected again, what the coordinator was told before still counts.
- **The coordinator is in a turn**: the event waits in its inbox, and it is told of it as of other events.
- **The orchestrator stops between storing an event and noting it as told**: after the start the event is not stored a second time.
- **The default branch is renamed or another one is chosen**: from then on the runs of the new default branch count, and what is known of the repository begins anew, so a failure that is still there on it is told once more. The runtime notices the change within 5 minutes; until then the runs of the old default branch count. An accepted limit of FR-013.
- **A run outside the newest 30 is started again and ends between two reads**: the runtime reads every 40 seconds, and such a run is in no list of running ones. If a job is known as broken from it, or it was known as waiting, its result is found when the runtime next looks at that run by itself: up to 80 seconds later for each such run. Any other such run is not found, unless GitHub was not read in between and the run was created in the last 24 hours. An accepted limit of FR-013.
- **A repository that was renamed or moved on GitHub** while the project keeps its old address: this counts as GitHub that cannot be read, so no event comes and the log says so, until the project has the new address. An accepted limit.
- **A workflow that gives its runs titles of their own** (`run-name`): GitHub does not name the workflow in its runs then, so the events name its file. The title of a scheduled run, or of one started by hand, is the name of its workflow, which looks the same: a workflow with only such runs is named by its file too, until another run gives its name.
- **More to read than FR-013 allows**, as when more than about 50 main runs end in an hour, cancelled ones included, or after days in which nothing was read: the events of the workflows that still have unread runs come later than 60 seconds, as soon as the runs are read, never wrongly. An accepted limit.
- **Clients**: the feature has no screen, so browsers do not differ.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The runtime MUST watch the main runs of every watched repository, without anybody asking for it, as long as a coordinator that has it selected runs.
- **FR-002**: When a CI workflow has a broken job that is no told job of the coordinator, the runtime MUST store one `main_ci_failed` event for the coordinator, naming the newest run in which such a job failed. Several such jobs known at one time make one event.
- **FR-003**: When main is well for a CI workflow that the coordinator is told of as failing, the runtime MUST store one `main_ci_recovered` event for the coordinator, naming the newest run in which a job that was broken before passed, whatever the result of that run as a whole.
- **FR-004**: The event MUST be stored within 60 seconds of the end of the run while GitHub can be read. After an outage of GitHub, a start of the coordinator or a start of the orchestrator, the 60 seconds count from its end. FR-013 goes before this requirement: the edge cases name where an event may come later.
- **FR-005**: Each event MUST name the project, the repository, the workflow, the run with its number and page, and the full commit. The failure event MUST also name the broken jobs, at most 20, with the number of the others. When the coordinator is already told of the workflow as failing, the event MUST say so and say which of the broken jobs are new, and these come first.
- **FR-006**: The runtime MUST NOT store a second failure event for the same failure. A failure is the same when every broken job is a told job of the coordinator: the same run read again, the same run started again and failed again in those jobs, a newer run that fails only in them, and a told job that passed and fails again before a recovery event.
- **FR-007**: FR-002, FR-003 and FR-006 MUST hold over a restart of the orchestrator, also one between the storing of an event and the noting of it.
- **FR-008**: The runtime MUST judge a job by its newest job result (Terms). At its first read of a repository, and after each change of its default branch, it MUST take into account the main runs with a result that were created in the last 24 hours, and no others; when none of these passed or failed without being cancelled, also the newest main run that did, and the cancelled ones with a result that are newer than it; both only as far as they are among the newest 30 ended runs of their kind (push, schedule, by hand). After that it MUST take into account every main run created since then or in the last 24 hours, and each run in which a job failed that it knows as broken, when that run is started again, but for the accepted limits of the edge cases. A job it knows as broken MUST stay broken, however old, until it passes. A run without a result MUST change nothing. When another branch becomes the default branch, what is known of the repository MUST begin anew.
- **FR-009**: When GitHub cannot be read, the runtime MUST store no event of this feature, keep what it knows, try again, and write the kind of the reason to its log, without a secret.
- **FR-010**: What one coordinator was told MUST NOT count for another, and a coordinator MUST get events only for repositories of projects it has selected, and only while it runs.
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

- **State of main**: for one CI workflow of one repository, the newest result of each job with its run and commit, and for each coordinator whether it is told of the workflow as failing and its told jobs.
- **Main CI event**: a message of the runtime to one coordinator about one CI workflow of main: failed or recovered, the project, the repository, the run and its commit and, for a failure, the failed jobs.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 100% of the tested failures of main the coordinator has the event within 60 seconds of the end of the run, where before it had none.
- **SC-002**: However long a tested failure lasts, and over at least one restart of the orchestrator and one re-run, its coordinator gets exactly one failure event for it, and exactly one more each time a job breaks that it was not told of.
- **SC-003**: In 100% of the tested recoveries the coordinator gets exactly one recovery event within 60 seconds of the end of the run that made main well.
- **SC-004**: In 0 of the tested cases does a waiting or running run, a cancelled run without a failed job, a run of another workflow or a run of a pull request raise a failure or a recovery event.
- **SC-005**: From every tested event alone, without another lookup, a reader can open the page of the run and tell the commit and, for a failure in which a job failed, the failed jobs.

## Assumptions

- "CI on main" in the issue means GitHub Actions runs, as its acceptance speaks of a run. The newest commit's overall check state is not enough: in this repository a newer push replaces the waiting CI run, and then the commit shows only the green checks of another workflow, which would read as a recovery.
- Every workflow that runs on a push to main counts, also one that releases or deploys: its failure on main goes just as unnoticed, no setting says which workflows block merges, and the event names the workflow so that the coordinator can judge.
- A run counts when it ended. In this repository a run takes one to two hours, and a failure is known at its end.
- The project's token that reads pull requests today can also be allowed to read workflow runs. A token that is not allowed to is treated as "cannot be read".
- A coordinator is told of a failure that is older than the coordinator itself, because main is still broken then.
