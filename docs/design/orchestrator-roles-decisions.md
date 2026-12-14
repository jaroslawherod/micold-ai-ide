# Orchestrator roles: decisions log

Issue #2404, epic #2286. This file records the user's input behind
[the Orca analysis](orchestrator-roles-orca-analysis.md): every comment the user wrote on the review
copy of the analysis (a Claude doc, now dropped), and the earlier instructions the user gave in the
comments of issue #2404. The repository is the only source of truth: review comments go on the pull
request, and decisions are logged here.

Quoted text is verbatim, including the user's spelling and typos. Do not correct it. Each comment on
the Claude doc was written as a message to Claude and starts with `@Claude` (followed by an invisible
word joiner, kept as written). The "anchored to" text is the label the doc connector kept for the
passage the comment was attached to; it is cut off with "…" by the connector, not by this file. All
times are 2026-12-12, UTC. Where an answer needed a clarification first, both comments are listed and
the outcome of the first points to the second.

Gaps found in Orca's source (PR #2410) and how the design covers them: see the table "Orca gap, design rule, milestone" in [the analysis](orchestrator-roles-orca-analysis.md#orca-gaps-and-where-the-design-covers-them). Milestone numbers in this log follow the plan in `specs/2286-orchestrator-bots/plan.md` (the authority): M1 is now M1a and M1b, M12 is M12a and M12b, and creation moved from M21 to M12a.

## Decisions at a glance

| # | Decision | Log entry (time, UTC) |
|---|---|---|
| 1 | Supervisor role removed; bot renamed coordinator; epic is a runtime object | entry 1 (13:37:00) |
| 2 | No role branches; the coordinator has its own repository, unrelated to any project | entry 2 (13:38:03) |
| 3 | Templates: read-only reference to an external repository; copied once at creation; no update policy | entry 3 (13:39:02) |
| 4 | Study Orca's source for cross-agent communication, wake, retry and patterns | entry 4 (13:40:50) |
| 5 | Reservation timeout 120 s | entry 5 (14:00:05) |
| 6 | Only the user creates coordinators, from a template | entry 6 (14:00:30) |
| 7 | Merge: per-PR approval, or a standing auto-merge permission per coordinator and project | entry 7 (14:00:55) |
| 8 | Target topology: simplest first, one daemon pod per coordinator and worker, event-driven via the orchestrator | entry 10 (14:04:40) |
| 9 | The coordinator runs on any healthy daemon chosen by the scheduler | entry 11 (14:04:56) |
| 10 | "Bot" stays the user-facing name; "coordinator" is the runtime role | entry 12 (14:05:51) |
| 11 | Workers never create sessions; they ask their coordinator | entry 13 (14:08:10) |
| 12 | Worker pushes at every checkpoint; modified autopilot skill installed or provided at runtime | entry 14 (14:09:10) |
| 13 | Any daemon may clone a project; the orchestrator owns and hands over credentials; no operator allow-list | entry 15 (14:10:13) |
| 14 | Coordinator weighs one third of a worker in the cap; parked when idle once events exist | entry 16 (14:11:08) |
| 15 | Write outside the state layout: report and refuse the next delegation; not a milestone 3 blocker | entry 17 (14:13:00) |
| 16 | A worker is never reassigned to another project | entry 18 (14:13:38) |
| 17 | User edits only the latest memory.md and decisions.md; history hidden at first | entry 20 (14:16:11) |
| 18 | Internal in-cluster git server; repo or branch per coordinator; lease-epoch check on push | entry 21 (14:16:50) |
| 19 | Lease TTL 60 s, renewed by the daemon heartbeat | entry 22 (14:17:07) |
| 20 | Warn mode: one setting per rule, blocks after one release | entry 23 (14:17:25) |
| 21 | Operator override: out of scope for now | entry 24 (14:18:05) |
| 22 | One shared data model with #2046 | entry 25 (14:21:59) |
| 23 | Events wake the coordinator promptly (event-driven), not held | entry 26 (14:23:08) |
| 24 | Project opt-out covers new units; existing ones finish | entry 27 (14:23:23) |
| 25 | Source of truth: state repo for decisions and memory; orchestrator database for units and status | entry 28 (14:24:10) |
| 26 | When the user creates a coordinator, the user selects the projects it may use (where it may create workers); the runtime enforces it; only the user changes it later, never the coordinator | entry 29 (14:32:48, relayed, not a doc comment) |
| 27 | A late answer to a finished worker reaches the coordinator as a notice; a follow-up is a new unit on the same branch; workers end | entry 30 (relayed, 2026-12-12) |
| 28 | Task dependencies as data now: `deps` edges and one decision gate type; edges optional | entry 31 (relayed, 2026-12-12) |
| 29 | Only the user answers a worker's permission prompt, unless coordinator allow is enabled for that coordinator and project; never for secrets, cost or security prompts | entry 32 (relayed, 2026-12-12) |
| 30 | The one resume counts as attempt 1 of the 3-failure ladder; a stale-base refusal does not count | entry 33 (relayed, 2026-12-12) |
| 31 | Stall means no output for 10 minutes, or a provider usage-limit or model-wait signal; a setting | entry 34 (relayed, 2026-12-12) |
| 32 | Resume once when exit is proven, otherwise a new fenced attempt; silence is never proof of exit | entry 35 (relayed, 2026-12-12) |
| 33 | A stale push is refused by a per-attempt credential, revoked when the attempt is fenced, plus a server-side attempt-id check | entry 36 (relayed, 2026-12-12) |
| 34 | Outcome `failed` means could not finish and counts toward the 3-failure breaker; finished work with bad results is `succeeded` with the problems in the body | entry 37 (relayed, 2026-12-12) |
| 35 | Mail limits 16 KiB per message, 50 messages per batch; priorities `urgent` and `normal` only; all as settings tuned after M6 | entry 38 (relayed, 2026-12-12) |

## Log of the user's comments on the Claude doc (chronological)

### 1. 13:37:00

- **Anchored to:** "Answered by the user: the bot's place is a project-less state area, not a project worktree. Open: may a supervisor also be stat…"
- **User's words (verbatim):**

  > @Claude⁠ Let's remove the supervisor concept and rename bot to coordinator role. So the bots are coordinators

- **Outcome:** Decided (decision 1). Roles are coordinator and worker; the epic is a runtime object.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Runtime responsibilities per role and for the epic (The epic as a runtime object); Mapping table; Comparison 2.

### 2. 13:38:03

- **Anchored to:** "Branch for a role worktree: a never-pushed bot/<name> and sup/<epic>-<n>, or detached at the default branch? Recommended: named…"
- **User's words (verbatim):**

  > @Claude⁠ no branches for roles. The bot supervisor will use own repository that is not related to project.

- **Outcome:** Decided differently from the recommendation (decision 2). No role branches; the coordinator has its own state repo.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Coordinator state area (its own repository); Role worktrees: coordinator and worker.

### 3. 13:39:02

- **Anchored to:** "Template update policy: may an update reach existing bots on its own? Recommended: never; the user approves a merge shown as a…"
- **User's words (verbatim):**

  > @Claude⁠ templates maybe just a reference to external repository that can be access in read only mode by micold

- **Outcome:** Clarified and then decided (decision 3). A template is a read-only reference to an external repository. The Claude doc first dropped copy-in; the user then corrected via the parent bot (not a comment in this log): files are copied once into the state repo at creation, no update policy.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Templates (a read-only reference, copied once at creation); Comparison 8.

### 4. 13:40:50

- **Anchored to:** "Orca: do we study its source for the wake and retry behavior (this analysis stayed at docs level)? Recommended: only if a miles…"
- **User's words (verbatim):**

  > @Claude⁠ I would do that to know how to solve the cross agent commmunication and to know patterns how to solve projem

- **Outcome:** Decided differently from the recommendation (decision 4). Study Orca's source.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Orca source study; Mapping table.

### 5. 14:00:05

- **Anchored to:** "Reservation timeout: how long may a reserved slot wait for the worktree and session to confirm before it is released? Recommend…"
- **User's words (verbatim):**

  > @Claude⁠ ok

- **Outcome:** Decided as recommended: 120 s.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Projects, daemons and placement (Selecting a daemon and starting there); Comparison 6.

### 6. 14:00:30

- **Anchored to:** "Who creates coordinators: the user in the web client, or another coordinator? Recommended: only the user, from a template; a co…"
- **User's words (verbatim):**

  > @Claude⁠ yes only user

- **Outcome:** Decided as recommended: only the user creates coordinators, from a template.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Runtime responsibilities per role and for the epic (Coordinator).

### 7. 14:00:55

- **Anchored to:** "May the coordinator merge a PR? Recommended: yes, only with a user approval record the daemon checks."
- **User's words (verbatim):**

  > @Claude⁠ yes, maybe merge it without approval if allowed by user

- **Outcome:** Decided differently from the recommendation: default per-PR approval; the user may grant a standing auto-merge permission per coordinator and project; the daemon checks and audits both.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Prompt rules that move into the runtime (rule 20); Runtime responsibilities (Coordinator); Proposed milestones (11).

### 8. 14:02:09

- **Anchored to:** "Share the tree and question store with #2046 (Kubernetes agents with roles), or keep it separate? Recommended: share the model;…"
- **User's words (verbatim):**

  > @Claude⁠ I don't understand

- **Outcome:** Clarified (the question was reworded plainly); decided later, see the 14:21:59 entry.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Open questions.

### 9. 14:03:02

- **Anchored to:** "Should an event for an idle or absent coordinator queue until its next start, or start it? Recommended: queue, and start only f…"
- **User's words (verbatim):**

  > @Claude⁠ I don't understand the idle or absent queue ? what it means ?

- **Outcome:** Clarified (reworded plainly); decided later, see the 14:23:08 entry.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Open questions.

### 10. 14:04:40

- **Anchored to:** "Placement preference: keep a coordinator's tree on one daemon when possible, or spread for capacity? Recommended: prefer one da…"
- **User's words (verbatim):**

  > @Claude⁠ initially what ever is simpler to implement but plan architecture as distributed. The end target should be that bots/coordinators and workers each instance gets own daemon pod. They communicate in event driven way via orchiestrator

- **Outcome:** Decided differently from the recommendation: simplest first, distributed design, one daemon pod per coordinator and per worker, event-driven through the orchestrator.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Projects, daemons and placement (Target topology); Proposed milestones (7, 18).

### 11. 14:04:56

- **Anchored to:** "Which daemon runs the coordinator itself? Recommended: any healthy daemon, chosen by the scheduler; it needs no project checkou…"
- **User's words (verbatim):**

  > @Claude⁠ as recommended

- **Outcome:** Decided as recommended.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Projects, daemons and placement; Open questions (Decided).

### 12. 14:05:51

- **Anchored to:** "bot"
- **User's words (verbatim):**

  > @Claude⁠ the bot is the name for user similar as described in orca

- **Outcome:** Decided (a correction to the rename): "bot" stays the name users see; "coordinator" is the role in the runtime.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Header (Naming); What to adapt, item 2.

### 13. 14:08:10

- **Anchored to:** "Worker depth: a worker may not create sessions at all. Is a "worker of workers" ever wanted (the plan allows depth 4)? Recommen…"
- **User's words (verbatim):**

  > @Claude⁠ let's simplify it and if worker need another session then it can ask parent coordinator

- **Outcome:** Decided (simplified): workers never create sessions; depth stops at coordinator and worker; a worker asks its coordinator, which may start a sibling.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Runtime responsibilities (Worker); Prompt rules (rule 13).

### 14. 14:09:10

- **Anchored to:** "Restart on another daemon needs pushed work. Should a worker be required to push on every commit (the supervised flow already p…"
- **User's words (verbatim):**

  > @Claude⁠ yes worker should push the work on each checkpoint. 
  > The micold work assumes to work with autopilot skill which should be modified and installed or provided for agent at runtime

- **Outcome:** Decided as recommended, with an addition: a worker pushes at every checkpoint; micold assumes a modified autopilot skill installed in the worker or provided by the runtime.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Runtime responsibilities (Worker); Affinity, move and restart.

### 15. 14:10:13

- **Anchored to:** "A project on several daemons: may the scheduler clone it on any daemon (cost, credentials)? Daemons are invisible to the user,…"
- **User's words (verbatim):**

  > @Claude⁠ the orchiestrator currently owns the crendetials and may pass them to daemon on demand to create new worktree

- **Outcome:** Decided differently from the recommendation: any daemon may clone; the orchestrator owns the credentials and hands them over when it creates a worktree; no operator allow-list.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Projects, daemons and placement (registry, selection policy).

### 16. 14:11:08

- **Anchored to:** "Weight of a coordinator session in the cap: full unit, a fraction, or parked when idle? Recommended: fraction (one third) now,…"
- **User's words (verbatim):**

  > @Claude⁠ as recommended

- **Outcome:** Decided as recommended: one third of a worker now, parked when idle once events exist.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Role worktrees (Cost of one worktree per role on a 6 GiB host).

### 17. 14:13:00

- **Anchored to:** "Should the runtime refuse coordinator writes to its state repo outside the known layout (ledger, tasks, activity log, memory, d…"
- **User's words (verbatim):**

  > @Claude⁠ as recommended

- **Outcome:** Decided as recommended: the runtime reports it and refuses the next delegation until fixed; not a blocker for milestone 3.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Coordinator state area (Layout check); Proposed milestones (3, 14).

### 18. 14:13:38

- **Anchored to:** "May a worker ever be reassigned to another project? Recommended: no; a unit belongs to the project of its worktree for life."
- **User's words (verbatim):**

  > @Claude⁠ no

- **Outcome:** Decided as recommended: never.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Runtime responsibilities (Worker).

### 19. 14:15:06

- **Anchored to:** "State area: do the orchestrator store and the daemon copy both accept writes, or only the orchestrator? Recommended: write thro…"
- **User's words (verbatim):**

  > @Claude⁠ don't understand

- **Outcome:** Clarified (reworded plainly as the source-of-truth question); decided later, see the 14:24:10 entry.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Open questions.

### 20. 14:16:11

- **Anchored to:** "How many revisions of memory.md and decisions.md does the store keep, and does the user edit them in the web client? Recommende…"
- **User's words (verbatim):**

  > @Claude⁠ allow only to edit last version. The history maybe use by coordinator it self. Initially not accessible to user

- **Outcome:** Decided differently from the recommendation: the user edits only the latest version; git history is for the coordinator's own use and hidden from the user at first.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Coordinator state area (Backup and versions); Comparison 7.

### 21. 14:16:50

- **Anchored to:** "Git server for coordinator state: a bare repo on the orchestrator host with a push hook, or a hosted service (Gitea, GitHub)? R…"
- **User's words (verbatim):**

  > @Claude⁠ we assume k8s deployment so we can put internal git server with repo per or brancdh coordinator what ever is simpler

- **Outcome:** Decided differently from the recommendation: an internal git server in the cluster (Kubernetes assumed); repo per coordinator or a branch, whichever is simpler; the lease-epoch check on push stays.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Coordinator state area (Internal git server); Comparison 7; Proposed milestones (13).

### 22. 14:17:07

- **Anchored to:** "Lease TTL and renewal: how long may a daemon hold a coordinator's lease without renewing, and who renews it? Recommended: 60 s…"
- **User's words (verbatim):**

  > @Claude⁠ as recommended

- **Outcome:** Decided as recommended: 60 s, renewed by the daemon heartbeat, never by the coordinator.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Coordinator state area; Comparison 7; Proposed milestones (15).

### 23. 14:17:25

- **Anchored to:** "Warn mode: may a runtime rule run as "warn" for a release before it blocks? Recommended: yes, one setting per rule, default blo…"
- **User's words (verbatim):**

  > @Claude⁠ as recommended

- **Outcome:** Decided as recommended: one setting per rule; it warns for one release, then blocks.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Comparison 3; Proposed milestones (3).

### 24. 14:18:05

- **Anchored to:** "Operator override: may an operator pin a unit to a daemon for debugging, outside the user's UI? Recommended: yes, an admin-only…"
- **User's words (verbatim):**

  > @Claude⁠ out of scope for now

- **Outcome:** Out of scope for now.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Comparison 6 (Improvement).

### 25. 14:21:59

- **Anchored to:** "Overlap with #2046 (agents with roles on Kubernetes). That issue also needs to record which agent started which (the parent tre…"
- **User's words (verbatim):**

  > as recommended

- **Outcome:** Decided as recommended (after clarification): one shared data model for the agent tree, roles and questions; the code that runs agents on a daemon or on Kubernetes stays separate.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Open questions; Answer next.

### 26. 14:23:08

- **Anchored to:** "Events while the coordinator is not running: a coordinator may be parked to save memory (no process) or stopped. If a worker fi…"
- **User's words (verbatim):**

  > I want more event driven approach. I would like to coordinator react on events more frequently.

- **Outcome:** Decided differently from the recommendation (after clarification): events wake the coordinator promptly, not held until its next start; which events, batching and the memory cost are spec details.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Runtime responsibilities (Event-driven wake); Prompt rules (rule 15); Proposed milestones (7).

### 27. 14:23:23

- **Anchored to:** "Does a project's opt-out of coordinators cover workers a coordinator already started there? Recommended: yes for new units, exi…"
- **User's words (verbatim):**

  > as recommended

- **Outcome:** Decided as recommended: yes for new units, existing ones finish.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Open questions; Projects, daemons and placement (registry).

### 28. 14:24:10

- **Anchored to:** "State area: who is the source of truth? A coordinator's state lives in two places: its git state repo (ledger, tasks, memory),…"
- **User's words (verbatim):**

  > as recommeded

- **Outcome:** Decided as recommended (after clarification): the git state repo for what the coordinator decides and remembers; the orchestrator database for where units run and their status.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Open questions; Gaps found.

### 29. 14:32:48 (relayed by the parent, not a doc comment)

- **Source:** a comment on issue #2404, posted by the orchestrator bot on the user's behalf, and the
  parent session's relay of the user's message to this unit. It is not a comment on the Claude doc,
  so it has no anchored text (the same kind of entry as entry 3's template correction).
- **Issue comment (verbatim):**

> Added decision from the user (2026-12-12): **when the user creates a coordinator (bot), the user selects the projects that are accessible to the coordinator, that is, the projects on which it may create workers.** The selection is part of creation, from the projects the user can access. The coordinator can create workers only in those projects; the runtime enforces it (see the assignment or permission of projects in the analysis). To be reflected in the analysis, the decisions file, the template parameters (allowed projects) and the plan.

- **Parent's relay (verbatim):**

> When the user creates a coordinator (bot), the user selects the projects accessible to it, that is, the projects on which it may create workers; the runtime enforces this, and only the user can change the selection later, never the coordinator.

- **Outcome:** Decided (new). The user selects the projects at coordinator creation; the runtime
  enforces them; only the user can change the selection, never the coordinator.
- **Landed in** `orchestrator-roles-orca-analysis.md`: Projects, daemons and placement (Cross-project
  work, Assignment as permission); Runtime responsibilities per role and for the epic (Coordinator);
  Templates (parameters); Prompt rules (rule 25); Comparison 4; Proposed milestones (M12a, M12b, M21); Open
  questions (Decided).

### 30. 2026-12-12 (relayed by the parent, not a doc comment)

- **Source:** the parent session's relay of the user's answer to question Q1 on the plan in PR #2411
  (`specs/2286-orchestrator-bots/plan.md`). It is not a comment on the Claude doc and has no
  anchored text, and no time of day was relayed.
- **Parent's relay (verbatim):**

> Q1: a late answer to a finished worker reaches the coordinator as a notice and a follow-up is a new unit on the same branch (workers end)

- **Outcome:** Decided (decision 27).
- **Landed in** `orchestrator-roles-orca-analysis.md`: Message model (rule 10); Orca gaps (gap 9); Runtime responsibilities (Worker); Open questions (Decided on the plan).

### 31. 2026-12-12 (relayed by the parent, not a doc comment)

- **Source:** the parent session's relay of the user's answer to question Q2 on the plan in PR #2411
  (`specs/2286-orchestrator-bots/plan.md`). It is not a comment on the Claude doc and has no
  anchored text, and no time of day was relayed.
- **Parent's relay (verbatim):**

> Q2: task dependencies as data now (deps edges and one decision gate type, edges optional)

- **Outcome:** Decided (decision 28).
- **Landed in** `orchestrator-roles-orca-analysis.md`: Runtime responsibilities (The epic as a runtime object); Orca gaps (gap 11); Proposed milestones (M5); Open questions (Decided on the plan).

### 32. 2026-12-12 (relayed by the parent, not a doc comment)

- **Source:** the parent session's relay of the user's answer to question Q3 on the plan in PR #2411
  (`specs/2286-orchestrator-bots/plan.md`). It is not a comment on the Claude doc and has no
  anchored text, and no time of day was relayed.
- **Parent's relay (verbatim):**

> Q3: only the user answers a worker's permission prompt, unless coordinator allow is enabled for that coordinator and project, never for secrets, cost or security prompts

- **Outcome:** Decided (decision 29).
- **Landed in** `orchestrator-roles-orca-analysis.md`: Message model (permission prompt); Orca gaps (gap 8); Open questions (4); Open questions (Decided on the plan).

### 33. 2026-12-12 (relayed by the parent, not a doc comment)

- **Source:** the parent session's relay of the user's answer to question Q4 on the plan in PR #2411
  (`specs/2286-orchestrator-bots/plan.md`). It is not a comment on the Claude doc and has no
  anchored text, and no time of day was relayed.
- **Parent's relay (verbatim):**

> Q4: the one resume counts as attempt 1 of the 3-failure ladder; a stale-base refusal does not count

- **Outcome:** Decided (decision 30).
- **Landed in** `orchestrator-roles-orca-analysis.md`: Attempt fencing (rule 5); Orca gaps (gap 5); Open questions (1, 3); Open questions (Decided on the plan).

### 34. 2026-12-12 (relayed by the parent, not a doc comment)

- **Source:** the parent session's relay of the user's answer to question Q5 on the plan in PR #2411
  (`specs/2286-orchestrator-bots/plan.md`). It is not a comment on the Claude doc and has no
  anchored text, and no time of day was relayed.
- **Parent's relay (verbatim):**

> Q5: stall means no output for 10 minutes or a provider usage-limit or model-wait signal, as a setting

- **Outcome:** Decided (decision 31).
- **Landed in** `orchestrator-roles-orca-analysis.md`: Message model (rule 11); Orca gaps (gap 10); Open questions (6); Open questions (Decided on the plan).

### 35. 2026-12-12 (relayed by the parent, not a doc comment)

- **Source:** the parent session's relay of the user's answers to the open questions of the analysis
  (this unit's questions 1 to 3, 7 and 8). It is not a comment on the Claude doc and has no anchored
  text, and no time of day was relayed. The same relay confirms decisions 27 to 31 (entries 30 to
  34) and that the stall threshold is 10 minutes, not 15 minutes per epic.
- **Parent's relay (verbatim):**

> (1) resume once when exit is proven, otherwise a new fenced attempt; silence is never proof.

- **Outcome:** Decided (decision 32).
- **Landed in** `orchestrator-roles-orca-analysis.md`: Attempt fencing (rule 5); Orca gaps (gaps 4, 5); Open questions (all answered; none open).

### 36. 2026-12-12 (relayed by the parent, not a doc comment)

- **Source:** the parent session's relay of the user's answers to the open questions of the analysis
  (this unit's questions 1 to 3, 7 and 8). It is not a comment on the Claude doc and has no anchored
  text, and no time of day was relayed. The same relay confirms decisions 27 to 31 (entries 30 to
  34) and that the stall threshold is 10 minutes, not 15 minutes per epic.
- **Parent's relay (verbatim):**

> (2) a stale push is refused by a per-attempt credential, revoked when the attempt is fenced, plus a server-side attempt-id check.

- **Outcome:** Decided (decision 33).
- **Landed in** `orchestrator-roles-orca-analysis.md`: Attempt fencing (rule 3 and the push check); Orca gaps (gap 4); Open questions (all answered; none open).

### 37. 2026-12-12 (relayed by the parent, not a doc comment)

- **Source:** the parent session's relay of the user's answers to the open questions of the analysis
  (this unit's questions 1 to 3, 7 and 8). It is not a comment on the Claude doc and has no anchored
  text, and no time of day was relayed. The same relay confirms decisions 27 to 31 (entries 30 to
  34) and that the stall threshold is 10 minutes, not 15 minutes per epic.
- **Parent's relay (verbatim):**

> (3) outcome failed = could not finish and it counts toward the 3-failure breaker; finished work with bad results is succeeded with the problems in the body.

- **Outcome:** Decided (decision 34).
- **Landed in** `orchestrator-roles-orca-analysis.md`: Message model (envelope); Orca gaps (gap 7); Open questions (all answered; none open).

### 38. 2026-12-12 (relayed by the parent, not a doc comment)

- **Source:** the parent session's relay of the user's answers to the open questions of the analysis
  (this unit's questions 1 to 3, 7 and 8). It is not a comment on the Claude doc and has no anchored
  text, and no time of day was relayed. The same relay confirms decisions 27 to 31 (entries 30 to
  34) and that the stall threshold is 10 minutes, not 15 minutes per epic.
- **Parent's relay (verbatim):**

> (4) mail limits: 16 KiB per message, 50 messages per batch, priorities urgent and normal only, as settings tuned after M6.

- **Outcome:** Decided (decision 35).
- **Landed in** `orchestrator-roles-orca-analysis.md`: Message model (rules 2 and 3); Orca gaps (gaps 2, 13); Open questions (all answered; none open).

## Earlier instructions from the issue #2404 comments

The user's instructions that shaped the design, quoted verbatim from the comments on
[issue #2404](https://github.com/jaroslawherod/micold-ai-ide/issues/2404), in order. Two comments
(13:34 and 13:42) were posted to the issue on the user's behalf by the orchestrator bot, as their
text says; they are quoted as posted. Later comments override earlier ones where they differ.

### 13:11:37 UTC: Hierarchy: project as top-level entity, placement by the orchestrator (superseded at 13:13:58)

> Concept from the user (adds to the requirements; the analysis and design must reflect it):
>
> - **Project is the top-level entity.** Bots are assigned to a project. A bot creates supervisors or workers, each with its own worktree. (So: project, then bot, then supervisor or worker, then worktree and its single session.)
> - **The orchestrator assigns placement.** It assigns the bot, the supervisors and the workers to the daemons they run on. Placement is a runtime decision (daemon capacity, memory, which daemon holds the repo), not something the agent decides or knows about itself.
>
> Questions for the analysis: how Orca models projects and hosts, what a daemon registry and scheduler need (capacity, health, affinity of a worktree to one daemon, moving or restarting a unit on another daemon), and how this fits cross-project and multi-daemon work in #2286 M3.

### 13:13:25 UTC: Each of bot, supervisor and worker gets its own worktree

> Correction from the user: **each** of the bot, the supervisor and the worker receives its own worktree, one session per worktree. The bot is not a project-root session any more. The runtime creates and binds the worktree when it creates the role.
>
> The analysis must cover: what a bot's and a supervisor's worktree holds (ledger, state, no product code edits), how it is created and cleaned, its branch and parent link, and the memory and disk cost of one worktree per role on a 6 GiB host.

### 13:13:58 UTC: Hierarchy changed: the bot is the top-level entity, not owned by a project

> Hierarchy changed by the user (supersedes the earlier comment "Project is the top-level entity"):
>
> - The **bot is the top-level entity**. It is not owned by a project.
> - A bot may create **supervisors and workers in different projects**. Each of them gets its own worktree (in the project it works on) and one session.
> - The projects a bot may act in are an assignment or permission of the bot, not its parent.
> - Placement stays a runtime decision: the orchestrator assigns the bot, supervisors and workers to daemons.
>
> The analysis must cover: the bot's own worktree (in which project does it live, or does it have a home project), cross-project tool access and permissions (today's tools see only one project, #2286 M3), cross-project routing of questions and answers, and a ledger that spans projects.

### 13:15:45 UTC: The bot's worktree is a project-independent state area

> Refinement from the user: the **bot's worktree is not bound to a project**. It is a bot state area, similar to Orca's bot state, that holds the bot's own data: the ledger (activity, tasks, units across projects), memory, notes and decisions. No product code lives there, and it is not a checkout of any project repository.
>
> The analysis must cover: how Orca keeps bot state and what it contains; the layout (ledger, task list, activity log, memory); where it is stored and who owns it (the daemon or the orchestrator); how it survives a bot restart, a context reset and a move to another daemon; how it is backed up or versioned; and how it relates to "one session per worktree" (the bot's session is bound to its state area, not to a project worktree).

### 13:16:53 UTC: The bot's state is versioned in git on an internal server

> Requirement from the user: the **bot's state worktree is versioned in git and pushed to an internal git server**, so that the bot can be restarted (resumed) on a different daemon by cloning or pulling its state.
>
> The analysis must cover: the internal git server (which one exists today in micold, or what is needed: hosting, auth per daemon, one repo per bot or one shared repo with a branch per bot); what is committed and when (ledger, tasks, activity log, memory; commit on each state change or per tick; push cadence and failure handling); conflict handling if two daemons run the same bot (single-writer lock or lease, fencing on takeover); secrets that must never be committed; size and history growth; and the move flow (stop on daemon A, push, pull and resume on daemon B, with a context reset as the resume point).

### 13:17:25 UTC: Templates define the initial state of the bot's worktree (superseded by decision 3)

> Requirement from the user: similar to Orca, a **bot can have templates** that define the initial state of its worktree when the bot is created.
>
> The analysis must cover: how Orca defines bot templates and what a template contains (initial ledger and task list, memory seed, instructions or skills, role and permissions, allowed projects, default caps); where templates live (a repo, the internal git server, the daemon) and how they are versioned; how creating a bot from a template works (clone or copy into the new state repo, parameters such as name and assigned projects); how a template change reaches bots already created (none, opt-in update, merge); and whether supervisors and workers also get templates (the autopilot worker template is the natural first one).

### 13:18:40 UTC: Compare the user's design against Orca, point by point

> Requirement from the user: the analysis must **compare the user's design against Orca**, section by section, and say: the gaps, what works better in the user's design, what will work worse, and what could be improved.
>
> The user's design points to compare:
> 1. Session bound to exactly one worktree.
> 2. Three roles: bot (top level, talks to the user), supervisor (one epic), worker (one task, ends, follows autopilot).
> 3. The runtime provides as much as possible; the agent knows little about itself.
> 4. Bot is the top-level entity, not owned by a project, and may create supervisors and workers in several projects.
> 5. Each of bot, supervisor and worker gets its own worktree.
> 6. The orchestrator assigns bots, supervisors and workers to daemons (placement is a runtime decision).
> 7. The bot's worktree is a project-independent state area (ledger, activity, tasks, memory), versioned and pushed to an internal git server so the bot can resume on another daemon.
> 8. Bot templates define the initial worktree state.
>
> For each point: Orca's approach, the user's approach, verdict (better, worse, same, unclear) with the reason and evidence, risks (for example git as state store: push latency and conflicts; one worktree per bot and supervisor: disk and memory; single-writer lease), and a concrete improvement. End with a ranked list of improvements and a recommendation on what to build first.

### 13:20:51 UTC: Daemons are an internal concept, transparent to the user

> Clarification of design point 6 (from the user): when an instance of a role (bot, supervisor or worker) is **created**, the orchestrator **selects the daemon** it runs on and then **starts it there**. Daemons are an **internal concept** and end up **transparent to the user**: the user never picks, sees or manages a daemon. The user deals with projects, bots, supervisors, workers and their results.
>
> The analysis must cover: the daemon selection policy (capacity and memory headroom, health, load, whether the repo or its clone is present, affinity for a worktree that already lives on a daemon); the start flow (reserve, create the worktree there, start the session, confirm); what the user sees instead of daemons (no daemon names in the UI, tools or messages; errors phrased in terms of capacity or availability); failure and rebalancing (daemon dies, restart the unit on another daemon from pushed state); and how Orca hides or exposes hosts today.

### 13:34:22 UTC: Design question: is the supervisor role needed? (posted by the bot on the user's behalf)

> Design question from the user: **is the supervisor role needed, or can the bot do the same?** The analysis must take a position.
>
> Bot's view (from running one bot over ~10 units in this project), to be tested against Orca and the user's design:
>
> - Most of what a bot does today is mechanical: cap and memory gate, queue, restart of dead sessions, context reset, cleanup after DONE, ownership checks. Under "the runtime provides as much as possible" these move into the runtime, not into any agent.
> - What stays is judgment: splitting an epic, ordering PRs, deciding what a child question needs from the user, when a review is enough, and routing to the user.
> - A supervisor agent pays off when there are many epics at once (one bot ledger and context get too big), when an epic needs judgment, when the bot must stay responsive to the user during a long epic, or when an epic spans projects.
> - Proposal: make the **epic a runtime object** (queue, cap, gate, restarts, cleanup, ledger). Start a **supervisor agent only for an epic that needs judgment**: same kind of agent as the bot, same state area, scoped to one epic. Roles become bot, worker, and an optional supervisor.
> - Risk of a mandatory supervisor: a second agent layer with context cost, latency and one more place a question can get stuck; it repeats today's overlap between the `orchestrator-bot` and `autopilot-supervisor` skills.
>
> The analysis should answer: what is the minimal set of roles; which supervisor duties are mechanical (runtime) and which need judgment (agent); when to spawn one (thresholds: units per epic, projects per epic, epic length); how Orca handles the equivalent; and the effect on the milestones and the open questions.

### 13:42:01 UTC: Decisions: no supervisor, no role branches, templates as reference, study Orca's source (posted by the bot on the user's behalf)

> Decisions from the user, commented on the Claude doc (https://claude.ai/artifact/DMPwKcqRueHWohhYrGWENt). They supersede the earlier requirements where they differ. The analysis `docs/design/orchestrator-roles-orca-analysis.md` (merged in #2405) and the Claude doc must be revised.
>
> 1. **No supervisor role.** Remove the concept. **Bots are renamed coordinators.** Roles: coordinator and worker. The epic is a runtime object (queue, cap, gate, restarts, cleanup, ledger). This answers the "is a supervisor needed" question.
> 2. **No branches for roles.** The coordinator uses its **own repository, unrelated to any project**. Drop the question about bot/sup branch naming for it. Workers still work in project worktrees.
> 3. **Templates are a reference to an external repository**, read-only for micold. No copy-in, no template update policy.
> 4. **Study Orca's source** (not only its docs) for cross-agent communication, wake and retry behaviour and the patterns it uses.
>
> Revise: rename throughout, remove supervisor sections, rework the roles table, runtime responsibilities, milestones and the 24 open questions (drop the ones decided here, add the new ones), add a section from the Orca source study. Then republish to the Claude doc.

