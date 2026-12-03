# Feature Specification: Add a project by GitHub URL

**Feature Branch**: `claude/project-thread-v3xuxa`

**Created**: 2026-12-02

**Status**: Closed 2026-12-02 — shipped in PRs #2083, #2088, #2090 and the close PR

**Input**: Issue #2081. "make it possible that I will simply pass the repository url at github and
that will be automatically cloned by orchiestrator or daemon". Adding a project in the web client
needs only a GitHub repository URL; the daemon clones it into its own storage, the client shows
progress and failure, and the project is usable (worktrees, sessions) once cloned. Builds on the
projects and worktrees API (#2061 M4a/M4b); the daemon's own `gh` login supplies credentials (the
web app never sees a token), shared with, not duplicating, M4c's GitHub access.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Add a project by pasting a GitHub URL (Priority: P1)

A user opens "Add project", pastes `https://github.com/owner/repo` (or `git@github.com:owner/repo.git`),
and submits. The daemon clones the repository into its storage and the project appears in the
sidebar, ready for worktrees and sessions, without the user knowing any path on the daemon's host.

**Why this priority**: it is the whole feature; today the user must clone by hand and type a host path.

**Independent Test**: with a daemon online and a reachable repository, submit a URL and observe the
project appear and accept a new worktree.

**Acceptance Scenarios**:

1. **Given** an online daemon with a clone root, **When** the user submits `https://github.com/o/r`,
   **Then** the request is acknowledged at once, the project appears in the sidebar marked cloning,
   and becomes a normal project when the clone completes.
2. **Given** the same, **When** the user submits `git@github.com:o/r.git`, **Then** it behaves as in 1
   and the project is the same one as for the https form.
3. **Given** a project that finished cloning, **When** the user creates a worktree or session in it,
   **Then** that works as for any other project.

---

### User Story 2 - See clone progress and failure (Priority: P1)

While a clone runs the project shows a "cloning" state; if it fails it shows why (not found or no
access, unreachable, disk full, other) and offers retry and remove.

**Why this priority**: a clone can take minutes; without state the user cannot tell working from stuck.

**Independent Test**: submit a URL of a repository that does not exist and observe a failed state with
a translated reason and a retry action.

**Acceptance Scenarios**:

1. **Given** a clone in progress, **When** any client is connected, **Then** every client shows the
   project as cloning, and the project's worktree and session actions are unavailable.
2. **Given** a clone that fails for lack of credentials, **When** it ends, **Then** the project shows
   a failed state "not found or no access" (hinting that the daemon's `gh` login may be missing), and Retry starts the clone again.
3. **Given** a failed project, **When** the user removes it, **Then** it leaves the list and no
   partial directory remains.

---

### User Story 3 - Survive restarts and repeats (Priority: P2)

Adding a URL already present does not duplicate it. A clone interrupted by a daemon restart is not
lost: after restart the project is shown failed (interrupted) and can be retried, or, when the
clone had completed, is a normal project.

**Why this priority**: robustness; the happy path works without it.

**Independent Test**: add a URL twice; restart the daemon mid-clone.

**Acceptance Scenarios**:

1. **Given** any existing project (cloned under the clone root or added by path) whose origin
   normalises to `o/r`, **When** the user adds `https://github.com/o/r` or `git@github.com:o/r.git`,
   **Then** no second project is made and the existing one is returned as is. If it is failed, the
   add triggers a retry; if it is cloning, it is returned unchanged.
2. **Given** a clone in progress, **When** the daemon restarts, **Then** the project reappears as
   failed with an interrupted reason and Retry works, and no orphaned `.partial-*` directory for
   that identity remains after startup.

### Edge Cases

- Empty input, a non-GitHub host, a URL with extra path (`/tree/main`), `.git` suffix, trailing
  slash, mixed case, whitespace: validated and normalised, or refused `invalid_url`, before any
  clone starts.
- A URL carrying an embedded credential (`https://user:token@github.com/...`): refused, never stored
  or logged.
- Private repository without a usable `gh` login on the daemon: failed state "not found or no access",
  no prompt hangs (git never waits for a terminal).
- Two clients submit the same URL at once: one clone, one project (multi-session, Principle II).
- Two different repos with the same name: distinct directories.
- Daemon with no clone root configured, offline daemon, or full disk: refused or failed with a
  distinct reason, nothing partial left.
- Several daemons online: the user picks the daemon, as for path add.
- The existing path-based add stays available.
- Browsers: the dialog behaves the same in the supported browsers (Principle VI).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The add-project dialog MUST accept a GitHub repository URL (https or `git@` form) as
  the only required input, and still offer the existing path form.
- **FR-002**: A URL MUST be validated and normalised to one canonical `owner/repo` identity;
  invalid or credential-bearing URLs MUST be refused `invalid_url` without any clone.
- **FR-003**: Submitting MUST return promptly; the clone runs on the daemon without holding the
  request, into a directory under the daemon's clone root derived from the identity.
- **FR-004**: Every accepted URL form (https, `git@`) MUST be cloned as the canonical
  `https://github.com/owner/repo.git`. Credentials come from the daemon's own `gh` login through a
  per-command credential helper (for example `-c credential.helper` running `gh auth git-credential`),
  never by changing global git configuration. With no `gh` login the clone is attempted anonymously.
  No token reaches the web app, and the clone MUST NOT prompt on a terminal.
- **FR-005**: A project MUST carry a clone state (cloning, ready, failed with a reason class) visible
  to every client through the existing feed, and survive daemon restart.
- **FR-006**: While not ready, worktree and session creation in the project MUST be refused with a
  clear reason; when ready the project MUST behave as any other.
- **FR-007**: Failure reasons MUST be distinguished as not found or no access (the message hints
  that the daemon's `gh` login may be missing), unreachable, disk full, interrupted,
  other; each has a translated message. A missing clone root is refused at request time (`no_clone_root`), not a clone failure.
- **FR-008**: A failed project MUST offer Retry and Remove; Remove leaves no partial directory.
- **FR-009**: Identity is the normalised `owner/repo`. Adding a URL whose identity matches any
  existing project (cloned under the clone root or added by path, matched by its origin) MUST NOT
  duplicate it and MUST return that project as is; re-adding a failed project MUST retry it, and
  re-adding one that is cloning MUST return it unchanged.
- **FR-010**: Concurrent adds of one identity MUST produce one clone and one project.
- **FR-011**: All new strings MUST exist in every shipped locale of the web client.
- **FR-012**: The feature MUST reuse the projects API and the daemon's existing clone routine; it
  MUST NOT add a second GitHub credential path.
- **FR-013**: At daemon startup the daemon MUST delete all orphaned `.partial-*` directories
  under the clone root; on Remove, those of the removed identity. Remove while cloning cancels the
  clone and then removes.
- **FR-014**: The failure sent to clients MUST be the reason class only; the client renders the
  translated text. Git's raw stderr (`Other(message)`) MUST reach only the daemon log, after scrubbing of
  URLs and credentials (plan research R5).

### Key Entities

- **Repository identity**: normalised `owner/repo` on github.com; the key for dedupe and the
  clone directory.
- **Clone state**: cloning, ready or failed(reason), attached to a project.

## Clarifications

### Session 2026-12-02

- Q: Is `storage.clone_root` an existing setting to rely on? → A: Yes, already used by the daemon. _(agent-resolved: crates/micold-daemon/src/repo_clone.rs, state.rs)_
- Q: Remaining material ambiguity? → A: None; wire shape and clone-state storage are deferred to the plan (Assumptions).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A user adds a project from a URL in one input and one confirmation, with no host path.
- **SC-002**: The add request answers in under 2 seconds regardless of repository size.
- **SC-003**: Every failure class in FR-007 (not found or no access, unreachable, disk full,
  interrupted, other; a missing clone root is a refusal at request time, not a clone failure) is shown with a distinct translated message.
- **SC-004**: Adding the same repository in any URL form 10 times yields one project.
- **SC-005**: No token or credential appears in client traffic, the feed, or logs; clients receive reason classes only, so no scrubber miss can reach them (FR-014).

## Assumptions

- GitHub.com only; GitHub Enterprise hosts are out of scope.
- The daemon host has `git`; `gh` is used for credentials when present via a per-command
  credential helper (FR-004), public repositories clone without it.
- Clone root is the existing `storage.clone_root` (#1537); a daemon without it refuses.
- Out of scope: progress percentages (state only), branch or shallow-clone options, cloning
  non-GitHub hosts, M4c issue/PR lookups.
- Clone-state storage and the exact wire shape are decided in the plan.

- Decided: a failed clone's project stays listed until removed, with Retry and Remove; a daemon
  with no `gh` login still attempts an anonymous clone.
