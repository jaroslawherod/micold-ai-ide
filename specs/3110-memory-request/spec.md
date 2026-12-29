# Feature Specification: Tune a Pod's Memory Request Separately from Its Limit

**Feature Branch**: `claude/project-thread-5r8ud6`

**Created**: 2026-12-28

**Status**: Draft

**Bugfix**: 2026-12-28 — [BUG-3143] A template's processor limit may be above its request (FR-023, SC-009).

**Input**: User description: "allow to tune memory that request memory will be different than limit" (issue #3110)

## Terms

*Worker setting*, *project value*, *proposal*, *evidence*, *evidence record*, *custom resource* and *listener* mean what they mean in
`specs/2996-coordinator-worker-tuning/spec.md` (*Terms*). Two words that spec uses for one thing are kept apart here:

- **Memory limit**: the most memory a pod may use. A process that passes it is killed.
- **Memory request**: the memory the node reserves for a pod. The cluster places a pod only on a node that has this much left.
- **Allowed range**: the smallest and largest memory that the administrator allows a project's own values. #2996 calls these *limits*.
- **The request follows the limit**: nobody set a request of its own, so the pod's request is its limit.
- **Set apart**: a template sets its request apart when it gives a limit above it. One with an equal limit, or without a limit, does not.

## Background: what exists today (read in the tree, main 33ca759)

- A DaemonTemplate gives each role, coordinator and worker, a memory request and optionally a limit. One whose limit differs from
  its request is refused: "memory.limits must equal requests" (`crates/micold-core/src/fleet/daemon_instance/spec.rs`).
- Every pod is made with one memory number as its request and its limit (`crates/micold-core/src/fleet/provisioning/pod.rs`).
- A project has one value for its workers' memory (#2996). It sets both numbers. #2996 assumed so: "The cluster is given the
  confirmed memory and CPU as a worker pod's request and limit alike".
- A new value reaches a running worker with its next pod. Only a worker that was killed for want of memory is started again for it.
  A worker whose pod has no place yet is made again with it at once (`crates/micold-core/src/fleet/daemon_instance/reconcile.rs`).
- **Worker settings** in a project's settings card shows the value in force, its source, the allowed range and every change, with
  **Revert**. "You cannot type a value here" (`docs/user-guide/projects.md`): only a coordinator's proposal changes one, and #2996
  left a page to edit values out of its scope.
- So every worker reserves its peak. With the chart's 6 GiB, a node with 24 GiB free takes four workers, also when each
  uses 2 GiB outside its builds.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The administrator lets pods use more memory than they reserve (Priority: P1)

The administrator writes a memory limit above the memory request in a template, for coordinators, for workers or for both. Pods made
from it reserve the request and may use up to the limit.

**Why this priority**: It is the smallest useful step, it needs no project value, and the other stories stand on it.

**Independent Test**: Install with a worker entry of 2 GiB request and 6 GiB limit; read both numbers from a worker's pod.

**Acceptance Scenarios**:

1. **Given** a template whose worker entry has a request of 2 GiB and a limit of 6 GiB, **When** a worker starts in a project without
   memory values, **Then** its pod has a request of 2 GiB and a limit of 6 GiB.
2. **Given** a template whose coordinator entry has a request of 1 GiB and a limit of 2 GiB, **When** a coordinator starts, **Then** its pod
   has these two values.
3. **Given** a template with a request of 6 GiB and no limit, or an equal one, **When** a pod is made from it, **Then** its request and
   limit are both 6 GiB, as today.
4. **Given** a template with a memory limit below its request, **When** it is applied, **Then** it is refused with a text that names the role and
   says that the limit must not be below the request, and no pod is made from it.
5. **Given** running pods of a template that does not set the request apart, **When** the installation is upgraded to this version with the same image and the same
   template, **Then** no pod is replaced because of this feature.

---

### User Story 2 - A user sees both values of a project and changes each through its coordinator (Priority: P1)

A project builds something large once in a while. The owner opens its worker settings and sees "Memory limit 6 GiB" and "Memory request
6 GiB, the same as the limit". They ask the coordinator in the chat for a request of 2 GiB and a limit of 10 GiB. It proposes the two, the
owner confirms both, and the next workers of the project have them.

**Why this priority**: This is what the user asked for: to tune the two apart. It is the way in which every other worker setting changes today.

**Independent Test**: Confirm a proposal for each value in the web app; on the kind stack, start a worker after such confirmations and read both from its pod (FR-021).

**Acceptance Scenarios**:

1. **Given** a project without memory values, **When** any role opens its worker settings, **Then** the memory limit and the memory request stand there
   each with its value and where it comes from, and a request that follows the limit says so.
2. **Given** a request that follows a limit of 6 GiB, and a user who asked for a request of 2 GiB and a limit of 10 GiB, **When** the coordinator proposes both, **Then** two
   proposals are open, each naming its setting, old value and new value, and nothing has changed.
3. **Given** these two open proposals, **When** an owner or operator confirms them, in either order, **Then** the second one is still open after the first, both values are in force after the second,
   each is listed under **Changes**, and the next worker's pod has a request of 2 GiB and a limit of 10 GiB.
4. **Given** a request that follows a limit of 6 GiB, **When** a proposal of a limit of 10 GiB is shown, **Then** its card says that the request will be 10 GiB too; **Given** a project request of 2 GiB, it says
   that the request stays 2 GiB.
5. **Given** a running worker, **When** either value is changed, **Then** its pod is the same one and its session goes on.
6. **Given** a worker that waits for room with a request of 8 GiB, **When** a request of 2 GiB is confirmed, or the change to 8 GiB is reverted, **Then** its waiting pod asks for the new request at once,
   the worker starts when that finds room, and no running worker's pod is replaced.
7. **Given** a confirmed request of 2 GiB that was the project's first, **When** the user reverts it, **Then** the request in force is the one that the template sets apart, else the limit.
8. **Given** a viewer, **When** they open the worker settings or a proposal, **Then** they see both values and cannot confirm, decline or revert.

---

### User Story 3 - A coordinator proposes the request and the limit separately (Priority: P2)

A coordinator sees that its workers use 2 GiB most of the time and reserve 6 GiB, so that fewer of them find room. It proposes a
memory request of 2 GiB. The user confirms it on the card; the limit stays 6 GiB.

**Why this priority**: After story 2 the user can already ask for it; here the coordinator notices it and is held to the rules.

**Independent Test**: Let a coordinator propose a request without being asked, confirm it, and read both values from the next worker's pod.

**Acceptance Scenarios**:

1. **Given** a request that follows a limit of 6 GiB, **When** the coordinator proposes a request of 2 GiB, **Then** the card names the memory request, 6 GiB
   and 2 GiB, and nothing changes; **When** the user confirms it, **Then** the next worker has a request of 2 GiB and a limit of 6 GiB.
2. **Given** a request of 2 GiB of the project, **When** the coordinator proposes a memory limit of 12 GiB after a kill for want of memory at
   6 GiB and the user confirms it, **Then** the killed worker starts again with a request of 2 GiB and a limit of 12 GiB.
3. **Given** a limit of 6 GiB, **When** the coordinator proposes a request of 8 GiB, **Then** it is refused at once and told the limit in force,
   and the user is not asked.
4. **Given** a request of 2 GiB and a limit of 8 GiB in force, **When** the coordinator proposes a request of 4 GiB, **Then** it is accepted with
   evidence of a worker with that request that was evicted or killed for want of memory, and refused without it, also when a worker only used more than 2 GiB.
5. **Given** a request of 2 GiB of the project, a limit of 6 GiB and a template that does not set the request apart, **When** the coordinator proposes to remove the request with such
   evidence, or because the user asked for it, **Then** it is accepted although 6 GiB is more than double, and its card says that the request will follow the limit, 6 GiB.
6. **Given** a worker of its own, **When** the coordinator reads its diagnostics or the project's worker settings, **Then** both values are there, each with its source.

### Edge Cases

- **No value, or no quantity**: a proposal with an empty value or a text that is no quantity is refused; going back to the default is a proposal of its own, the removal.
- **The value that is in force already**, also written another way (`2Gi`, `2048Mi`): refused as no change, as for memory today.
- **A proposal of a limit below the project's request**: refused; it says to lower the request first. The removal of the limit is judged the same way.
- **The limit falls below the project's request in another way** (a revert, a change in the cluster, a lower template or allowed range): the request in force
  is cut to the limit and marked. The project's own value stays, and applies again when the limit rises.
- **The limit falls below a request that the template sets apart**: the same. Lowering the limit is not refused for it, since the user cannot change the template's.
- **The project raises only the limit over a template that sets the request apart**: the request stays the template's.
- **The project raises only the limit over any other template**: the request follows, as today.
- **A request outside the allowed range**: held to it as the limit is, and after that never above the memory limit.
- **Proposals for both values are open, and the limit is confirmed**: the one for the request stays open, also when the request follows the limit and so has another value now; its card then shows the value of now. It becomes
  outdated only when the value it asks for is above the new limit, or is what is in force already. One that asks for the removal stays open for as long as the project has that request of its own, also when the request that follows is now a larger one; the card shows that value before the user confirms.
- **A request that only the proposed larger limit would allow**: refused while the smaller limit is in force. The coordinator proposes it again after the limit is confirmed.
- **Proposals for both values are open, and the request is confirmed**: the one for the limit stays open, unless its limit is below the new request. Then it becomes outdated and its coordinator is told why.
- **Two people answer at once, the cluster cannot be written, or the orchestrator stops during a confirmation**: as for every worker setting (#2996, *Edge Cases*). Each of the two values is confirmed on its own, so one can be in force without the other.
- **The node runs out of memory although no pod passed its limit**: the cluster evicts pods that use more than they requested first. This is more
  likely with a request below the limit. The worker is reported as evicted, as today, and that is evidence for a higher request. An eviction for another cause, such as a full disk, is not.
- **A kill for want of memory below the pod's limit** (the node itself had none left): it is reported as today, and speaks for a higher request too.
- **The larger pod finds no room**: only the request takes room on a node. A pod with a larger limit and the same request is placed as the one before it; a quota that counts limits may still refuse it.
- **A worker waits for room, or a quota refuses its pod, when a value changes**: nothing of it runs, so the change applies to it at once, also when it lowers only the request. It does not keep asking for the old size.
- **A policy of the cluster refuses the two values together** (for example a largest ratio): the pod is not made and the cause is told as for every other pod
  that the cluster refuses.
- **Browsers**: the worker settings and the proposals show both values the same in every browser of Principle VI, at phone and desktop widths, by touch and by keyboard.
- **Installations where the orchestrator makes pods without the listener**: they have no templates and no project values. Their pods keep one memory number, and
  proposals are refused with that reason, as today.

## Requirements *(mandatory)*

### Functional Requirements

**Which values a pod gets**

- **FR-001**: A template MUST be able to give a memory limit above the memory request, for each role on its own. Without a limit, the limit MUST be the request.
  A limit below the request, or one that is no quantity, MUST make the template refused, naming the role and the field. ~~The rule for the processor stays: its limit equals its request.~~ (superseded by FR-023, BUG-3143)
- **FR-002**: Every pod made from a template MUST have the memory request and the memory limit that are in force for its role. For a coordinator these are the
  template's.
- **FR-003**: For a worker, the memory limit in force MUST be the project's own limit, else the template's. The memory request in force MUST be, in this order, the project's
  own request, the request that the template sets apart, or the limit in force.
- **FR-004**: No pod MUST ever be made with a request above its limit. A request in force that would be above the limit in force MUST be cut to it, whatever the cause, and marked as cut
  to the memory limit wherever it is shown. The stored value MUST NOT be changed by the cut. A request that follows the limit has no mark.
- **FR-005**: The project's request and limit MUST each be held to the allowed range as #2996 FR-019 says, with the same marks; a value confirmed above the range keeps
  that exception. The cut of FR-004 comes after that. A template's own values are not held to the range, as today.
- **FR-006**: Both project values MUST be kept where the project's other values are (#2996 FR-026), each on its own: setting or removing one MUST NOT write or remove the other. A project's memory
  value from before this feature MUST be its limit, without a request, so that its workers' pods get the same numbers as before.
- **FR-007**: Installing this version MUST NOT by itself replace, restart or make outdated any pod whose two values stay the same. A change of a template's limit reaches its running pods as every
  change of a template's memory does (#2794).

**When a change applies**

- **FR-008**: A change of either project value MUST reach a running worker with its next pod and MUST NOT stop or restart it (#2996 FR-027, FR-028). The one exception stays and looks at the limit only: a worker killed for want
  of memory under a smaller limit than the one in force starts again with both values in force. A change of the request alone MUST NOT start any worker again.
  A worker whose pod is not placed, because it waits for room or because a quota refused it, has nothing running: a changed request or limit MUST apply to it at once, whether it comes from a confirmation, a revert or the cluster.
- **FR-009**: Whether a new pod asks for more than the one it replaces (#2996 FR-030) MUST be judged by its request, and by its limit only when a quota refused it. The size named in "waiting for room" MUST be the request,
  or the limit when the quota refused that.

**Showing and changing the values**

- **FR-010**: A project's worker settings MUST show the memory limit and the memory request in force, each with its source, its allowed range and its mark, to every role. A request that follows
  the limit MUST say so instead of naming a source. The two MUST be told apart by name everywhere a setting is named: the settings, the list of changes, the proposals and the diagnostics.
- **FR-011**: A project's request and its limit MUST each change only as its other worker settings do: by a coordinator's proposal that an owner or operator confirms, also one that the user asked for in the chat
  (#2996 FR-014), or by a revert. The app MUST NOT offer a field to type either value in. The administrator changes the values of all projects without their own in the template (FR-001).
- **FR-012**: The card of a proposal for either value MUST show, beside what #2996 FR-009 asks, both values that the next worker's pod will have after it, and whether the request then follows the limit. It MUST say that a
  worker killed for want of memory is started again when its limit is raised, and that none is when only the request changes.
- **FR-013**: A proposal for the request and one for the limit MUST be able to be open at the same time, and be confirmed in either order. This holds for two proposals that are each allowed against the values in force. One that is not, such as a
  request above the limit in force beside a larger limit, is refused (FR-017), and can be proposed once the other is confirmed. A change of the limit MUST NOT by itself make an open proposal for the request outdated: in the check of
  #2996 FR-016, its old value is the project's own request, else the one that the template sets apart, else "follows the limit", before the cut of FR-004. It MUST become outdated when that
  changed, when the request it asks for is above the limit in force, or when that is the request in force already. The last two are about a proposed value: the removal of the request is a change for as long as the project has a request of its own,
  also when the value in force stays the same, and also when it raises the request only because the limit or the template rose since it was proposed: it is not asked for evidence again. An open proposal for the limit MUST become outdated when it would leave the project's own request above it. Every other check of
  #2996 FR-016 holds for both. The card MUST show the values of now.
- **FR-014**: Each confirmed change MUST be one entry in the list of changes and in the audit log under the name of its setting, and MUST be possible to revert, as #2996 FR-031 to FR-033 say.
  A revert MUST NOT be refused because the project's request is then above the limit: FR-004 applies.
- **FR-015**: A change made in one window MUST show in the others without a reload.

**Coordinators**

- **FR-016**: A coordinator MUST be able to propose the memory request and the memory limit, or the removal of each, as two settings. The setting that is called memory
  today MUST go on as the limit, so that proposals that are open at an upgrade, listed changes and stored evidence keep their meaning.
- **FR-017**: Every rule of #2996 for a proposal to change memory MUST hold for the memory request too, with these differences:
  - A request above the limit in force MUST be refused, naming the limit.
  - The evidence to raise it MUST be an eviction for want of memory or a kill for want of memory, of a worker of the project under the same request. Use above the request is no evidence: with a request below the limit it is normal.
  - The removal of the project's request MUST NOT be refused for more than doubling the request (#2996 FR-018), since the limit bounds what follows. When it raises the request it needs the evidence of a raise, or the user's word (#2996 FR-014),
    and a refusal MUST name what is missing.

  A proposal of the limit, or of its removal, that would leave the project's own request above the limit MUST be refused, saying that the request comes first. The confirmation checks all of this again, but the evidence for a removal of the request (FR-013).
- **FR-018**: The evidence records of evictions, kills and peaks (#2996 FR-040) MUST say the request as well as the limit that the worker had, and that of an eviction whether it was for want of memory. A record from before this
  feature counts its one memory value as both, and one of an eviction from then does not count as one for want of memory. A request that was not known when a record was made MUST be shown as unknown, and the record MUST NOT count for a higher request. Evidence for the limit stays as it is: a kill, or a peak above 90% of the limit.
- **FR-019**: The diagnostics of a worker and the worker settings that a coordinator reads MUST hold both values with source, mark and allowed range, and whether a newer one waits for the next pod.
  The instructions that a coordinator gets MUST say what each value does and when to propose which.

**Proof and documentation**

- **FR-020**: Every new string MUST be a key in the client's `en` and `pl` catalogues. What is new in the worker settings and on the card MUST follow the UI design rules, stay inside the project's group of worker settings and the card, and be usable by keyboard and with a screen reader.
- **FR-021**: An end-to-end test on the kind stack MUST let a coordinator propose a request and a larger limit for a project, confirm both with the requests that the web app sends, start a worker, and read both numbers from the worker's pod; it MUST fail without this feature.
  A second one MUST confirm both in the web app itself, in a browser, against a real orchestrator and daemon.
  Tests below that level MUST cover both roles of a template and the case without a request.
- **FR-022**: The user guide MUST describe the two values: in the templates' values, in the worker settings of a project, in a coordinator's proposals, and in the room that pods need. The last MUST say that room is counted by the request, that
  a node whose pods together may use more than it has can evict them, those above their request first, and that a quota can count both.
- **FR-023** (BUG-3143): A template MUST be able to give a processor limit at or above the processor request, for each role on its own; without one the
  limit is the request. A limit below the request, or one that is no quantity, MUST make the template refused with `roles.<role>.cpu.limits must be a quantity
  not below requests`. A project's processor value is the limit. A worker's processor request is the template's request, cut to the limit in force, where the
  template sets its limit above its request, else the limit in force. A coordinator's pod has the template's request, and a processor limit only where the
  template's is above it. A worker waits for room by the processor request, and by the limit only when a quota refused it. FR-004 and FR-007 hold for the
  processor too.

### What changes from earlier specs

| Rule | Now |
|---|---|
| #2689 FR-007 and the template's check "memory.limits must equal requests" | The memory limit may be above the request (FR-001). ~~The processor's rule stays.~~ The processor limit may be above its request too (FR-023, BUG-3143). |
| #2996, assumption: a confirmed memory is the pod's request and limit alike | It is the limit. The request follows it unless the project or the template sets one (FR-003). |
| #2996 FR-016: a proposal is outdated when its old value no longer holds | An open proposal for the request stays when only the limit changed and it is still allowed (FR-013). |
| #2996 FR-013: a peak above 90% of the limit is evidence for more memory | For the limit only. The request needs an eviction or a kill for want of memory (FR-017). |
| #2996 FR-018: no proposal may more than double memory | The removal of the project's request may (FR-017). |
| #2996 FR-030: "waiting for room" names the pod's memory | It names the request, or the limit when a quota refused that (FR-009). |

### Key Entities

- **Template memory of a role**: a request, and optionally a limit that is not below it.
- **Project memory limit**: optional; the value and, when above the allowed range, the largest value it was confirmed against.
- **Project memory request**: optional; the same shape, on its own.
- **Memory in force of a worker**: request and limit after FR-003 to FR-005; per value its source (project, template, changed in the cluster, or for the request: the limit) and its mark (cut to the allowed range, above it, cut to the memory limit).
- **Change**: as in #2996; the request and the limit are two settings in it.
- **Evidence record**: as in #2996, with the request that the worker had and, for an eviction, whether it was for want of memory.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In the end-to-end run, the worker's pod has exactly the request and the limit that the user confirmed, and the limit is the larger one.
- **SC-002**: On a node with 24 GiB of memory free for workers and enough of everything else, 12 workers with a request of 2 GiB and a limit of 6 GiB are placed, where 4 are today.
- **SC-003**: For 100% of the tested combinations of template, project values and allowed range without a set request, pods get the same two numbers as before this feature.
- **SC-004**: No tested combination makes a pod whose request is above its limit.
- **SC-005**: From an open proposal for each value, a user puts both in force with one confirmation each, in either order (FR-013), without a dialog and without a new proposal.
- **SC-006**: An upgrade with unchanged templates and project values replaces 0 pods because of this feature.
- **SC-007**: After a change of either value, 0 running workers are restarted, apart from one that was killed under a smaller limit.
- **SC-008**: In 100% of the tested cases, a worker that waits for room starts after a confirmed or reverted request that fits, without any other action.
- **SC-009** (BUG-3143): A template with a worker processor request of 1 and limit of 4 makes worker pods with exactly these two values, and no worker stays gated because of it.

## Out of scope

- ~~Separate processor requests and limits.~~ A project's own processor request, and a field or proposal for it (BUG-3143: a template sets the two apart, FR-023).
- Pods without any processor limit for a worker.
- Changing the memory of coordinators' pods in the app (#3084); a template sets it.
- A field in the app to type either memory value, or any other worker setting, without a proposal.
- Another default in the chart: its templates keep an equal request and limit.
- Pods that the orchestrator makes without the listener, and their one memory setting.
- Choosing a request by itself from measured use, and adding more places when there is more room (`maxInstances` stays the administrator's).
- The tabs of the Settings page (#3109).

## Assumptions

Choices that the issue leaves open, each with the default taken:

- **The project's memory value of today becomes the limit.** It is what kills and what its evidence measures; projects that have one see no change.
- **A request that the template sets apart stays when a project changes only its limit.** The administrator reserved less on purpose, and raising a peak should not raise the reservation.
- **An unfit request is refused where a coordinator proposes it, and cut and marked where it comes about otherwise.** The issue allows both.
- **The two values change through the coordinator, not in a field of the app.** The coordinator of this autopilot run decided this, not the user. The request and the limit so change as every other worker setting does, and #2996 keeps its rule that only a proposal
  changes one. The issue's acceptance line says the same.
- **One allowed range for both values.** The administrator's smallest value (1 GiB by default) so is also the smallest request that a project can set. An administrator who wants smaller ones lowers it.
- **Raising the request needs evidence from a coordinator, lowering it does not**, as for memory in #2996. Only an eviction or a kill counts, because use above the request is what this
  feature is for. A kill counts whether the pod's own limit or the node caused it, since the product cannot always tell; the user judges it on the card.
- **Removing the request may more than double it.** It only restores the case without this feature, and the user confirms it.
- **A proposal above the allowed range** is possible for both values, as for memory in #2996.
- "The user" is any owner or operator, as in #2996.

## Dependencies

- #2996, #2689, #2794 and #2915 as merged.
- #3109 (open) changes how Settings is laid out. This feature changes only what is inside a project's group of worker settings, so either can come first.
