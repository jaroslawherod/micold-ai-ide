# Feature Specification: Orchestrator-owned GitHub tokens, handed to daemons per project

**Feature Branch**: `claude/project-thread-btae6m`

**Created**: 2026-12-04

**Status**: Draft

**Input**: Issue #2126. "do you have on road map to support multiple github tokens; it should work in way
that tokens are owned by orchestrator and it can pass it to daemon based on projects; the daemon is kind
of worker and can get a task from different projects" (jaro, 2026-12-04).

## Background

Since #2061 M5d2 (#2108) each daemon stores one GitHub token itself, as an owner-only file under its
data directory, behind a per-daemon opt-in. The daemon's git credential helper, its `gh` shim, a
session's git environment and add-by-URL cloning all read that one file. The web client has a "GitHub
token" block per daemon. This does not fit how the product is used: one person works with repositories
of several owners (an organisation, a client, a personal account), each needing its own fine-grained
token, and a daemon is a generic worker that the orchestrator can send work from any project. A single
per-daemon token either lacks access to some projects or is too broad, and it is pasted again on every
daemon.

The new model: the **orchestrator** stores any number of named GitHub tokens. A project is tied to one
of them. When the orchestrator gives a daemon work for a project (starting a session, cloning, and
other git work for that project), it hands the daemon that project's token for that work, and only
that token. The daemon holds no standing token of its own.

## Clarifications

Three design choices are open and are escalated to the product owner with a recommendation. They are
marked in the requirements and become clarify questions.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Manage several named tokens in the web client (Priority: P1)

A signed-in user opens the orchestrator's GitHub token settings, adds tokens with a name each (for
example one per organisation), replaces or removes them, and sees which are stored, without ever seeing
a token's value again.

**Why this priority**: Nothing else works without a token store that holds more than one token.

**Independent Test**: Against an orchestrator with no daemon connected, add two tokens, list them,
replace one, remove the other; the list shows names and "saved" only, and no reply or log contains a
token value.

**Acceptance Scenarios**:

1. **Given** no tokens, **When** the user adds a token named "acme" with a value, **Then** the list
   shows "acme" as saved, and the value is in no reply, log line or error.
2. **Given** a token "acme", **When** the user adds another named "acme", **Then** it is refused as a
   duplicate name and the first is unchanged.
3. **Given** a token mapped to a project, **When** the user removes it, **Then** the client says which
   projects lose their token and asks to confirm; after confirming, those projects have no token.
4. **Given** a value that is blank or has whitespace, **When** it is saved, **Then** it is refused
   `invalid_token` and nothing is stored.
5. **Given** the English or Polish language, **When** the section is shown, **Then** every label,
   hint, error and the security note is translated.

---

### User Story 2 - A daemon works on a project with that project's token (Priority: P1)

A user starts a session, or adds a project by URL, on a daemon. The orchestrator picks the token for
that project and hands it to the daemon for that work; the daemon's git and `gh` calls for that work
authenticate with it.

**Why this priority**: This is the point of the feature; it replaces the per-daemon token.

**Independent Test**: With tokens "a" (project P1) and "b" (project P2), start a session for P1 and one
for P2 on the same daemon; the git credential the daemon gives in P1's session is "a" and in P2's is
"b", and "b" was never delivered to anything of P1.

**Acceptance Scenarios**:

1. **Given** project P1 mapped to token "a", **When** a session starts on daemon D, **Then** D's git
   and `gh` for that session authenticate with "a".
2. **Given** D works on P1 then P2 (mapped to "b"), **When** P2's session runs, **Then** it uses "b" and
   no process of P2's work can read "a".
3. **Given** project P3 has no token, **When** work starts for it, **Then** the daemon gets no token,
   and git on a private repository fails with a message that names the missing token (not a value).
4. **Given** the work for P1 has ended, **When** a later task for another project reaches D, **Then**
   D holds no token for P1 (lifetime: see FR-009).
5. **Given** a token is replaced while a session for its project runs, **When** the next git command of
   that session runs, **Then** it uses a token that works, per the lifetime rule in FR-009.

---

### User Story 3 - Choose which token a project uses (Priority: P2)

A user sees each project with its token, picks a named token for it, or clears it. The choice may also
come from the repository's owner (rule open: FR-006).

**Why this priority**: Without the mapping the orchestrator cannot choose; it can ship after US1 and
US2 if a default rule exists.

**Independent Test**: Map P1 to "a", change it to "b": the next session for P1 uses "b".

**Acceptance Scenarios**:

1. **Given** P1 with no mapping, **When** the user selects "acme" for it, **Then** the project shows
   "acme" and the next work for P1 uses it.
2. **Given** a project whose repository owner matches a token's declared owner and has no explicit
   mapping, **When** work starts, **Then** the rule of FR-006 decides which token applies.
3. **Given** a project known to several daemons, **When** its token changes, **Then** every daemon gets
   the new token on its next work for it, and none keeps the old.

---

### User Story 4 - Existing per-daemon tokens carry over (Priority: P2)

A user who saved a token on a daemon in M5d2 does not lose it silently and does not have it keep
working outside the new model unnoticed.

**Why this priority**: Without it, upgrading breaks working setups or leaves two token systems.

**Independent Test**: A daemon with a stored token and the opt-in on connects to an upgraded
orchestrator; the outcome matches the migration rule of FR-012.

**Acceptance Scenarios**:

1. **Given** a daemon with a stored token, **When** the upgraded pair connects, **Then** the outcome of
   FR-012 holds and the user is told what happened, once.
2. **Given** an upgraded orchestrator and an older daemon (or the reverse), **When** they connect,
   **Then** neither fails: the older side keeps the behaviour of its version, and the web client says
   per-project tokens need the newer daemon.

---

### User Story 5 - See which tokens a daemon holds or may use (Priority: P2)

A user opens a daemon's details and sees the GitHub tokens it currently holds or may use: each token's
name or id and its scope (which projects or owner it is mapped to, and for which work it is held), never a value.

**Why this priority**: Without it the user cannot check that a daemon holds only what it should.

**Independent Test**: With work for P1 running on D, D reports "a" (P1, held for session S) and no
token of any other project; after the work ends the held list is empty.

**Acceptance Scenarios**:

1. **Given** D holds the token for P1's running session, **When** the client asks D for its tokens,
   **Then** the reply names that token, its project and work, and contains no value.
2. **Given** D holds none, **When** asked, **Then** the reply is an empty list, not an error.
3. **Given** D may use tokens of projects it is mapped to but holds none now, **When** asked, **Then**
   they appear as "may use" and not as "held".

---

### Edge Cases

- **Empty**: no tokens stored; a project with none; an orchestrator that never stored a token. Work
  proceeds without a token as today for public repositories.
- **Failure**: the token store cannot be written or read (`io_failed`); delivery to a daemon fails
  (daemon offline mid-hand-over): the work does not start with a wrong or stale token, and the user is
  told which step failed.
- **Concurrency (Principle II)**: two sessions of different projects start at once on one daemon, each
  gets its own token and neither sees the other's; two clients edit the same token at once, the last
  write wins and a reader never sees a half-written value; several browser tabs show the same list.
- **Unrelated daemon**: a daemon never receives a token for a project it has no work for, including
  when a user is authorised for the token but the daemon is not involved.
- **Revoked or expired token**: a GitHub 401 is reported against the token's name, never its value.
- **Browser differences (Principle VI)**: the value is entered in a password-type field, is not kept by
  browser autofill or history, and is cleared from the page after saving, in every supported browser.
- **Daemon restart or crash** during work: a token the daemon held for that work is not left readable
  on disk after the daemon recovers.
- **Orchestrator restart**: stored tokens survive; mappings survive.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The orchestrator MUST store any number of GitHub tokens, each with a unique,
  user-chosen name, and list, add, replace and remove them through the client API.
- **FR-002**: A token's value MUST never be returned to a client, written to a log, put in an error
  text, or passed in a command-line argument or an environment variable visible to other processes.
- **FR-003**: Tokens MUST be kept at rest so that only the orchestrator's own user can read them, and
  the web client MUST say so, and who else can read the orchestrator's data, in a security note.
- **FR-004**: Every state-changing token request MUST be authorised like other settings writes (D1
  `may_drive` for per-daemon writes; a user-level permission for the store itself) and an unauthorised
  request MUST change nothing.
- **FR-005**: A project MUST be mappable to at most one token, or to none, and the client MUST show
  and change the mapping.
- **FR-006**: When a project has no explicit mapping, the orchestrator MUST decide its token by the
  precedence rule between an explicit mapping and a match on the repository's owner. **[NEEDS
  CLARIFICATION: precedence of explicit mapping versus owner matching, and whether an unmapped,
  unmatched project falls back to nothing or to a default token]**
- **FR-007**: For work on a project (session start, add by URL, other git work for it) the
  orchestrator MUST give the daemon that project's token with that work, and no other token.
- **FR-008**: The orchestrator MUST NOT send a token to a daemon that has no work for the project the
  token is mapped to, and a daemon MUST NOT use a token for any project other than the one it was
  handed for.
- **FR-009**: A daemon MUST hold a project's token only as long as that work needs it, and MUST NOT
  keep or reuse it for another project's work. **[NEEDS CLARIFICATION: token lifetime on the daemon:
  per session (dropped at session end), per task, or per daemon connection with revocation on change]**
- **FR-010**: A changed or removed token MUST take effect for the next git command of running work
  within the same bounded delay as the per-daemon token had (the very next command, SC-004 of #2061),
  or the work MUST fail with a message naming the token, not use a stale value.
- **FR-011**: The daemon's git credential helper, `gh` shim, session git environment and add-by-URL
  clone MUST use the handed token for the project in hand, and MUST NOT fall back to a token file of
  another project.
- **FR-012**: A token already stored on a daemon by M5d2 MUST be handled by the migration rule.
  **[NEEDS CLARIFICATION: migration: import it into the orchestrator as a named token and map it to
  nothing, import and map to the projects of that daemon, keep it as a legacy fallback for projects
  with no token, or ignore and remove it]**
- **FR-013**: The per-daemon "GitHub token" block of the web client MUST be replaced by the
  orchestrator-level section and the per-project choice, and the old per-daemon requests MUST be
  retired with a defined behaviour for older clients.
- **FR-014**: All new texts, including errors and the security note, MUST exist in English and Polish.
- **FR-015**: An orchestrator and a daemon of different versions MUST keep working: the side that
  lacks the feature behaves as it did.
- **FR-016**: A token request, hand-over and removal MUST leave an audit record naming the token and
  project, never the value.

- **FR-017**: A daemon MUST be able to report the GitHub tokens it currently holds or may use, as
  name or id, scope (project or owner) and state (held, may use), never a value; the client MUST
  show them per daemon. The report MUST list only tokens of projects that daemon has work for.

- **FR-018**: The orchestrator MUST use a project's token itself for GitHub API reads such as issues,
  and the daemon MUST receive only a request (for example to create a worktree), so it needs the token
  only for git operations inside a task (clone, fetch, push in the worktree), never for API reads. The
  move of issue fetching to the orchestrator is another thread's work and a dependency of this feature.

### Key Entities

- **Token**: name, value (write-only), optional declared owner (for matching), created time.
- **Project mapping**: project identity (forge, owner, repository) to a token name or none.
- **Hand-over**: a token delivered to one daemon for one project's work, with a lifetime.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A user can store a second token and map a project to it in under one minute without a
  daemon connected.
- **SC-002**: In a test with N projects on one daemon, 100% of git credential answers use the token
  of the project in hand, and 0 answers use another project's token.
- **SC-003**: A search of every client reply, daemon and orchestrator log and process argument list in
  the end-to-end tests finds 0 occurrences of a token value.
- **SC-004**: A daemon that has finished work for a project exposes 0 readable copies of its token.
- **SC-005**: After upgrade, 100% of pre-existing per-daemon tokens end in the outcome chosen for
  FR-012, with the user told.
- **SC-006**: Every new string has an English and a Polish text; a missing one fails a test.
- **SC-007**: The report of FR-017 matches the daemon's real holdings in 100% of tests and contains 0 values.

## Out of Scope

- Moving issue fetching to the orchestrator (a dependency, specified elsewhere).
- Tokens for forges other than GitHub, and the Jira token (stays per daemon).
- GitHub App or OAuth flows, token creation or scope checking on GitHub, token rotation.
- Hardware-backed or external secret stores (a vault).
- The desktop-stored tokens of `KubeSettings.github_tokens` (a deployment delivery; its relation is
  decided in clarify).
- Per-user tokens (each person's own token); tokens are shared by the orchestrator's users.

## Assumptions

- The orchestrator already knows which daemon runs which project and a project's repository URL, so
  it can compute the project identity.
- The orchestrator runs as an opt-in network deployment (Constitution IV); local mode without an
  orchestrator keeps the existing local token behaviour.
- The orchestrator's store is on its own machine, so putting tokens there is a choice of who holds
  them, not a new off-device transmission; the daemon link is already authenticated.
