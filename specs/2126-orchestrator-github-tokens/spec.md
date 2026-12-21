# Feature Specification: Orchestrator-owned GitHub tokens, handed to daemons per project

**Feature Branch**: `claude/project-thread-btae6m`

**Created**: 2026-12-04

**Status**: Draft

**Amended**: 2026-12-09 — #2309 (jaro: "the data for orchestrator and daemon should be in 100% stored at volume"; spec `specs/2309-state-survives-pod-loss/spec.md`) amends FR-023 and the M9 choices "sessions don't resume", "Restart opens a terminal session" and "no catalog file on the daemon": a daemon outside local mode keeps a per-session record file on its own volume (no project registry, no `projects.json`, no per-project settings, still stateless about projects), recovered Claude Code sessions are structured sessions that resume, and the orchestrator keeps its task book and handover notes on its volume.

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

Decided by the product owner (jaro, 2026-12-04) after the spec's first draft:

- **Q1 (FR-006), token choice**: an explicit project mapping wins; else a token whose declared owner
  matches the repository owner; else no token. There is no default token.
- **Q2 (FR-009), lifetime**: a daemon holds a project's token per session or task, deletes it when
  that ends, and sweeps leftovers when it restarts.
- **Q3 (FR-012), migration**: the existing per-daemon token is imported into the orchestrator
  automatically and mapped to the projects that daemon served; the daemon's file is then removed,
  because a daemon holds no standing token. FR-024 governs the exact migration.
- **Q4, `gh`**: the daemon image ships `gh` for sessions only. The `gh` shim gives a session its
  project's per-task token. The daemon itself never runs `gh`.
- **Scope widening**: GitHub reads for the web client (issue list, per-worktree review status, pull
  request changes, head and file diff) move from the daemon to the orchestrator, which uses its own
  tokens. The daemon receives a request to create a worktree (branch and issue details in the
  request) and does git work with a per-task token. This also fixes the kind stack's
  `could not read GitHub issues: Other("gh: command not found")`.
- **Ownership model (jaro, 06:30; scope settled by Q5)**: the orchestrator owns the projects, the tokens and the
  configuration for them. It gives a daemon what it needs to create a worktree and perform a task in
  it; the daemon is a worker that keeps no project registry of its own. How far this goes in this
  feature: see Q5.
- **Q5, scope of the registry (jaro, 06:32): everything at once.** The orchestrator owns all project
  configuration in this feature: repository URL, default branch, git identity, token mapping, daemon
  placement, and the Jira settings. Outside local mode the daemon is stateless and
  `projects.json` is retired. There is no separate follow-up epic for the stateless daemon, and the
  end-to-end test and image smoke test are part of this feature's milestones: the feature is not
  done until they pass. Because that is more than four milestones, the work is split into
  sub-epics (see *Milestone sizing*).
- **`KubeSettings.github_tokens`**: the desktop client that wrote it was removed (#2048); nothing in
  the workspace writes or reads it beyond its own serde round trip. It is out of scope; deleting the
  dead field is a separate chore.

Sub-epic D (jaro, 2026-12-04): "I would like to run agent with limited resources"; "try to integrate
it in similar way into micold"; "update the plan to provide support". Read as: pair a remote daemon
from the web client with a one-time link, run sessions there with credentials kept on the
orchestrator, and limit each session's resources (US9 to US11, FR-027 to FR-036).

Sub-epic E (issue #2175, jaro): two parts. (1) A credential relay for MCP tools: an agent session gets only
a localhost address plus a per-session token; the orchestrator owns the real credentials (API keys, OAuth
tokens) and delivers them with the work order like the `gh` shim and git credential helper; the daemon
adds the real header or token on each call to the upstream MCP or HTTP server, so agents never hold those
secrets (US12, FR-037 to FR-043). (2) An environment allowlist: a session and a worktree setup script
inherit only the variables named for them plus basics, never the daemon's whole environment (US13,
FR-044 to FR-048). The agent-tree contract and stored decision gates are out of scope. Three questions are
open for the clarify unit (marked in FR-038, FR-040, FR-045).
Clarified (jaro, 2026-12-05): static header or API key first, OAuth refresh later (FR-038); HTTP and
streamable-HTTP upstreams only, no stdio (FR-040); per-project allowlist with a daemon-wide default (FR-045).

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
5. **Given** the user adds or replaces a token with an optional owner (for example `acme-org`),
   **When** the list is shown, **Then** the owner is shown beside the name; with no owner the token
   never matches by owner.
6. **Given** a user without the settings-write permission, **When** they add, replace, remove or map a
   token, **Then** the request is refused `forbidden` and the store and mappings are unchanged; a
   reader still sees the names list.
7. **Given** the English or Polish language, **When** the section is shown, **Then** every label,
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
   for that work and the session's `gh` (through the shim) authenticate with "a".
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
come from the repository's owner (FR-006).

**Why this priority**: Without the mapping the orchestrator cannot choose; it can ship after US1 and
US2 (until it does, a project has no token unless the owner rule of FR-006 matches).

**Independent Test**: Map P1 to "a", change it to "b": the next session for P1 uses "b".

**Acceptance Scenarios**:

1. **Given** P1 with no mapping, **When** the user selects "acme" for it, **Then** the project shows
   "acme" and the next work for P1 uses it.
2. **Given** a project whose repository owner matches a token's declared owner and has no explicit
   mapping, **When** work starts, **Then** the owner-matching token applies; with an explicit mapping, the mapping wins.
3. **Given** a project known to several daemons, **When** its token changes, **Then** every daemon gets
   the new token on its next work for it, and none keeps the old.

---

### User Story 4 - Existing per-daemon tokens carry over (Priority: P2)

A user who saved a token on a daemon in M5d2 does not lose it silently and does not have it keep
working outside the new model unnoticed.

**Why this priority**: Without it, upgrading breaks working setups or leaves two token systems.

**Independent Test**: A daemon with a stored token connects to an upgraded orchestrator; the token, the
daemon's projects and their Jira settings are imported with unchanged values, the token is
mapped to those projects, and the daemon's token file, `projects.json` and settings files are gone.

**Acceptance Scenarios**:

1. **Given** a daemon with a stored token, **When** the upgraded pair connects, **Then** the token is
   imported, mapped and removed from the daemon per FR-012, and the user is told once.
2. **Given** an upgraded orchestrator and an older daemon (one that announces no work-order
   capability: it keeps `projects.json`, takes no work orders and no per-task token), **When** they
   connect, **Then** the link works: the orchestrator keeps its projection of that daemon's projects,
   starts work the old way with no token handed over (the daemon keeps using its own per-daemon token
   file, as before), still answers GitHub reads itself (US6-5), and the web client shows "per-project
   tokens need a newer daemon" on that daemon. Nothing is migrated or removed on it (FR-025).
2a. **Given** an upgraded daemon and an older orchestrator, **When** they connect, **Then** the daemon
   behaves as its previous version: it keeps its own files, uploads no migration and removes nothing.
3. **Given** a request `get_github_tokens` or `set_github_tokens` (the per-daemon requests) for a
   daemon that announces work-order and task-token capability, **When** an upgraded orchestrator
   with its token store receives it, **Then** it refuses it with reason `github_tokens_moved` and a
   translated message that points to the orchestrator's GitHub tokens section, and changes nothing.
   For an older daemon (US4-2), a daemon that cannot hold a task token, or an orchestrator with no
   token store, the requests keep working per daemon, as before.

---

### User Story 5 - See which tokens a daemon holds (Priority: P2)

A user opens a daemon's details and sees the GitHub tokens it currently holds: each token's name, the
project and the task it is held for, never a value.

**Why this priority**: Without it the user cannot check that a daemon holds only what it should.

**Independent Test**: With work for P1 running on D, D reports "a" (P1, session S) and no token of any
other project; after the work ends the list is empty.

**Acceptance Scenarios**:

1. **Given** D holds the token for P1's running session, **When** the client asks for D's tokens,
   **Then** the reply names that token, its project and task, and contains no value.
2. **Given** D holds none, **When** asked, **Then** the reply is an empty list, not an error.
3. **Given** D is mapped to tokens it does not currently hold, **When** asked, **Then** those do not
   appear: the list holds only tokens D holds now.

---

### User Story 6 - GitHub reads are done by the orchestrator (Priority: P1)

Issue lists, per-worktree review status (pull request and checks), pull request changes, pull request
head and a file's diff are read by the orchestrator with the project's token. The daemon never calls
GitHub's API for them and needs no `gh` for them.

**Why this priority**: It removes the daemon's need for `gh` and for a standing token, and it fixes the
kind stack, where the daemon's image has no `gh`.

**Independent Test**: On a stack whose daemon image has no `gh`, list a project's issues and open a
pull request's changes through the client API; both return data and the daemon log has no `gh` error.

**Acceptance Scenarios**:

1. **Given** project P1 mapped to token "a", **When** the client lists issues, **Then** the
   orchestrator reads them with "a" and no daemon runs `gh`.
2. **Given** a worktree with a pull request, **When** the client asks for review status, pull request
   changes, head or a file diff, **Then** the orchestrator answers from GitHub with the project's
   token.
3. **Given** a project with no token and a private repository, **When** the client lists issues,
   **Then** the reply is a typed error naming the missing token, not `gh: command not found`.
4. **Given** the user picks an issue to work on, **When** the orchestrator asks a daemon to create the
   worktree, **Then** the request carries the branch and issue details, and the daemon does git work
   only, with a per-task token.
5. **Given** a daemon older than this feature, **When** a read is needed, **Then** the orchestrator
   still answers it itself and the daemon is not asked.

---

### User Story 7 - A missing binary is caught before release (Priority: P1)

A contributor who breaks a daemon or orchestrator dependency on an external binary (for example `gh`
absent from the image) sees a failing check in CI, not a user's log.

**Why this priority**: Product owner: "issues like missing gh in docker image should be already
detected".

**Independent Test**: Remove `gh` from the daemon image; the image smoke test fails naming `gh`.

**Acceptance Scenarios**:

1. **Given** the real kind images, **When** the smoke test runs, **Then** every external binary the
   daemon and orchestrator shell out to runs (`--version` or an equivalent) inside the image that
   needs it, and a missing or non-executable one fails the test naming the binary and image.
2. **Given** the kind end-to-end run with the fake GitHub, **When** it exercises the API, **Then** it
   covers a token per project, issue and pull request reads through the orchestrator, worktree
   creation from an issue, and a daemon never receiving another project's token.
3. **Given** a new `Command::new("<tool>")` in the daemon or orchestrator, **When** it is not in the
   smoke test's list, **Then** a test fails asking for it to be added.

---

### User Story 8 - See and edit project configuration in the orchestrator (Priority: P1)

A signed-in user opens a project in the orchestrator's client and sees its repository URL, default
branch, git identity, token, daemon placement, and Jira settings, and a user with the
settings-write permission edits them. A daemon outside local mode keeps none of it.

**Why this priority**: Q5: the orchestrator owns all project configuration; without a place to
view and edit it, the daemon's files cannot be retired.

**Independent Test**: After migration, change a project's default branch and git identity in the
client; the next work order carries the new values, and the daemon has no `projects.json` and no
per-project settings file.

**Acceptance Scenarios**:

1. **Given** a migrated project, **When** the user opens it, **Then** every setting of FR-023 is
   shown, including Jira settings, as it was on the daemon.
2. **Given** a user with the settings-write permission, **When** they edit the branch, git identity,
   Jira settings, **Then** the change is stored and the next work order carries it.
3. **Given** a user without it, **When** they edit, **Then** the request is refused `forbidden` and
   nothing changes (FR-004); they can still view.
4. **Given** a daemon outside local mode, **When** its data directory is inspected after migration,
   **Then** it holds no `projects.json` and no per-project settings file.

---

### User Story 9 - Pair a remote daemon with a one-time link (Priority: P1)

Sub-epic D. A person owns a Linux host, a VM or a container somewhere else and wants Micold to run
agents there. From the web client's Daemons section they create a pairing link; on the remote machine
they run the one-line command the link shows. The daemon enrols, links to the orchestrator over TLS and
appears in the Daemons list as online. It holds no GitHub token: work reaches it as work orders (US2).

**Independent Test**: on kind plus a second "remote" daemon container that only reaches the
orchestrator's public URL, create a pairing link, run its command in the container, and see the daemon
online in the list in under 2 minutes; run the command a second time and it is refused as used.

**Acceptance Scenarios**:

1. **Given** an Owner in the Daemons section, **When** they create a pairing link, **Then** the client
   shows a URL and a one-line install command, both expiring at the shown time, and the daemon list
   gains nothing yet.
2. **Given** a bare Linux host with `curl` and systemd, **When** the command runs, **Then** it installs
   the daemon binary of the orchestrator's compatible version, enrols with the bundled one-time token
   (pinning the bundled CA fingerprint), starts a service (a system unit as root, a `systemd --user` unit otherwise), and the
   daemon appears online.
3. **Given** a used, expired or revoked link, **When** the command runs, **Then** it stops with a
   message naming the reason and installs nothing that keeps running.
4. **Given** a paired remote daemon, **When** its disk is inspected, **Then** no GitHub token and no
   orchestrator password is stored there, only its certificate and key (FR-009, FR-023).

---

### User Story 10 - Run a session on the daemon I choose (Priority: P1)

Sub-epic D. When starting a session (or creating a worktree) a person picks which daemon runs it from
the project's placements, or leaves "automatic" (D9). A remote daemon is a placement like any other.

**Independent Test**: a project placed on the local and the remote daemon; start one session with the
remote daemon chosen and one on automatic; the first runs on the remote daemon, the second where D9 says.

**Acceptance Scenarios**:

1. **Given** a project with two placements, **When** the person opens the new-session form, **Then** a
   daemon choice lists both with their online state and "automatic" preselected.
2. **Given** the remote daemon chosen and online, **When** the session starts, **Then** its worktree
   and agent run there and the session shows that daemon's name.
3. **Given** the chosen daemon offline, **When** the session starts, **Then** it is refused naming the
   daemon; nothing falls back silently to another daemon.
4. **Given** a project with no placement on a paired daemon, **When** the person adds that daemon as a
   placement in the project page, **Then** the next work order for the project can go there.

---

### User Story 11 - Limit the resources of one session (Priority: P1)

Sub-epic D. "I would like to run agent with limited resources." A person sets CPU, memory, writable
storage and process-count limits for a session; defaults come from the project, else from the daemon.
The daemon enforces them on that session only, shows usage against each limit, and tells the person
when a limit was hit. Where the daemon cannot enforce a limit, the session is refused with a message
naming the limit and the daemon, before anything starts.

**Independent Test**: start a session with 256 MiB memory and 64 processes on the remote daemon; a
command in it that allocates 512 MiB is killed and the session shows "memory limit hit"; a fork bomb
stops at 64 processes; another session on the same daemon is unaffected.

**Acceptance Scenarios**:

1. **Given** the new-session form, **When** the person opens "Limits", **Then** it shows CPU, memory,
   storage and processes, prefilled from the project's defaults or else the daemon's, each clearable.
2. **Given** limits set and a daemon that can enforce them, **When** the session runs, **Then** its
   processes (agent, tools, terminals) are held to them and the session view shows usage and limit.
3. **Given** a session that exceeds its memory or process limit, **When** the kernel refuses or kills,
   **Then** the session records the hit (which limit, when) and shows it; other sessions keep running.
4. **Given** a session whose writable storage passes its limit, **When** the daemon's check sees it,
   **Then** the session is paused with "storage limit hit" and can be resumed after space is freed or
   the limit raised.
5. **Given** a limit the daemon cannot enforce (no cgroup v2 delegation, a runtime without the
   control), **When** the session starts, **Then** it is refused with `limit_unsupported` naming the
   limit and daemon; a session with that limit cleared starts.
6. **Given** a session limit above the daemon's own limit, **When** it starts, **Then** it is refused
   with `limit_exceeds_daemon` naming both values.

---

### User Story 12 - An agent calls an upstream MCP server without holding its credential (Priority: P1)

Sub-epic E (#2175). A person stores, in the orchestrator, the credential of an upstream MCP or HTTP
server (for example a metrics or cluster-management server) and maps it to a project. A session of that
project is given only a localhost address and a per-session token for that server. When the agent calls
it, the daemon adds the real header or token on the way out. The agent, its tools, its logs and its
transcripts never contain the credential.

**Independent Test**: store a credential for a fake upstream MCP server that rejects calls without it;
start a session of the mapped project; the agent's tool call succeeds, and a search of the session's
environment, config files, command lines and transcript finds 0 occurrences of the value.

**Acceptance Scenarios**:

1. **Given** a stored upstream credential mapped to a project, **When** a session of that project starts
   on a daemon, **Then** the session's MCP configuration lists the relay's localhost address and a
   per-session token for that upstream, and no upstream value.
2. **Given** such a session, **When** the agent calls an upstream tool, **Then** the daemon forwards the
   call with the real header (or token) added and returns the upstream's reply unchanged.
3. **Given** the session ended, **When** the daemon is inspected, **Then** the credential is gone from
   memory and disk and the per-session token is refused (FR-009 rules).
4. **Given** a credential replaced or removed in the orchestrator, **When** the next call is made,
   **Then** it uses the new value, or fails with a message naming the credential, never a stale value
   (FR-010).
5. **Given** a session of a project with no mapped upstream credential, **When** it starts, **Then** it
   gets no relay entry for that upstream and nothing else changes.
6. **Given** a session token of session S1, **When** it is presented for another session's upstream or
   after S1 ended, **Then** the relay answers `403` and forwards nothing.

---

### User Story 13 - A session and a setup script see only the variables named for them (Priority: P1)

Sub-epic E (#2175). A session, and a worktree setup script, run with a small environment: basics such as
`PATH`, `HOME` and `LANG`, the variables the daemon itself sets for the session, and the variables named
in the allowlist. The daemon's other variables (its own credentials, cloud keys, tokens exported by its
start script) are not passed on.

**Independent Test**: start the daemon with `SECRET_PROBE=x` in its environment; a session and a setup
script that print their environment do not show it; add it to the allowlist and both do.

**Acceptance Scenarios**:

1. **Given** a daemon whose environment has a variable not on the allowlist, **When** a session or a
   setup script starts, **Then** it does not see that variable.
2. **Given** a variable named in the allowlist, **When** a session or a setup script starts, **Then** it
   sees the daemon's value. The work order carries allowlist names only, never values, so it cannot
   inject a value that bypasses FR-037 to FR-039.
3. **Given** `PATH`, `HOME`, `LANG` and the daemon's per-session variables (task socket, hook URL and
   token, terminal settings), **When** a session starts, **Then** they are present with no allowlist
   entry.
4. **Given** an allowlist entry that is a reserved name of FR-045 (for example `GH_TOKEN`,
   `GIT_SSH_COMMAND`, `GIT_CONFIG_COUNT` or `MICOLD_ORCHESTRATOR_SOCKET`), **When** it is saved, **Then** it is refused with the message "This
   variable is set by the daemon or carries a credential; use the token store or an upstream credential
   instead", and nothing is saved.
5. **Given** an existing install with no allowlist configured, **When** it upgrades (FR-046), **Then**
   its sessions and setup scripts get only the basics, the daemon-set variables and the allowlist
   (empty), and the person sees one notice, once, listing the names of the variables the daemon had that
   are no longer passed on (names only, never values).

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
- **Daemon restart or crash** during work: the daemon sweeps any token file left from that work on
  start, so none is left readable on disk after it recovers.
- **Orchestrator restart**: stored tokens survive; mappings survive; the registry survives.
- **Migration edge cases (FR-024)**: two daemons serving one repository; one daemon with two paths of
  one repository; a token name collision; an interrupted migration that is retried; sessions in
  flight at the moment of migration.
- **Sub-epic E, empty**: no allowlist (only basics and daemon-set variables pass); no upstream credential
  mapped to a project (no relay entry, nothing else changes); an allowlist name absent from the daemon's
  environment (left unset, FR-047).
- **Sub-epic E, failure**: the upstream is unreachable or times out (the agent gets an error naming the
  credential, no retry with another host, no value in the message); the relay's loopback port is taken
  (the daemon picks another or the session starts without that entry and says so, never fails
  silently); the orchestrator cannot deliver the credential (the session does not start with a stale
  one).
- **Sub-epic E, concurrency (Principle II)**: two sessions of one project on one daemon each get their
  own relay token and neither works on the other's upstream; two clients edit one credential or the
  allowlist at once (last write wins, a reader never sees a half-written value); a call in flight when
  the credential is replaced finishes with the old value or fails, never mixes.
- **Sub-epic E, browser differences (Principle VI)**: the credential value field is password-type, not
  kept by autofill or history and cleared after saving; the allowlist editor accepts, trims and
  validates names the same way in Chromium, Firefox and Safari.
- **Sub-epic E, daemon restart**: the daemon sweeps all relay state (held credentials, per-session
  tokens, ports) on start; a per-session token from before the restart is refused (`403`); the
  orchestrator re-sends the work order with fresh tokens, as in the stateless restart case.
- **Stateless daemon restart mid-task**: the daemon, holding no registry and sweeping its token on
  start, loses the work order of a task in flight; the orchestrator notices the lost link, marks the
  task interrupted, and re-sends the work order with a fresh token on reconnect (or tells the user
  which task needs a restart); no token is left on disk.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The orchestrator MUST store any number of GitHub tokens, each with a unique,
  user-chosen name and an optional owner, and list (name, owner, saved), add, replace and remove them
  through the client API.
- **FR-002**: A token's value MUST never be returned to a client, written to a log, put in an error
  text, or passed in a command-line argument or an environment variable visible to other users'
  processes. Residual: while one `gh` call runs, a process of the same OS user can read that child's
  `/proc/<pid>/environ` (research.md D14, Complexity Tracking); no file, log, argument or long-lived
  environment holds a value.
- **FR-003**: Tokens MUST be kept at rest so that only the orchestrator's own user can read them, and
  the web client MUST say so, and who else can read the orchestrator's data, in a security note.
- **FR-004**: Only users with the settings-write permission MAY change the token store, a mapping or any project
  configuration of the registry (FR-023);
  every other user's add, replace, remove, map or edit request MUST be refused `forbidden` and change
  nothing. Listing names, mappings and project configuration (never a value) is open to every signed-in user.
- **FR-005**: A project MUST be mappable to at most one token, or to none, and the client MUST show
  and change the mapping.
- **FR-006**: The orchestrator MUST choose a project's token in this order: the explicit mapping;
  else the token whose declared owner equals the repository's owner (case-insensitive); else none.
  There is no default token. Two tokens with the same owner and no mapping: none is chosen and the
  client shows the ambiguity.
- **FR-007**: For work on a project (session start, add by URL, other git work for it) the
  orchestrator MUST give the daemon that project's token with that work, and no other token.
- **FR-008**: The orchestrator MUST NOT send a token to a daemon that has no work for the project the
  token is mapped to, and a daemon MUST NOT use a token for any project other than the one it was
  handed for.
- **FR-009**: A daemon MUST hold a project's token only for the session or task it was handed for,
  delete it when that session or task ends, and sweep any leftover token on start. It MUST NOT keep
  or reuse it for another project's work.
- **FR-010**: A changed or removed token MUST take effect for the next git command of running work
  within the same bounded delay as the per-daemon token had (the very next command, SC-004 of #2061),
  or the work MUST fail with a message naming the token, not use a stale value.
- **FR-011**: The daemon's git credential helper, a session's git environment and add-by-URL
  clone MUST use the handed token for the project in hand (git with a per-task token, never `gh`),
  and MUST NOT fall back to another project's token. A session's `gh` is a real `gh` shipped in the
  daemon image for sessions only; the `gh` shim MUST give it the session's project token, per task.
  The daemon process itself MUST NOT run `gh`.
- **FR-012**: Outside local mode, the token stored on a daemon by M5d2 MUST be migrated as part of FR-024's single
  migration (one upload over the authenticated link, not a separate step): imported into the
  orchestrator as a named token, mapped to the projects that daemon served, and then removed from the
  daemon. The user MUST be told once. If import fails, the daemon's file stays and the failure is
  reported.
- **FR-013**: For a daemon that announces work-order and task-token capability (FR-025), served by an
  orchestrator with its token store, the per-daemon "GitHub token" block of the web client MUST be
  replaced by the orchestrator-level section and the per-project choice, and the old per-daemon
  requests (`get_github_tokens`, `set_github_tokens`) MUST be refused with reason
  `github_tokens_moved` and a translated message pointing to the orchestrator's GitHub tokens
  section, and change nothing. For a daemon that does not announce both, or an orchestrator with no
  token store, the block and the two requests stay and keep working per daemon (FR-025).
- **FR-014**: All new texts, including errors and the security note, MUST exist in English and Polish.
- **FR-015**: An orchestrator and a daemon of different versions MUST keep working: the side that
  lacks the feature behaves as it did. Lockstep upgrade is not assumed: the chart's sidecar daemons
  share the orchestrator image version, but a daemon on another host connects over the same link and
  can lag or lead. FR-025 defines the behaviour.
- **FR-016**: A token request, hand-over and removal MUST leave an audit record naming the token and
  project, never the value.

- **FR-017**: A daemon MUST be able to report the GitHub tokens it currently holds, as name,
  project and task, never a value; the client MUST show them per daemon. The report lists only tokens
  held now, and only for projects that daemon has work for.
- **FR-018**: The orchestrator MUST do the GitHub reads for the web client itself with the project's
  token: issue list, per-worktree review status (pull request and checks), pull request changes,
  pull request head and a file's diff. The daemon MUST NOT run `gh` or call GitHub's API for them.
- **FR-019**: To create a worktree from an issue, the orchestrator MUST send the daemon a request that
  carries the branch and issue details; the daemon does only git work, with the per-task token.
- **FR-020**: An image smoke test MUST run every external binary the daemon and orchestrator shell out
  to (at least `git` and `gh`, plus any other found by the list test of US7) on the real kind images,
  and fail naming the binary and image when one is missing. A test MUST fail when the code gains a
  `Command::new` of a binary absent from that list.
- **FR-021**: A kind end-to-end test, through the client API with the fake GitHub
  (`MICOLD_LOCAL_FAKES`), MUST cover: a token per project, issue and pull request reads through the
  orchestrator, worktree creation from an issue, and a daemon never receiving another project's
  token. The `scripts/local-stack-kind-live.sh` probe MUST also check that the issue list works on
  the kind stack. Each sub-epic's milestones include the part of this e2e that covers it, and the
  feature is not done until the whole e2e and the image smoke test (FR-020) pass.
- **FR-022**: The change MUST record why the existing tests missed the missing `gh` (see
  *Why existing tests missed it*).
- **FR-023**: The orchestrator MUST own all project configuration: for each project its identity
  (forge, owner, repository), repository URL, default branch, token mapping (FR-005), git identity
  (author name and email), daemon placement, and the Jira settings that the daemon keeps
  per project today. For a task on a project the orchestrator MUST send the daemon a work order with
  everything needed to create the worktree and run the task in it (repository URL, base branch,
  branch name, issue details, git identity, the project's Jira settings, the per-task
  token). Outside local mode the daemon MUST be stateless: it keeps no project registry, no
  `projects.json` and no per-project settings, and acts only on work orders. Local mode without an
  orchestrator keeps the daemon's own files (Constitution IV).
  _(#2309: a daemon outside local mode now keeps a per-session record file on its own volume; the
  project registry, `projects.json` and per-project settings stay off it. See `specs/2309-state-survives-pod-loss/spec.md`.)_
- **FR-024**: On the first connection of an upgraded pair the daemon MUST upload, in one migration
  message over the authenticated link, its projects (`projects.json`: path, name, repository from its
  git remote), their per-project Jira settings, and its M5d2 token (FR-012). The
  orchestrator imports all of it into its registry (the token named, mapped to those projects), and
  only after it confirms does the daemon remove `projects.json`, the per-project settings and the
  token file (outside local mode). No project, session or setting is lost; if import fails the
  daemon's files stay and the failure is reported. The migration MUST be idempotent and resumable:
  each daemon's upload carries a migration id, the orchestrator imports a project at most once, and a
  retry after an interruption (either side down, link cut) finishes the rest and never duplicates; the
  daemon removes its files only after the final confirmation. Two projects are the same when their
  identity (forge, owner, repository) matches: two daemons serving the same repository yield one
  registry entry with both daemons as placements, and a token name already taken is kept
  unchanged when its value is equal and otherwise imported under a unique name
  (`<name>-<daemon>`), the user told. One daemon with two paths of the same repository yields one
  entry and keeps both paths as that daemon's worktrees of it. Sessions running during the migration
  continue on the old files until the confirmation; the daemon then adopts the registry's data
  without ending them.
- **FR-025**: The daemon MUST announce in its hello whether it supports work orders and per-task
  tokens, and the orchestrator MUST announce whether it supports migration; the orchestrator MUST
  know each daemon's capability from its hello (the mechanism is left to the plan). Older daemon
  with an upgraded orchestrator: the orchestrator keeps projecting that daemon's projects, starts
  its work the old way with no token handed over and no migration, answers reads itself, and the
  client shows that per-project tokens need a newer daemon. Upgraded daemon with an older
  orchestrator: the daemon keeps its own files and per-daemon behaviour and uploads nothing. The
  per-daemon token block and the two per-daemon requests (FR-013) stay, and work, for a daemon that
  cannot take a hand-over; they are retired only for a daemon that announces the capability.
- **FR-026**: The client MUST let a user view and edit, per project in the orchestrator, the
  repository URL, default branch, git identity, token mapping, daemon placement, and the Jira
  settings; edits are subject to FR-004 and reach a daemon in its next work order (FR-023).
  *Amended in M8 (review B F2, drift-M8.md):* FR-023, FR-026, US8 and SC-010 named "review
  settings" too, but the daemon holds no per-project review settings (its `settings.json` keeps
  only the Jira connections, Jira base URLs and setup commands; review options are client-wide),
  so there is nothing to move: the project settings are the Jira settings. Owner to confirm.

#### Sub-epic D: remote daemons with resource limits

- **FR-027**: An Owner MUST be able to create a one-time pairing link that bundles the orchestrator's
  public URL, the fingerprint of its CA and a one-time enrollment token (#1729), with an expiry;
  #1729's enrollment-token dialog shows the link, a one-line install command and the expiry, and its
  list shows which daemon used each token.
- **FR-028**: The install command MUST, on a Linux host or VM with systemd (x86_64 and aarch64), fetch
  the daemon binary of a version the orchestrator accepts, verify its checksum, enrol with the bundled
  token against the pinned CA, install and start a service (as root a system unit; as a non-root
  user a `systemd --user` unit with lingering enabled), and fail without a running service on any
  error, naming it. A container daemon MUST be pairable by passing the same link to its image.
- **FR-029**: A paired remote daemon MUST link over TLS WebSocket (#1730), hold no GitHub token or user
  credential at rest, and receive work only as work orders (FR-007, FR-009).
- **FR-030**: Pairing links MUST be single use, expire (default 30 minutes, at most 24 hours), be
  revocable through #1729's revoke and audited by #1729's enrollment events, without the token.
  A link is a rendering of a #1729 enrollment token, not a separate record.
- **FR-031**: Starting a session or creating a worktree MUST accept an optional daemon; the client MUST
  offer the project's placements with online state and "automatic" (D9). A chosen daemon that is
  offline or not a placement MUST be refused naming it, never replaced.
- **FR-032**: A session MUST carry optional limits: CPU (millicores), memory (MiB), writable storage
  (MiB) and processes (count). Each unset field takes the project's default, else the daemon's
  default, else none. Projects and daemons MUST store these defaults in the registry.
- **FR-033**: A daemon MUST enforce a session's CPU, memory and process limits with a cgroup v2 group
  per session (a delegated subtree; container and kube daemons only where the runtime gives a
  read-write cgroupfs, see Assumptions), holding every process of the session. Writable storage MUST
  be measured over the session's worktree and scratch directories and the session paused when over.
- **FR-034**: A daemon MUST announce which session limits it can enforce (capability
  `session-limits/1` with a per-limit list); the orchestrator MUST refuse before dispatch a session
  whose limit is not enforceable there (`limit_unsupported`) or exceeds the daemon's own limit
  (`limit_exceeds_daemon`).
- **FR-035**: A daemon MUST report per session the usage against each limit and each limit hit (kind,
  time); the client MUST show both on the session, and a hit MUST raise an attention item.
- **FR-036**: Every new user text in sub-epic D MUST have `en` and `pl` keys (SC-006 rule).

#### Sub-epic E: credential relay for MCP tools and environment allowlist

- **FR-037**: The orchestrator MUST store any number of upstream credentials for MCP or HTTP servers,
  each with a unique name, the upstream URL, the auth kind and a value (write-only, like FR-001 to
  FR-004: never returned, logged or placed in an argument; owner-only at rest; only settings-write users
  change them). A project MUST be mappable to zero or more of them. The choice is explicit; there is no
  matching by owner.
- **FR-038**: The credential's auth kind MUST be one of the kinds the product supports for a relay.
  In scope first: a static header or API key (jaro, 2026-12-05); an OAuth access token with refresh by
  the orchestrator is a later addition.
- **FR-039**: For a session of a project, the work order (FR-023) MUST carry the project's upstream
  credentials as handed tokens (FR-007 to FR-009 rules: only for that work, held in daemon memory per
  task, ended with the task, swept on start). The daemon MUST NOT receive an upstream credential for a
  project it has no work for.
- **FR-040**: The daemon MUST run a relay on loopback that serves, per session and per upstream, a
  localhost address and a per-session token. The MCP configuration the daemon itself writes for the
  session (the binding from `micold_core::mcp::binding::plan` plus the relay entries) MUST contain only
  that address and token. MCP servers a person configured in their own CLI settings are not policed. The relay covers HTTP and
  streamable-HTTP upstream servers only (jaro, 2026-12-05); stdio servers are out of scope.
- **FR-041**: On each call the daemon MUST check the per-session token (a mismatch is a bare `403` that
  reveals nothing, as the hook receiver does today), add the real header or token, forward the call to the
  upstream URL of that credential only, and return the reply. It MUST NOT forward to any other host,
  follow a redirect to another host with the credential, or log a value.
- **FR-042**: A replaced or removed credential MUST take effect on the next call (FR-010 rules): the
  orchestrator sends the update or revoke over the existing link; a call after revoke fails naming the
  credential, never uses a stale value. An upstream `401` is reported against the credential's name.
- **FR-043**: The relay MUST work only for a daemon that announces the capability (`mcp-relay/1`, FR-025
  rules). An older daemon with an upgraded orchestrator gets no upstream credential and the client says
  per-project upstream credentials need a newer daemon; an upgraded daemon with an older orchestrator has
  no relay entries. Handing over, use and removal leave an audit record naming the credential and project,
  never the value (FR-016). *M16 deferred, see `drift-M16.md`: the `upstream.used` audit row, `HeldTokens.kind` and the `RelayUnavailable` session notice are not built.*
- **FR-044**: A session (every provider, terminal and structured) and a worktree setup script MUST be
  started with an explicit environment: the basics (`PATH`, `HOME`, `LANG` and the locale, `USER`,
  `SHELL`, `TERM`, `TMPDIR`, `TZ`), the variables the daemon sets for that session itself, and the
  variables named in the allowlist. The daemon's other environment, including variables exported by its
  start script (#1533), MUST NOT be passed on.
- **FR-045**: The allowlist MUST be configured and shown in the client. The allowlist is per
  project (in the registry, FR-023) with a daemon-wide default, carried in the work order (jaro,
  2026-12-05). The work order
  carries allowlist names only, never values; the daemon reads each value from its own environment. The
  daemon refuses, on save and again when applying a work order, one list of reserved names: every name
  the daemon config already reserves (`is_reserved` in `micold-core` `daemon_config/validate.rs`:
  `RESERVED_NAMES`, including `GIT_SSH_COMMAND`, `GH_HOST`, `TERM`, `COLORTERM`, `CLAUDE_CONFIG_DIR`,
  `CODEX_HOME`, `COPILOT_HOME`, `XDG_DATA_HOME`, `PATH` and `HOME`, plus every name starting with
  `GIT_CONFIG_` or `MICOLD_`), plus `GH_TOKEN`, `GITHUB_TOKEN`, `GIT_ASKPASS` and `GIT_TERMINAL_PROMPT`.
  This covers every variable the daemon sets for a session (gh shim, git credential helper wiring,
  orchestrator socket). Basics such as `PATH` and `HOME` are always passed (US13-3), so an entry naming
  one is refused like any other reserved name rather than accepted as a no-op. The message shown is
  "This variable is set by the daemon or carries a credential; use the token store or an upstream
  credential instead".
- **FR-046**: The new rule MUST apply identically to a session started in local mode without an
  orchestrator (Constitution IV), from the daemon's own configuration. For an install
  with no allowlist configured, an upgrade MUST pass the basics only (plus daemon-set variables) and MUST
  show one notice, once, listing the names (never values) of the variables the daemon had that are no
  longer passed on, with how to allowlist them. It MUST NOT silently drop a variable without that notice.
- **FR-047**: A variable named in the allowlist but absent from the daemon's environment MUST be left
  unset, not set empty. A session MUST show which names it received (never values) so a person can see
  why a tool lacks a variable.
- **FR-048**: Every new user text in sub-epic E MUST have `en` and `pl` keys (SC-006 rule).


### Key Entities

- **Token**: name, value (write-only), optional owner (for matching), created time.
- **Project (registry entry)**: identity, repository URL, default branch, git identity, token name or none, daemon placement (which daemons may run it), Jira settings.
- **Work order**: what the orchestrator sends a daemon for one task: repository URL, base branch, branch, issue details, git identity, Jira settings and the per-task token.
- **Project mapping** (part of the registry entry): project identity (forge, owner, repository) to a token name or none.
- **Hand-over**: a token delivered to one daemon for one session or task of a project; it ends with it.
- **Upstream credential** (sub-epic E): unique name, upstream URL, auth kind, value (write-only), and the
  projects it is mapped to (zero or more).
- **Per-session relay token** (sub-epic E): a secret the daemon issues for one session and one upstream;
  it lives only in that session's MCP configuration and dies with the session or a daemon restart.
- **Allowlist entry** (sub-epic E): one environment variable name, in a project's list or the daemon-wide
  default; never a value.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A user can store a second token and map a project to it in under one minute without a
  daemon connected.
- **SC-002**: In a test with N projects on one daemon, 100% of git credential answers use the token
  of the project in hand, and 0 answers use another project's token.
- **SC-003**: A search of every client reply, daemon and orchestrator log and process argument list in
  the end-to-end tests finds 0 occurrences of a token value.
- **SC-004**: A daemon that has finished work for a project exposes 0 readable copies of its token.
- **SC-005**: After upgrade, 100% of pre-existing per-daemon tokens are imported, mapped and removed
  from the daemon (FR-012), with the user told.
- **SC-006**: Every new string has an English and a Polish text; a missing one fails a test.
- **SC-007**: The report of FR-017 matches the daemon's real holdings in 100% of tests and contains 0 values.
- **SC-008**: On the kind stack the issue list, review status and pull request reads succeed with no
  `gh` in the daemon image's path for them, and the daemon log has 0 `gh: command not found`.
- **SC-009**: The image smoke test fails in CI when any listed binary is removed from its image.
- **SC-010**: After migration, 100% of pre-existing projects and their Jira settings are
  present in the registry with unchanged values, and 0 of them are lost or duplicated, also after an
  interrupted and retried migration.
- **SC-011**: A daemon outside local mode holds 0 project or settings files after migration; local
  mode keeps its own.
- **SC-012**: An older daemon with an upgraded orchestrator (and the reverse) completes a session
  start with the older side's behaviour and no error, in the version-pair tests.

- **SC-013**: From creating a pairing link to the remote daemon showing online takes one command on the
  remote machine and under 2 minutes on the e2e runner; a reused link is refused 100% of the time.
- **SC-014**: A session with a memory limit of L cannot hold more than L resident (the e2e's
  allocation test is killed at L) and its hit is shown; a neighbouring session is not killed.
- **SC-015**: A session with a process limit of N cannot exceed N tasks; the limit hit is shown.
- **SC-016**: A session started with an unenforceable limit (e.g. memory on a daemon whose cgroupfs
  is read-only) never starts any process; the refusal names
  the limit and the daemon.
- **SC-017**: The e2e on kind plus a second "remote" daemon passes: pairing, a session on the chosen
  remote daemon with a token-handed clone (FR-008), memory and process hits, and refusal.

- **SC-018**: In the e2e, a session using a relayed upstream gets 100% of its allowed calls through with
  the real header added, and a search of its environment, MCP configuration, command lines, logs and
  transcript finds 0 occurrences of the upstream value (extends SC-003).
- **SC-019**: A per-session relay token presented for another session or after its end is refused `403`
  100% of the time and the upstream receives 0 requests.
- **SC-020**: A daemon variable not on the allowlist appears in 0 sessions and 0 setup scripts in the
  tests; every allowlisted name appears; the basics and per-session variables are never lost.

## Out of Scope

- Tokens for forges other than GitHub, and the Jira token (stays per daemon; only the per-project
  Jira settings move to the registry, FR-023).
- GitHub App or OAuth flows, token creation or scope checking on GitHub, token rotation.
- Hardware-backed or external secret stores (a vault).
- `KubeSettings.github_tokens`: dead since the desktop app's removal (#2048); deleting the field is a
  separate chore.
- Per-user tokens (each person's own token); tokens are shared by the orchestrator's users.

- Sub-epic D: Windows and macOS remote hosts; GPU limits; network bandwidth limits; hard filesystem
  quotas (storage is measured and the session paused, not blocked by the filesystem); a daemon running
  each session as a separate Pod or VM; automatic scaling of remote machines.
- Sub-epic E: the credential relay requires an orchestrator (local mode, Constitution IV, has no
  upstream credential store and no relay entries; the env allowlist still applies there, FR-046); MCP
  servers a person configured in their own CLI settings (FR-040); the child-to-parent agent contract and stored decision gates (agent tree design); OAuth
  flows that need a person to log in (the orchestrator stores and refreshes tokens, it does not run a
  consent screen) unless FR-038 widens this; relaying any protocol other than HTTP-based MCP and plain HTTP
  upstreams; per-user upstream credentials; hardware-backed or external secret stores.

## Assumptions

- The orchestrator already knows which daemon runs which project and a project's repository URL, so
  it can compute the project identity.
- The orchestrator runs as an opt-in network deployment (Constitution IV); local mode without an
  orchestrator keeps the existing local token behaviour.
- The orchestrator's store is on its own machine, so putting tokens there is a choice of who holds
  them, not a new off-device transmission; the daemon link is already authenticated.

- Sub-epic D: whole-daemon CPU, memory, process and storage limits already exist
  (`crates/micold-core/src/daemon_resources.rs`, `docs/user-guide/sandboxed-daemon.md`). Enrollment
  tokens, CA and certificate renewal come from #1729, the TLS WebSocket link from #1730; D builds on
  both and does not re-plan them.
- Sub-epic D: a host or VM daemon runs under a systemd unit with `Delegate=cpu memory pids` (system
  unit as root; `systemd --user` unit otherwise, where the user manager may delegate only `memory
  pids`, so `cpu` can be missing). Container runtimes do NOT give a writable cgroup by default:
  Docker needs `--cgroupns=private` plus a read-write cgroup mount (or `--privileged`); Podman gives
  one only in systemd mode (`--systemd=always`); Kubernetes mounts `/sys/fs/cgroup` read-only and the
  kubelet delegates nothing, so per-session limits on kube daemons are off by default and need the
  opt-in chart value `daemon.sessionLimits.enabled` (a securityContext allowing a read-write
  cgroupfs). Wherever cgroupfs is read-only the probe announces no cgroup limit.

- Sub-epic E: today a session's MCP configuration is the per-session binding file written by
  `micold_core::mcp::binding::plan`, which holds the daemon's own loopback server and a per-session
  bearer credential (feature 034, `crates/micold-daemon/src/mcp`); any upstream MCP server a person
  configured in their own CLI settings holds its secret itself, in the CLI's configuration or the
  environment. The hook receiver (`hooks.rs`) already uses the same loopback plus per-session bearer
  pattern the relay reuses.
- Sub-epic E: the work order (FR-023), per-task holding and lease (FR-009), the per-task socket and the
  capability announcement (FR-025) come from sub-epics B and D (M5a, M5b) and E builds on them. The
  token store pattern (FR-001 to FR-004) is reused for upstream credentials rather than re-planned.

## Why existing tests missed it

To be confirmed against the test layout while planning, then recorded here and in the plan. Likely
causes: unit and integration tests run on the host, where `gh` is installed, so a missing `gh` in the
image never shows; the fake GitHub (`MICOLD_LOCAL_FAKES`) replaces the `gh` call path, so the shell-out
is never executed; the kind e2e of #2120 did not call the issue-list API. The smoke test (US7) and the
e2e (FR-021) close each gap.

Sub-epic E, current behaviour (found in the crates, #2175): no daemon spawn clears the environment. A
session's command is built with `apply_env_hygiene` (`crates/micold-daemon/src/supervisor.rs`), which
only edits the inherited environment (strips another terminal's identity variables, removes
`MICOLD_DATA_DIR`, adjusts `LANG` and git settings) and then adds the session's own variables, so every
other variable of the daemon, including anything its start script exported (#1533), reaches the agent;
no `env_clear` exists outside a test fake. The worktree setup run (`setup.rs`, a shell started by the
daemon) inherits the daemon environment the same way. Existing tests check what is added or stripped,
never that an unrelated variable is absent, and the sandbox suite runs without a secret in the daemon's
environment, so the leak never showed. The new e2e puts a probe variable in the daemon's environment and
a fake upstream that needs a header, and checks both (SC-018, SC-020).

## Where projects live today, and fit

Today the daemon owns projects: `projects.json` (single writer `Catalog`, `crates/micold-daemon/src/catalog.rs`)
keyed by a filesystem path, with per-project Jira settings in `settings.json`. The
orchestrator keeps only a projection (`projects` table in `orchestrator/db/registry.rs`: id, daemon,
name, clone state) fed by the daemon's lists. The widened model reverses the direction of ownership:
the registry becomes authoritative in the orchestrator and the daemon, stateless outside local mode,
receives work orders.
Decisions Q1, Q2 and Q4 hold unchanged. Q3 changes: "map to the projects that daemon served"
becomes FR-024 (migrate the daemon's projects and their token into the registry). Local mode without
an orchestrator keeps the daemon's own `projects.json` (Constitution IV); outside local mode it is retired (Q5).

## Milestone sizing

Q5 puts the whole ownership move, the e2e and the smoke test in this feature: eleven milestones (M5 is cut into M5a and M5b), so three
sub-epics, each its own GitHub issue under #2126 with three or four milestones and its e2e inside. The
order is fixed (A, then B, then C); each sub-epic ships working software.

**Sub-epic A, tokens and reads (3 milestones)**
- M1 token store, API, web section next to the existing per-daemon block, permissions, the compatible protocol range of D13 without a bump, and the mapping stored and chosen on the server (no client control yet) (US1, FR-004). The per-daemon token, its requests and its block stay and keep working: they are retired only in M6, after hand-over (M5b) and migration exist, so no milestone leaves a user without a working token path. Until M5b a mapped token serves the orchestrator's own reads (M2).
- M2 GitHub reads in the orchestrator: issue list, review status, pull request changes, head, file diff (US6 reads, FR-018).
- M3 e2e of A on kind with the fake GitHub (tokens, mapping, reads, no secret in logs) and the image smoke test with its `Command::new` list test (US7, FR-020, FR-022).

**Sub-epic B, registry and work orders (5 milestones: M4, M5a, M5b, M6, M7)**
- M4 orchestrator project registry (identity, URL, branch, git identity, mapping, placement); the mapping of M1 moves into it, and the client gets the mapping control (US3, FR-005, SC-001, FR-023 part).
- M5a work orders: work order, capability announcement of FR-025, the old-daemon path (work started the old way), worktree creation from an issue (US2, FR-007, FR-019).
- M5b per-task hand-over: git credential helper, session git environment, `gh` shim, lease, sweep on start (US2, FR-008 to FR-011, SC-002 to SC-004).
- M6 migration of daemon projects, settings and token (idempotent, resumable, dedupe by identity), in two steps (step 1 here: projects and token, only the token file is deleted; step 2 in M8: Jira settings; `projects.json` and settings are deleted only in M9), then retirement of the per-daemon token block and requests, only for a daemon that announces work-order and task-token capability (`github_tokens_moved` refusal, FR-013); an older daemon keeps both, daemon token list (US4, US5, FR-012, FR-013, FR-017, FR-024, FR-025).
- M7 e2e of B on kind: token per project, worktree from an issue, a daemon never receiving another project's token, migration (including two daemons on one repository, interruption and retry, sessions in flight), old and new version pairs both ways (FR-015, FR-025, SC-012).

**Sub-epic C, stateless daemon (3 milestones)**
- M8 Jira settings move to the registry and ride in the work order; the client view and edit of every project setting (US8, FR-023, FR-026, settings).
- M9 daemon stateless outside local mode: no `projects.json`, no per-project settings; restart mid-task re-sends the work order; local mode unchanged (US8-4, FR-023, SC-011, Constitution IV).
- M10 final e2e on kind (the full FR-021 list, `local-stack-kind-live.sh` issue-list probe) and the smoke test on the release images; the feature is done when this passes.
- Sub-epic D (after #1729 and #1730 merge; independent of A to C except for work orders, M5a):
- M11 pairing link and installer: pairing records, client section, install script, container image
  entry, audit (US9, FR-027 to FR-030, SC-013).
- M12 daemon choice and per-session limits model: daemon picker, limits in registry, order and form,
  capability and refusals (US10, US11-1, -5, -6, FR-031, FR-032, FR-034, FR-036).
- M13 enforcement and reporting: cgroup v2 per session, storage check and pause, usage and hits,
  attention item (US11-2 to -4, FR-033, FR-035, SC-014 to SC-016).
- M14 e2e on kind plus a remote daemon (SC-013, SC-017).
- Sub-epic E (#2175, after M5a and M5b; independent of D):
- M15 environment allowlist: explicit environment for sessions and setup scripts, allowlist in the
  registry and work order, client control, upgrade notice (US13, FR-044 to FR-048, SC-020).
- M16 credential relay: upstream credential store and mapping, work-order hand-over, loopback relay with
  per-session token, capability, audit (US12, FR-037 to FR-043, SC-019).
- M17 e2e on kind with a fake upstream MCP server and a probe variable (SC-018 to SC-020).
