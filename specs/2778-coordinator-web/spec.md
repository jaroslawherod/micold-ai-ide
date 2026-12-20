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
with the minimal slices of M6, M12b, M18 and M24 that M21 depends on. Deviations from M21 as
planned: (1) M16 (templates) is not needed, the template stays accepted and ignored; (2) M21 "fixes
#2284", but #2284 (MCP confirmations that never reach the web client) is closed and is a separate
surface, so it is split off and untouched here; (3) the inbox carries questions only, permission
prompts stay on the existing attention path (M7 event and M11 record are out of scope). Sources: `specs/2286-coordinator/{plan,mvp}.md`,
`specs/2451-coordinator-creation`, `specs/2460-coordinator-pods`.

**Built (merged):**

- Roles, depth and one session per worktree (M1a, M1b, M2); role policy rows (M3); refusal codes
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
- G6. **No way to hand a goal to a coordinator from the web client** other than opening its session
  by hand: the runtime view carries the session id, but no page binds the two.

## Clarifications

### Session 2026-12-20

- Q: How does the user imagine it? A (jaro's UX, taken as the requirement, no outside product is
  copied): like a project with a lead chat. The user writes a goal in the coordinator's chat; the
  coordinator starts child sessions (workers, each in its own worktree in a selected project) and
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
  batching of M7, PR events (M8), approvals (M11). They stay in plan.md for later.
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

### Clarify round 1 (2026-12-20)

- Q: Does every user of the tenant see every coordinator? -> A: Yes. Every owner, operator and viewer
  sees all coordinators of the tenant (as projects are shared today); only owner and operator change
  them (the user-only controls decision above). _(provisional (jaro to confirm at design review); the install has
  a single user today, so the choice does not change the goal.)_
- Q: What moves a unit to `done` (FR-026)? -> A: Only the coordinator's `close_unit`, or removing the
  coordinator. A worker's `done` leaves the unit `running`. Merge detection needs GitHub events (M8)
  and stays in Out of scope. _(provisional (jaro to confirm at design review))_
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

Next to the chat the user sees the sessions the coordinator started, one row each: project, worktree
label, state (working, waiting on you, ready for review, done, failed, stopped), last activity, and
the pull request when there is one. A row opens that child's transcript.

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
8. **Given** a child showing `ready for review`, **When** the coordinator calls `close_unit` for it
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

From its project-less session the coordinator creates workers by project-qualified reference. The
runtime refuses a project outside the selection and chooses where the worker runs.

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
  projects; phone width (the page is a stack of sections with tabs: chat, children, needs you), keyboard
  operation, screen reader names for state, an RTL pass as `rtl.spec.ts` does for other pages.
- **Limits**: a question body or answer over 16 KiB is refused `too_large`, text longer than that is a
  file path in the state area; more than 200 children are paged.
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
- **FR-002**: A "New coordinator" dialog takes a name and a multi-select of registry projects and
  submits `CreateCoordinator`; each typed refusal of M12a has its own message; a viewer sees no
  dialog entry point.
- **FR-003**: The sidebar has a "Coordinators" section listing each coordinator with its runtime
  state and its needs-you count; selecting one opens its page. The section is absent for a client
  that has none and still offers "New coordinator".
- **FR-004**: A coordinator's page has four regions: header (name, runtime state and cause, selected
  projects, actions), chat, children, "Needs you". On a phone they are tabs; on a wide screen the chat
  sits beside children and inbox.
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

- **FR-010**: The orchestrator refuses a worker creation naming a project outside the coordinator's
  selection with `project_not_assigned` and `next` "ask the user to add the project". The selection
  is read when the request is handled; an opt-out applies to new units only (#2447).
- **FR-011**: The parent link and `neighbourhood` accept a project-less parent: a worker reports its
  coordinator as parent with no project (#2447).
- **FR-012**: A pure function chooses the daemon for every coordinator and worker from the registry
  facts: eligible (healthy, project reachable, start-gate headroom), then least loaded. The
  orchestrator reserves for 120 s, creates the worktree, starts the session, confirms, and on failure
  or timeout releases and retries the next candidate (#2454). With no candidate the start is refused
  `no_capacity`.
- **FR-013**: No tool result, message, error or client answer names a daemon (plan decision 5).
- **FR-014**: A coordinator's tools `create_worktree`, `create_session`, `get_session`,
  `list_sessions`, `read_session_output`, `send_session_input`, `delete_worktree` take project-qualified
  refs `project / worktree`, authorized against the selection; the orchestrator forwards each call to
  the daemon that holds the unit (from the unit record's placement) and `create_*` goes through FR-012
  (#2455). A coordinator can reach only units of its own.
- **FR-015**: A worker's `send_parent_input` and its new question and done calls (FR-030) reach a
  coordinator on another daemon through the orchestrator.

**Web client: children**

- **FR-020**: The client reads a coordinator's children from a new read request, and receives pushed
  changes for them. A child row has: the session id, project, worktree label, state (FR-025), last
  activity time, the pull request number if known, and whether a question of it is pending.
- **FR-021**: Rows are ordered: waiting on you first, then by last activity, newest first.
- **FR-022**: Opening a row opens that session's transcript in the existing session view, with a
  breadcrumb back to the coordinator.
- **FR-023**: A row never names a daemon; the request's answer type has no field that could.
- **FR-024**: A child ends in `done`, `failed` or `stopped` and stays listed (greyed, collapsible)
  until the coordinator is removed.
- **FR-025**: A child's state is one of six values, shown in this order of precedence: a pending
  question escalated to the user, or a session at a permission prompt (the existing attention state,
  answered in the child's own transcript as today, not an inbox item): `waiting_on_user`; the unit
  `failed`, or the latest `done` report has outcome `failed`: `failed`; the unit `stopped`: `stopped`; a `done` report with outcome `succeeded` and a
  pull request, unit not `done`: `ready_for_review`; the unit `done`: `done`; otherwise `working`. The
  six values are an enum on the wire, translated by the client. The derivation is one pure function
  (placement in the plan).
- **FR-026**: A worker's `done` message does not by itself make the unit `done`: the unit stays
  `running` and the child shows `ready_for_review` (or `working` without a pull request). The unit
  becomes `done` when the coordinator calls `close_unit` for it or the coordinator is removed. A
  `done` with outcome `failed` makes the child show `failed` (FR-025) while the unit stays `running`;
  the latest `done` governs, and `close_unit` moves the unit to `done` whatever the outcome. A
  session that ends after it sent `done` does not turn the unit `stopped` or `failed`.

**Runtime: durable messages and inbox (M6 minimal)**

- **FR-030**: The orchestrator stores messages of three kinds: `question` (child to coordinator),
  `answer` (to the asker), `done` (child to coordinator, with `outcome` `succeeded` or `failed`,
  optional PR number and a body listing problems). Each has a runtime-set id, `from`, sequence and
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
- **FR-039**: The user requests are classified `Access::Write` (viewer refused `forbidden`); no
  daemon tool and no link message carries `AnswerQuestion`, or `CreateCoordinator`.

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

- **Coordinator**: id, name, selected projects, runtime view (built: `CoordinatorRow`, `CoordinatorRuntimeView`).
- **Child**: a unit of a coordinator as the user sees it: session, project, worktree label, derived
  state, last activity, PR, pending question. No daemon.
- **Question / Answer / Done**: the durable messages of FR-030, keyed by request id.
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
- **SC-005**: A worker in an unselected project is refused 100% of the time with `project_not_assigned`
  (e2e), and a selected one is accepted.
- **SC-006**: With two daemons, workers are placed on both by capacity, a failing start retries on the
  next and no start waits beyond the 120 s reservation (two-daemon e2e).
- **SC-007**: Every milestone merged has its e2e test in the same PR (FR-050), verified by the plan's
  milestone table.
- **SC-008**: The new pages pass the existing axe, pseudo-locale, RTL and screenshot checks in both
  themes on Chromium, Firefox and WebKit.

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
- The coordinator skill (`.claude/skills/coordinator/SKILL.md`) is updated in the plan's last
  milestone to name the new tools; the full skill shrink is M20.

## Out of scope

- Queue, overlap hold, dependencies, decision gates (M5 rest); the wake table, batching and `stalled`
  (M7); PR events and merge detection (M8); restart ladder (M9); cleanup (M10); approvals and runtime
  merge (M11); git server, lease and epoch (M13, M15); templates (M16); restart on another daemon
  (M19); role preambles and skill shrink (M20); attempt and reader fencing (M22); budgets (M25).
- Permission prompts as durable records and who may answer them (M7 event, M11 record); the existing
  attention path for a session at a permission prompt is unchanged.
- Merge detection (M8): a merged pull request stays `ready_for_review` until `close_unit`.
- Per-user project access, a coordinator-owned project list, and operator override of placement.
- The old desktop client and the MCP confirmation dialogs (#2284, closed; split off from M21).
- Showing or choosing daemons.
- Editing the coordinator's memory or decisions files from the web client (plan decision 3's
  user-edit rule is a later page).
