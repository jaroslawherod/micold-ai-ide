# Feature Specification: Orchestrator and daemon state survives a restart or a deleted pod

**Feature Branch**: `claude/project-thread-nt4ivh`

**Created**: 2026-12-09

**Status**: Closed 2026-12-10 — shipped in PRs #2319, #2330, #2336, #2337

**Input**: Issue #2309, jaro, 2026-12-09, local kind stack (docker), verbatim:
"when I added the project back it noticed the past sessions but I've added them as terminal which
simply doesn't work / it looks like part of data is lost with restart or recreate of daemon / or
orchestrator / the data for orchestrator and daemon should be in 100% stored at volume so it's not
lost / e.g. when pod is dropped it should restore its state". Labels at entry: bug, enhancement,
in-progress, flow:feature. Switched from the bugfix flow: `specs/2071-persistent-local-kind-stack/bugs/BUG-2309.md`
holds the reproduction, the root cause and the state inventory.

**Amends**: `specs/2126-orchestrator-github-tokens` FR-023 (the orchestrator owns all project
configuration; a daemon outside local mode keeps no project registry, `projects.json` or per-project
settings) and the M9 choices recorded in its `autopilot.md` (lines 168 and 188) and `drift-M9.md`
("sessions don't resume", "Restart opens a terminal session", "no catalog file on the daemon"),
explicitly, on the owner's words above (jaro, #2309). Clarifies `specs/2225-structured-default-sessions`
FR-004 and restates `specs/2071-persistent-local-kind-stack` FR-004, SC-001, SC-002 (which promise 100%
of projects, worktrees and sessions after a pod restart) for the orchestrator and every daemon.

## Overlap

Draft PR #2300 (issue #2299, another thread's branch, not touched here) makes a daemon's first-seen
boot id count as a restart in `task_book.rs`, `link.rs` and `ws_registry_sync.rs`. This feature
persists the boot ids it compares with, and makes the same rule. Whichever of the two merges second
merges the other in.

## Clarifications

### Session 2026-12-09

- Q: Is the owner's "100% stored at volume" a decision or a question? → A: A decision: it reverses
  FR-023's "no catalog file on a stateless daemon" for session records only. _(agent-resolved:
  the owner's words in #2309, `bug-review-r1-findings.md` orchestrator note)_
- Q: What stays off the volume? → A: Live process memory (a terminal's running process and its screen,
  a turn being generated, open connections) and scratch (task-token sockets, `/run/micold`, `/tmp`;
  tokens are reissued). Everything else is on the volume or rebuilt from what is. _(agent-resolved)_
- Q: How long are task rows and handover notes of a daemon that never comes back kept? → A: Until the
  daemon is forgotten (`forget_daemon`, which already cascades over its rows); no timer.
  _(agent-resolved: `crates/micold-daemon/src/orchestrator/db/setup.rs` `forget_daemon`)_
- Q: Restart of an interrupted task on a Claude Code location opens a structured session; 2126's
  open owner item (`autopilot.md:188`) objected that a structured session "would start an agent
  nobody asked for". → A: It opens an idle structured session in Auto: no agent runs and no turn
  starts until the user sends a prompt; the session only holds the task's token. The terminal session
  it replaces cannot continue a Claude conversation (the #2309 defect). _(agent-resolved)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A recovered Claude conversation is a working session (Priority: P1)

A developer's stack loses a daemon's in-memory state (the daemon or its pod is replaced) or the
developer adds a project back. The Claude Code conversations recorded on the daemon's volume appear
in the project as the same kind of session a new one is: structured, in Auto mode, and the next
prompt resumes the conversation. They no longer appear as terminal sessions, which cannot continue
a Claude conversation.

**Why this priority**: This is the defect jaro reported ("I've added them as terminal which simply
doesn't work"). It ships first.

**Independent Test**: Record a Claude conversation on a daemon's volume, add the project with no
session records, and check the session is structured, Auto, and a prompt continues the conversation.

**Acceptance Scenarios**:

1. **Given** a Claude Code conversation record under a project's path and no session record for it,
   **When** the project is added or relisted, **Then** the session appears as `structured` in `auto`,
   its earlier messages are shown, and its first prompt resumes that conversation.
2. **Given** the same for a conversation of an AI CLI that cannot run structured, **When** it is
   recovered, **Then** it is a terminal session as before.
3. **Given** a session already in the catalog (any kind), **When** discovery runs again, **Then** it
   is not changed and not duplicated.
4. **Given** an interrupted task on a Claude Code location, **When** the user restarts it, **Then** a
   structured Auto session opens (not a terminal one) and the task's token stays held.

---

### User Story 2 - The orchestrator's task book survives a restart (Priority: P1)

The tasks the orchestrator handed to daemons and the last boot id it saw of each daemon are kept on
its volume. After the orchestrator is replaced, a task that was running is listed as interrupted when
its daemon is gone, and a daemon that restarted while the orchestrator was down is recognised as
restarted, so its placed projects are listed on it again.

**Why this priority**: Without it a pod deletion silently forgets running work and leaves projects
unlisted (the #2299 symptom). It is part of the reported bug.

**Independent Test**: Hand a task to a daemon, restart the orchestrator and the daemon together, and
check the task is listed as interrupted and the project is listed again.

**Acceptance Scenarios**:

1. **Given** a task running on a daemon, **When** the orchestrator pod is deleted and replaced, **Then**
   the task is still known (running, or interrupted when its daemon came back with a new boot id).
2. **Given** a daemon whose boot id the orchestrator saved, **When** both restart, **Then** the
   daemon is seen as restarted and its placements are relisted exactly once.
3. **Given** no saved book (a fresh volume), **When** a daemon connects for the first time, **Then**
   its boot id counts as a restart (relist), as in #2299.
4. **Given** an unreadable row of the saved book, **When** the orchestrator starts, **Then** it starts
   without that row, logs it, and keeps the bad row in place as its backup.

---

### User Story 3 - A session comes back with its settings, even if never prompted (Priority: P2)

Each daemon keeps one record per session on its own volume: the session's id, project, worktree or location path, AI CLI, kind, model,
effort, permission mode, main flag, unread mark and label, written when the session is created or changes.
After a restart a session returns exactly as it was, including one never prompted (no conversation
record yet) and one in a mode other than Auto (it keeps its own mode, never silently reset to Auto).

**Why this priority**: jaro's requirement is "100%": a conversation record alone loses these. It
follows the P1 slice because it needs a new store and the amendment of FR-023.

**Independent Test**: Create sessions with a non-default model, effort and mode, one never prompted,
delete the pod, and check each is listed with the same id and settings.

**Acceptance Scenarios**:

1. **Given** a session with model M, effort E, mode Plan, main flag and unread mark, **When** its
   daemon is restarted, **Then** it is listed with the same id and all of those values.
2. **Given** a session created and never prompted, **When** the daemon restarts, **Then** it is listed.
3. **Given** a session record and a conversation record for the same session, **When** the daemon
   recovers, **Then** the session record wins and the conversation is not adopted a second time.
4. **Given** a conversation with no session record (a record written before this feature, or lost),
   **When** the daemon recovers, **Then** User Story 1 applies.
5. **Given** a session the user closes or deletes, **When** the daemon restarts, **Then** it is not
   listed again.
6. **Given** a session with a non-default model, effort or mode, and one never prompted, **When** the
   kind end-to-end suite deletes the pod, **Then** each is listed with the same id and settings (the
   slice-2 step of the suite, User Story 5).
7. **Given** a session record, **When** the file is inspected, **Then** it is owner-only, holds no
   secret value, and is replaced atomically (no partial file is ever visible), FR-012.

---

### User Story 4 - The orchestrator's handover notes survive a restart (Priority: P2)

The record of which token (id and name, never the value) and upstream credential names were handed to
which running task is kept on the orchestrator's volume. A token replaced or removed while only the
orchestrator restarted still reaches the task that holds it on a surviving daemon.

**Why this priority**: The owner's "100%" covers it; the impact is narrower than US1-3.

**Independent Test**: Hand a token to a running task, restart the orchestrator alone, replace the
token, and check the task's daemon receives the replacement.

**Acceptance Scenarios**:

1. **Given** a running task that holds token T, **When** the orchestrator alone restarts and T is then
   replaced, **Then** the daemon holding the task is told.
2. **Given** a task that ended, **When** the orchestrator restarts, **Then** its note is not restored.
3. **Given** the saved notes, **When** the file is read, **Then** it holds ids and names only, never a
   token value.

---

### User Story 5 - A dropped pod, an orchestrator restart and a daemon restart are all proven (Priority: P1)

A kind end-to-end test deletes the orchestrator pod (the daemon sidecars are containers of it),
restarts the orchestrator alone and a daemon alone, waits for the replacement each time, and checks
that nothing the developer made is gone.

**Why this priority**: The owner's standing rule is that the acceptance is end to end, and nothing
today tests the claim.

**Independent Test**: The `kubectl delete pod` suite on the kind stack in CI.

**Acceptance Scenarios**:

1. **Given** a stack with a project, a worktree, a working structured Claude session with
   earlier messages, a project setting and a Claude sign-in, **When** the orchestrator pod is deleted
   and the replacement is Ready, **Then** all of them are back, the session is structured in Auto with
   its earlier messages shown, and it resumes on a prompt (slice 1: recovered from its conversation).
2. **Given** the same stack, **When** only the orchestrator restarts, **Then** the same holds.
3. **Given** the same stack, **When** only a daemon restarts, **Then** the same holds.
4. **Given** the slice-2 session store, **When** the same deletions run, **Then** sessions with
   non-default model, effort or mode, and one never prompted, are also back with their settings
   (User Story 3 scenario 6).
5. **Given** a task running on a daemon, **When** the pod is deleted, **Then** the task is listed as
   running or interrupted afterwards (SC-004), and its handover note survives (slice 2).
6. **Given** the old orchestrator or daemon pod is terminating while its replacement starts, **When**
   the old process makes a late write, **Then** no task, note or session record made after the
   replacement's start is lost (FR-015; slice 1 covers the task book, slice 2 adds notes and records).

---

### Edge Cases

- A session record whose conversation record is gone: the session is listed and its first prompt
  starts a new conversation under the same session id; nothing fails.
- A session record whose project path no longer exists: it is not listed and the record is kept
  (a later restore of the path brings it back); a record is removed only by closing the session or
  removing the project.
- Empty volume (first start): no records, no book: start empty, no error.
- An unreadable or truncated record or book (power loss mid-write): writes are atomic so a partial
  file does not occur; if one is found it is moved aside as a backup, logged, and the rest is used.
- A turn being generated when the pod died: the session is listed idle and the next prompt resumes
  the conversation; the lost partial reply is not recovered (live process memory).
- Two daemons on one volume or two orchestrators: each owns its subdirectory; no record is shared.
- Overlap while a pod is replaced: `kubectl delete pod` starts the replacement while the old process
  is still terminating, so old and new may briefly share a data directory. The terminating process
  MUST NOT overwrite state its replacement loaded (an exclusive lock on the data directory, or
  writes stop at the termination signal). Observable: once the replacement is Ready, no task, note
  or session record made after its start is lost to a late write of the old process.
- A terminal session's process: listed, and relaunched on attach as today; its screen is live memory.
- Concurrency (Principle II, multi-session): a settings change and a restart racing never leave a
  half-written record, and one session's write never blocks another's prompt.
- Browser differences (Principle VI): none; recovered sessions use the existing wire shape the web
  client already renders for structured sessions.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A Claude Code conversation recovered from a daemon's volume with no session record MUST
  become a structured session in Auto mode (Auto-unavailable notice where the CLI lacks it) that
  resumes on its next prompt. Conversations of other AI CLIs stay terminal sessions.
- **FR-002**: A session already in the daemon's catalog MUST NOT be changed or duplicated by recovery.
- **FR-003**: Restarting an interrupted task on a Claude Code location MUST start a structured Auto
  session, keeping the task's token held.
- **FR-004**: The orchestrator's task book (the tasks it handed to daemons with their states, and the
  last boot id seen of each daemon) MUST be on the orchestrator's volume and loaded at start. A
  missing book is empty; an unreadable row of the book (it is a table of the SQL store) is skipped, logged and kept in place as its backup, and the orchestrator still starts.
- **FR-005**: A daemon boot id never seen before MUST count as a restart, so the daemon's placed
  projects are listed on it.
- **FR-006**: A task running before the orchestrator was replaced MUST be shown as running, or as
  interrupted when its daemon restarted, never forgotten.
- **FR-007**: Each daemon outside local mode MUST keep one record per session on its volume (id, project, worktree or
  location path, AI CLI, kind, model, effort, permission mode, main flag, unread mark, label), written atomically at creation and on
  every change to those fields, and removed when the session is closed or its project is removed.
  A project registry, `projects.json` and per-project settings stay off the daemon (FR-023 of 2126
  otherwise unchanged).
- **FR-008**: At start and when a project is relisted, a daemon MUST restore its sessions from the
  records first, then adopt conversations that have no record (FR-001). A recovered session keeps its
  own mode, model and effort, never reset to Auto, and, when it has a conversation record, shows its earlier conversation history.
- **FR-009**: Sessions never prompted (no conversation record) MUST be restored from their records.
- **FR-010**: The orchestrator's handover notes of running tasks (token and upstream credential ids and
  names only, never a value) MUST be on its volume, loaded at start, and removed when the task ends or the daemon is forgotten.
- **FR-011**: Every piece of orchestrator and daemon state except live process memory and scratch
  sockets MUST be on a volume or rebuilt from state that is, so that a dropped pod comes back with its
  full state. The inventory in `specs/2071-persistent-local-kind-stack/bugs/BUG-2309.md` is the
  reference and the user guide carries it. `helm uninstall` of a non-local install may delete the
  claim; that is documented, not a loss.
- **FR-012**: No state file written by this feature MUST contain a secret value (token, key,
  password): ids, names, paths and settings only. Files are written atomically, owner-only.
- **FR-013**: A kind end-to-end suite MUST run `kubectl delete pod` on the orchestrator pod, restart
  the orchestrator alone and restart a daemon alone, wait for the replacement each time, and assert the
  projects, worktrees, sessions (working structured sessions that resume, with their settings), project
  settings and Claude sign-in are back, and that a late write of the terminating process loses nothing
  made after the replacement's start (FR-015). The behaviors it guards MUST also have cargo or jest tests
  that run in CI's diff coverage, since e2e does not count there.
- **FR-014**: The change MUST ship in slices, the first being FR-001 to FR-006, FR-011's guards for
  the volumes, FR-015 (the overlap guard applies to the slice-1 task book), and the pod-deletion e2e for them, so the reported bug is fixed before the new session
  store (FR-007 to FR-010) lands. FR-014 is a delivery constraint, not a behavior. Slice 1's e2e
  asserts what slice 1 can deliver (a structured Auto session recovered from its conversation, with
  its history; projects, worktrees, project settings, sign-in, task book); the assertions on
  non-default settings and never-prompted sessions are added in slice 2. It also asserts that the late write of the terminating orchestrator does not lose a task book entry made after the replacement's start.
- **FR-015**: A process that is terminating MUST NOT overwrite state that its replacement loaded
  from the same volume (see the overlap edge case); the observable is that no state made after the
  replacement's start is lost.

### Key Entities

- **Session record**: the daemon's durable description of one session: id, project, worktree or
  location path, AI CLI, kind, model, effort, mode, main flag, unread mark, label. Not a transcript (the AI CLI owns that).
- **Task book**: the orchestrator's durable list of tasks handed to daemons and each daemon's last boot id.
- **Handover note**: which token and upstream credential names a running task holds.
- **State inventory**: the table of every piece of state, its place and whether it survives.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After the orchestrator pod is deleted, once the replacement is Ready and each daemon is
  online, 100% of the projects, worktrees, project settings and Claude sign-in states are present.
- **SC-002**: In the same run, 100% of sessions with a record or a conversation are listed, every one
  with its recorded kind, model, effort and mode (once the session store of slice 2 lands; in slice 1
  every Claude conversation is listed as structured Auto), its earlier messages shown, and every
  Claude session answers its next prompt as a continuation of its conversation.
- **SC-003**: The same holds after restarting only the orchestrator and after restarting only a daemon.
- **SC-004**: A task running before the replacement is listed as running or interrupted afterwards in
  100% of runs; none disappears.
- **SC-005**: No Claude conversation is ever adopted as a terminal session: 0 in the e2e and the tests.
- **SC-006**: A search of the files this feature writes for the test's token values finds none.

## Assumptions

- The state lives on the volumes the stack already has (orchestrator data directory or SQL store, each
  daemon's directory with its `HOME`); no chart change is expected, and a chart check guards it.
- The AI CLI's own conversation records live under the daemon's `HOME` on its volume and are not
  changed by this feature.
- Local mode (a daemon without an orchestrator) already persists its catalog and is unchanged.
- One daemon per data directory; one orchestrator per volume.
- The orchestrator keeps the task rows and handover notes of a daemon that does not come back until
  that daemon is forgotten (the existing `forget_daemon` operation, which already removes the rest
  of the daemon's rows, e.g. `project_setup`); there is no timer, so an outage of any length loses
  nothing, and forgetting the daemon removes them with it.

## Out of Scope

- Live process memory: a terminal's process and screen, a partial reply being generated.
- Rewriting the AI CLI's conversation records, or sessions of CLIs that cannot resume.
- Moving the orchestrator's SQL store, Postgres, or the chart's volume layout.
- Cluster-wide backup, off-host copies, and `helm uninstall` deleting a non-local claim.
- PR #2300's own change (a draft of another thread); this feature only merges with it.
