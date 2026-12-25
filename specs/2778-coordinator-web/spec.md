# Feature Specification: Coordinator in the web client, end to end

**Feature Branch**: `claude/project-thread-j4m55k`

**Created**: 2026-12-20

**Status**: Draft (design only: spec, plan and milestone plan; no build until jaro reviews)

**Input**: Issue #2778 (epic #2286). jaro, 2026-12-20: "I would also like you to start work on
coordinator concept" — "one session that coordinates the work of other sessions" — "I think that
was already partially planned so analyze the backlog". Scope chosen by jaro on the decision card
"Web UX plus the runtime gap": one design that makes a coordinator work end to end from the web
client. jaro's standing rule: every milestone ships with an end-to-end test.

## Background: what exists today (verified in the tree, origin/main 3ad2e55)

The backlog already plans most of the runtime; what is missing is the web client and a few runtime
pieces that stop a coordinator from doing real work. In backlog terms this feature **delivers M21**
(coordinator registry and question inbox, `specs/2286-coordinator/plan.md` lines 304-308) together
with the minimal slices of M6, M12b, M18 and M24 that M21 depends on, and (owner clarification of
2026-12-20, below) a minimal slice of M5's queue and of M8's PR events. Deviations from M21 as
planned: (1) M16 (templates) is not needed, the template stays accepted and ignored; (2) M21 "fixes
#2284", but #2284 (MCP confirmations that never reach the web client) is closed and is a separate
surface, so it is split off and untouched here; (3) the queue is a separate task entity (a task exists before any unit does) and the coordinator may reorder it with `reorder_task`, where M5 planned a unit queue with user-only reorder ("coordinator cannot reorder"); the coordinator plans the order from the goal and the user overrides it (FR-064, FR-065); (4) the inbox carries questions only, permission
prompts stay on the existing attention path (M7 event and M11 record are out of scope). Sources: `specs/2286-coordinator/{plan,mvp}.md`,
`specs/2451-coordinator-creation`, `specs/2460-coordinator-pods`.

**Built (merged):**

- Roles, depth and one session per worktree (M1a, M1b, M2; workers move to one session per workspace here, see the 13:20 decision); role policy rows (M3); refusal codes
  (M23); start gate and cap (M4); unit record (M5 cut: `UnitRecord` with project, worktree,
  coordinator, attempt, state `running|stopped|done|failed`, PR; `crates/micold-core/src/orchestrator/unit.rs`).
- Coordinator creation (M12a, #2451): user-only requests `CreateCoordinator {name, projects[],
  template?}` and `SetCoordinatorProjects` (`crates/micold-core/src/client_api/messages.rs`, handled in
  `crates/micold-daemon/src/orchestrator/ws.rs`), answered with a `CoordinatorRow {id, name, projects}`.
- Daemon registry facts (M17); coordinator state area (M14 cut) and a dedicated pod per coordinator
  with backup and restore (Pods 5, #2460): `StartCoordinatorSession`, `StartCoordinator`,
  `RemoveCoordinator`, `GetCoordinatorRuntime`, answered with a `CoordinatorRuntimeView` (state
  `not_started|starting|running|recovering|failed|removing|removed`, cause, attempts, session id,
  briefing, backup). No answer names a daemon.
- The web client shows a coordinator only as a hint on its dedicated daemon in
  `apps/client/src/features/settings/ProvisionedDaemons.tsx` (`coordinator.state.*`, `coordinator.pod.*`
  keys). No page, sidebar entry, list, chat or inbox exists for coordinators.

**Verified gaps, all of which stop an end-to-end run:**

- G1. **The client cannot list coordinators.** The wire has create, set-projects, start, remove and
  get-one-runtime requests, but no list request: a coordinator the user created is unreachable after
  the page reloads (no client message returns the `CoordinatorRow`s).
- G2. **The client cannot list a coordinator's children.** Unit rows exist in the store
  (`db/units.rs`) and carry the coordinator id, but no client request returns them, and the unit
  state has four values where the user needs six (working, waiting on the user, ready for review,
  done, failed, stopped).
- G3. **A coordinator cannot create workers in a selected project** from its project-less session:
  its tools are scoped to the caller's project. Needs M12b (#2447, `project_not_assigned`
  and a project-less parent) and the minimal M24 (#2455, project-qualified refs forwarded by the
  orchestrator). The code `project_not_assigned` is reserved in `crates/micold-core/src/mcp/errors.rs`
  (M23, category `RefusedByPolicy`) but nothing emits it yet.
- G4. **A worker's daemon is not chosen by the runtime.** The orchestrator has no placement
  function and start flow (M18, #2454); a start names its daemon today.
- G5. **Questions from children do not reach the user.** Today a worker types `Q`/`A`/`DONE` text
  into its parent's input (`send_parent_input`, `crates/micold-daemon/src/mcp/tools.rs`): no id, no
  record, lost if the parent session is not there, and nothing is shown in the web client. M6 (durable
  typed messages) is deferred in the MVP cut; this feature needs a minimal cut of it. #2284 (MCP
  confirmations never reach the web client), which M21 planned to fix, is closed and a separate
  surface; this feature does not touch it.
- G7. **No task queue.** The unit record exists (M5 cut), but a coordinator has no runtime queue of
  work to start when capacity frees: today it holds the list in its own head or memory file, and the
  user cannot see or reorder it.
- G8. **Nobody watches a worker's pull request.** `UnitRecord` can hold a PR number, but nothing
  reads its CI or review state, and a worker learns of a failing check only by polling itself; the
  GitHub reads exist in the orchestrator (`orch/github_api.rs`) but feed no event.
- G6. **No way to hand a goal to a coordinator from the web client** other than opening its session
  by hand: the runtime view carries the session id, but no page binds the two.
- G9. **A project is one repository.** The registry row holds one repository URL, one default branch,
  placements and one token mapping, so a product made of several repositories is several projects and a
  change across them several workers. There is no request to add or remove a repository.

## Clarifications

### Session 2026-12-20

- Q: How does the user imagine it? A (jaro's UX, taken as the requirement, no outside product is
  copied): like a project with a lead chat. The user writes a goal in the coordinator's chat; the
  coordinator starts child sessions (workers, each in a workspace of one worktree per repository of the one selected project its task names) and
  supervises them; the user sees the children with their state and last activity, opens any child's
  transcript, and has one inbox of the questions that need them. Several coordinators can exist.
- Decision: **daemons stay invisible** (plan decision 5). No page, label, tooltip, error or message
  names a daemon, pod or placement, for the user or the coordinator. The registry's existing
  settings page for daemons is unchanged.
- Decision: **a question goes to the coordinator first.** A worker's question is a durable record
  addressed to its coordinator. The coordinator answers it itself, or escalates it to the user. Every
  pending question is visible in the web client either way; "Needs you" is the set the coordinator
  escalated plus the ones that cannot go to a coordinator (FR-032). Escalating flags a question for
  the user; it does not lock it: the coordinator may still answer any pending question, escalated or
  not. The first answer wins, whoever
  gives it; a second answer is refused with the typed code `already_answered` (the first-answer-wins
  rule of `plan.md` M6, line 181).
- Decision: **minimal M6.** Only what the inbox needs: durable question, answer and done records with
  ids, routing by request id, first answer wins, replay until acknowledged, one pointer to the
  reader. Not built here: attempt and generation fencing (M22), priority levels, the wake table and
  batching of M7, PR events beyond FR-070 to FR-079 (the rest of M8), approvals (M11). They stay in plan.md for later.
- Decision: **no timers.** The coordinator learns of a record by a pointer typed into its session when
  the record is stored (edge triggered, at most one outstanding pointer); nothing polls. This is the
  existing delivery path of `send_parent_input`, not the M7 event design.
- Decision: **user-only controls.** Creating a coordinator, changing its projects, and starting and
  removing it are done by users (owner or operator); a viewer sees everything and changes nothing;
  no agent has a route to any of them (as M12a). Answering a question is open to both: a user through
  `AnswerQuestion`, the coordinator through its `answer_question` tool, first answer wins (FR-033).
- Decision: **the child state is derived, not stored.** The six states are computed from the unit
  record, the child session's state and the question records (FR-025); the unit's stored four-value
  state is not widened.

### Owner clarifications (jaro, 2026-12-20 13:04)

jaro's words: "the Coordinator should work cross project and can have few projects assigned";
"coordinator may run a worker and worker should be bound to specific project (if that has some
downsides like increased token usage let me know)"; "coordinator should have task queue presented at
UI and supported by micold runtime"; "coordinator should be able to see PRs created by workers and
runtime should allow to register the monitors to watch the PR. When it fails then worker should be
notified about failure to not create hundreds of polling monitorings".

- **Confirmed, already covered: cross-project coordinator with a few projects assigned.** A coordinator
  has a selection of projects (US1, US5, FR-010, FR-014); it is project-less itself. No change.
- **Reversed (jaro, 2026-12-20 13:20 and 13:22): a worker per task, not per repository.** The first
  answer kept one project per worker (the downsides were listed at 13:04: a cross-repository change
  becomes two workers, two startup contexts, two slots, and an ordering edge). jaro then asked: "is
  there a way to simplify the approach to not have worker per repo suggest that", and chose the option
  "Worker per task, multi-repo workspace": "A task names one or more projects; its one worker gets a
  worktree of each in one workspace, and tokens for those projects only. One PR per repo." The "one or
  more projects" part was narrowed at 14:41 (below): a task and a worker name exactly one project.
  Decision kept: **the worker's session is bound to one *workspace*,** a directory holding one worktree per
  repository of its project. One session per workspace replaces one session per worktree for workers (a
  deviation from plan decisions 1, "a worker does one task in one worktree", and 3, and from M1b's
  one-session-per-worktree rule; a workspace of one repository is that single worktree, so the
  one-repository case is unchanged). The project is checked against the selection (FR-010); the worker
  receives GitHub tokens for exactly the repositories of its project (FR-016); placement needs one daemon that can
  clone or reach all of them (FR-012); the worker opens one PR per repository and each PR gets its
  monitor, linked to the unit (FR-070). A cross-repository dependency edge is not needed for a change
  inside one project (one worker does every half); `after` stays for ordering only. Trade-offs, as asked:
  one briefing and one startup context instead of one per repository, and one capacity slot per change;
  against that, the worker's context spans every repository of its project (more tokens per worker than
  a single-repository worker, though fewer than several workers), its reach is limited to that project and its
  tokens, a failure or cost is attributable to the task, and placement is stricter (all repositories of
  the project on one daemon).
- **New scope: a runtime task queue per coordinator, shown in the UI** (US10, FR-060 to FR-069). It was
  out of scope (M5 queue). Cut to the smallest useful part: ordered tasks, each for one selected
  project, with an optional ordering edge, started by the coordinator with `start_task` (the runtime enforces
  capacity and sends `capacity_free`, 14:41 below), managed by the coordinator
  through tools and by the user (reorder, cancel) in the page. Staying out of M5: the `Touches:`
  overlap hold, decision gates, epics, and epic-level state (Out of scope).
- **New scope: PR monitors** (US11, FR-070 to FR-079). It was out of scope (M8 PR events). Cut to:
  the coordinator sees each worker's PR (number, state, CI, review) in its tools and the page; one
  runtime monitor per PR, registered automatically when the runtime learns a unit's PR number or by
  the coordinator; on CI failure or requested changes the runtime notifies the worker through a durable
  message (M6 records) and the coordinator, and on merge shows the unit as ready to close. Staying out of
  M8: conflicting-state events, auto-merge, and anything the worker did not need to act on.

- **Extended (jaro, 2026-12-20 13:25, right after confirming the option twice): a project may consist of
  several repositories.** jaro's words: "then adapt that project may consist from multiple
  repositories". Today a project is one repository (a registry row with one repository URL, one default
  branch, placements per daemon, one token mapping: `crates/micold-daemon/src/orchestrator/db/projects.rs`,
  `specs/2126-orchestrator-github-tokens`). Decision: **a Micold project is a named set of one or more
  repositories** (US12, FR-080 to FR-087). The coordinator's selection names *projects*; a task and a
  worker name exactly one (14:41, below); the workspace of a worker holds one worktree per repository of its
  project (FR-016), the workspace is created all or nothing, there is one PR per repository
  (FR-070, keyed by project, repository and number), and placement needs one daemon that reaches every
  such repository (FR-012). The user adds and removes a project's repositories in the web client's
  project settings (FR-083). Existing projects migrate unchanged as one-repository projects (FR-081).
  Tokens (answered from #2126, which maps per project, not per repository): the explicit mapping stays
  one per project and applies to all its repositories; with no mapping the owner-match rule of #2126
  FR-006 applies to each repository by its own owner (FR-082). Left out, as simplifications (Out of
  scope): a task naming a subset of a project's repositories, a token mapping per repository, editing
  a repository in place, a repository in two projects. Trade-offs: a task for a project of several
  repositories always gets every repository of it, so the worker's context and clone cost grow with
  the project's repository count; the owner can split a project to narrow it.

- **Question (jaro, 2026-12-20 13:26): how are repository-level skills and settings enforced?** jaro's
  words: "but how to enforce the project (repository ) level skills and settings". **Superseded by the
  14:44 and 14:49 answer below.** The first answer (the worker starts at the workspace root, each
  repository's `CLAUDE.md` and skills load on demand, and the runtime generates the root settings by
  merging every repository's deny, allow, hook and MCP settings, FR-092 and FR-093 of the earlier text) is
  withdrawn: no merge of repositories' settings is built.
- **Decision (jaro, 2026-12-20 14:41, decision card "One project per task"): a task and a worker name
  exactly one project.** The option jaro chose: "A task names one project, which may hold several repos.
  That project's Micold settings apply unchanged; the runtime merges only the repos' own .claude
  settings." (The merge part is superseded by the 14:49 harness answer, FR-090 to FR-097.) This narrows the 13:22 choice ("one or more projects"): a queue task and a worker name one
  project, not a set; cross-repository work is repositories in one project; the workspace is one worktree per
  repository of that project. Removed with it: the set of projects in a task, a worker, an enqueue, a PR
  report and a tool ref, the `empty_projects` refusal, and any rule for tokens or settings across projects.
  The project's Micold settings (default prompt, permission mode, environment allowlist, MCP relay, git
  author, token mapping) apply as for any session of that project (FR-096). The "merges only the repos' own
  .claude settings" part of that option is replaced by the 14:49 choice below. Kept: multi-repository projects,
  one PR per repository, the queue and the PR monitors. A change across two projects is two tasks, ordered
  with `after` when needed. jaro, 14:42: "And task is bound to project". **Confirmed, already the rule**
  (no change): every task, worker and queue row is bound to exactly one project (FR-060, FR-016).
- **Owner input (jaro, 2026-12-20 14:41): the coordinator assigns the tasks to workers.** jaro's words:
  "Coordinator assigns the tasks to workers". Adopted: the coordinator, not the runtime, decides which
  queued task starts and when, with a new tool `start_task {task}` (FR-062). The runtime stores the queue,
  enforces capacity, placement and the project selection, refuses a start with `no_capacity` when there is
  no slot, and sends the coordinator a `capacity_free` event when capacity frees, so nothing polls. The
  runtime no longer starts the task of lowest position by itself (the earlier FR-062 and the scheduler it
  implied are removed); the queue order is a priority hint of the coordinator and the user, shown in the UI,
  which the coordinator reads from `list_queue` and from the event. The user can still reorder and cancel.
  Trade-off: a coordinator that is stopped, failed or slow leaves capacity unused (queued tasks wait for it)
  where the runtime scheduler would have used it; against that, the coordinator can hold a task back for a
  reason the runtime cannot see (a decision, a review, a dependency it knows of), and the runtime keeps no
  scheduling policy.
- **Question and choice (jaro, 2026-12-20 14:44 and 14:49): which `.claude` harness applies in a
  multi-repository project, and where do skills come from?** jaro's words (14:44): "Please clarify how to
  ensure or select project harness for multi repo setup. Source of sills" (sic: skills). He chose on a
  decision card (14:49) the option "One repo of the project is the harness": "You mark one repo (default:
  the first) as the harness. Its .claude settings, hooks, MCP and skills apply at the workspace root. Other
  repos add only CLAUDE.md, skills and deny rules." Adopted (FR-090 to FR-097): the worker's session
  starts at the workspace root; the **harness repository**, picked by the user in the project settings,
  supplies the session's `.claude/settings.json`, hooks, `.mcp.json`, root `CLAUDE.md` and skills, applied
  at the workspace root; every other repository adds only its `CLAUDE.md` and `.claude/skills` (loaded on
  demand when the worker works there) and its permission deny rules (anchored to its path), and all its
  other settings, hooks and MCP servers are ignored. Precedence: Micold managed settings, then the harness
  repository, then the other repositories. A skill name used by the harness and another repository: the
  harness wins and the runtime records a warning visible in the project settings. Source of skills: the
  harness repository's `.claude/skills` and each repository's own, never a Micold-owned copy. Trade-offs:
  there is no merge to build, test or explain, and the user knows which repository governs; against that,
  a hook, MCP server or allow rule that matters only in a non-harness repository does not run, and the user
  must move it to the harness repository (or make that one the harness).

### Clarify round 1 (2026-12-20)

- Q: Does every user of the tenant see every coordinator? -> A: Yes. Every owner, operator and viewer
  sees all coordinators of the tenant (as projects are shared today); only owner and operator change
  them (the user-only controls decision above). _(provisional (jaro to confirm at design review); the install has
  a single user today, so the choice does not change the goal.)_
- Q: What moves a unit to `done` (FR-026)? -> A: Only the coordinator's `close_unit`, or removing the
  coordinator. A worker's `done` leaves the unit `running`. A merged PR shows the unit as ready to
  close (FR-076) but does not make it `done`. _(provisional (jaro to confirm at design review))_
- Q: May an operator answer a question, or only an owner? -> A: Owner and operator, as for starting a
  coordinator; a viewer cannot answer. _(provisional (jaro to confirm at design review))_
- Q: What does a worker `done` with outcome `failed` show? -> A: The child shows `failed`; the unit
  stays `running` until the coordinator calls `close_unit` (or retries by asking the worker again,
  which sends a newer `done`; the latest `done` governs). _(agent-resolved: review round 2 finding F1,
  FR-025/FR-026)_

### Plan research (2026-12-20)

- Clarification: "invisible" in FR-007, FR-013 and FR-023 means never rendered and never present in
  an answer, message, error or tool result that this feature adds. The existing snapshot keeps the
  routing ids it carries today (a session's project names its daemon, `Project.daemon_id`), because
  the client opens a transcript through them (`research.md` R1); the client joins by session id and
  never shows them. The scan test (SC-004) covers rendered text and the new answers, not the
  snapshot's routing fields. _(agent-resolved from the plan's research R1)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Create a coordinator and select its projects (Priority: P1)

A user opens the web client, chooses "New coordinator", names it and ticks the projects it may use
from the registry. The coordinator appears in the sidebar and survives a page reload.

**Why this priority**: nothing else is reachable without it, and it is the first visible slice.

**Independent Test**: Playwright against the local stack with the fake CLI: create `payments` with
two projects, reload, assert it is listed with its projects and a runtime state.

**Acceptance Scenarios**:

1. **Given** the registry holds projects `a` and `b`, **When** the user submits the form with name
   `payments` and project `a`, **Then** a coordinator `payments` is listed, its selection is `a`, and
   its runtime state shows (`starting`, then `running` once its session is up).
2. **Given** a coordinator exists, **When** the page is reloaded, **Then** it is still listed, with
   the same selection and state (G1).
3. **Given** a name already in use, an empty name or no project ticked, **When** the user submits,
   **Then** the form shows the typed refusal in the user's language and nothing is created.
4. **Given** a viewer, **When** the page is opened, **Then** coordinators are listed and every
   control that changes one is absent or disabled with the read-only notice.

---

### User Story 2 - Give the coordinator a goal in its chat (Priority: P1)

The coordinator's page has a chat: the coordinator's own session. The user writes a goal; the
coordinator replies and acts.

**Why this priority**: it is the user's entry point.

**Independent Test**: Playwright: open the coordinator, type a goal, assert the message appears in
the transcript and the fake CLI's reply streams in.

**Acceptance Scenarios**:

1. **Given** a `running` coordinator, **When** the user types a goal and sends it, **Then** it is
   typed into the coordinator's session and shown in the transcript like any session's input.
2. **Given** a coordinator that is `starting`, `recovering`, `failed` or `removed`, **When** its page
   is opened, **Then** the composer is disabled with the state and its cause in words, and `failed`
   offers "Start again" (the existing `StartCoordinator`).
3. **Given** the coordinator's pod was lost and recovered (#2460), **When** the user reopens the
   chat, **Then** the new session's transcript shows, with the note that the earlier conversation is
   not restored (the briefing from orchestrator state is shown as the first message).

---

### User Story 3 - See the coordinator's children and open one (Priority: P1)

Next to the chat the user sees the sessions the coordinator started, one row each: its project (one
chip), workspace label, state (working, waiting on you, ready for review, done, failed, stopped), last activity, and
its pull requests when there are any. A row opens that child's transcript.

**Why this priority**: supervising the work is the point of a coordinator.

**Independent Test**: Playwright with a coordinator whose fake CLI creates two children (through the
real tools); assert two rows and their states move as the children change.

**Acceptance Scenarios**:

1. **Given** the coordinator creates a worker in selected project `a`, **When** the list is open,
   **Then** a row appears within 5 seconds with state `working` and no daemon named.
2. **Given** a child asks a question that is escalated to the user, **When** the list is open,
   **Then** its state is `waiting on you` and the row links to the question in the inbox.
3. **Given** a child sent `done` (succeeded) with PR 12, **When** the list updates, **Then** its state
   is `ready for review` and shows `#12`.
4. **Given** a child whose session was stopped by hand, or ended with a failure, **Then** the state is
   `stopped` or `failed`.
5. **Given** a row, **When** the user opens it, **Then** the child's own transcript shows, with a way
   back to the coordinator.
6. **Given** no children, **Then** an empty state tells the user to give the coordinator a goal.
7. **Given** a coordinator with many children, **Then** the list is ordered with the ones that need
   the user first, then by last activity, and scrolls.
8. **Given** a child of project `a` whose repositories are `api` and `web`, **Then** its row shows one project chip
   (with the count 2) and, once the worker opened one PR in each, two PRs (`a/api #12`, `a/web #3`), each with its own state.
9. **Given** a child showing `ready for review`, **When** the coordinator calls `close_unit` for it
   (or the coordinator is removed), **Then** the row shows `done`, greyed and collapsible (FR-024,
   FR-026).

---

### User Story 4 - A "Needs you" inbox of questions; answering routes back (Priority: P1)

Pending questions show in one inbox with their request id, the asking child, the coordinator, the
text and any options. The user answers; the answer reaches the asking session; the question leaves
the inbox. If anyone answered first, the user is told.

**Why this priority**: it removes the human relay between children and the user; it is why the
coordinator is the only path for questions.

**Independent Test**: Playwright plus a kind or local-stack e2e: a worker asks, the coordinator
escalates, the user answers in the web client, the worker's transcript shows the answer with the
same request id.

**Acceptance Scenarios**:

1. **Given** a worker asks the coordinator a question, **When** the coordinator escalates it, **Then**
   it shows under "Needs you" with a count badge and, when the page is not in view, a notification.
2. **Given** a pending question, **When** the user answers (free text or an option), **Then** the
   answer is delivered to the asking session by request id, the question shows as answered with the
   answer, and the badge count drops.
3. **Given** the coordinator already answered, **When** the user submits, **Then** the answer is
   refused with `already_answered`, the user sees who answered first and what, and nothing is
   delivered twice.
4. **Given** the asking session was resumed, `/clear`ed or restarted before the answer, **Then** the
   answer is still delivered to it, once, with its request id.
5. **Given** the coordinator is `failed` or `removed`, **When** a child asks, **Then** the question
   goes to the user directly (FR-032).
6. **Given** the asker was stopped, **When** the user opens the question, **Then** it shows as
   `asker gone` and can be dismissed; no answer is delivered.
7. **Given** the coordinator escalated a question, **When** the coordinator answers it before the
   user does, **Then** the answer is accepted and delivered, the question leaves "Needs you", and the
   user's later submit is refused `already_answered` naming the coordinator (FR-031, FR-033).

---

### User Story 5 - The coordinator works in selected projects and only there (Priority: P1)

From its project-less session the coordinator creates workers, each for one project, by
project-qualified reference. The runtime refuses a project outside the selection and chooses where the
worker runs.

**Why this priority**: without it US3 and US4 have no children.

**Independent Test**: e2e in `crates/micold-e2e` on the local or kind stack with two daemons: a
coordinator creates a worker in a selected project and reads its output; a call naming an unselected
project is refused `project_not_assigned`.

**Acceptance Scenarios**:

1. **Given** project `a` is selected, **When** the coordinator calls `create_worktree` and
   `create_session` for `a / feat-x`, **Then** a worker runs in a new worktree there, its parent link
   names the coordinator (project-less), and no result names a daemon.
2. **Given** project `c` is not selected, **When** the coordinator names `c / x`, **Then** the call is
   refused `project_not_assigned` with `next`: ask the user to add the project.
3. **Given** the user deselects `a` while a worker runs, **Then** the worker finishes and a new
   worker in `a` is refused.
4. **Given** two daemons, **When** the coordinator creates two workers, **Then** the runtime places
   each by capacity and health, the coordinator reads output from and sends input to either by
   project-qualified ref, and a start that fails on one daemon is retried on the next.
5. **Given** a worker calls a tool that creates sessions, **Then** it is refused (role policy, built).
6. **Given** project `a` has repositories `api` and `web`, **When** the coordinator creates a worker for
   `a`, **Then** one session runs in one workspace root holding a worktree of `api` and one of `web`, the worker
   holds GitHub tokens for those two repositories only (an attempt on a repository of selected project `d`
   fails), and no result names a daemon (FR-016).
7. **Given** project `a` has repositories `api` (the harness) and `web`, `web`'s `.claude/settings.json` denies
   `Read(./secrets/**)` and `api` has no such rule, **When** the worker, started at the workspace root, reads
   `web/secrets/key`, **Then** the read is blocked by `web`'s deny rule anchored to `web`; reading
   `api/secrets/key` is not blocked by that rule (FR-093).
8. **Given** the same project, `api` defines a hook and an MCP server and `web` defines a different hook, an
   MCP server and an allow rule, **When** the worker edits a file in either repository, **Then** `api`'s hook
   runs, `web`'s hook does not run, `api`'s MCP server is available, `web`'s is not, and `web`'s allow rule
   grants nothing; and when the worker works in `api` its own skill is listed and when it works in `web` its
   skill is listed (FR-091 to FR-093).
9. **Given** `api` (the harness) and `web` both have a skill named `lint`, **When** a workspace is created,
   **Then** `api`'s `lint` is the one listed, `web`'s is not, and the project settings show a warning naming
   the skill and both repositories (FR-095).

---

### User Story 6 - Several coordinators, switched from the sidebar (Priority: P2)

The user has more than one coordinator; each has its own chat, children and inbox; a combined badge
shows how many questions need the user across all.

**Independent Test**: Playwright: two coordinators with children and questions; assert no
cross-talk and the combined count.

**Acceptance Scenarios**:

1. **Given** two coordinators sharing project `a`, **When** each starts a worker there, **Then** each
   page lists only its own children and questions.
2. **Given** questions pending in both, **Then** the shell's needs-you count and the Overview's
   needs-you group include both, and an answer in one leaves the other.

---

### User Story 7 - Change the selection, start again, remove (Priority: P2)

On a coordinator's page the user edits the project selection, starts a failed coordinator again, or
removes it with a confirmation.

**Independent Test**: Playwright: edit the selection, assert the next worker request obeys it;
remove, assert it leaves the sidebar and its children are shown as stopped.

**Acceptance Scenarios**:

1. **Given** a coordinator, **When** the user adds project `b`, **Then** the change is stored,
   audited, and a worker in `b` is accepted from then on.
2. **Given** removal is confirmed, **Then** the coordinator leaves the list and its pending questions
   are marked `asker gone` or closed (FR-036).
3. **Given** removal is cancelled, **Then** nothing changes.

---

### User Story 8 - Messages survive restarts (Priority: P2)

Questions, answers and done reports are durable. An orchestrator restart, a coordinator pod loss or a
worker resume loses none of them and delivers none twice.

**Independent Test**: kind e2e (`crates/micold-e2e`, `scripts/e2e-kind.sh`): ask, restart the
orchestrator, assert the question is still in the inbox; answer, restart, assert it is not
redelivered.

**Acceptance Scenarios**:

1. **Given** a pending question, **When** the orchestrator restarts, **Then** the inbox still lists it.
2. **Given** a delivered but unacknowledged answer, **When** the asking session reads its inbox, **Then**
   the answer is replayed until acknowledged, then not again.
3. **Given** the same mutation sent twice with the same request id and input, **Then** it is replayed;
   with other input it is refused `request_mismatch`.

---

### User Story 9 - The shell tells the user what needs them (Priority: P2)

The sidebar entry of a coordinator shows its state and its needs-you count; the status bar and the
Overview include coordinator questions; a notification fires once per newly escalated question.

**Independent Test**: Playwright: escalate a question with the page hidden; assert one notification
and the badge.

**Acceptance Scenarios**:

1. **Given** the coordinator page is not open, **When** a question is escalated, **Then** the sidebar
   entry shows a badge and the Overview lists the question under needs-you.
2. **Given** the user answers, **Then** the badge clears on every open window of the same user.

---

### User Story 10 - A task queue the coordinator starts from, and the user can reorder (Priority: P2)

The coordinator puts tasks in a queue, each for one selected project, optionally after another task.
The runtime stores the queue and enforces capacity; the coordinator decides which task starts and when,
and the runtime tells it when capacity frees, so nobody polls and nobody keeps the list in a session's
head. The coordinator's page shows the queue (queued, running, done) in the order that is the
coordinator's and the user's priority hint, and the user can reorder or cancel queued tasks.

**Why this priority**: it turns "many issues" from a conversation into a durable plan, but a single
goal and a few workers (US1 to US5) already work without it.

**Independent Test**: Playwright with a fake-CLI coordinator that enqueues three tasks (the third
after the first) with capacity for one worker; assert nothing starts until the coordinator calls
`start_task`, the first then starts, a second `start_task` is refused `no_capacity` and that task stays
`queued`, the coordinator receives `capacity_free` when the first is closed, and the user's reorder and
cancel change the order the coordinator reads and what it can start.

**Acceptance Scenarios**:

1. **Given** the coordinator enqueues a task for selected project `a` and capacity is free, **Then** the task
   stays `queued` and nothing starts; **When** the coordinator calls `start_task` for it, **Then** the runtime
   starts a worker for it in `a` and the task shows `running` with a link to that child.
2. **Given** no capacity (start gate full or no candidate), **When** the coordinator calls `start_task`, **Then**
   it is refused `no_capacity` and the task stays `queued`; **When** capacity frees, **Then** the coordinator
   receives one `capacity_free` event naming the tasks it can start, without any polling.
3. **Given** task B depends on task A, **When** A is not `done`, **Then** `start_task` for B is refused
   `task_waiting` naming A however free the capacity, and the row shows "waiting for A"; when A is `done`, B can
   be started.
4. **Given** the user drags a queued task above another, **Then** the order changes for every open window,
   `list_queue` and the next `capacity_free` event return the new order, and nothing starts by itself.
5. **Given** a queued task, **When** the user (or the coordinator) cancels it, **Then** it shows
   `cancelled` and `start_task` for it is refused `task_finished`; a running task cannot be cancelled from the
   queue (the coordinator ends its worker with `close_unit`).
6. **Given** task A failed, **Then** task B that depends on it shows `blocked` and the coordinator
   gets a notice; it may change B's edge with `set_task_after` (which turns B back to `queued`) or cancel B.
7. **Given** a task naming a project outside the selection, **Then** the
   enqueue is refused `project_not_assigned` naming it (FR-010), and so is a `start_task` for a task whose
   project has left the selection.
8. **Given** an orchestrator restart, **Then** the queue, its order and the running links are intact, a
   `capacity_free` event not yet delivered is delivered after it, and a second `start_task` for a task that
   already started is refused `task_running` (no task starts twice).
9. **Given** no tasks, **Then** an empty state says the coordinator has not queued any.
10. **Given** a worker's latest `done` has outcome `failed` and the coordinator calls `close_unit`,
    **Then** the task ends `failed` (not `done`) and a task that depends on it becomes `blocked`; with
    outcome `succeeded` the task ends `done` and the dependent becomes startable (FR-063).
11. **Given** a task `blocked` because its project left the selection, **When** the project is
    selected again, **Then** the task goes back to `queued` and can be started (FR-062).
12. **Given** a task naming project `a` with repositories `api` and `web`, **When** the coordinator starts it, **Then** one
    worker runs in one workspace with a worktree of each, the task shows one project chip and one child, and no second
    task or `after` edge is needed for a change that spans both repositories (FR-060, FR-062).
13. **Given** two coordinators and one free slot, **When** both call `start_task` for a task of their own,
    **Then** one starts and the other is refused `no_capacity`, and each is sent `capacity_free` when the next
    slot frees (FR-062).

---

### User Story 11 - Watch the workers' pull requests, once (Priority: P2)

The coordinator and the user see each worker's pull request with its CI and review state. The runtime
watches each PR once (a worker of a project of several repositories has one per repository); when CI fails or a reviewer asks for changes it tells the worker (and the
coordinator) in a durable message, and when the PR merges the unit shows as ready to close. No agent
polls GitHub.

**Why this priority**: it closes the loop the coordinator exists for (work reaches main), and removes
the per-agent polling that costs tokens, but the base journey (US1 to US5) works without it.

**Independent Test**: kind or local-stack e2e with a recorded GitHub fake: a worker reports PR 12, CI
goes failing, then passing, then the PR merges; assert one monitor for PR 12, one failure message to the
worker, one to the coordinator, and the unit shows as ready to close after the merge.

**Acceptance Scenarios**:

1. **Given** a worker reports (or the coordinator names) PR 12, **Then** the runtime registers one
   monitor for it, the child row shows `#12` with its state and CI status, and the coordinator's
   `list_prs` returns it.
2. **Given** two agents refer to PR 12, **Then** there is still one monitor and one watcher.
3. **Given** CI on PR 12 turns failing, **Then** the worker receives one durable message naming the
   failing checks (read through `read_inbox`, pointer typed once, edge triggered) and the coordinator
   one notice; polling the same failing state again sends nothing new.
4. **Given** a new push makes CI fail again, **Then** a new message is sent (one per distinct failure,
   not per observation).
5. **Given** a reviewer requests changes, **Then** the worker and the coordinator are notified the
   same way.
6. **Given** PR 12 merges, **Then** the coordinator is notified, the unit shows as ready to close
   (the row says so), and the monitor ends; the unit becomes `done` on `close_unit` (FR-026).
7. **Given** the worker's session has ended, **Then** the message is stored `asker gone` (FR-036 rule)
   and the coordinator still gets its notice.
8. **Given** the orchestrator restarts, **Then** monitors are restored, each PR is read once to
   reconcile, and no message already sent is sent again.
9. **Given** a worker for project `a` (repositories `api` and `web`) opens PRs `a/api #12` and `a/web #3`,
   **Then** there is one monitor each, both linked to the unit, and the child row shows both; when only
   `a/web #3` fails CI the worker gets one message naming `a/web #3` and its failing checks, the coordinator one
   notice, and the row shows `a/api #12` unaffected; the unit is ready to close only when both are merged (FR-076).
10. **Given** project `a` has repositories `api` and `web` and a worker for `a` opens `a/api #12` and
    `a/web #3`, **Then** the monitors are keyed by project, repository and number (a PR `#12` of `web`
    would be another one), and `report_pr` without `repository` is refused until the worker names one.
11. **Given** the worker closes `a/api #12` unmerged and opens `a/api #13` for the same repository, and
    `a/web #3` is merged, **When** `a/api #13` merges, **Then** the unit is ready to close (the latest PR of each
    repository counts, FR-076); while `a/api #13` is open the unit is not ready, and a closed PR that nothing
    replaced keeps it not ready.
12. **Given** a worker for `a` reports a PR of project `c` (not its project), **Then** the call
    is refused `not_in_unit` with `next` for it, not `project_not_assigned`, and nothing is monitored.

---

### User Story 12 - Manage a project's repositories (Priority: P2)

In the project settings a user sees which repositories make up a project, adds one or removes one, and
picks which one is the harness (the repository whose `.claude` settings, hooks, MCP servers and skills
apply to a worker's session; the default is the first repository added). A project that was one
repository stays one repository until the user adds another; a coordinator task for the project then gets
a worktree of each repository in one workspace.

**Why this priority**: it is what lets one project stand for a product made of several repositories, but
every earlier story works with one-repository projects.

**Independent Test**: Playwright on the local stack: open the settings of a project, add a second
repository, reload and assert both are listed and the first is marked harness, make the second the harness,
remove the first, assert one; plus an e2e where a task for the two-repository project starts a worker whose
workspace holds two worktrees and whose session uses the harness repository's settings.

**Acceptance Scenarios**:

1. **Given** a project `a` of one repository, **When** the user adds `https://example.invalid/a-web`, **Then**
   `a` lists two repositories with their labels, in every open window and after a reload.
2. **Given** `a` of two repositories, **When** the user removes one after the confirm dialog, **Then** it
   lists one, and the worker running in `a` (if any) keeps its workspace (FR-084).
3. **Given** a project of one repository, **When** the user removes it, **Then** it is refused
   `last_repository`; adding a URL already in the project is `duplicate_repository`, one that belongs to
   another project `repository_in_use`, a malformed one `invalid_repository_url`; nothing changes.
4. **Given** an upgrade from a build with one-repository projects, **Then** every project lists its one
   repository, its token mapping and settings are as before, and a worker started in it has the one
   worktree it had (FR-081).
5. **Given** `a` has repositories on two different owners and no token mapping, **When** a worker
   starts, **Then** each repository gets the token that matches its owner; with a mapping, the mapped
   token serves both (FR-082).
6. **Given** a viewer, **Then** the repositories are listed with the harness marked and no add, remove or
   make-harness control shows.
7. **Given** a task for `a` is queued and the user adds a repository to `a`, **When** the task starts,
   **Then** its workspace holds the new repository too (FR-084).
8. **Given** a project `a` of one repository, **Then** that repository is its harness; **When** the user adds a
   second, **Then** the first stays the harness (the default is the first repository added) and the list marks it.
9. **Given** `a` of two repositories, **When** the user makes the second the harness, **Then** it is marked in
   every open window and a worker started afterwards uses its settings, hooks, MCP servers and skills at the
   workspace root; a worker already running keeps the harness it started with (FR-097, FR-084).
10. **Given** the harness repository of `a`, **When** the user removes it, **Then** the removal is refused
    `harness_repository` ("pick another harness first") and nothing changes; after the user picks another
    harness the removal succeeds; removing the only repository stays `last_repository` (FR-097).
11. **Given** a workspace was created for `a` and `web`'s skill `lint` clashed with the harness's, **Then** the
    project settings list a warning naming the skill and both repositories (FR-095).

---

### Edge Cases

- **Empty**: no coordinators (empty state with "New coordinator"); no projects registered (the form
  explains and links to project setup, creation disabled); no children; no pending questions; an
  answer of only whitespace is refused.
- **Failure**: a refused `create_coordinator` (`duplicate_name`, `reserved_name`, `invalid_name`,
  `unknown_project`, `too_many_projects`) shows each with its own text; a failed or lost coordinator shows its
  cause through the daemon-free `coordinator.cause.*` strings (FR-007), never `coordinator.pod.*`; a `daemon_offline` or `no_capacity` start is shown as "no room
  now, try later", never with a daemon name; the link or orchestrator down shows the existing
  connection banner and keeps the last data, read-only.
- **Concurrency (Principle II)**: two users answer at once (first wins, the other sees
  `already_answered`); the coordinator and the user answer at once (same); two windows of one user;
  two coordinators using one project; a selection edited while the coordinator creates a worker (the
  creation is judged against the selection at the time the orchestrator handles it, once); an answer
  arriving after the asker ended (kept as `asker gone`, no delivery).
- **Browser differences (Principle VI)**: Chromium, Firefox and WebKit through the stack Playwright
  projects; phone width (the page is a stack of sections with tabs: chat, children, queue, needs you), keyboard
  operation, screen reader names for state, an RTL pass as `rtl.spec.ts` does for other pages.
- **Multi-repository workers**: one repository of the project unreachable at start (the workspace is created
  all or nothing: worktrees already made are removed, the start is refused `no_capacity` or the task
  stays `queued`, never a half workspace; a project removed from the registry blocks the task as
  below); the selection edited while a multi-repository worker runs (the worker keeps all its
  worktrees and tokens until it ends; a new unit naming the deselected project is refused, and a task
  naming it is `blocked` when it would start); two PRs of one unit, one failing (only the failing PR's
  event is sent and the unit shows `working` until it is fixed, the other PR unaffected); a worker
  that opens a PR for a project or repository outside its unit (refused, FR-070); a creation or task that
  names two projects or none (refused by the tool's schema: a change across projects is one task per
  project, ordered with `after`).
- **Repositories of a project**: a repository added while a worker of the project runs (the worker keeps
  its workspace and tokens; later workspaces include it); a repository removed while a worker holds it
  (the worker keeps the worktree, the token and its PR monitors until it ends; new workspaces omit it); the
  same repository added from two windows at once (one wins, the other `duplicate_repository`); the last
  repository removed (`last_repository`); one repository of a multi-repository project unreachable
  (the project's tasks stay `queued` with `no_capacity` naming the repository, FR-087; a running worker
  is unaffected); a repository that is slow to clone (the 120 s reservation applies to the whole workspace
  and then the start retries on the next candidate); two repositories with the same name in two
  projects (no clash: a workspace holds one project's repositories, whose labels are unique, FR-080); a project whose
  repositories need two tokens, one missing (that repository is unreachable, the others unchanged);
  a PR closed unmerged and replaced by a new one for the same repository (the new one governs
  readiness, FR-076); a PR for a repository the unit never held (`not_in_unit`).
- **Harness and repository settings in a workspace (FR-090 to FR-097)**: a repository that is not the
  harness with a hook, an MCP server, an allow or ask rule or an environment setting (all ignored, only its
  deny rules, `CLAUDE.md` and skills count); a deny rule of a non-harness repository without a path (a
  command or a whole tool: ignored, and listed in the project settings with the other ignored items, since
  it cannot be anchored); the harness and a non-harness repository with opposing rules (a harness allow
  never loosens a non-harness deny anchored to that repository's path; a managed rule outranks both); a
  skill name used by the harness and another repository (harness wins, warning, FR-095); the same skill name
  in two non-harness repositories (each loads where the worker works, no clash, no warning); a repository
  with no `.claude` (contributes nothing); a harness repository with no `.claude` (the session has only the
  managed settings and the project's Micold settings); a settings file that does not parse (the repository
  contributes no settings and the workspace is still created; a warning names the file); the harness changed
  or a repository's `.claude` edited while a worker runs (not applied until the next workspace, FR-084); a
  harness change racing a start (the start uses the harness it read once, FR-016); a project of one
  repository (its repository is the harness; nothing else to choose); the harness repository removed from a
  project (refused `harness_repository`); managed settings and a repository that tries to allow the same
  thing (managed wins).
- **Queue and PRs**: an empty queue; a task whose project was removed from the registry while queued
  (`blocked`); a dependency on a task that is cancelled while the dependent waits; two `start_task` calls
  for the one free slot, from two coordinators or twice from one (one starts, the other `no_capacity` or
  `task_running`); a free slot and a coordinator that never calls `start_task` (the task waits and the
  slot stays free, the coordinator is told once per transition); a `capacity_free` event for a coordinator
  that is stopped (not sent, the next one after it runs again); the user reorders while the coordinator
  starts a task (the start is the call, whichever the orchestrator handled first, and the other window
  sees the result); the user cancels a task the instant it starts (`task_running`); a PR closed and
  reopened (the monitor restarts as a new registration); a PR rebased after a CI failure (new head
  commit, new event); the same PR named by two units (one monitor, linked to both units: each live worker gets one copy of an event and the coordinator one, FR-073; the monitor ends only when both units are `done`, FR-075); a worker session that was reset when the failure
  event arrives (the event waits in its inbox); GitHub unreachable (FR-078); a force-pushed PR that
  never reaches CI (`ci: none`, no event).
- **Limits**: a question body or answer over 16 KiB is refused `too_large`, text longer than that is a
  file path in the state area; more than 200 children are paged; a queue holds 200 unfinished tasks (FR-060).
- **Data**: a project removed from the registry while selected shows as `unavailable` in the
  selection and cannot be chosen for new workers; a child whose session was deleted shows `stopped`
  with its last known facts.
- **Internationalisation**: every new string is a key in `en.json` and `pl.json` (dotted keys, plural
  forms for counts); times are relative with the existing `RelativeTime`.
- **Theme**: all colour comes from theme tokens; dark mode is checked by a screenshot test.

## Requirements *(mandatory)*

### Functional Requirements

**Web client: coordinators**

- **FR-001**: The client lists every coordinator of the tenant, from a new read request that returns
  each coordinator's id, name, projects and runtime view (G1). The `implicit` coordinator is not
  listed. The list updates when a coordinator is created, changed or removed by anyone, without a
  reload.
- **FR-002**: A "New coordinator" dialog takes a name and a multi-select of registry projects (each option shows its
  repository labels) and submits `CreateCoordinator`; each typed refusal of M12a has its own message; a viewer sees no
  dialog entry point.
- **FR-003**: The sidebar has a "Coordinators" section listing each coordinator with its runtime
  state and its needs-you count; selecting one opens its page. The section is absent for a client
  that has none and still offers "New coordinator".
- **FR-004**: A coordinator's page has five regions: header (name, runtime state and cause, selected
  projects, actions), chat, children, queue (FR-066), "Needs you". On a phone they are tabs; on a wide
  screen the chat sits beside children, queue and inbox.
- **FR-005**: The header's actions are: edit projects (`SetCoordinatorProjects`), "Start again" when
  `failed` (`StartCoordinator`), and remove with a confirm dialog (`RemoveCoordinator`). Each is
  hidden or disabled for a viewer.
- **FR-006**: The chat is the coordinator's own session shown with the existing transcript and
  composer components. Its composer is enabled only in the runtime state `running`; otherwise it
  shows why (each runtime state in words).
- **FR-007**: The page never shows or mentions a daemon, pod, instance or node. A failed or lost
  coordinator shows its cause through new daemon-free strings (`coordinator.cause.*`, e.g. "could not
  start", "lost, recovering"), mapped from the runtime cause codes; the existing `coordinator.pod.*`
  strings name a daemon or a pod and stay on the daemons settings page only. A test scans every
  rendered string of the page (cause strings included) and every answer used by it for daemon ids,
  pods and nodes.

**Runtime: selection, placement, cross-project tools (M12b, M18, M24 minimal)**

- **FR-010**: A worker creation names exactly one project (a required single value; the tool's schema
  refuses a missing or a list value). The orchestrator checks it against the
  coordinator's selection and, if it is outside it, refuses the creation with
  `project_not_assigned`, naming the project, and `next` "ask the user to add the project";
  nothing is created. The selection is read when the request is handled; an opt-out applies to new
  units only (#2447), so a running worker keeps its project.
- **FR-011**: The parent link and `neighbourhood` accept a project-less parent: a worker reports its
  coordinator as parent with no project (#2447).
- **FR-012**: A pure function chooses the daemon for every coordinator and worker from the registry
  facts: eligible (healthy, every repository of the project reachable by that one daemon with the
  tokens of FR-082, start-gate headroom), then least loaded; a project none of whose daemons reaches all
  its repositories is not placed. The orchestrator reserves for 120 s, creates the workspace (FR-016), starts the session,
  confirms, and on failure or timeout releases and retries the next candidate (#2454). The workspace is
  created all or nothing: if one worktree of it cannot be made (one repository unreachable), those
  already made are removed before the retry. With no
  candidate the start is refused `no_capacity`.
- **FR-013**: No tool result, message, error or client answer names a daemon (plan decision 5).
- **FR-014**: A coordinator's tools `create_worktree`, `create_session`, `get_session`,
  `list_sessions`, `read_session_output`, `send_session_input`, `delete_worktree` take project-qualified
  refs `project / worktree` (for a project of several repositories the ref names its workspace, which `create_worktree` creates with a
  worktree of each repository; the plan fixes the wire shape), each authorized
  against the selection for the one project it names; the orchestrator forwards each call to
  the daemon that holds the unit (from the unit record's placement) and `create_*` goes through FR-012
  (#2455). A coordinator can reach only units of its own.
- **FR-015**: A worker's `send_parent_input` and its new question and done calls (FR-030) reach a
  coordinator on another daemon through the orchestrator.

- **FR-016**: A worker is bound to one workspace: a directory holding one worktree per repository of
  the project its task names (for a project of one repository, that worktree, as today), and one
  session whose working directory is the workspace root (FR-090). In a workspace of several repositories each
  worktree sits at a path named by its repository label, and the worker's first prompt
  lists them. The repository set is read once when the start is handled and stored on the unit; the
  worker receives GitHub tokens for exactly those repositories (FR-082) and no others: its session holds
  no credential for any other project or repository. Deselecting the project, or adding or removing a
  repository of it (FR-084), does not change a running worker's workspace or revoke its tokens (they
  end with the worker, FR-010).

**Web client: children**

- **FR-020**: The client reads a coordinator's children from a new read request, and receives pushed
  changes for them. A child row has: the session id, its project (one chip),
  workspace label, state (FR-025), last
  activity time, its pull requests, one per repository where known (project, repository label, number, state, CI status and review state, FR-071), whether a question of it
  is pending, and whether the unit is ready to close (FR-076).
- **FR-021**: Rows are ordered: waiting on you first, then by last activity, newest first.
- **FR-022**: Opening a row opens that session's transcript in the existing session view, with a
  breadcrumb back to the coordinator.
- **FR-023**: A row never names a daemon; the request's answer type has no field that could.
- **FR-024**: A child ends in `done`, `failed` or `stopped` and stays listed (greyed, collapsible)
  until the coordinator is removed.
- **FR-025**: A child's state is one of six values, shown in this order of precedence: a pending
  question escalated to the user, or a session at a permission prompt (the existing attention state,
  answered in the child's own transcript as today, not an inbox item): `waiting_on_user`; the unit
  `failed`, or the latest `done` report has outcome `failed`: `failed`; the unit `stopped`: `stopped`; a `done` report with outcome `succeeded` and at least one
  pull request, unit not `done`, and no newer `ci_failed` or `review_changes` event for any of its pull
  requests (FR-073): `ready_for_review`; the unit `done`: `done`; otherwise `working`. The
  six values are an enum on the wire, translated by the client. The derivation is one pure function
  (placement in the plan).
- **FR-026**: A worker's `done` message does not by itself make the unit `done`: the unit stays
  `running` and the child shows `ready_for_review` (or `working` without a pull request). The unit
  becomes `done` when the coordinator calls `close_unit` for it or the coordinator is removed. A
  `done` with outcome `failed` makes the child show `failed` (FR-025) while the unit stays `running`;
  the latest `done` governs, and `close_unit` moves the unit to `done` whatever the outcome. A
  session that ends after it sent `done` does not turn the unit `stopped` or `failed`. A merged pull
  request does not make the unit `done` either: it shows the unit as ready to close (FR-076) and the
  coordinator still calls `close_unit`.

**Runtime: durable messages and inbox (M6 minimal)**

- **FR-030**: The orchestrator stores messages of four kinds (the fourth, `event`, is FR-073): `question` (child to coordinator),
  `answer` (to the asker), `done` (child to coordinator, with `outcome` `succeeded` or `failed`,
  an optional list of PRs, each `{project, repository, number}`, with `repository` required when the unit's project has several, as `report_pr` in FR-070, and a body listing problems). Each has a runtime-set id, `from`, sequence and
  time, and agent-set `to`, `subject`, `body`, `options` (for a question), `reply_to` and
  `request_id`. Bodies are at most 16 KiB.
- **FR-031**: A worker has MCP tools to send a `question` (answered with its request id) and a `done`,
  and a tool `read_inbox` with `ack` to read answers addressed to it. A coordinator has `read_inbox`,
  `answer_question {request_id, text|option}`, `escalate_question {request_id}` and
  `close_unit {session}` (FR-026). The coordinator may answer any pending question, escalated or not;
  the first answer wins, so its answer after an escalation is accepted unless the user answered first. `send_parent_input`
  remains and writes a record.
- **FR-032**: A question is addressed to the worker's coordinator. It is "needs you" when the
  coordinator escalated it or when the coordinator is not `running`. Permission prompts are not
  inbox items. The client's inbox lists every pending question of the coordinator, "needs you" first.
- **FR-033**: `answer` by a user goes through a new user request `AnswerQuestion {request_id,
  text|option}` and by the coordinator through `answer_question`; the first answer to a request id
  wins, whoever gives it, a second is refused `already_answered`
  naming who answered first and what. Same id and same input replays, other input is
  `request_mismatch`.
- **FR-034**: An answer is routed down by request id to the asking session. It survives the asker's
  resume, `/clear` and restart: it stays readable through `read_inbox` until acknowledged, and a
  pointer is typed into the asker's session once per stored answer, edge triggered, never while one
  pointer is unacknowledged.
- **FR-035**: A message for a coordinator types one pointer ("N messages, call `read_inbox`") into its
  session when stored and no pointer is outstanding; nothing polls.
- **FR-036**: A question whose asker stopped is marked `asker gone` and notifies no one; the coordinator
  or user may dismiss it. Removing a coordinator closes its pending questions the same way.
- **FR-037**: A `done` is delivered once; an answer after `done` reaches the coordinator as a notice
  (plan decision 9, Q1), never the finished worker.
- **FR-038**: Messages, selections, units and questions survive an orchestrator restart on SQLite and
  PostgreSQL (migration in both dialects).
- **FR-039**: The user requests, including the queue requests of FR-065, are classified
  `Access::Write` (viewer refused `forbidden`); no daemon tool and no link message carries
  `AnswerQuestion`, `CreateCoordinator`, a queue request or a repository request (FR-083).

**Runtime: task queue (M5 queue, minimal)**

- **FR-060**: The orchestrator keeps one queue per coordinator, durable (FR-038). A task has an id, one
  project (of the coordinator's selection; the task gets every repository of it, never a subset, Out of scope), a title, a brief (the worker's first prompt, at most
  16 KiB), a position, an optional `after` (one task id of the same queue, for ordering only: a change that spans the repositories of one project is one task, not several; a change across projects is one task per project, ordered with `after`), a state `queued`,
  `running`, `done`, `failed`, `cancelled` or `blocked`, and, once started, the unit it became. A queue
  holds at most 200 tasks that are not finished; the next enqueue is refused `queue_full`.
- **FR-061**: A task with `after` is not startable until that task is `done`: `start_task` for it is refused
  `task_waiting`, naming the task it waits for. An edge to a task of
  another queue or to a missing task is refused `unknown_task`; an edge that would make a cycle is
  refused `dependency_cycle`. When the task it waits for ends `failed` or `cancelled`, the dependent
  becomes `blocked` and the coordinator gets a notice (FR-037 rule); it stays blocked until the
  coordinator clears or changes the edge (`set_task_after`, FR-064) or cancels it.
- **FR-062**: The coordinator, not the runtime, decides which queued task starts and when: the runtime never
  starts a task by itself, and the queue position is a priority hint (FR-064, FR-065) that decides nothing at
  the runtime. A coordinator has the tool `start_task {task}`, authorized against its own queue. The runtime:
  (1) refuses a task that is not `queued` (`task_running`, `task_finished`, `task_blocked`, `unknown_task`)
  and one that waits for another task (`task_waiting`, FR-061); (2) judges the task's project against the
  selection when the call is handled, and a project outside it is refused `project_not_assigned`, leaving the
  task `blocked` with that cause (naming the project), back to `queued` when the project is selected again;
  (3) places it (FR-012) and, when placed, creates the workspace with a worktree of each repository of its
  project and one session (FR-016) and links the unit, and when there is no slot or no candidate refuses
  `no_capacity` and leaves the task `queued` (its cause text names a repository, never a daemon). A task
  starts at most once, also across restarts and two calls at once (the later is `task_running`). The
  runtime tells the coordinator when it can try again: it sends a `capacity_free` event, a durable message
  (FR-030, FR-037), when capacity frees (a unit ends, the start gate or a daemon changes) and the
  coordinator is `running` and has a `queued` task that is not waiting for another; the event lists those
  tasks in queue order (id, title, project) and names no daemon. It is sent once per transition (a second
  one is not added while one is undelivered), so no coordinator polls. Capacity is shared: two
  coordinators may be told of the same slot and the first `start_task` takes it, the other is refused
  `no_capacity`.
- **FR-063**: The task is `running` while its unit is. Its final state follows how the unit ends: on
  `close_unit` it is `done` when the unit's latest `done` report has outcome `succeeded` and `failed`
  when that outcome is `failed` or the unit sent no `done`; it is `failed` when the unit ends `failed`
  or `stopped` without `close_unit`. When a unit becomes `done` through coordinator removal (FR-068) the
  task follows the same latest-`done`-outcome rule. A dependent task therefore starts only after a succeeded one
  (FR-061).
- **FR-064**: A coordinator has tools `enqueue_task {project, title, brief, after?}`, `list_queue`,
  `start_task {task}` (FR-062), `reorder_task {task, position}`, `set_task_after {task, after?}` and
  `cancel_task {task}`, authorized
  against its own queue and selection (`project_not_assigned`, FR-010); a worker has none of them.
  `set_task_after` sets or clears the edge of a `queued` or `blocked` task, runs the `unknown_task`
  and `dependency_cycle` checks of FR-061, and turns a `blocked` task whose cause is gone back to
  `queued`; on a `running` or finished task it is refused `task_running` or `task_finished`.
- **FR-065**: The user has requests `ReorderQueueTask {task, position}` and `CancelQueueTask {task}`
  for any coordinator's queue, owner and operator only. `cancel` applies to `queued` and `blocked`
  tasks only (a `running` one is refused `task_running`); the user cannot enqueue (the coordinator
  does, from the goal). A reorder moves one task, and a position past the end means last; it does not
  change a running task, and it starts nothing: the order is a priority hint that the coordinator reads
  (`list_queue`, `capacity_free`) and the user sees.
- **FR-066**: The queue region lists the coordinator's tasks, `running` and `queued` first in queue order
  (the priority hint, FR-062), then finished ones collapsed; each row shows title, its project (one chip), state, what a task waits for
  and, when running or finished, a link to its child. Changes arrive by the live feed (FR-041), for
  every open window.
- **FR-067**: An enqueue is refused with its own typed code when the project is outside the selection
  (`project_not_assigned`, naming it), the brief is empty (`empty_brief`) or over 16 KiB (`too_large`), or the queue
  is full (`queue_full`).
- **FR-068**: Removing a coordinator cancels its queued and blocked tasks and ends its running units as
  `done` (FR-026); a coordinator that is not `running` still keeps its queue, but no task starts until
  it is, and that coordinator is sent no `capacity_free` event until then.
- **FR-069**: No per-coordinator limit on running workers is added here (budgets are M25); the start
  gate of M4 alone bounds how many tasks run, and `start_task` is refused `no_capacity` beyond it.

**Runtime: PR monitors (M8 PR events, minimal)**

- **FR-070**: The runtime keeps one monitor per pull request, keyed by project, repository and number,
  not per agent and not per unit. A unit of a project of several repositories has one PR per repository,
  so one monitor each, all linked to the unit. It is registered automatically when
  the runtime learns a unit's PR number (a worker's `report_pr {repository?, number}` tool, with
  `repository` required when the unit's project has several repositories, or the PRs in its `done`,
  FR-030), or by the coordinator's `watch_pr {project, repository?, number}` (`repository` required when
  the project has several). A PR for a project other than the unit's, or for a repository outside the
  unit's stored repository set (FR-016), is refused
  `not_in_unit`, with `next` "report it from a worker whose task names that project, or tell the
  coordinator"; a repository label the project does not have is refused `unknown_repository`.
  `project_not_assigned` is kept for a project outside the coordinator's selection. Registering the same PR again changes nothing; a PR already monitored for another coordinator is refused `pr_watched_elsewhere` (a `done` that carries it is still stored and links nothing). No agent tool reads
  GitHub for a PR's state; the agent-side polling this replaces is not offered.
- **FR-071**: A monitored PR has a record the runtime keeps current: `state` (`open`, `merged`,
  `closed`), `ci` (`none`, `pending`, `passing`, `failing` with the names of the failing checks, or `unknown` with a reason class, FR-078), `review`
  (`none`, `approved`, `changes_requested`) and the head commit it describes. The coordinator reads
  these through `list_prs` and `get_pr`; the client reads them in the child row (FR-020).
- **FR-072**: How the runtime learns of changes is a plan decision (a GitHub webhook, or one shared
  poller that reads each monitored PR with conditional requests so an unchanged PR costs no rate
  limit). The requirement is the outcome: the number of GitHub reads depends on the number of
  monitored PRs, never on the number of agents, sessions or coordinators, and there is no timer in
  any agent session or in the web client for it (FR-041).
- **FR-073**: On a transition of a monitored PR the runtime stores an `event` message with `type`:
  `ci_failed` (CI turns `failing` for a head commit), `review_changes` (review turns
  `changes_requested`), `pr_merged`, or `pr_closed` (closed unmerged). It is sent once per transition
  and head commit: observing the same failing state again sends nothing. A monitor has a set of linked units (every unit that reported or was named for the PR). `ci_failed`
  and `review_changes` go to the live worker of each linked unit (one copy each) and once to the
  coordinator; `pr_merged` and `pr_closed` go to the coordinator. A monitor registered by `watch_pr`
  with no linked unit notifies the coordinator only. The worker's copy follows FR-034 (durable, read through `read_inbox` until
  acknowledged, one pointer typed per stored message, edge triggered); it carries the failing check
  names and the PR number, nothing that names a daemon.
- **FR-074**: A worker whose session has ended gets no delivery: the event is stored `asker gone`
  (FR-036) and the coordinator's copy is unaffected.
- **FR-075**: A monitor ends when its PR is `merged` or `closed`, when every linked unit is `done` (a
  `watch_pr`-only monitor never ends this way), or when its coordinator is removed; its record and events stay readable until the coordinator is removed.
- **FR-076**: Ready to close is a derived flag, not a stored unit state: a unit is ready to close when
  it is not `done`, it has at least one linked PR, and for every repository of the unit that has a
  linked PR its latest linked PR record is `merged` (latest: the last one linked for that project and
  repository, so a PR closed unmerged and replaced by a new one for the same repository no longer
  counts; a closed PR that nothing replaced, or an open one, keeps the unit not ready; a repository of
  the unit with no linked PR does not count; the coordinator gets each `pr_merged` as it comes). It is computed with the child state
  (FR-025) and is independent of it (a merged PR after an earlier `ci_failed` shows `working`, plus
  ready to close). The child row shows it and the coordinator is notified (FR-073, `pr_merged`); it
  does not move the unit to `done` (FR-026). Because the PR record survives a restart (FR-077), the
  flag does too.
- **FR-077**: Monitors, PR records and sent-event marks survive an orchestrator restart (FR-038);
  on restart each live PR is read once to reconcile, and an event already sent is not sent again.
- **FR-078**: A PR that GitHub cannot be read for (no token, no access, rate limit) shows `ci:
  unknown` with the reason class (never a secret) in the row; it sends no failure event, and the
  coordinator gets one notice per change of that reason.
- **FR-079**: The client's pull request view is read only: it shows number, state, CI, review and a link
  to GitHub. Merging stays with the coordinator through its existing means (runtime merge is M11).

**Projects of several repositories (G9)**

- **FR-080**: A project is a named set of one or more repositories, and never zero. A repository has a
  URL, an optional default branch (unset: the repository's own default) and a label, derived from the
  URL and unique within its project (a clash gets a numeric suffix). The project keeps what it has
  today and it applies to all its repositories: name, token mapping, git author, environment
  allowlist, issue tracker and Jira settings, default prompt. A repository belongs to at most one
  project when it is added (`repository_in_use`); two existing projects that already share one URL
  (an `override:` identity) keep it on migration, and each stays a one-repository project (FR-081). Placements (where a daemon holds a clone) are per repository.
- **FR-081**: Every existing project becomes a one-repository project on upgrade, with no change a user
  or an agent can observe: its identity, name, token mapping, settings, placements, selections, units,
  tasks and PR records stay, and its URL and default branch become its one repository; a PR record that
  has only a project and a number takes that repository. A one-repository project's refs, workspace and
  PR keys behave as before. The migration runs on SQLite and PostgreSQL (FR-038) and a second run
  changes nothing.
- **FR-082**: Tokens follow #2126, which maps per project and not per repository: the explicit mapping
  of the project (one token) applies to every repository of it and wins; with no mapping, the owner
  rule applies to each repository by its own owner (a project whose repositories have two owners can
  resolve two tokens; two tokens of one owner and no mapping resolve none, as #2126 FR-006). A worker
  receives the token resolved for each repository of its workspace and none for any other repository
  (FR-016). A repository whose token does not give access is unreachable for placement (FR-012). A
  token mapping per repository is Out of scope.
- **FR-083**: The project settings page of the web client lists a project's repositories (label, URL,
  default branch, harness mark) and has "Add repository" (URL, optional default branch), a "Make harness"
  action (FR-097) and a remove action with a confirm dialog on each row, through new user requests
  `AddProjectRepository {project, url, default_branch?}`, `RemoveProjectRepository {project, repository}`
  and `SetProjectHarness {project, repository}`. The page also lists the project's settings warnings
  (FR-095). All three need the permission that
  changes project settings today, a viewer sees the list and no control, and each change shows in every
  open window without a reload (FR-041). Typed refusals, each with its own text: `invalid_repository_url`,
  `duplicate_repository` (the URL is already in this project), `repository_in_use` (it belongs to another
  project), `unknown_repository`, `last_repository` (a project keeps at least one), `harness_repository` (the harness cannot be removed,
  FR-097), `unknown_project`.
  Adding stores the repository and clones nothing; reachability is judged when a worker starts (FR-012).
- **FR-084**: A change of a project's repositories applies to workspaces created after it. A running
  worker keeps its workspace, its tokens, its stored repository set and its PR monitors until it ends;
  a queued or blocked task is judged when it starts (FR-062), so it gets the set as it is then; a
  removed repository's PR records and monitors stay until the PR ends or the units are `done`
  (FR-075), and the removed repository can be added again later as a new repository. Removing a
  repository does not delete anything on a daemon.
- **FR-085**: The coordinator reads the repositories (label and URL, no daemon or path) of each project
  of its selection in the project facts it already receives (FR-014) and in `list_queue` rows; it cannot
  add or remove one (FR-039).
- **FR-086**: The page of a coordinator and the queue and children regions show projects, never
  repositories, except where a PR is shown: a PR row names its repository label (FR-020), and the
  project chip of a project with several repositories shows their count.
- **FR-087**: A repository an install cannot reach (no daemon holds it, no token gives access) leaves a
  task that names its project `queued` with the `no_capacity` cause (FR-012), the repository named in the
  cause text (a repository name, never a daemon); a `start_task` for another task that can be placed
  still succeeds (FR-062).

**Runtime: the harness repository, skills and settings in the workspace (owner choice, 14:49)**

- **FR-090**: A worker's session starts in the workspace root: the directory that holds one worktree per
  repository of its project (FR-016), not inside any one of them. A project has exactly one **harness
  repository** (FR-097). For a project of one repository the workspace is that single worktree and that
  repository is the harness, so its own `.claude` is the session's own and the runtime adds nothing.
- **FR-091**: What applies to a worker's session, from the strongest source to the weakest: (1) **Micold
  managed settings** (the project's permission mode, the environment allowlist, the MCP relay and the rules
  of role and project policy), which no repository setting, allow rule or hook can loosen or replace;
  (2) the **harness repository**: its `.claude/settings.json`, hooks, `.mcp.json`, root `CLAUDE.md` and
  `.claude/skills`; (3) every **other repository**: only what FR-093 says. A rule or setting of a weaker
  source never overrides a stronger one.
- **FR-092**: The harness repository's `.claude/settings.json` (permissions, hooks, environment keys that
  managed settings do not own), `.mcp.json`, root `CLAUDE.md` and `.claude/skills` apply at the workspace
  root, as they would had the session started inside that repository: its hooks run for the session's tool
  calls wherever the worker works, with the harness worktree as their working directory, its MCP servers are
  available and its skills and root `CLAUDE.md` are loaded. The runtime provides them at the workspace
  root itself (the plan decides how: a runtime-owned copy or link, never written into a worktree, never
  committed, never read back); it merges nothing.
- **FR-093**: Every repository that is not the harness contributes only: its `CLAUDE.md` and
  `.claude/skills`, which load on demand when the worker works in that repository (nested discovery), and its
  permission **deny** rules, which are kept and anchored to that repository's path (a deny of `web` blocks
  `web/secrets`, not `api/secrets`). All its other settings, its hooks, its `.mcp.json` servers, its allow
  and ask rules and its environment keys are ignored, and a deny rule without a path (a command or a whole
  tool) is ignored too, because it cannot be anchored; ignored items are listed in the project settings
  (FR-095). A deny rule of a non-harness repository is never loosened by the harness's allow rules.
- **FR-094**: Rules Micold enforces and no repository may bypass go into the session's managed settings,
  which outrank the harness and every other repository (FR-091): no repository setting, allow rule or hook
  loosens them.
- **FR-095**: The runtime records warnings when it creates a workspace and shows them, newest first, in the
  project settings (FR-083), one entry per distinct warning with the time of the latest workspace that
  produced it: a **skill name clash** (a skill name used by the harness repository and
  another repository: the harness's skill is the one listed and the other repository's of that name is not,
  naming the skill and both repositories); a settings or `.mcp.json` file that does not parse (the file
  is ignored and named); and the ignored items of FR-093. Warnings name repositories, never a daemon or a path
  outside the workspace, and do not stop the workspace from being created.
- **FR-096**: The project's Micold settings (default prompt, permission mode, environment allowlist, MCP
  relay, git author, token mapping, FR-080) apply to the worker as to any session of that project,
  unchanged (they are the managed layer of FR-091). A worker has one project, so the runtime combines
  nothing across projects.
- **FR-097**: A project's harness repository is chosen by the user in the project settings with the request
  `SetProjectHarness {project, repository}` (owner and operator, as FR-083; `unknown_repository`,
  `unknown_project`). The default is the first repository added to the project, and a project of one
  repository has that repository as its harness. Removing the harness repository is refused
  `harness_repository` until the user picks another (the sole repository is `last_repository`). A change of
  harness, like any change of a project's repositories, applies to workspaces created after it (FR-084);
  the harness, and which repository supplied what, are read once when the start is handled and stored on
  the unit (FR-016), so a later edit of a repository's `.claude` files or a later harness change does not
  change a running worker. Migration (FR-081): every existing project's one repository is its harness.

**Shell integration, i18n, theme**

- **FR-040**: The status bar, the Overview needs-you group and the attention list include escalated
  questions of every coordinator; a newly escalated question raises one notification when the page is
  not in view (the existing `toNotify` rule).
- **FR-041**: Pushed changes use the existing live feed to the client; no polling timer is added to
  the web client for coordinators, children or questions.
- **FR-042**: Every string is an `en.json` and `pl.json` key (dotted, plural-aware); a lint test
  fails on a key in one file and not the other (existing check), and the pseudo-locale test renders the
  new pages.
- **FR-043**: Colours, borders and shadows are theme tokens; the page passes the axe check in light
  and dark and has a screenshot test in both.
- **FR-044**: The new pages use the same dialogs, status pills, relative times and selectors as the
  existing pages, so a user meets no new control pattern; the list of shared components to reuse, and
  a Principle VIII note for any new shared component, are in the plan.

**Delivery**

- **FR-050**: Every milestone of the plan has an end-to-end test in its acceptance: a Playwright test
  under `apps/client/e2e/stack` for web work, or a `crates/micold-e2e` test (kind through
  `mise run e2e-kind`, or the local stack) for runtime work. A milestone with only unit tests is not
  done.
- **FR-051**: The full journey (create, goal, child, question, answer, done) has one e2e test that is
  the last milestone's gate.

### Key Entities

- **Project**: a named set of one or more repositories with one token mapping and the settings of
  FR-080 (built: the registry row, one repository today).
- **Repository**: URL, optional default branch, label unique in its project, placements; belongs to one
  project (FR-080).
- **Coordinator**: id, name, selected projects, runtime view (built: `CoordinatorRow`, `CoordinatorRuntimeView`).
- **Child**: a unit of a coordinator as the user sees it: session, project, workspace label, derived
  state, last activity, PRs (one per repository), pending question. No daemon.
- **Question / Answer / Done**: the durable messages of FR-030, keyed by request id.
- **Task**: a queued unit of work of one coordinator: one project, brief, position (a priority hint),
  optional `after`, state, linked unit (FR-060); the coordinator starts it (FR-062).
- **PR monitor / PR record**: one per pull request (project, repository and number), with state, CI,
  review and the sent-event marks (FR-070, FR-071); a multi-repository unit links several.
- **Workspace**: the directory of one worker: one worktree per repository of the project its task names,
  the repository set and the harness stored on the unit (FR-016, FR-097), and the harness files the runtime
  provides at its root (FR-092).
- **Harness repository**: the one repository of a project whose `.claude` settings, hooks, MCP servers,
  root `CLAUDE.md` and skills apply at the workspace root; chosen in the project settings, default the first
  added (FR-097).
- **Settings warning**: a recorded skill name clash, unparsable settings file or ignored item of a
  non-harness repository, shown in the project settings (FR-095).
- **Inbox**: the pending questions of one coordinator (or of all, in the shell), "needs you" first.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A new user creates a coordinator, gives it a goal and sees its first child listed in
  under 60 seconds of their own time, without leaving the web client (journey e2e).
- **SC-002**: A child's change of state shows in the children list within 5 seconds on the local
  stack, with no polling timer in the client (e2e asserts the latency and the absence of timers).
- **SC-003**: 100% of questions escalated to the user show in the inbox with their request id; an
  answer reaches the asking session exactly once, including across a resume and an orchestrator
  restart (e2e on the kind stack).
- **SC-004**: 0 daemon, pod or node identifiers in any rendered string or client answer of the new
  pages (scan test).
- **SC-005**: A worker creation or task naming a project outside the selection is refused 100% of the time
  with `project_not_assigned` naming it and nothing created (e2e), and a selected project is accepted.
- **SC-006**: With two daemons, workers are placed on both by capacity, a failing start retries on the
  next and no start waits beyond the 120 s reservation (two-daemon e2e).
- **SC-007**: Every milestone merged has its e2e test in the same PR (FR-050), verified by the plan's
  milestone table.
- **SC-008**: The new pages pass the existing axe, pseudo-locale, RTL and screenshot checks in both
  themes on Chromium, Firefox and WebKit.

- **SC-009**: With capacity for N workers and more than N tasks enqueued, no task starts without a
  `start_task` call (0 starts by the runtime, 100%); at most N run, a start beyond N is refused
  `no_capacity` and the task stays `queued`; the coordinator receives one `capacity_free` event within
  5 seconds of capacity freeing, with no polling by it; a task started by `start_task` starts exactly once,
  including across an orchestrator restart and two calls at once (queue e2e, one project, so every task can
  be placed).
- **SC-010**: A task `after` another never starts before it is `done` (100% in the queue e2e,
  including after a restart); a cycle and a foreign edge are refused.
- **SC-011**: For one PR that fails CI once, referred to by two units of one coordinator, there is 1
  monitor, 1 message to each of the two workers and 1 to the coordinator (a PR named only by
  `watch_pr`: 1 to the coordinator), and across a 10-minute run with the PR unchanged 0 further
  messages; GitHub reads for the run depend on the number of PRs only (PR e2e with a recorded GitHub
  fake counting reads).
- **SC-012**: A merged PR shows its unit as ready to close within 30 seconds of GitHub reporting the merge,
  and the unit is not `done` until `close_unit`.
- **SC-013**: A task naming project `a` of three repositories runs as one worker in one workspace with
  three worktrees (one slot, one session); its tokens work for those three repositories and 0 others;
  three PRs give three monitors; one failing PR sends one message to the worker and one notice to the
  coordinator; the unit is ready to close only after the latest PR of each repository that has one is
  merged, and a PR closed unmerged and replaced does not block that; a start where one repository is
  unreachable leaves 0 worktrees behind (multi-repository e2e on the local stack with a recorded GitHub
  fake).
- **SC-014**: A user adds a second repository to a one-repository project and removes it again in the
  project settings, the list is right after a reload and in a second window within 5 seconds, 100% of
  the invalid, duplicate, in-use and last-repository changes are refused with their typed code and
  change nothing, and an upgraded install shows every existing project with its one repository and
  starts workers in it exactly as before, with its one repository as the harness; a project of two
  repositories keeps the first added as harness, `SetProjectHarness` changes it in every open window and
  removing the harness is refused `harness_repository` (project settings e2e plus a migration test on both
  databases).
- **SC-015**: A worker for a project of two repositories, `api` the harness and `web` not, started at the
  workspace root (FR-090 to FR-094), 100% of the scripted checks against the real permission, hook and
  skill machinery: `web`'s deny rule blocks a read of the matching path in `web` and not in `api`; `api`'s
  hook runs for an edit and `web`'s hook does not run; `api`'s MCP server is available and `web`'s is not;
  `api`'s skill is listed when the worker works in `api` and `web`'s when it works in `web`; a skill name
  used by both lists the harness's and the project settings show a warning naming it; making `web` the
  harness (for a worker started afterwards) reverses which hook runs; a managed-settings rule is not
  loosened by any repository's allow rule; removing the harness repository is refused `harness_repository`
  (harness e2e on the local stack plus table tests of the precedence).

## Assumptions

- The web client reaches a session on any daemon through the orchestrator by session id, as it does
  for sessions on provisioned daemons today; the plan's research confirms it also holds for a
  coordinator's dedicated pod and for children placed on other daemons. If not, the plan adds the
  missing relay to M24.
- The coordinator's session runs an AI CLI that can call micold MCP tools (as today's coordinator
  skill does); the fake CLI of `apps/client/e2e/stack/fake-cli` can be scripted to call them for the
  e2e tests (the plan checks this and, if not, adds a scripted-tool mode to it).
- Users are the existing roles (owner, operator, viewer); per-user project access is out of scope as
  in 2451.
- The template field stays accepted and ignored (M16 deferred).
- The orchestrator can read pull requests through its existing GitHub access (`orch/github_api.rs`), or
  receive webhooks, with a token the user already configured; with none, FR-078 applies and the rest
  of the feature works. The plan decides webhook or shared poller (FR-072) and checks rate limits.
- A daemon that holds or can clone every repository of the task's project exists in the install; if
  none does, the task stays `queued` with the `no_capacity` cause (the plan checks how tokens reach a
  worker per repository, FR-016, FR-082).
- The coordinator skill (`.claude/skills/coordinator/SKILL.md`) is updated in the plan's last
  milestone to name the new tools; the full skill shrink is M20.
- Claude Code loads a repository's `CLAUDE.md` and `.claude/skills` on demand when the session works under
  that repository's directory, and does not read a `.claude/settings.json` or `.mcp.json` from a
  subdirectory of the working directory (source: code.claude.com/docs/en/large-codebases, the nested
  discovery section); that is why one repository is the harness and its files are provided at the workspace
  root (FR-092). The plan checks both against the CLI version the install pins, and that a deny rule can be
  anchored to a path, and adds a test for each (FR-092, FR-093).
- The coordinator's session can call `start_task` and receive the `capacity_free` event as a durable message
  like the other notices (FR-030, FR-037); the fake CLI can be scripted to do both.

## Out of scope

- The rest of M5: the `Touches:` overlap hold, decision gates, epics and epic-level state, a
  user-created task from the client (the coordinator enqueues), per-coordinator limits (M25), and
  dependency edges to more than one task (one `after` only). The rest of M8: conflicting-state events,
  auto-merge, check-run logs inside the message, and a client control to register a monitor.
  The wake table, batching and `stalled` (M7); restart ladder (M9); cleanup (M10); approvals and runtime
  merge (M11); git server, lease and epoch (M13, M15); templates (M16); restart on another daemon
  (M19); role preambles and skill shrink (M20); attempt and reader fencing (M22); budgets (M25).
- Permission prompts as durable records and who may answer them (M7 event, M11 record); the existing
  attention path for a session at a permission prompt is unchanged.
- A merged pull request does not close its unit: it shows it as ready to close and the coordinator calls
  `close_unit` (FR-076); automatic closing is a later choice.
- Repository subsets: a task names one project, never some of a project's repositories (the worker gets
  all of them); split the project to narrow it. A token mapping per repository; editing a repository's
  URL in place (remove and add); moving a repository between projects and one repository in two
  projects (`repository_in_use`); per-repository settings (Jira, tracker, prompt, author stay per
  project); a monorepo's sub-paths as separate repositories; progress of a clone in the UI; a client
  control to rename a repository label.
- One pull request spanning several repositories (a multi-repository change is one PR per repository),
  and per-project cost accounting inside one multi-repository worker.
- Merging the `.claude` settings of several repositories or of several projects (the earlier merge design is
  withdrawn: the harness repository supplies the settings and the others only `CLAUDE.md`, skills and deny
  rules); a settings source other than the harness (a per-project settings file in Micold, a template);
  per-repository Micold settings; reloading harness settings into a running worker; a repository's
  user-level or local settings (`settings.local.json`); a hook, MCP server or allow rule of a non-harness
  repository; a resolver that renames clashing skills (the harness wins, FR-095).
- A scheduler in the runtime that starts queued tasks by itself (the coordinator starts them, FR-062);
  per-coordinator limits and fair sharing of capacity between coordinators (M25).
- Per-user project access, a coordinator-owned project list, and operator override of placement.
- The old desktop client and the MCP confirmation dialogs (#2284, closed; split off from M21).
- Showing or choosing daemons.
- Editing the coordinator's memory or decisions files from the web client (plan decision 3's
  user-edit rule is a later page).
