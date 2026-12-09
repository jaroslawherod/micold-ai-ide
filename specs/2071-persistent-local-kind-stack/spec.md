# Feature Specification: Persistent local kind stack with the web client

**Feature Branch**: `claude/project-thread-ldd729`

**Created**: 2026-12-01

**Status**: Closed 2026-12-02 — shipped in PRs #2072, #2077, #2080, #2086, #2089, #2091, #2096

**Bugfix**: 2026-12-09 — BUG-2309 added FR-016 to FR-018 and SC-006: a stateless daemon (#2126 M9) no longer keeps its session records, so recovery of sessions, the orchestrator's task book and the pod-deletion check are now stated.

**Input**: Issue #2071 "Local kind stack with the web client keeps its state across restarts".
User description: "where I can start kind with web client and work there with persistent state".
`mise run local-stack` should keep the kind cluster by default (with an explicit reset/teardown
command), and store Postgres and daemon data (worktrees, sessions) in a host directory mounted via
kind extraMounts, so state survives reruns, reboots and cluster recreation. Document how to start
kind with the web client and work there with persistent state.

## Clarifications

### Session 2026-12-01

- Q: What is the data-location environment variable called? → A: `MICOLD_LOCAL_DATA_DIR`, following the script's `MICOLD_LOCAL_*` convention (`MICOLD_LOCAL_MODE`, `MICOLD_LOCAL_EPHEMERAL`). _(agent-resolved: scripts/local-stack-kind.sh#mode-and-tool-checks)_
- Q: Are `local-stack-down` and `local-stack-reset` safe to run when no cluster or data directory exists? → A: Yes, both are idempotent and exit 0 when there is nothing to remove, like `kind delete cluster`. Mechanism of the FR-014 single-run guard is a plan decision. _(agent-resolved: scripts/local-stack-kind.sh#stop)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Work survives stopping and rerunning the stack (Priority: P1)

A developer runs `mise run local-stack`, opens the web client, creates a project, worktree and
session, and does some work. They stop the stack with Ctrl+C. Later they run `mise run
local-stack` again and find the same projects, worktrees, sessions and session history in the web
client.

**Why this priority**: This is the request: today Ctrl+C deletes the cluster, and daemon data lives
in an `emptyDir`, so every rerun starts empty.

**Independent Test**: Start the stack, create a session with one message via the web client, stop
with Ctrl+C, rerun, and check the session and its message are listed.

**Acceptance Scenarios**:

1. **Given** a running local stack with a session created in the web client, **When** the developer
   presses Ctrl+C, **Then** the cluster is kept and the script says how to reset it.
2. **Given** a stack stopped as above, **When** the developer reruns `mise run local-stack`,
   **Then** the web client lists the same projects, worktrees and sessions, with their history.
3. **Given** a running stack, **When** the orchestrator pod restarts (rerun with new images),
   **Then** daemon worktrees and sessions are still there.

---

### User Story 2 - Work survives cluster recreation and host reboot (Priority: P2)

The developer reboots the host, or the kind cluster is deleted (by hand, by a kind upgrade, or
because the container runtime was reset). Running `mise run local-stack` creates a new cluster and
the previous state is still there, because it lives in a host directory.

**Why this priority**: Reboots and runtime resets are common; a kept cluster alone does not
survive them reliably.

**Independent Test**: Create a session, run `kind delete cluster --name micold-local`, rerun the
stack, and check the session is listed.

**Acceptance Scenarios**:

1. **Given** state created in a previous cluster, **When** the cluster is deleted and the stack is
   rerun, **Then** Postgres data, daemon worktrees and sessions are restored from the host
   directory.
2. **Given** a host reboot after which the kind node container is stopped, **When** the developer
   reruns the stack, **Then** the stack comes up with the previous state (restarting or recreating
   the cluster as needed).

---

### User Story 3 - Reset to a clean state on purpose (Priority: P2)

The developer wants a clean slate (or to free disk). They run one explicit command that deletes the
cluster (`mise run local-stack-down`) or the cluster and the persisted host data (`mise run local-stack-reset`).

**Why this priority**: Keeping state by default needs a deliberate way out.

**Independent Test**: Run the reset command with data removal, rerun the stack, and see no
projects or sessions.

**Acceptance Scenarios**:

1. **Given** a kept cluster and persisted data, **When** the developer runs `mise run local-stack-down`, **Then** the cluster is deleted and the host data directory stays.
2. **Given** the same, **When** the developer runs `mise run local-stack-reset`, **Then**
   the cluster and the host data directory are both removed, and the next run starts empty.
3. **Given** the developer wants the old throwaway behaviour, **When** they set `MICOLD_LOCAL_EPHEMERAL=1`, **Then** the cluster is deleted at exit as before.

---

### User Story 4 - Documented how-to (Priority: P3)

A developer who has never used the local stack finds one page that tells them how to start kind
with the web client, where state is stored, how it persists, how to reset it and how to change
the data location.

**Why this priority**: The request explicitly asks "where" to start this.

**Independent Test**: Follow the doc from a clean checkout to a running web client with a session
that survives a rerun.

**Acceptance Scenarios**:

1. **Given** the docs, **When** a developer searches for the local stack, **Then** one page covers
   start, URLs, persistence location, reset/teardown and the process-mode alternative.

### Edge Cases

- **Empty input**: first run with no host data directory: it is created and the stack starts
  empty; an empty existing directory behaves the same.
- **Failure**: the host data directory is not writable or on a full disk: the script stops with a
  message naming the directory before creating the cluster. A failed helm install keeps the
  cluster and data and prints diagnostics, never deleting data.
- **Data from an incompatible version** (e.g. a Postgres major upgrade or schema the new image
  cannot read): the stack fails with diagnostics and the docs point to the reset command; the
  data is never deleted automatically.
- **Existing cluster created without the mount** (from before this feature): the script detects
  the missing mount and tells the developer to reset the cluster (data loss is only the old,
  non-persisted state) rather than running without persistence silently.
- **Concurrency (Principle II, multi-session)**: several sessions and worktrees in the daemon
  persist together; two concurrent `mise run local-stack` invocations on the same host must not
  both deploy: the second reuses or refuses with a clear message. Postgres and the daemon must not
  both write the same host subdirectory.
- **File ownership**: files written by in-cluster containers (non-root UIDs) under the host
  directory are readable and removable by the reset command without manual `sudo` where the
  runtime allows it (rootless podman included).
- **Browser differences (Principle VI)**: persistence is server side; the web client in Chromium,
  Firefox and WebKit shows the same restored state after a rerun; no browser-local storage is
  relied on for it.
- **Port-forward drop**: when a forward exits, the script stops but the cluster and data are kept.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `mise run local-stack` (kind mode) MUST keep the kind cluster when it exits
  (Ctrl+C, a forward exiting, or an error) by default, and print the command that removes it.
- **FR-002**: `MICOLD_LOCAL_EPHEMERAL=1` MUST restore the old ephemeral behaviour (cluster deleted at exit).
- **FR-003**: Postgres data MUST be stored in a host directory mounted into the kind node, so it
  survives cluster deletion and recreation.
- **FR-004**: Daemon data (worktrees, sessions and their history) MUST be stored in the same
  host directory tree, so it survives pod restarts, cluster deletion and recreation. Postgres and each daemon MUST write to separate
  subdirectories of the host data directory.
- **FR-005**: The host data directory MUST have a documented default location (under the user's
  data directory, not the repository) and be overridable by `MICOLD_LOCAL_DATA_DIR`.
- **FR-006**: `mise run local-stack-down` MUST delete the kind cluster and keep the host data;
  `mise run local-stack-reset` MUST delete the cluster and the host data. Both MUST succeed
  when there is nothing to remove.
- **FR-007**: A rerun against an existing cluster MUST keep its state and run the newly built
  images (as today).
- **FR-008**: A rerun after the cluster is gone or stopped MUST bring the stack up with the
  previous state from the host directory.
- **FR-009**: When the existing cluster lacks the host mount, the script MUST stop with a message
  telling the developer to run `mise run local-stack-down`, rather than running without persistence.
- **FR-010**: The script MUST never delete host data except through `mise run local-stack-reset`.
- **FR-011**: The chart MUST keep its current defaults for non-local installs (emptyDir/PVC
  behaviour unchanged unless a value opts in), so production and CI values are unaffected.
- **FR-012**: Documentation MUST describe starting the kind stack with the web client, its URLs,
  where state lives, how it persists, how to reset or tear down, the opt-out and the data-location
  variable.
- **FR-013**: Before creating the cluster, the script MUST stop with a message naming the host
  data directory when that directory is not writable.
- **FR-014**: A second `mise run local-stack` started while one is running on the same host MUST
  refuse with a clear message and change nothing.
- **FR-015**: `mise run local-stack-reset` MUST remove all persisted files without `sudo`, on
  docker and on rootless podman.

- **FR-016** (BUG-2309): Deleting the orchestrator pod, which holds the daemon sidecars, MUST lose no
  state that has no other source. Every piece of orchestrator and daemon state is either on the data
  volume, or rebuilt from state that is (the daemon's catalog from the orchestrator's placements,
  its sessions from the AI CLI's own conversation records on the daemon's volume), or scratch by
  design (sockets, `/tmp`, task tokens). The orchestrator's task book (the tasks it handed to
  daemons and the last boot id seen of each) is on the volume. `helm uninstall` of a non-local
  install may delete the claim; that is documented, not a loss.
- **FR-017** (BUG-2309): A Claude Code conversation recovered from the daemon's volume (a project added
  again, a project relisted after a restart) MUST become a structured session in Auto mode that
  resumes on the next prompt, never a terminal session. Other AI CLIs' recovered conversations stay
  terminal sessions (#2225 FR-005). A session already in the catalog is not changed.
- **FR-018** (BUG-2309): Restarting an interrupted task (#2126 M9) on a Claude Code location MUST start
  a structured Auto session, not a terminal one.

### Key Entities

- **Host data directory**: the directory on the developer's machine holding all persisted local
  stack state, with one subdirectory per owner (Postgres, each daemon).
- **Local kind cluster** (`micold-local`): now long-lived; disposable because its state is on the
  host.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After stop and rerun, 100% of projects, worktrees and sessions created before the
  stop are shown in the web client.
- **SC-002**: After deleting the cluster and rerunning, 100% of that state is shown again.
- **SC-003**: Timed from command start to the first HTTP 200 from the web client, a rerun with a
  kept cluster and cached images takes at least 30% less time than a run that creates the cluster.
- **SC-004**: A developer resets to an empty state with one command.
- **SC-005**: A new developer gets from the docs to a web client with persistent state in one
  documented command.

- **SC-006** (BUG-2309): After `kubectl delete pod` of the orchestrator pod, once the replacement is
  Ready and the daemon is online, 100% of the projects, the settings and the Claude sign-in state
  are back, and every Claude conversation with a record is listed as a structured Auto session.
  Sessions with no recorded conversation, and a session's model, effort, non-Auto mode, main flag
  and unread mark, are not kept (they are on no volume since #2126 M9).

## Assumptions

- Single developer, single host: the host data directory is not shared between machines.
- Process mode (`MICOLD_LOCAL_MODE=process`) is out of scope; its persistence is unchanged.
- The default data location follows XDG (`${XDG_DATA_HOME:-~/.local/share}/micold/local-stack`).
- Linux hosts only (#1897).
- Hot reload of source changes into the cluster is out of scope.

## Out of Scope

- Persistence for production or CI chart installs; backup and restore tooling; migrating data
  between incompatible versions; process-mode persistence; multi-node kind clusters.
