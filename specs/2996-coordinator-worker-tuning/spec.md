# Feature Specification: A coordinator diagnoses its workers and proposes changes to how they run

**Feature Branch**: `claude/project-thread-256ucw` (spec number = issue number)

**Created**: 2026-12-25

**Status**: Closed 2026-12-28 — shipped in PRs #2997 (design), #3009, #3058, #3103 and the close PR (some tests came after their code, see tdd/verification.md)

**Input**: Issue #2996 "Let a coordinator diagnose its workers and tune their environment": "A coordinator cannot see why a
worker fails (for example, it ran out of memory) and cannot change how workers run. It should read its workers' diagnostics
and propose changes to their settings, harness and start-up script, within limits the user controls."
The user, 2026-12-25: "Coordinator should ask about any worker change", "The change should wait for user confirmation",
"Not as dialog but in chat similar to questions", "The changes should be persistent in crd instances", "Don't implement another
way of passing the configuration".

**Builds on**: #2915 (a pod per worker), #2778 (coordinators, messages, inbox, harness repository), #2689 and #2794
(daemon templates, daemon instances and the listener).
**Depends on**: #2995 (worker status and the interrupted notice), open; see [Dependencies](#dependencies).

## Terms

*Worker*, *worker pod*, *unit*, *over*, *template* and *room* mean what they mean in `specs/2915-worker-pods/spec.md` (*Terms*).

- **Diagnostics**: what the runtime knows about one worker's health: its state and reason, resource use, start-up result and
  the settings it runs with.
- **Worker setting**: one named value that decides how a project's workers run. Each of these is one setting: memory, CPU,
  model, effort, start-up script, extra instructions, and each environment variable, skill, hook and MCP server by its name.
- **Project value**: a worker setting that a user confirmed for a project, stored in a custom resource. Without one, the template's or the product's default applies.
- **Custom resource**: an object of the `micold.dev` kinds in the cluster. Today a *DaemonTemplate* says what pods are made of and a
  *DaemonInstance* is one wanted daemon; the *listener* turns both into pods (#2689, #2794).
- **Proposal**: a coordinator's request to change one worker setting of one project. It is *open* until it is confirmed,
  declined, withdrawn, outdated or *replaced* by a newer one for the same setting.
- **Evidence record**: a failure or a high use that the runtime measured on a worker of the project, with its time and the value it was
  measured under, for example an out-of-memory kill at 6 GiB. It belongs to the project and outlives the worker (FR-040).
- **Evidence**: the evidence record that a proposal names.
- **Limits**: the smallest and largest memory and CPU of a worker, set by the administrator of the installation. A proposal may go above the
  largest only as an *above-limit proposal*, which says so to the user (FR-018). An *above-limit value* is one the user confirmed that way.
- **Start of a worker's environment**: a pod is made for the worker, or the container restarts inside the pod it has. Both begin
  without what an earlier start left outside the volume.
- **Start-up script**: a script that runs at every start of a worker's environment, before the worker's session. It is not a
  repository's own worktree setup script.

## Background: what exists today (read in the tree, main 5868417)

- Every worker pod gets the CPU and memory of its template's worker role (default 4 CPU, 6 GiB; `deploy/helm/micold/values.yaml`).
  #2915 FR-003 forbids that a coordinator or worker chooses anything about it.
- When a pod ends for want of memory, Kubernetes makes it again on the same volume, with the same memory, "and nobody is
  told" (`docs/user-guide/coordinators.md`, *A restart*).
- The daemon already measures its own memory use, limit and out-of-memory kills (`crates/micold-core/src/platform/memory.rs`,
  #2383). No coordinator can read them.
- The configuration of a worker pod's daemon is generated again at each pod start and has no start-up script
  (`crates/micold-core/src/fleet/provisioning/pod.rs`, `config_toml`). One set there by hand would be lost at the next start.
  This was read in the code, not tried out.
- A DaemonTemplate holds the image, CPU and memory per role, environment variables, volume and credentials, and its limit of places counts
  the instances that use it. The chart writes it, and the orchestrator may only read it (#2689 FR-011). A DaemonInstance names its template
  and can set nothing about its pod (#2689 FR-005).
- A worker's DaemonInstance is deleted when its pod is released, so nothing stored only there reaches a later worker.
- A change of a template's image, CPU, memory or environment replaces the pod of every running instance of it, one after the other by
  default, and interrupts their sessions (`docs/user-guide/daemon-templates.md`, *Template changes*).
- A question for the user stands above the transcript under **Chat** and under **Needs you**, and is answered in place. The one about
  checks that failed too often can be answered by the user only; what is typed to the coordinator is no answer to it.
- A coordinator can choose the model and effort of a session it creates (`create_session`, `create_worktree`), without a confirmation.
- A project has one harness repository, whose instructions, skills, hooks and MCP servers its workers use (#2778 FR-090 to FR-097).

## Clarifications

### Session 2026-12-25

- Q: May a coordinator still choose the model and effort of each worker it starts without asking? → A: Yes, as today, while the project has no
  confirmed value for that setting. Once it has one, using another waits for the user's confirmation. _(user, card of
  2026-12-25: a model or effort for one start needs a confirmation only when it differs from the confirmed project value)_ Effect: FR-020, US4.5.
- Q: What waits for the confirmation when a coordinator wants another model or effort than the project value for one worker? → A: A proposal to change
  the project value. The start with the other choice is refused; there is no value for one worker only.
  _(user, the same card; spec.md#Out of scope, FR-037)_ Effect: FR-020.
- Q: Which wins when the worker default of a coordinator (#2811) differs from the confirmed project value? → A: The confirmed project value. The start is not
  refused, since it named nothing. _(user, card of 2026-12-25: "Confirmed project value")_ Effect: FR-020.
- Q: What happens to an open proposal when a newer one for the same setting arrives? → A: The newer one replaces it, whichever coordinator of the project made it.
  An answer to the replaced one changes nothing. _(agent-resolved: design doc shown to the user, "One open proposal per setting; a newer one replaces
  it")_ Effect: US3.2, US3.9, FR-011, FR-015, FR-016, FR-033.
- Q: Can a value above the administrator's largest limit be proposed? → A: Yes. The user is shown that it is above the limit and can confirm it. The
  limit itself does not change, and the doubling rule and the smallest limit still refuse. _(agent-resolved: design doc shown to the user, row "Anything
  above a limit: You")_ Effect: US2.5, US2.8, FR-018, FR-019.
- Q: Is an above-limit value cut to the limit later? → A: Not by the limit it was confirmed against, nor by a higher one. When the administrator lowers the limit after the
  confirmation, the newer act counts and the value is cut, as any other. _(agent-resolved: spec.md#FR-019)_ Effect: FR-019, FR-032.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The coordinator learns why a worker failed (Priority: P1)

A worker's build uses all the memory of its pod and is killed. The coordinator gets a message that names the task and the
reason, reads the worker's diagnostics and can tell the user what happened, without anybody opening a cluster console.

**Why this priority**: Without the reason, neither the coordinator nor the user can choose a remedy. It is useful alone.

**Independent Test**: Make a worker exceed its memory; the coordinator has one message with the reason "out of memory", and
the diagnostics show the peak and the limit.

**Acceptance Scenarios**:

1. **Given** a running worker, **When** a process in its pod is killed for want of memory, **Then** its coordinator gets one
   message within 60 seconds that names the task and says "out of memory" with the limit, and the diagnostics show it.
2. **Given** a worker whose pod ended with an error, was evicted, or finds no room, **When** the coordinator reads its
   diagnostics, **Then** they show that reason, with the exit code when there is one, and the number of restarts.
3. **Given** a healthy worker, **When** the coordinator reads its diagnostics, **Then** it sees memory now, peak and limit, CPU
   use and limit, free disk, the start-up script's result, and each current setting with its source and allowed range.
4. **Given** a start-up script that printed a token, **When** the diagnostics are read, **Then** the token's value is masked.
5. **Given** a worker of another coordinator, **When** this coordinator asks for its diagnostics, **Then** it is refused as unknown.

---

### User Story 2 - More memory for a worker after the user confirms (Priority: P1)

After an out-of-memory kill the coordinator proposes 12 GiB instead of 6. The user sees the old value, the new value and the
reason, and confirms. The worker starts again with 12 GiB, keeps its files and goes on with its conversation. The project's
later workers get 12 GiB too.

**Why this priority**: This is the case the issue was filed for.

**Independent Test**: On the kind stack, make a worker run out of memory, propose more, assert that nothing changed, confirm,
and assert the new limit on the worker's next pod and that the conversation resumed.

**Acceptance Scenarios**:

1. **Given** a worker that ran out of memory at 6 GiB, **When** the coordinator proposes 12 GiB, **Then** the proposal shows in
   the coordinator's chat as a question does, with old value, new value, reason and evidence, and no pod or custom resource changes.
2. **Given** that open proposal, **When** the user confirms it, **Then** the project value is 12 GiB, and the worker that ran out
   of memory starts again with 12 GiB, with its files, and resumes its conversation.
3. **Given** another worker of the project that is in a turn, **When** the proposal is confirmed, **Then** that worker is not
   restarted; the next pod made for it has 12 GiB.
4. **Given** a confirmed value, **When** a worker's pod, the listener or the orchestrator restarts, or every worker of the project is
   done and its instance removed, **Then** the value is still in a custom resource and the next worker pod has it.
5. **Given** a value of 6 GiB, **When** the coordinator proposes more than 12 GiB (more than double), or less than the smallest limit, **Then** the
   proposal is refused at once with the allowed range, and the user is not asked.
6. **Given** a project whose workers never used more than 90% of their memory and had no out-of-memory kill, **When** the
   coordinator proposes more memory on its own, **Then** it is refused for want of evidence.
7. **Given** a worker that was busy when 12 GiB was confirmed and so still runs with 6 GiB, **When** it is killed for want of memory
   later, **Then** it starts again with 12 GiB without another proposal, with its files, and resumes its conversation.
8. **Given** a largest limit of 12 GiB and a worker that ran out of memory at 12 GiB, **When** the coordinator proposes 16 GiB, **Then** the proposal is open and says that
   16 GiB is above the administrator's limit of 12 GiB; **When** the user confirms it, **Then** the next worker pod has 16 GiB and the limit is still 12 GiB.

---

### User Story 3 - The user stays in control of every change (Priority: P1)

Proposals wait for the user as long as it takes. The user confirms or declines each one, sees who changed what and why, and
takes a change back.

**Why this priority**: The user made confirmation a condition of the feature.

**Independent Test**: Leave a proposal open over an orchestrator restart, decline it, let the coordinator repeat it, confirm
another and revert it.

**Acceptance Scenarios**:

1. **Given** an open proposal, **When** days pass or the orchestrator restarts, **Then** it is still open and nothing has changed.
2. **Given** an open proposal, **When** any coordinator of the project makes another one for the same setting that is not refused, **Then** the newer one stands in its
   place, one proposal is open, and nothing else has changed.
3. **Given** a declined proposal, **When** the coordinator proposes the same change again without new evidence, **Then** it is
   refused; **When** a worker has run out of memory again since, **Then** it is accepted.
4. **Given** confirmed changes, **When** the user opens the project's worker settings, **Then** each change is listed with the old
   and new value, the coordinator that proposed it, the user who confirmed it, the reason and the time.
5. **Given** a confirmed change in force, **When** the user reverts it, **Then** the value before it applies to the next worker
   pod, no running worker is restarted, and the revert is listed as a change.
6. **Given** a viewer, **When** they open a proposal, **Then** they can read it but not confirm, decline or revert.
7. **Given** an open proposal, **When** the coordinator, a worker or any other agent tries to confirm it, **Then** it cannot:
   no agent tool does that, and words typed to the coordinator are no confirmation.
8. **Given** an open proposal, **When** the user confirms or declines it, **Then** they do so in the chat or under **Needs you**, in place, as
   for a question; no dialog opens, before or after.
9. **Given** a user who reads a proposal for 10 GiB, **When** a newer one for 12 GiB replaces it and the user then presses *Confirm* on the one for 10 GiB,
   **Then** nothing changes, and the user is told that it was replaced and sees the newer one.

---

### User Story 4 - CPU, model and effort by proposal (Priority: P2)

The coordinator sees that workers use all their CPU, or that a task type fails with a light model, and proposes other values.

**Why this priority**: Same path as memory with small additions; less urgent than a worker that dies.

**Independent Test**: Propose and confirm a CPU value and a model; the next worker's pod and session have them.

**Acceptance Scenarios**:

1. **Given** workers held at their CPU limit, **When** a proposal for 8 CPU is confirmed, **Then** the next worker pod has 8 CPU.
2. **Given** a confirmed model and effort, **When** a worker is started without a choice of its own, **Then** its session has them.
3. **Given** a model the worker's CLI does not accept, **When** it is proposed, **Then** the proposal is refused, naming it.
4. **Given** a worker with a conversation, **When** a model change is confirmed, **Then** its conversation keeps its model.
5. **Given** a project without a confirmed model, **When** the coordinator starts a worker with a model it chose, **Then** it starts at once, without a
   confirmation; **Given** a confirmed model, **When** it starts one with another model, **Then** no worker starts and it is told to propose the change.

---

### User Story 5 - Start-up script and environment by proposal (Priority: P2)

Workers fail because a tool is missing. The coordinator proposes a start-up script that installs it, or a variable that
points to a cache. The user reads the whole script and confirms.

**Why this priority**: It ends a class of repeated failures, but builds on the proposals of stories 2 and 3.

**Independent Test**: Confirm a script that makes a tool available and a variable; the next worker finds both, also after its
container restarted in the same pod and after its pod was made again.

**Acceptance Scenarios**:

1. **Given** a proposed script, **When** the user opens the proposal, **Then** the whole new text and its difference from the
   current one are shown.
2. **Given** a confirmed script, **When** a worker's pod is made, is made again, or its container restarts inside the same pod, **Then**
   the script runs each time before the session starts or resumes, and the diagnostics show its last result, duration and masked last output.
3. **Given** a script that fails or runs over its time, **When** a worker starts, **Then** the session starts all the same, the
   coordinator gets one message, and the diagnostics show the failure.
4. **Given** a variable whose name or value looks like a secret, or a name the product sets itself, **When** it is proposed,
   **Then** it is refused with the reason, and the value is neither stored nor shown.
5. **Given** a confirmed variable that the harness repository's settings also set, **When** a worker starts, **Then** its session has the
   repository's value, and the diagnostics and the project's worker settings show the confirmed one as not in effect.

---

### User Story 6 - Harness additions by proposal (Priority: P3)

The coordinator notices that workers repeat a mistake and proposes extra instructions, a skill, a hook or an MCP server for
the project's workers. The repository's own harness stays as it is.

**Why this priority**: The most powerful change and the least urgent; it needs every guard of the earlier stories.

**Independent Test**: Confirm one addition of each kind; the next worker has them beside the repository's own, and no
repository file changed.

**Acceptance Scenarios**:

1. **Given** a repository with instructions and skills, **When** confirmed additions apply, **Then** a new worker has both, and
   its worktree shows no changed or new file from them.
2. **Given** an added skill, hook or MCP server with the name of one the repository has, **When** a worker starts, **Then** the
   repository's own is used, and the project's worker settings show that the added one is not in effect.
3. **Given** an addition that would widen permissions, or holds a credential, **When** it is proposed, **Then** it is refused.

### Edge Cases

- **No data**: a worker that is starting, unreachable or gone shows its last known values with their time; a value never measured
  reads as unknown, never as zero.
- **A kill that the pod survives**: only a child process, such as a build, was killed and the session goes on. It is reported
  all the same. If the worker is in a turn at the confirmation, it starts again only after that turn has ended.
- **A worker with the older memory runs out of it after the confirmation**: it does not go on with the old value. If its session was cut off, it starts
  again at once with the confirmed value; if only a child process was killed, it does so when the turn has ended.
- **Killed again before the user answers**: the pod comes back with its old memory as today. Further kills of the same worker
  while its message is unread are counted in the diagnostics and send no further message.
- **The worker is over or gone at the confirmation**: the value is stored for later workers and nothing is started.
- **The worker is over before the coordinator proposes**: its evidence record still supports a proposal for 30 days. An open proposal keeps its copy after that.
- **The custom resource cannot be written at the confirmation** (the cluster refuses or does not answer): the user is told so, the
  proposal stays open, nothing is listed as changed, and the user can confirm again.
- **The orchestrator stops in the middle of a confirmation**: after its restart the change is either in force and listed once, or not in
  force and the proposal still open.
- **Someone changes or deletes the custom resource in the cluster**: what it holds is in force; a value that differs from the last listed
  change shows with the source "changed in the cluster", and nothing writes the old value back.
- **The administrator changes the template or upgrades the installation**: project values stay and go before the template's; everything
  else of the new template, such as the image, reaches the project's workers as it does today (#2794).
- **A container that restarts inside the same pod** keeps the values of that pod, and runs that pod's start-up script again. Values change only
  with a new pod, which a worker killed for want of memory gets when a larger confirmed value waits (FR-028).
- **The bigger pod finds no room**: the worker shows as waiting for room with the size it asks for, its volume and work stay,
  its board item is BLOCKED with that cause and not as unreachable,
  the coordinator is told once, and the user can revert the change, which then applies to that waiting worker.
- **Two people answer at once**: the first answer counts; the second is told who answered and how.
- **The value or a limit changed while a proposal was open** (a revert, a new limit, another template value): a proposal whose old value no longer holds,
  or whose value is above a limit that was lowered or below one that was raised meanwhile, becomes outdated, cannot be confirmed, and the coordinator is told.
- **An administrator lowers a limit below a value in force**: the next worker pod gets the limit, and the settings say so. This holds for an
  above-limit value too, because the administrator's act is the newer one.
- **The template's own value is above the limit**: it stays in force; any raise is an above-limit proposal.
- **A newer proposal is refused**: the open one stays as it is.
- **The user confirms while a newer proposal arrives**: whichever is stored first counts. Either the older one is confirmed and the newer one is checked
  against the new value, or it is replaced and the confirmation changes nothing.
- **The coordinator whose newer proposal replaced another withdraws it**: the replaced one does not come back.
- **Two coordinators share a project**: the settings belong to the project and apply to the workers of both. The proposal says so. There is one open proposal per
  setting for the project, so one coordinator's newer proposal replaces the other's, which is told.
- **The coordinator is removed, or loses the project**: its open proposals there are withdrawn; confirmed values and the list stay.
- **The project is removed**: its values, with what holds them in the cluster, and its open proposals go with it; the audit log stays.
- **The coordinator is down when a worker dies**: the message waits and is delivered once when it is back.
- **Many workers fail together** (a node is lost): each unit gives one message, and the chat shows one pointer (#2778 FR-035).
- **An installation where the orchestrator makes no worker pods**: diagnostics show what is known and the rest as unavailable;
  proposals are refused with that reason.

**Browsers (Principle VI)**: proposals, the settings list and the revert work the same in Chromium, Firefox and WebKit, at phone
width, by keyboard and with a screen reader. An answer given in one window shows in the others without a reload.

## Requirements *(mandatory)*

### Functional Requirements

**Diagnostics**

- **FR-001**: A coordinator MUST be able to read the diagnostics of each worker it started, including one that ended, until its
  unit is over and its pod released. A worker of another coordinator MUST be refused as unknown.
- **FR-002**: The diagnostics MUST hold: the worker's status as #2995 defines it; the reason of its last failure as one of out of
  memory, ended with an error (with exit code), evicted, no room, start-up script failed, could not start (with the cause of #2915
  FR-009), or unknown; its time; the count of restarts; memory now, peak and limit; CPU use and limit; free disk; the start-up
  script's result; and every worker setting in force with its value, source (template, product default, chosen at its start,
  project value, or changed in the cluster), whether a newer value waits for its next pod, and, for memory and CPU, the allowed range. The source is left out when it cannot be known, and a size that is unknown has only its allowed range.
- **FR-003**: Measured values of a reachable worker MUST be at most 30 seconds old and carry their time. The peak and the last
  failure MUST outlive the pod they were measured in, while the unit is not over. What supports a proposal is kept longer (FR-040).
- **FR-040**: The runtime MUST keep an evidence record per project for each failure of FR-002, each peak of memory above 90% of the limit and each use of CPU
  above 90% of the limit over one minute or longer: what was measured, when, the value in force on that worker, and the task. It MUST be kept for 30 days after its last time,
  also after the unit is over, its pod is released or its coordinator is removed, and over a restart of the orchestrator; it goes with the project. Repeats
  of one kind on one worker under the same value are one record with a count and the last time.
  A coordinator MUST be able to read the records of the projects in its selection;
  those of another coordinator's worker show only what this requirement lists. An open proposal MUST keep its own copy of the evidence it names, for as
  long as the proposal is kept, and a check at the confirmation (FR-016) uses that copy.
- **FR-004**: Diagnostics, messages and proposals MUST NOT contain a secret's value, a raw pod log, or the name of a pod or daemon
  (#2778 FR-013). The start-up script's output MUST be masked for secrets and limited to its last 4 KiB.
- **FR-005**: When a worker's process is killed for want of memory, its pod ends with an error or is evicted, or it cannot start,
  its coordinator MUST get one durable message within 60 seconds, naming the task, the reason and where to read more. The
  coordinator MUST NOT need to poll. Where #2995 or #2915 already sends a message for the same event, that one message MUST carry
  the reason, and no second one is sent. While a worker's message is unacknowledged, a repeat of the same reason sends none.

**Proposals**

- **FR-006**: A coordinator MUST be able to propose a change of one worker setting, or its removal (back to the default), for a project
  in its selection, with a reason of 1 to 2,000 characters. The answer MUST come at once: the proposal is open, or refused and why.
- **FR-007**: No worker setting MUST change, and no pod MUST be started or restarted for a change, before a user has confirmed it.
  This holds for every setting and every size of change, also one that only lowers a value. Until then no custom resource MUST change.
- **FR-008**: Only an owner or operator MUST be able to confirm or decline, by answering the proposal itself (FR-010). A viewer can read. No
  agent tool or message MUST be able to confirm or decline: unlike a worker's question, a proposal MUST NOT be answerable by the coordinator
  (#2778 FR-031, FR-033), and what a user types to the coordinator in the chat MUST NOT count as an answer.
- **FR-009**: An open proposal MUST show the project, the setting, the old and the new value, the reason, the evidence, the
  coordinator, the time, which workers it affects, whether one is started again for it, that it is above the administrator's limit with that limit (FR-018), and
  the value of the open proposal it replaced. Texts (script, instructions, skill, hook, MCP
  server) MUST be shown whole and as a difference from the current one. The reason and texts are shown as plain text; a long text
  folds out in place.
- **FR-010**: An open proposal MUST appear and be answered as a question for the user is: above the transcript in the coordinator's chat and
  under **Needs you**, with the options *Confirm* and *Decline* and an optional note, in the counts of waiting questions, and with the one
  notification a new question gives. A note without an option is no answer. There MUST be no dialog and no confirm card of
  another kind, also not as a second step. It MUST stay open without a time limit and over any restart. An answer in one place MUST close it in all.
- **FR-011**: There MUST be at most one open proposal per setting and project, also with calls at the same moment. A newer proposal that passes every check
  MUST replace the open one, whichever coordinator made it, and is a new question to the user (FR-010); a refused one MUST leave the open one as it is. A
  replaced proposal is closed: it leaves every place it is shown in as open, MUST NOT come back, and an answer to it MUST change nothing and MUST NOT count for the newer one. A
  proposal with the same value, reason and evidence as the open one of the same coordinator MUST NOT replace it: the answer names the open one.
  The coordinator that made a proposal MUST be able to withdraw it.
- **FR-012**: After a decline, a proposal for the same setting and project that asks for the same value, or for memory and CPU a value
  in the same direction, MUST be refused unless it names evidence whose last time is after the decline, or FR-014 applies. For settings other
  than memory and CPU, evidence is any failure in the project's evidence records (FR-040).
- **FR-013**: A proposal to raise memory MUST name evidence from a worker of the project under the current value: an out-of-memory
  kill, or a peak above 90% of the limit. A proposal to raise CPU MUST name a use above 90% of the limit over one minute or longer.
  The runtime MUST check the evidence against the project's evidence records (FR-040), also when that worker is over; the coordinator's word is not enough.
- **FR-014**: When the user asked for a change, the coordinator MAY propose it without the evidence of FR-012 and FR-013. The runtime
  MUST accept that only when a user has written to this coordinator's chat since the last proposal it made on that ground for this
  setting and since the last decline, and the proposal MUST then say "The coordinator says that you asked for this; no measurement
  supports it". The confirmation is needed all the same.
- **FR-015**: The coordinator MUST get one message when its proposal is confirmed, declined (with the user's optional note of up to
  2,000 characters), outdated, or replaced by another coordinator's proposal.
- **FR-016**: A proposal MUST be checked again when it is confirmed. If its old value or the setting's rules no longer
  allow it, or a limit was changed so that its value is now below the smallest, or was lowered while its value is above the largest, it MUST become outdated and change
  nothing. The first answer wins; a later one is told who answered and how, and an answer to a replaced proposal is told that and shown the newer one. A confirmation MUST
  count only once the value is in its custom resource; when that cannot be written, the user is told and the proposal stays open.

**Limits**

- **FR-017**: The administrator MUST be able to set the smallest and largest memory and CPU of worker proposals in the Helm values of the
  installation. The defaults MUST be 1 to 12 GiB and 0.5 to 8 cores. No tool or page MUST change them.
- **FR-018**: A proposal below the smallest limit, or that raises memory or CPU to more than double the value in force, MUST be refused
  with the allowed range. One above the largest limit MUST be accepted as an above-limit proposal when every other rule allows it: it needs the same evidence
  (FR-013, FR-014), MUST say "Above the administrator's limit of <limit>", and is confirmed like any other. Confirming it MUST NOT change the limit, and
  the next proposal above the limit MUST say so again.
- **FR-019**: A project value outside the limits MUST be cut to the nearest limit for the next worker pod, and the project's worker settings and the diagnostics MUST
  say so. There is one exception: an above-limit value MUST stay in force uncut while the largest limit is not lower than the one it was confirmed against, and they
  MUST show it as above the limit. That it is one, and against which limit, MUST be kept with the value in the custom resource (FR-026). So a value is cut when the administrator lowers the limit
  after the confirmation, and when it was written in the cluster without that mark.

**What can be proposed**

- **FR-020**: Memory, CPU, model and effort MUST be possible settings. A model or effort that the worker's CLI does not accept MUST be
  refused. While the project has no project value for the model, a coordinator MAY choose the model of each worker it starts, as today, without a confirmation. Once
  it has one, a worker's start with another model MUST be refused, naming the project value and that a change can be proposed; no worker is started by that call.
  Without a choice the worker gets the project value, also when its coordinator has another worker default (#2811 FR-004) or Settings a default model (#2992 FR-005); those count, in that order, only while the
  project has no value. A session that takes no model or effort (#2811 FR-004a, a terminal session) starts as today: the project value is skipped for it and
  refuses nothing. The same holds for effort, on its own. An open proposal is no project value. Workers already running keep what they have (FR-027).
- **FR-021**: The start-up script MUST be a setting of up to 64 KiB. It MUST run at every start of a worker's environment, also when
  the container restarts inside the same pod, before the session starts or resumes, with the worker's rights and no more, for at most 10 minutes. A failure or a timeout MUST NOT keep the
  session from starting; it MUST be told to the coordinator once per change of the script and shown in the diagnostics.
- **FR-022**: Each environment variable MUST be a setting of its own, given to the worker's session and the start-up script. One that
  the product sets itself or that would change sign-in, permissions, or where the worker sends its requests MUST be refused, and so
  MUST a name or value that looks like a secret. A refused value MUST NOT be stored or logged.
  When the harness repository's `.claude/settings.json` sets a variable of the same name (#2778 FR-092), the session MUST have the
  repository's value, and the confirmed value MUST be shown as not in effect, naming the repository, in the diagnostics and the project's
  worker settings. The start-up script, which runs before the repository's settings apply, has the confirmed value.
- **FR-023**: Harness additions MUST be extra instructions (one text), skills, hooks and MCP servers, each up to 64 KiB. They MUST
  add to what the harness repository gives (#2778 FR-092), MUST NOT change or replace any of it, and MUST NOT write a file into a worktree.
  They are the weakest source in the order of #2778 FR-091, after the managed settings, the harness repository and every other repository.
  With equal names the repository's own is used and the addition is shown as not in effect.
- **FR-024**: No setting MUST be able to widen a worker's permissions. An addition that names permission rules or holds a credential
  MUST be refused, and a decision by an added hook MUST be able to block a tool call but never to allow one that would else be
  asked or denied. The managed settings of #2778 FR-091 and FR-094 go before every addition.
- **FR-025**: A proposal for anything else (permissions, secrets, tokens, security settings, image, number of worker places, the
  limits, or a coordinator's own settings) MUST be refused as not changeable.

**Applying a change**

- **FR-026**: Confirmed values of every setting MUST be persisted per project in Kubernetes custom resource instances of the `micold.dev` group,
  and that MUST be the only place that decides which value is in force. They MUST outlive every worker and its DaemonInstance, and survive the loss
  of any worker, coordinator, listener or orchestrator pod and an upgrade of the installation. Proposals and the list of changes
  (FR-031) are records of the orchestrator, on every supported database; a value MUST NOT be read back from them.
  *Choice for the plan*: which kind holds the values (one there is today, extended, or a new one), and how a worker's instance refers to them.
- **FR-027**: Every worker pod made after the confirmation MUST have the values in force at that moment: the pod of a worker started later,
  also when no instance of the project existed in between, and a pod made again for a worker that was running, whose session MUST NOT resume before
  it has them. Model and effort apply to newly started workers only; a resumed conversation keeps its own.
- **FR-028**: A confirmed change or a revert, and the change of the custom resource it makes, MUST NOT stop, restart or replace the pod of a running
  worker, busy or idle, nor any coordinator's pod. This differs from a template change today, which rolls out to running instances. There
  is one exception: a worker of the project that was killed for want of memory under a smaller limit than the value in force MUST start again in a
  new pod with the value in force, with its files, and resume its conversation. This holds for a worker whose last failure is such a kill when a raise is
  confirmed, and for one that is killed so later, while the larger value waits for its next pod; the later one needs no new proposal.
  A turn that still runs MUST NOT be interrupted: the restart follows its end.
  A session that the kill cut off MUST NOT resume in the old pod first. A worker that still runs with older values MUST NOT count as failed or as rolling out, and
  MUST NOT hold up the rollout of a template. A change that the administrator makes to a template rolls out as #2794 has it; this feature does not change that.
  *Choice for the plan*: how a new value waits for a worker's next pod while the resource already holds it.
- **FR-029**: That restart MUST NOT count as a failed attempt. The coordinator MUST be told when the worker runs again, and a worker that was cut
  off in its work is marked and reported as #2995 says.
- **FR-030**: When a new pod of a worker that asks for more than the pod it replaces, because of a confirmed memory or CPU value, is
  not placed for want of room within the relink bound of #2915 FR-034 (default 180 seconds), the unit,
  the volume and the conversation MUST stay, and the worker MUST show as waiting for room with the size asked for. Its board item MUST be BLOCKED
  with the cause "waiting for room for a worker with <size>", and the coordinator MUST get one message with that cause. This replaces the report of
  #2915 FR-034 for this worker: it MUST NOT be reported as unreachable for the same wait, in the item, the status or a message. When the pod is placed and the
  worker is back, the item MUST return to the phase it had, the coordinator is told once (FR-029), and no failed attempt is counted. A revert MUST apply
  to that worker at once. An owner or operator can discard its pod as #2915 FR-034 allows. A new pod that fails or stays away for another reason is reported as
  #2915 FR-034 has it.
  A user may also let such a worker go on at its last size: specs/3079-last-size-fallback/spec.md, *What changes from earlier specs*.

- **FR-037**: Confirmed configuration MUST reach workers only on the way that exists: the custom resources, which the listener turns into the
  pod and the pod's configuration. Model and effort are read from the custom resource and given with the session's start, as a coordinator's
  choice is today. There MUST be no second way: no other store, no message or tool that hands settings to a running worker, and no file
  that the orchestrator puts into a worker.
- **FR-038**: Project values MUST fit beside the rules for templates and instances: an instance still holds no value of its pod, and may at most
  have one added field that names the project's values (#2689 FR-005);
  the limit of places counts the workers of all projects and all coordinators together, as before (#2915 FR-016); an upgrade of the chart neither
  overwrites nor removes a project value; resource changes are by addition only (#2689 FR-008); the orchestrator gets the right to
  write what holds project values and still none on pods, volume claims or secrets, nor to change the administrator's templates.
- **FR-039**: The confirmed values of one project MUST be at most 512 KiB together, so that the cluster can store them. A proposal that would
  pass this MUST be refused with the size in use. Custom resources MUST hold no secret (#2689 FR-012); FR-022 and FR-024 refuse them before.

**History and revert**

- **FR-031**: Each project MUST have a list of all changes of its worker settings, newest first: setting, old and new value, proposing
  coordinator, confirming or reverting user, reason and time. It MUST be readable by every role in the project's settings, beside
  the values in force, and kept as long as the project. The coordinator MUST be able to read it for its projects.
- **FR-032**: An owner or operator MUST be able to revert any listed change whose value is still in force; that restores the value
  before it, with the mark of an above-limit value if it had one, checked against the limits (FR-019). A revert is the user's own act and needs no second confirmation and no dialog. It applies as in FR-027,
  restarts no running worker and is listed as a change.
- **FR-033**: Each proposal, confirmation (also that it was above the limit), decline, withdrawal, replacement and revert MUST be in the audit log with who did it, the project and
  the setting, without the text of scripts, instructions or variable values.

**Showing it, proof and documentation**

- **FR-034**: Every new string MUST be a key in the client's `en` and `pl` catalogues, with plural forms for counts, and the new parts of the
  pages MUST follow the UI design rules.
- **FR-035**: Each of the two deliveries (*Delivery*) MUST ship an end-to-end test on the kind stack that fails without it. The first
  MUST run a worker out of memory and show the message, the proposal in the chat, that no custom resource and no pod changed before the confirmation,
  the value in a custom resource after it, the new limit on the worker's pod, the resumed conversation, a second worker in a turn whose pod
  stays the same, and the value on the pod of a worker started after the instances of the earlier ones were removed.
  The second MUST confirm a start-up script, an environment variable and one harness addition of each kind (instructions, skill, hook, MCP server) in the chat, and show that
  before the confirmation nothing changed; that the next worker's script ran before its session and ran again after its container restarted in the same pod;
  that its session has the variable and each addition beside the repository's own; that its worktree has no changed or new file from them; that a script that
  fails still lets the session start and gives the coordinator one message; and that a reverted addition is missing on the worker started after the revert.
- **FR-036**: The user guide (coordinators, projects, installing on Kubernetes) and the coordinator skill MUST describe diagnostics,
  proposals, the limits, the start-up script and the list of changes.

### Delivery

Two pull requests, in the build order of the design doc (see [Assumptions](#assumptions)):

1. Diagnostics, proposals, persistence in custom resources, history, and the settings memory, CPU, model and effort (stories 1 to 4).
2. Start-up script, environment and harness additions (stories 5 and 6). Until then these are refused as not supported yet.

### What changes from earlier specs

Rules without an issue number are those of #2915 and of the user guide.

| Rule | Now |
|---|---|
| FR-003: a worker pod has the template's CPU and memory and "nothing a coordinator or a worker can choose" | The project value, once a user confirmed it, goes before the template's. A coordinator still chooses nothing by itself. The volume and credentials stay the template's. |
| #2689 FR-005: an instance sets nothing about its pod beyond the fields it lists, among them the template reference | An instance still holds no value of its pod. It gets to the project's values by a reference only: either the template it names carries them, or it has one added field that names the project's values. The plan chooses (FR-026, FR-038). |
| #2689 FR-007: the pod's resources come from the role's entry in the template | For a worker, a confirmed memory or CPU value of the project goes before that entry, cut to the limits unless the user confirmed it above them (FR-019). Without one, and for every coordinator, the entry holds. |
| #2689 FR-011: the orchestrator only reads templates and writes nothing but instances | It may also write what holds the project values. Still no right on pods, volume claims or secrets (FR-038). |
| #2794: a change of the resource a pod is made from rolls out to running instances | Not for project values: they wait for the next pod, apart from the out-of-memory case (FR-028). Unchanged for the administrator's templates. |
| #2778 FR-031, FR-033: the coordinator may answer any pending question | Not a proposal: only an owner or operator answers it (FR-008). |
| #2778 FR-090: in a project of one repository "the runtime adds nothing" to the repository's own harness | The confirmed additions of the project apply there too. The repository's own files stay as they are. |
| #2778 FR-091: managed settings, then the harness repository, then every other repository | One more source, the weakest: (4) the project's confirmed harness additions and environment variables. None overrides a stronger one (FR-022 to FR-024). |
| #2778 FR-092: the runtime provides the harness repository's files at the workspace root and "merges nothing" | Still so for the repository's files. The additions are given to the session beside them, outside every worktree, and change none of them (FR-023). |
| User guide, *A restart*: after an end for want of memory "nobody is told" | The coordinator is told (FR-005). The pod still comes back by itself and no attempt is spent. |
| #2811 FR-004: a start that names no model or effort takes the coordinator's worker default | A confirmed project value goes before that default, which counts only without one. A default that differs refuses nothing. Sessions that take no such choice (#2811 FR-004a) skip both (FR-020). |
| #2992 FR-005: the model of a worker is the one its start names, its coordinator's worker default, the worker default of Settings, or the CLI's | A confirmed project value stands after the one that the start names and before both defaults (FR-020). |
| FR-013: a start that finds no room is put back in TODO | Unchanged for a start. A worker that has run and waits for a bigger pod stays (FR-030). |
| FR-034: a worker whose pod is not placed again is reported once as unreachable, its item BLOCKED with that cause | Not when a new pod of it that asks for more because of a confirmed memory or CPU value finds no room: then the item is BLOCKED with the cause "waiting for room" and its size, and that one message replaces the unreachable one (FR-030). Unchanged for every other cause. |
| #2814 FR-036: causes of BLOCKED | One more: the worker waits for room for a bigger pod (FR-030). |

### Key Entities

- **Worker diagnostics**: per unit; status, last failure with reason and time, restarts, resource measurements with their time, start-up
  script result, settings in force.
- **Evidence record**: per project; kind (failure reason, memory or CPU use), measured value, value in force, task, count, first and last time.
- **Worker setting value**: per project and setting, in a custom resource; the value in force and, for an above-limit value, the limit it was confirmed against.
- **Proposal**: project, setting, old and new value, reason, a copy of the evidence, whether the user is said to have asked, coordinator, state (open,
  confirmed, declined, withdrawn, outdated, replaced), the limit it is above, if any, who answered, when, and their note.
- **Change**: project, setting, old and new value, the proposal or the reverted change it comes from, user, time.
- **Limits**: smallest and largest memory and CPU of the installation.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In the end-to-end run, the coordinator has exactly one message with the reason "out of memory" within 60 seconds of the kill.
- **SC-002**: In the end-to-end run, the worker that ran out of memory runs with the confirmed memory and the same conversation within
  240 seconds of the confirmation, and its uncommitted file is unchanged.
- **SC-003**: In every test, no pod and no custom resource differs before the confirmation from before the proposal; the only
  way found to confirm is a user's action.
- **SC-004**: After a restart of the orchestrator, the listener and the worker's pod, 100% of the confirmed values are in force and 100% of the open
  proposals are still open.
- **SC-005**: With a second worker in a turn at the confirmation, that turn ends normally and its pod is the same one.
- **SC-006**: From an open proposal, a user confirms or declines a numeric change in at most 2 actions, and reverts a listed change in at most 3.
- **SC-007**: In tests that put known secret values into the script's output, variables and reasons, none of them is found in diagnostics,
  messages, proposals, the audit log or logs.
- **SC-008**: Every project value in force can be traced to one listed change with a user's name, or shows as changed in the cluster.
- **SC-009**: After all workers of a project are done and their instances removed, 100% of the confirmed values are on the pod of the next worker.
- **SC-010**: A proposal is answered from the coordinator's chat with no dialog opened, in every browser of Principle VI.

## Out of scope

- Changing permissions, secrets, tokens, security settings, the image, the volume size or the number of worker places.
- Changes to coordinators' own pods or sessions, and the coordinator changing its own limits.
- Any change without a confirmation, for example a standing approval for small steps.
- A page to edit worker settings freely; the user confirms, declines and reverts. A user may ask the coordinator for a value.
- Another way to pass configuration to workers than the custom resources and the listener (FR-037).
- Changing how an administrator's template change or an upgrade rolls out (#2794).
- Settings for one worker or one task only, and for sessions that a user starts by hand.
- Restarting a busy worker, or resuming an interrupted worker without the coordinator (#2995), apart from FR-028.
- Raw logs, long-term charts of resource use, and host room on the board (#2937).
- Installations where the orchestrator makes no worker pods, apart from the diagnostics that are known there.

## Assumptions

- "The user" who confirms is any owner or operator, as for the other actions on coordinators.
- "Workers of a coordinator's own projects" means the workers this coordinator started, as in all its other tools. The values belong
  to the project, so they reach other coordinators' workers there.
- "Crd instances" means custom resources in the cluster, not the DaemonInstance kind alone: that one goes away with its worker, and the
  values must reach later workers.
- Whoever may write custom resources in the namespace is an administrator. A change made there is theirs and needs no confirmation in the chat.
- The issue sets no numbers and no build order. These come from the design doc "Coordinator tunes worker environments (#2996)" that the user was shown on
  2026-12-25 (https://claude.ai/artifact/NkgrvEN4ynHPSndaNhDfu5): 12 GiB and 8 cores as proposed defaults, at most doubling per step, the peak above 90% as
  evidence, and two pull requests. The user has not confirmed them one by one, so they are assumptions here.
- This spec follows that doc in two more points: a newer proposal replaces the open one, and the user can confirm a value above a limit. The doc's "You" there is any
  owner or operator, as for every other proposal. The limits so bind the coordinator and what applies by itself, not the user's own confirmation.
- That doc gives largest values only. The smallest (1 GiB, half a core) keep a proposal from making a pod that cannot start.
- The doc's "peak above 90%" is taken for memory as it is. For CPU, a short burst says nothing, so one minute is taken.
- Evidence records are kept for 30 days: long enough for a user who is away, short enough that old measurements do not support new values.
- A failed start-up script does not stop the worker, because one bad script would otherwise stop all workers of the project until
  a user is there to revert it.
- Whether a user asked for a change cannot be proved by the runtime. FR-014 bounds the claim and shows it to the user, who decides.
- Secrets are found by the masking rules the product has, and by the names and shapes of common credentials. That catches mistakes, not intent.
- The cluster is given the confirmed memory and CPU as a worker pod's request and limit alike, as the template does by default.

## Dependencies

- **#2995 (open)** defines a worker's status and the interrupted notice. This feature reads and extends them and builds no second
  status. The first delivery needs it merged; the plan says what can be done before.
- **#2937 (open)** shows host room on the board and types the refusal for a full host. Diagnostics use its reason once it is there.
- **#2915, #2778, #2689, #2794** as merged: worker pods, messages, inbox, harness repository, custom resources, listener.
