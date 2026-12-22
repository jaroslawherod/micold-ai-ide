# Feature Specification: GitHub access and git identity for workers and coordinators

**Feature Branch**: `claude/project-thread-v4dqo7`

**Created**: 2026-12-22

**Status**: Draft

**Input**: Issue #2816, "Coordinators and workers have no GitHub access or git identity (`gh` unauthenticated)". The primary bug is its *Update 2026-12-22*: a worker started by `start_task` could read its repository but could not commit, merge, push, or use `gh`, and nothing said so before it started.

## Background: what exists and what is missing

Found by reading the code at `56f3262dc`; to be confirmed by the first failing e2e test.

**Already built, reused and not re-planned here:**

- The orchestrator stores named GitHub tokens, maps one to each project (or matches the repository owner) and hands it to a daemon per task (#2126). A session's git and `gh` ask for it on every call; it is not in the session's environment and not on the daemon's disk.
- The orchestrator stores a git author per project and hands it over with the same order (#2248); the web client edits it (#2261).
- A restarted daemon is handed the tokens of its sessions' locations again (#2614).
- The orchestrator reads issues and pull requests with the project's token (#2126), and coordinators have `report_pr`, `watch_pr`, `list_prs` and `get_pr` (#2778).

**The gap:**

| # | Gap | Evidence |
|---|---|---|
| G1 | A worker over one repository gets the token and author only when the project has them. When it has neither, the start succeeds and says nothing. | `Directory::hold_location` returns no order; `start_unit` has no such check |
| G2 | A worker over several repositories starts at a workspace root for which no token or author is handed over at all. | `provision_workspace_of` sends no order |
| G3 | A coordinator's session starts in its state area with no token or author handed over, and has no tool to read or file an issue. | `coordinator_area_of` sends no order |
| G4 | `start_capacity` answers for memory and load only; it takes no project and says nothing about GitHub access. | `start_capacity` in `mcp/tools.rs` |
| G5 | No end-to-end test starts a worker with `start_task` and then commits, pushes and runs `gh`. | `crates/micold-e2e/tests/coordinator` |

**Not established:** which gap the observed worker (task b5f534bb) hit. Its symptoms match G1, a project with no usable token and no author, but the deployment's settings were not inspected. The plan must not assume the hand-over itself is sound: User Story 1's test decides that.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A worker can commit, push and use `gh` (Priority: P1)

A coordinator starts a task on a project that has a GitHub token and a git author. The worker commits, merges, pushes its branch and uses `gh` on the project's repository without any setup, whether the project has one repository or several.

**Why this priority**: This is the observed failure. Without it a worker can plan and edit but deliver nothing.

**Independent Test**: On the kind stack, configure a project's token and author, start a task with `start_task`, and from inside the worker's session check `gh`, make a commit and push the branch to the fake GitHub.

**Acceptance Scenarios**:

1. **Given** a project with a token and an author, **When** `start_task` starts a worker, **Then** in that session `gh auth status` succeeds, a commit carries the project's author as author and committer, and pushing the task's branch succeeds.
2. **Given** the same worker and a moved base branch, **When** it merges that branch, **Then** the merge commit is made with the project's author.
3. **Given** a project with several repositories, **When** `start_task` starts its worker, **Then** scenario 1 holds in each repository's worktree, each with the credential of its own repository.
4. **Given** the token or author removed from the project, **When** the test of scenario 1 runs with the preflight bypassed, **Then** it fails, which shows the test detects the bug.

---

### User Story 2 - A start that cannot work is refused with the reason (Priority: P1)

A coordinator that starts a task on a project with no usable GitHub access or no git author is refused before anything is created. The refusal says what is missing and where to set it. The coordinator can also ask beforehand.

**Why this priority**: The silent start is what made the failure expensive: the worker planned, passed into IMPLEMENT, then stopped.

**Independent Test**: Remove the project's token, call `start_task`, and check the refusal names the token, no worktree or session exists, and the task is still in the queue. Repeat with only the author removed.

**Acceptance Scenarios**:

1. **Given** a GitHub project with no usable token, **When** `start_task` is called, **Then** it is refused with a reason naming the project and the missing token, no worktree, branch or session is made, and the task stays queued.
2. **Given** a project with a token and no author, **When** `start_task` is called, **Then** it is refused in the same way, naming the author.
3. **Given** both missing, **When** `start_task` is called, **Then** one refusal names both.
4. **Given** any of these projects, **When** the coordinator calls `start_capacity` for that project, **Then** the answer says a start would be refused, with the same reason, and starts nothing.
5. **Given** the missing setting is then saved, **When** `start_task` is called again, **Then** the worker starts, with no restart of the daemon or orchestrator.
6. **Given** a task refused for this reason, **When** a user opens the coordinator's page, **Then** the task shows the reason in the user's language and where to fix it.

---

### User Story 3 - Access survives losing a daemon (Priority: P1)

A daemon's pod is deleted and recreated, with or without its volume. Sessions that come back, and workers started afterwards, have the same access as before.

**Why this priority**: The owner's rule is that daemon state may be lost and orchestrator state may not. Access that lived on a daemon volume would bring the bug back after every recreation.

**Independent Test**: On the kind stack, delete the daemon's pod, wait for it to return, and repeat User Story 1's checks in a resumed worker and in a new one.

**Acceptance Scenarios**:

1. **Given** a running worker with access, **When** its daemon restarts and the session resumes, **Then** commit, push and `gh` work with no user action.
2. **Given** a daemon recreated with an empty volume, **When** a new worker starts there, **Then** commit, push and `gh` work, from the orchestrator's records alone.
3. **Given** a worker over several repositories, or a coordinator, **When** its daemon restarts and the session resumes, **Then** it has the access it had before.

---

### User Story 4 - A coordinator can read and file issues (Priority: P2)

A user asks a coordinator to "add 1737 to the queue". The coordinator reads the issue and queues a task whose title and brief reflect it. Asked to report a bug, it drafts an issue, the user confirms, and it is filed.

**Why this priority**: It removes copy-and-paste work, but a coordinator can already start workers without it.

**Independent Test**: With an issue on the fake GitHub, have a coordinator read it by number, then file one and answer the confirmation both ways.

**Acceptance Scenarios**:

1. **Given** a coordinator that selected a project with a token, **When** it reads an issue by number, **Then** it gets the title, body, state and labels.
2. **Given** a coordinator filing an issue, **When** the user confirms, **Then** the issue exists on the project's repository and the coordinator gets its number and address.
3. **Given** the same request, **When** the user declines or does not answer in time, **Then** nothing is sent to GitHub and the coordinator is told which of the two happened.
4. **Given** a project the coordinator did not select, **When** it reads or files an issue there, **Then** it is refused and no request reaches GitHub.
5. **Given** a coordinator's session, **When** it commits in its state area, **Then** the commit succeeds with a configured author.

---

### Edge Cases

- **Empty**: no token stored at all; a project with no repository address; an author with only a name or only an email counts as missing.
- **Not on GitHub**: a project whose repository is not on GitHub is not refused for a missing token. The author is still required.
- **Ambiguous token**: two tokens match the owner and none is mapped. The start is refused and the reason says to choose one.
- **Rejected token**: GitHub answers that the token is invalid or cannot push to the repository. The start is refused, naming the token by its name only.
- **GitHub unreachable or rate limited** during the check: the start is not refused for that; `start_capacity` reports the access as not verified.
- **Several repositories, one without access**: the start is refused, naming that repository.
- **Token replaced or removed while a worker runs**: the next git or `gh` command uses the new one, or fails naming the token (#2126 FR-010).
- **Concurrency (Principle II)**: two workers of different projects on one daemon each use only their own project's token and author. A setting removed between `start_capacity` and `start_task` is caught by `start_task`.
- **Older daemon** that cannot take a per-task token: the start is refused saying the daemon must be updated, and no token is sent.
- **Resumed session whose access is gone**: the session resumes; its git and `gh` fail with a message naming what is missing.
- **Local mode with no orchestrator**: unchanged. Sessions use the user's own git and `gh`.
- **Browser differences (Principle VI)**: the reason is plain text and a link, the same in Chromium, Firefox and Safari.

## Requirements *(mandatory)*

### Functional Requirements

**Access**

- **FR-001**: A worker started by `start_task`, or by a coordinator's `create_worktree`, on a project with a usable token and an author MUST be able to run authenticated `gh`, commit, merge and push its branch with no setup in the session.
- **FR-002**: FR-001 MUST hold for a project with several repositories, in every repository's worktree, each using the token and author chosen for that repository.
- **FR-003**: A session MUST NOT be able to use a token chosen for a project it does not work on.
- **FR-004**: Commits made by a worker MUST carry the project's configured author as author and committer. [NEEDS CLARIFICATION: when a project has no author, is the start refused (Recommended: no made-up authorship, one place to fix it), or is the author taken from a default, either one set for the whole orchestrator or the token owner's GitHub name and no-reply address?]
- **FR-005**: A coordinator's session MUST be able to commit in its state area with a configured author.
- **FR-006**: A coordinator MUST be able to read an issue by number, and to file an issue, on the projects it selected and on no other. [NEEDS CLARIFICATION: through tools the orchestrator serves, so no token reaches the coordinator's session (Recommended: a coordinator may select several projects with different tokens, and filing can ask the user first), or with a token in the session, so that `gh` works there?]
- **FR-007**: Filing an issue MUST wait for a user's confirmation that shows the repository, title and body. Without it nothing is sent.

**Preflight**

- **FR-008**: `start_task`, and a coordinator's `create_worktree`, MUST refuse before creating a worktree, branch or session when the project has no usable token (for a GitHub repository) or no author under FR-004.
- **FR-009**: The refusal MUST have a code of its own, distinct from `no_capacity`, MUST name the project or repository and every missing item, MUST say where to set it, and MUST NOT name a daemon or contain a credential.
- **FR-010**: A refused task MUST stay queued, take no capacity, and be startable as soon as the setting is saved.
- **FR-011**: `start_capacity` MUST let a coordinator ask about a named project and MUST then report whether each item is present, missing or not verified, using the same decision as `start_task`. Called without a project it MUST answer as it does today.
- **FR-012**: A token that GitHub reports as invalid, or as unable to push to the repository, MUST count as missing. A failure to reach GitHub MUST NOT.

**Durability**

- **FR-013**: Everything needed to give a session its access MUST come from the orchestrator's stored state. A daemon recreated with an empty volume MUST need no user action.
- **FR-014**: A session resumed after its daemon restarts MUST get its access before it runs its first command, for workers over one repository, workers over several, and coordinators.

**Secrecy**

- **FR-015**: The system MUST NOT write a credential's value into a session's transcript or terminal output, the coordinator's ledger, the audit log, a daemon or orchestrator log, a refusal or a tool's answer.
- **FR-016**: Handing over a token and filing an issue MUST each leave an audit entry naming the token by name, the project and the actor.
- **FR-017**: A credential that an agent prints itself, for example with `gh auth token`, MUST be handled as follows: [NEEDS CLARIFICATION: is the value masked before the transcript is stored or shown (Recommended: the owner's rule is "never", and the session's git needs a readable value), or is this accepted as a documented residual risk?]

**Client, documentation and tests**

- **FR-018**: A task refused under FR-008 MUST show its reason on the coordinator's page, with a way to the project's settings. All new text a user reads MUST come from the web client's translation catalog in every shipped language.
- **FR-019**: The user guide MUST state which sessions get GitHub access and an author, where both are set, and what a refusal means.
- **FR-020**: Every milestone MUST ship an end-to-end test on the kind stack that fails without that milestone's change. Together they MUST cover: a worker's `gh`, commit and push; the same with the token missing and with the author missing; several repositories; a recreated daemon; a coordinator's issue read and filing; and a search of the transcript, ledger, audit log and logs for the test token's value.
- **FR-021**: The feature's close MUST say plainly whether the observed bug (a worker with no `gh` login, push or git identity) is covered by an end-to-end test, naming the test.

### Key Entities

- **Project access**: for one repository of a project, whether a usable token and an author exist: each present, missing or not verified. Derived from the orchestrator's records, never stored on a daemon.
- **GitHub token**: a named credential the orchestrator keeps (#2126). Only its name is ever shown.
- **Git author**: a name and email belonging to a project (#2248).
- **Start refusal**: the code, the missing items and where to set them; kept with the queued task.
- **Issue draft**: repository, title and body a coordinator proposes; it reaches GitHub only when confirmed.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a configured project, 100% of workers started in the end-to-end tests commit, push and use `gh` with no setup step.
- **SC-002**: With the token, the author or both missing, 100% of starts are refused before any worktree or session exists, and the reason names every missing item.
- **SC-003**: After the missing setting is saved, the next start succeeds with no restart.
- **SC-004**: After a daemon is recreated with an empty volume, a new worker has full access with zero user actions.
- **SC-005**: A search for the test token's value in transcripts, ledger, audit log and logs after the full end-to-end run finds zero matches.
- **SC-006**: A coordinator turns "add issue N to the queue" into a task whose title matches the issue, with no text pasted by the user.
- **SC-007**: Zero issues are filed without a confirmation.

## Delivery Constraints

- Milestones are bundled into as few, larger pull requests as the plan allows.
- Each milestone carries its own end-to-end test (FR-020).

## Out of Scope

- New ways to obtain a token: GitHub App or OAuth sign-in, token creation or rotation.
- Changing how a token is chosen for a project, or the web forms for tokens and authors.
- Commenting on, editing, labelling or closing issues, and rerunning CI, as coordinator tools. A worker can do these with `gh`.
- Forges other than GitHub; commit signing; per-user tokens or authors.
- Moving tasks between board phases on CI results (#2814).
- Sessions a user starts from the web client on an unconfigured project: they still start.

## Assumptions

- The kind stack's fake GitHub can accept an authenticated push and answer `gh auth status`; if it cannot, extending it is part of the first milestone.
- "Usable" means chosen by #2126's rules, with a saved value, and not rejected by GitHub.
- A public repository still needs a token to start a worker, because a worker is expected to push.
- The existing confirmation prompt for agent requests is reused for filing an issue.
- The per-task hand-over (#2126) and re-hold (#2614) are extended to the sessions that lack them, not replaced.
