# Feature Specification: GitHub access and git identity for workers and coordinators

**Feature Branch**: `claude/project-thread-v4dqo7`

**Created**: 2026-12-22

**Status**: Closed 2026-12-24 — shipped in PRs #2833, #2841, #2880, #2926 and the close PR

**Input**: Issue #2816, "Coordinators and workers have no GitHub access or git identity (`gh` unauthenticated)". The primary bug is its *Update 2026-12-22*: a worker started by `start_task` could read its repository but could not commit, merge, push, or use `gh`, and nothing said so before it started.

## Background: what exists and what is missing

Found by reading the code at `56f3262dc`; to be confirmed by the first failing e2e test.

**Already built, reused and not re-planned here:**

- The orchestrator stores named GitHub tokens, maps one to each project (or matches the repository owner) and hands it to a daemon per task (#2126). A session's git and `gh` ask for it on every call; it is not in the session's environment and not on the daemon's disk.
- The orchestrator stores a git author per project and hands it over with the same order (#2248); the web client edits it (#2261).
- A restarted daemon is handed the tokens of its sessions' locations again (#2614).
- The orchestrator reads issues and pull requests with the project's token (#2126), and coordinators have `report_pr`, `watch_pr`, `list_prs` and `get_pr` (#2778).
- A daemon can have an author of its own: the `[git] config_file` of its startup configuration, delivered with the pod and not kept on its volume. A session whose project has no author commits as that one (#2248, `docs/user-guide/daemon-configuration.md`, *Git author of a session*). This is called the *daemon's author* below.
- A session in a pod for which no author resolves is told so in the variable `MICOLD_GIT_IDENTITY_MISSING`, and its commits fail (#2248). Only the session sees this, after it started.
- The daemon commits a coordinator's state area by itself, soon after each change, with a fixed author, "micold coordinator runtime" (`state_area.rs`), so that works with no author configured.

**The gap:**

| # | Gap | Evidence |
|---|---|---|
| G1 | A worker over one repository gets the token and author only when the project has them. When the project has neither, the start succeeds and whoever started it is told nothing. The worker may still have the daemon's author; if not, only its own session holds `MICOLD_GIT_IDENTITY_MISSING`. Nothing tells it about a missing token before `gh` or a push fails. | `Directory::hold_location` returns no order; `start_unit` has no such check; `git_identity.rs` |
| G2 | A worker over several repositories starts at a workspace root for which no token or project author is handed over at all. | `provision_workspace_of` sends no order |
| G3 | A coordinator's session starts in its state area with no token or author handed over, so a commit it makes itself has no author unless the daemon has one, and it has no tool to read or file an issue. | `coordinator_area_of` sends no order |
| G4 | `start_capacity` answers for memory and load only; it takes no project and says nothing about GitHub access. | `start_capacity` in `mcp/tools.rs` |
| G5 | No end-to-end test starts a worker with `start_task` and then commits, pushes and runs `gh`. | `crates/micold-e2e/tests/coordinator` |

**Not established:** which gap the observed worker (task b5f534bb) hit. Its symptoms match G1, a project with no usable token and no author on a daemon with no author of its own, but the deployment's settings were not inspected, so G2 or a fault in the hand-over is not ruled out. The hand-over itself was not sound: no coordinator's worker got a token or an author from its project (research R12), so every such worker lacked them, whatever G1 says of a configured project. M1 fixes it.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A worker can commit, push and use `gh` (Priority: P1)

A coordinator starts a task on a project that has a GitHub token and a git author. The worker commits, merges, pushes its branch and uses `gh` on the project's repository without any setup, whether the project has one repository or several.

**Why this priority**: This is the observed failure. Without it a worker can plan and edit but deliver nothing.

**Independent Test**: On the kind stack, configure a project's token and author, start a task with `start_task`, and from inside the worker's session check `gh`, make a commit and push the branch to the fake GitHub.

**Acceptance Scenarios**:

1. **Given** a project with a token and an author, **When** `start_task` starts a worker, **Then** in that session `gh auth status` succeeds, a commit carries the project's author as author and committer, and pushing the task's branch succeeds.
2. **Given** the same worker and a moved base branch, **When** it merges that branch, **Then** the merge commit is made with the project's author.
3. **Given** a project with several repositories, **When** `start_task` starts its worker, **Then** scenario 1 holds in each repository's worktree, each with the credential of its own repository.
4. **Given** a project with a token and no author, and a daemon able to take the task that has an author of its own, **When** `start_task` starts a worker, **Then** the start is not refused and its commits carry that daemon's author.

---

### User Story 2 - A start that cannot work is refused with the reason (Priority: P1)

A coordinator that starts a task on a project with no usable GitHub access or no git author is refused before anything is created. The refusal says what is missing and where to set it. The coordinator can also ask beforehand.

**Why this priority**: The silent start is what made the failure expensive: the worker planned, passed into IMPLEMENT, then stopped.

**Independent Test**: Remove the project's token, call `start_task`, and check the refusal names the token, no worktree or session exists, and the task is still in the queue. Repeat with only the author removed, on daemons with no author of their own.

**Acceptance Scenarios**:

1. **Given** a GitHub project with no usable token, **When** `start_task` is called, **Then** it is refused with a reason naming the project and the missing token, no worktree, branch or session is made, and the task stays queued.
2. **Given** a project with a token and no author, and no daemon able to take the task that has an author of its own, **When** `start_task` is called, **Then** it is refused in the same way, naming the author.
3. **Given** both missing, **When** `start_task` is called, **Then** one refusal names both.
4. **Given** any of these projects, **When** the coordinator calls `start_capacity` for that project, **Then** the answer says a start would be refused, with the same reason, and starts nothing.
5. **Given** the missing setting is then saved, **When** `start_task` is called again, **Then** the worker starts, with no restart of the daemon or orchestrator.
6. **Given** a task refused for this reason, **When** a user opens the coordinator's page, **Then** the task shows the reason in the user's language and where to fix it.
7. **Given** a coordinator calling `create_worktree` on a project with the token or author missing, **When** the call is made, **Then** it is refused with the same reason and creates nothing.
8. **Given** a project with a token and no author, and two daemons able to take the task, only one with an author of its own, **When** `start_task` is called, repeatedly and also when the other daemon has more room, **Then** every worker starts on the daemon with the author and commits as that author. **When** that daemon has no room left, **Then** the refusal is `no_capacity`, not a missing author. **When** a coordinator calls `create_worktree` for the project and names the daemon with no author, **Then** it is refused for the missing author and creates nothing.
9. **Given** a project whose saved token GitHub reports as invalid, or as unable to push to the repository, **When** `start_task` is called, **Then** it is refused as in scenario 1, naming the token by its name and never its value.
10. **Given** a project with a token and an author while GitHub cannot be reached, **When** `start_capacity` is called for it, **Then** the token is reported as not verified, and **When** `start_task` is called, **Then** it is not refused for the token.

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

### User Story 4 - A coordinator can find, read, file and comment on issues (Priority: P2)

A user asks a coordinator to "add 1737 to the queue". The coordinator reads the issue and queues a task whose title and brief reflect it. Asked what is open, it lists the project's issues or searches them. Asked to report a bug, it drafts an issue, the user confirms, and it is filed. That one confirmation covers what this coordinator session later files or comments on the same repository.

**Why this priority**: It removes copy-and-paste work, but a coordinator can already start workers without it.

**Independent Test**: With issues on the fake GitHub, have a coordinator list and search them, read one by number with its comments, then file one with the confirmation answered both ways, and comment on it with no further confirmation.

**Acceptance Scenarios**:

1. **Given** a coordinator that selected a project with a token, **When** it reads an issue by number, **Then** it gets the title, body, state, labels and comments, each comment with its author.
2. **Given** a selected project with several repositories, **When** the coordinator lists, reads, files or comments on an issue without naming the repository, or names one the project does not have, **Then** it is refused with a reason that lists the project's repositories, no confirmation is shown and no request reaches GitHub. With the repository named, the call is about that repository's issues.
3. **Given** a coordinator session's first write to a repository, filing an issue, **When** the user confirms, **Then** the issue exists on the project's repository and the coordinator gets its number and address.
4. **Given** the same request, **When** the user declines or does not answer before the prompt is withdrawn, **Then** nothing is sent to GitHub and the coordinator is told which of the two happened. Its next write asks again.
5. **Given** a project the coordinator did not select, **When** it lists, reads, files or comments on an issue there, **Then** it is refused and no request reaches GitHub.
6. **Given** a coordinator that selected no project, one, or several with different authors, **When** its session commits in its state area, **Then** the commit succeeds with the runtime's fixed author, and with no project's author.
7. **Given** a coordinator that selected a project with a token, **When** it lists the project's issues, with or without a search text, **Then** it gets the open issues, or the open ones that match, each with its number, title and labels, and is told how many are open and whether the list is complete.
8. **Given** a coordinator commenting on an issue as its session's first write to the repository, **When** the user confirms, declines or does not answer in time, **Then** it goes as in scenarios 3 and 4, and on an allow the coordinator gets the comment's address.
9. **Given** a coordinator session whose write to a repository the user allowed, **When** it files or comments there again, also after the orchestrator or the daemon restarted, **Then** it is sent with no confirmation. **When** it writes to another repository, or another coordinator session writes to the same one, **Then** the user is asked.

---

### User Story 5 - Tokens stay secret and separate (Priority: P1)

A user gives the orchestrator a token for one project. No record the system keeps shows its value, the audit log says where it went, and workers of other projects cannot get it.

**Why this priority**: Giving more sessions access must not spread the credential further than the work that needs it.

**Independent Test**: On the kind stack, run two projects with different test tokens on one daemon, do User Story 1's work in both, then search every record for both values and try each token from the other project's worker.

**Acceptance Scenarios**:

1. **Given** a worker that has committed, pushed and run `gh`, **When** its transcript, the coordinator's ledger, the audit log and the daemon's and orchestrator's logs are searched for the token's value, **Then** it is in none of them, and the audit log has an entry for the hand-over naming the token, the project and the actor.
2. **Given** workers of two projects with different tokens on one daemon, **When** each uses git and `gh`, and asks for access to the other project's repository, **Then** each is served its own project's token only and obtains the other's in no answer.
3. **Given** a worker that prints its token with `gh auth token`, **When** the turn has ended and its stored transcript, the ledger and the audit log are read, **Then** the value is masked.
4. **Given** a coordinator that filed a confirmed issue, **When** the audit log is read, **Then** an entry names the token, the project and the actor, and holds no token value.

---

### Edge Cases

- **Empty**: no token stored at all; a project with no repository address; an author with only a name or only an email counts as missing, for the project's and for the daemon's author.
- **Not on GitHub**: a project whose repository is not on github.com (GitHub Enterprise included) is not refused for a missing token. An author is still required (FR-004).
- **Author only on some daemons**: with no project author, the worker is started only on a daemon that has its own (FR-022, User Story 2 scenario 8).
- **Daemon that does not report whether it has an author** (an older version): it counts as having none.
- **Ambiguous token**: two tokens match the owner and none is mapped. The start is refused and the reason says to choose one.
- **Rejected token**: GitHub answers that the token is invalid or cannot push to the repository. The start is refused, naming the token by its name only.
- **GitHub unreachable or rate limited** during the check: the start is not refused for that; `start_capacity` reports the access as not verified.
- **GitHub does not answer after an issue or a comment was sent**: the coordinator is told it may or may not exist; nothing is sent again by itself, and the same draft asks the user even in an approved session (FR-023).
- **Several repositories, one without access**: the start is refused, naming that repository.
- **Token replaced or removed while a worker runs**: the next git or `gh` command uses the new one, or fails naming the token (#2126 FR-010).
- **Concurrency (Principle II)**: two workers of different projects on one daemon each use only their own project's token and author. A setting removed between `start_capacity` and `start_task` is caught by `start_task`.
- **Older daemon** that cannot take a per-task token: the start is refused saying the daemon must be updated, and no token is sent.
- **Resumed session whose access is gone**: the session resumes; its git and `gh` fail with a message naming what is missing.
- **Browser differences (Principle VI)**: the reason is plain text and a link, the same in Chromium, Firefox and Safari.

## Requirements *(mandatory)*

### Functional Requirements

**Access**

- **FR-001**: A worker started by `start_task`, or by a coordinator's `create_worktree`, on a project with a usable token and an author MUST be able to run authenticated `gh`, commit, merge and push its branch with no setup in the session.
- **FR-002**: FR-001 MUST hold for a project with several repositories, in every repository's worktree, each using the token and author chosen for that repository.
- **FR-003**: The system MUST NOT hand a session a token chosen for a project it does not work on. A request for a token MUST be answered only when it comes from a session bound to that work, or from a git command the system itself started for it; any other request MUST be refused with an answer that names no token. Accepted limit: a hostile process that runs as the same system user on the same daemon can still read another process's memory or environment, and so reach a token. The user guide MUST state this limit.
- **FR-004**: Commits made by a worker MUST carry, as author and committer, the project's author, or the daemon's author when the project has none. When neither exists the author is missing and the start MUST be refused (FR-008). No author is ever made up, and an author a daemon only remembers from an earlier order does not count, because it is lost on restart.
- **FR-005**: A commit made in a coordinator's state area, by the runtime or by the coordinator's own session, MUST succeed with the runtime's existing fixed author, whatever number of projects the coordinator selected and whatever authors they have. A missing project author MUST NOT stop a coordinator from starting.
- **FR-006**: A coordinator MUST be able to list and search a project's open issues, to read an issue by number with its comments, to file an issue, and to comment on an issue, on the projects it selected and on no other, through tools the orchestrator serves with the project's token. No token is given to a coordinator's session. A list or a set of comments that is cut short MUST say so. The tools MUST take the project and, as `report_pr` does, require the repository when the project has several; a missing or unknown repository MUST be refused with a reason before anything is asked of the user or GitHub.
- **FR-007**: A coordinator session's first write to a repository, filing an issue or a comment, MUST wait for a user's confirmation that shows the repository, the title and the full text to be sent, and for a comment the issue's number. The confirmation MUST say that allowing it also covers what this session later files or comments on that repository. After an allow those later writes need no confirmation; another repository, and another coordinator session, MUST ask. A decline or no answer approves nothing. Listing, searching and reading need none. The approval belongs to the coordinator's session: it survives a restart of the orchestrator and of the daemon, and ends with the session. The confirmation itself follows the existing rules for agents' requests (#2349): after 60 seconds the coordinator is told it is still pending, the prompt stays answerable for 10 more minutes, and while no approval exists a changed draft asks again. Any user who may answer agents' requests today may answer it; a viewer may not.
- **FR-023**: When GitHub gives no answer to a filing or a comment, the coordinator MUST be told that it may or may not exist, and the same draft MUST NOT be sent again without a new confirmation, whatever the session's approval covers.

**Preflight**

- **FR-008**: `start_task`, and a coordinator's `create_worktree`, MUST refuse before creating a worktree, branch or session when the project has no usable token (for a GitHub repository) or its author is missing under FR-004 and FR-022. There is no way to bypass this check.
- **FR-009**: The refusal MUST have a code of its own, distinct from `no_capacity`, MUST name the project or repository and every missing item, MUST say where to set each, and MUST NOT name a daemon or contain a credential. For a missing author it MUST name both places: the project's author setting, and the daemon configuration's git author with its user-guide page. Saying "the daemon configuration" in general does not name a daemon.
- **FR-010**: A refused task MUST stay queued, take no capacity, and be startable as soon as the setting is saved.
- **FR-011**: `start_capacity` MUST let a coordinator ask about a named project and MUST then report whether each item is present, missing or not verified, using the same decision as `start_task`. The author is missing when the project has none, every eligible daemon (FR-022) has none, and at least one daemon is eligible; with none eligible the author is reported as not verified and the answer is today's no-daemon answer. When only some eligible daemons have one it is present. Called without a project it MUST answer as it does today.
- **FR-012**: A token that GitHub reports as invalid, or as unable to push to the repository, MUST count as missing. A failure to reach GitHub MUST NOT; no answer within 30 seconds, the orchestrator's existing limit for one GitHub request, is such a failure.
- **FR-022**: When the project has no author, `start_task` and a coordinator's `create_worktree` MUST place the work only on a daemon that has an author of its own. A daemon is *eligible* when it passes every placement check of today (healthy, connected, current version, able to reach every repository of the work) except room.
  - When there are eligible daemons and none has an author, the start MUST be refused for the missing author (FR-008, FR-009).
  - When an eligible daemon has an author but none of those has room, the refusal MUST be `no_capacity`, as today, because no setting is missing.
  - When no daemon is eligible, the refusal MUST be the one given today.
  - When the caller of `create_worktree` names a daemon, only that daemon counts: the call MUST be refused for the missing author when that daemon has none, whatever other daemons have.
  - The decision MUST use each daemon's current startup configuration, and only whether it has a complete author; an author remembered from an earlier order MUST NOT count. An older daemon that cannot tell counts as having none.

**Durability**

- **FR-013**: Everything needed to give a session its access MUST come from the orchestrator's stored state. The one exception is the daemon's author (FR-004), which comes from the daemon's startup configuration; nothing may depend on a daemon's volume or memory. A daemon recreated with an empty volume MUST need no user action.
- **FR-014**: A session resumed after its daemon restarts MUST get its access before it runs its first command, for workers over one repository, workers over several, and coordinators. For a coordinator that is its author and its issue tools, not a token.

**Secrecy**

- **FR-015**: The system itself MUST NOT write a credential's value into a session's transcript or terminal output, the coordinator's ledger, the audit log, a daemon or orchestrator log, a refusal or a tool's answer.
- **FR-016**: Handing over a token, filing an issue and commenting on one MUST each leave an audit entry naming the token by name, the project and the actor.
- **FR-017**: When an agent prints a credential itself, for example with `gh auth token`, the value of a token handed to that session MUST be masked in everything the system itself stores or relays, the session's saved events, its saved terminal history, the ledger and the audit log, before it is stored. The transcript files that Claude Code writes itself, those of its subagents included, MUST be masked in place when the turn or the subagent ends, when the session ends and before it resumes. This is best effort, with these accepted limits: the plain value stays in Claude Code's transcript until the turn ends; it stays longer when the daemon stops in the middle of a turn, until the session resumes, and for good when it never resumes or the token was replaced or removed meanwhile; the files that Codex, Copilot, Pi and OpenCode write themselves are not masked; a value the agent encodes, splits or writes to a file is not caught; and the live terminal is not masked. The user guide MUST state each of these limits.

**Client, documentation and tests**

- **FR-018**: A task refused under FR-008 MUST show its reason on the coordinator's page, with a link to the project's settings. For a missing author it MUST also name the daemon configuration as the other place, with a link to its user-guide page. All new text a user reads MUST come from the web client's translation catalog in every shipped language.
- **FR-019**: The user guide MUST state which sessions get GitHub access and an author, where both are set, what a refusal means, and the limits of FR-003 and FR-017.
- **FR-020**: Every milestone MUST ship an end-to-end test on the kind stack that fails without that milestone's change; the failing run on the code before the change is recorded. Together they MUST cover: a worker's `gh`, commit and push; the same with the token missing and with the author missing; a project with no author and two daemons, one with an author; several repositories; a recreated daemon; two projects' workers on one daemon, neither obtaining the other's token; a coordinator's issue listing, search, read, filing and comment; and a search of the transcript, ledger, audit log and logs for the test token's value, including after a worker's shell printed it and after recorded tool output that holds it was written to the session's and a subagent's transcript and the session resumed. Accepted limit: the kind stack has no Claude sign-in, so no test there shows the masking of a token that a tool run by the model printed; daemon tests with recorded events and hooks MUST cover that. As a negative control, the worker's checks MUST also run in a session a user starts on a project with no token and no author, on a daemon with no author, and be seen to fail there. That start is allowed today and stays allowed, so the control needs no bypass.
- **FR-021**: The feature's close MUST say plainly whether the observed bug (a worker with no `gh` login, push or git identity) is covered by an end-to-end test, naming the test.

### Key Entities

- **Project access**: for one repository of a project, whether a usable token and an author exist: each present, missing or not verified. Derived from the orchestrator's records and, for the author only, from whether an eligible daemon reports one of its own (FR-022).
- **GitHub token**: a named credential the orchestrator keeps (#2126). Only its name is ever shown.
- **Git author**: a name and email belonging to a project, or to a daemon's startup configuration as the fallback (#2248).
- **Start refusal**: the code, the missing items and where to set them; kept with the queued task.
- **Issue draft**: project, repository, title and body a coordinator proposes, or the text of a comment and its issue's number; it reaches GitHub only when confirmed, or covered by the approval of its coordinator session for that repository.
- **Write approval**: a coordinator session and a repository; made by the user's allow, ended with the session.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a configured project, 100% of workers started in the end-to-end tests commit, push and use `gh` with no setup step.
- **SC-002**: With the token, the author or both missing, 100% of starts are refused before any worktree or session exists, and the reason names every missing item.
- **SC-003**: After the missing setting is saved, the next start succeeds with no restart.
- **SC-004**: After a daemon is recreated with an empty volume, a new worker has full access with zero user actions.
- **SC-005**: A search for the test token's value in transcripts, ledger, audit log and logs after the full end-to-end run finds zero matches, also when a worker's shell printed the token in plain form or recorded tool output held it. The search runs after the turn has ended and any stopped session has resumed, and the limits of FR-017 apply.
- **SC-006**: A coordinator turns "add issue N to the queue" into a task whose title matches the issue, with no text pasted by the user.
- **SC-007**: Zero issues and zero comments are sent to a repository before a user allowed the coordinator session to write there, and an allowed session's later writes there open zero prompts.

## Clarifications

### Session 2026-12-22

The orchestrator chose the recommended option for the first three on the owner's behalf. **The owner has not confirmed them yet.**

- Q: What happens when a project has no author? → A: The start is refused. An author from the daemon's `[git] config_file` counts as present (FR-004).
- Q: How does a coordinator reach GitHub issues? → A: Through tools the orchestrator serves; no token in the coordinator's session (FR-006).
- Q: What happens to a credential the agent prints itself? → A: It is masked in transcripts, ledger and audit log, best effort, and the limits are documented (FR-017).

Chosen by the spec unit while fixing the review, also **to be confirmed by the owner** (the first because the issue asks for a configured author for coordinators too):

- Q: Which author do a coordinator's own commits use? → A: The runtime's fixed author. The state area is the coordinator's own record and not project work, and a coordinator may have no project or several with different authors (FR-005).
- Q: What if only some daemons have an author and the project has none? → A: The work goes only to those; if they are full the answer is `no_capacity` (FR-022).

Clarify round 1, all settled by the repository:

- Q: How long does a request to file an issue wait for the user, and can one allow file it twice? → A: The existing rules: 60 seconds, then pending and answerable for 10 more minutes. That one allow files once is superseded by the owner's choice below (FR-007). _(agent-resolved: specs/2349-mcp-late-confirmation/spec.md#FR-001, crates/micold-daemon/src/mcp/confirm.rs#CONFIRM_TIMEOUT)_
- Q: Who may confirm it? → A: Whoever may answer agents' requests today, never a viewer (FR-007). _(agent-resolved: crates/micold-core/src/client_api/classify.rs#AnswerConfirmation)_
- Q: What if GitHub does not answer a confirmed filing? → A: The result is unknown and is reported so; no automatic repeat (FR-023). _(agent-resolved: crates/micold-daemon/src/orchestrator/github_writes.rs#NoAnswer)_
- Q: When does the token check give up on GitHub? → A: After 30 seconds, and the token is then not verified (FR-012). _(agent-resolved: crates/micold-daemon/src/orchestrator/github_writes.rs#TIMEOUT)_
- Q: Does a GitHub Enterprise repository count as "on GitHub"? → A: No, only github.com does. _(agent-resolved: crates/micold-core/src/github.rs#GithubRepo::from_remote_url)_

### Session 2026-12-23

The owner accepted the wording of FR-003, FR-017, FR-020 and SC-005 with these limits (decision card "Accept and build M2", ledger D10, D11 and D14):

- Q: Must a hostile process of the same system user be kept from another session's token? → A: No. The system answers no such request, but the process can read another's memory or environment (FR-003).
- Q: Must a printed token be masked before Claude Code's own transcript holds it? → A: No. It stays there until the turn ends, longer in the cases FR-017 lists.
- Q: Must the kind stack show that a token printed by a tool the model ran is masked? → A: No, it has no Claude sign-in; daemon tests cover it (FR-020).

## Delivery Constraints

- Milestones are bundled into as few, larger pull requests as the plan allows.
- Each milestone carries its own end-to-end test (FR-020).

## In Scope beyond the orchestrator

- The daemon reports whether its startup configuration has a complete author, for the decision in FR-022. Only that yes or no is reported, not the name or email.

## Out of Scope

- New ways to obtain a token: GitHub App or OAuth sign-in, token creation or rotation.
- Changing how a token is chosen for a project, or the web forms for tokens and authors.
- Editing, labelling or closing issues, and rerunning CI, as coordinator tools. A worker can do these with `gh`.
- Forges other than GitHub; commit signing; per-user tokens or authors.
- Moving tasks between board phases on CI results (#2814).
- Sessions a user starts from the web client on an unconfigured project: they still start.

## Assumptions

- No daemon reports today whether it has an author of its own; the report FR-022 needs is new. How it is carried is for the plan.
- A coordinator's `create_worktree` takes a project and a branch today, no daemon. FR-022's rule for a named daemon, and its case in User Story 2 scenario 8, apply wherever a call can name one; the plan must say whether any can.
- The daemon's author is the one in `[git] config_file` only. On a host or SSH daemon a session can also commit as the machine user's own git configuration; under FR-004 that does not count, so a project without an author is refused there unless that daemon's `config_file` is set. The plan must check that such a daemon's sessions then use that author.
- Sessions on one daemon run as the same system user and could reach each other's hand-over channel on purpose before M2. The plan settles this for FR-003 and User Story 5 scenario 2 (research.md R7).
- The kind stack's fake GitHub can accept an authenticated push and answer `gh auth status`; if it cannot, extending it is part of the first milestone.
- "Usable" means chosen by #2126's rules, with a saved value, and not rejected by GitHub.
- A public repository still needs a token to start a worker, because a worker is expected to push.
- The existing confirmation prompt for agent requests is reused for filing an issue.
- The per-task hand-over (#2126) and re-hold (#2614) are extended to the sessions that lack them, not replaced.

The owner widened Story 4 the same day ("ensure that access to github issues is possible", on the path already designed; ledger D27):

- Q: What must a coordinator be able to do with issues? → A: List and search them, read one with its comments, file one, and comment on one (FR-006).
- Q: Through GitHub's own MCP server? → A: No. The same path as before: tools the orchestrator serves with the project's token, and no token in the coordinator's session (FR-006).
- Q: Does a comment wait for the user's confirmation, as a filing does? → A: Yes, under the same rule (FR-007, FR-023).

The owner's choice of 2026-12-21, on a decision card before the spec was written, found on 2026-12-23 (ledger D29):

- Q: Which confirmation rule do `create_issue` and commenting follow? → A: "Confirm per coordinator session: One tap approves writes for that coordinator session for its project repo; reads need none." (FR-007, FR-023, SC-007)
