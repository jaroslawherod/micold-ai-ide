# Feature Specification: Per-project issue tracker

**Feature Branch**: `feat/2341_make-jira-and-github-issues-integration-a`

**Created**: 2026-12-10

**Status**: Draft

**Input**: User description: "Make Jira and GitHub issues integration a per-project setting (issue #2341). The Jira and GitHub issues integration is configured at the daemon or global level. It should be a per-project setting. Expected: each project has its own issue tracker configuration (Jira, GitHub issues, or none), including connection details such as site, repository and credentials reference; projects do not inherit or share the integration from the daemon or global settings, so different projects can use different trackers or accounts; the settings UI exposes the integration under project settings, not global or daemon settings; existing global or daemon-level configuration is migrated to the project(s) it applies to, or handled with a clear fallback, so current setups keep working. Acceptance: configuring the integration in one project does not affect another project, and no daemon-level or global setting is needed to use it."

## Context

Today the issue tracker integration is split between two levels:

- **Daemon level**: each daemon has a *GitHub issues* switch (on by default) and a *Jira* switch (off
  by default), shown under *Integrations* in the web client's settings. The Jira API token of each
  project is pasted there too, and saved on that daemon's machine, so a project placed on two
  daemons needs its token saved twice. A switch turns the tracker on or off for every project of
  that daemon at once.
- **Project level**: the orchestrator's project registry already holds each project's Jira
  connection (Jira site, project key, account email) and Jira link base URL, and each project's
  GitHub token mapping (a named orchestrator token, or the token of the repository's owner).

The GitHub issues read for a project always come from the repository of the project's GitHub remote.
A project cannot choose another repository, and cannot turn GitHub issues off without turning them
off for every project of its daemon.

This feature makes the choice of tracker, its connection and its credential a setting of the
project alone, and removes the daemon-level switches and token entry it replaces.

## Clarifications

### Session 2026-12-10

- Q: Once a project's Jira API token is entered, does the orchestrator keep it and hand it to a
  daemon only with the work that needs it, or copy it to every daemon the project is placed on? → A:
  The orchestrator keeps it and hands it over per piece of work, as it does named GitHub tokens; no
  daemon stores it. _(agent-resolved: docs/user-guide/daemon-configuration.md#tokens-a-daemon-is-handed,
  #a-stateless-daemon-and-what-a-restart-does: with an orchestrator, tokens belong to the
  orchestrator and a linked daemon keeps nothing of its own)_
- Q: Does a daemon with no orchestrator link need a per-project tracker setting of its own? → A: No.
  A daemon in local mode keeps its own settings and today's switches and Jira tokens; FR-008 and US3
  apply to daemons linked to an orchestrator. _(agent-resolved:
  docs/user-guide/daemon-configuration.md#a-stateless-daemon-and-what-a-restart-does (local mode
  keeps its files); spec.md#assumptions (the web client, which reaches daemons only through the
  orchestrator, is the only settings UI updated))_
- Q: Must a project be able to use GitHub issues and Jira at the same time, as a daemon with both
  switches on allows today? → A: No. Exactly one tracker per project: *GitHub issues*, *Jira* or
  *None*. A project that had both migrates to *Jira*, and its card shows a one-time notice that
  GitHub issues were turned off. _(decided by user)_
- Q: Does a worktree made from an issue of a tracker its project no longer uses keep a live issue
  status? → A: No. It keeps its issue link and the last status read; that tracker is not read again
  for the project. _(agent-resolved: spec.md#functional-requirements FR-010, US1 scenario 1)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Choose a project's issue tracker in its settings (Priority: P1)

A user opens a project's card in the web client's settings and, in a new *Issue tracker* group,
picks *GitHub issues*, *Jira* or *None*, fills in the connection details for that choice and saves.
From then on, creating a worktree in that project offers issues from that tracker only, on any
daemon the project is placed on, without any daemon-level switch.

**Why this priority**: it is the feature: the tracker becomes a property of the project.

**Independent Test**: with two projects on the same daemon, set project A to *Jira* and project B to
*GitHub issues*; open *New worktree* in each and confirm A offers only Jira tickets and B only
GitHub issues.

**Acceptance Scenarios**:

1. **Given** a project set to *None*, **When** the user opens *New worktree* in it, **Then** neither
   *From a GitHub issue* nor *From a Jira ticket* is offered, and no request is made to GitHub
   issues or Jira for that project.
2. **Given** a project set to *GitHub issues* with no repository entered, **When** the user opens
   *From a GitHub issue*, **Then** the open issues of the repository of the project's GitHub remote
   are listed, read with the GitHub token the project uses.
3. **Given** a project set to *GitHub issues* with a repository `owner/name` entered, **When** the
   user opens *From a GitHub issue*, **Then** the open issues of `owner/name` are listed, and a
   worktree created from one is named and linked from that issue.
4. **Given** a project set to *Jira* with a site, project key, account email and saved API token,
   **When** the user opens *From a Jira ticket*, **Then** the open tickets of that Jira project are
   listed.
5. **Given** two projects on one daemon, **When** the user changes the tracker, connection or
   credential of one, **Then** the other's tracker, connection, credential and issue lists are
   unchanged.
6. **Given** a project placed on two daemons, **When** the user saves its tracker settings once,
   **Then** both daemons use the same tracker and credential for that project, with nothing entered
   on either daemon.

---

### User Story 2 - Existing setups keep working after the upgrade (Priority: P1)

A user who has used GitHub issues or Jira through the daemon switches upgrades. Each of their
projects comes up with the tracker it had in practice, no connection or token they saved is lost,
and a project that loses a tracker (FR-012) says so.

**Why this priority**: without it the upgrade silently turns off issue lists users rely on.

**Independent Test**: start from a daemon with Jira on, a project with a Jira connection and saved
token, and GitHub issues on; upgrade; confirm the project's settings show *Jira* with the same
connection, and that *From a Jira ticket* lists the same tickets as before.

**Acceptance Scenarios**:

1. **Given** a daemon with *Jira* on and a project with a Jira connection, **When** the upgrade
   migrates its settings, **Then** that project's tracker is *Jira* with the same site, project key,
   account email and link base URL, and its Jira API token is carried over as the project's Jira
   credential.
2. **Given** a daemon with *GitHub issues* on and a project with a GitHub remote and no Jira tracker
   from scenario 1, **When** the upgrade migrates, **Then** that project's tracker is *GitHub issues*
   with no repository override.
3. **Given** a daemon with *GitHub issues* off and *Jira* off (or a project with no GitHub remote
   and no Jira connection), **When** the upgrade migrates, **Then** that project's tracker is *None*.
4. **Given** a project whose tracker the user has already set, **When** a daemon placing it links
   and migrates, **Then** the project's setting is kept, not replaced by the daemon's.
5. **Given** the migration has run, **When** it runs again (a cut link, a restart), **Then** nothing
   changes and nothing is imported twice.
6. **Given** a project placed on two daemons whose switches differ, **When** both migrate, in either
   order, **Then** the project ends with the same tracker setting (FR-012 looks at every placing
   daemon, not the first to link).
7. **Given** a project placed on daemon A with no Jira token saved and daemon B with one saved,
   **When** A migrates before B, **Then** the project still ends with B's token as its Jira
   credential, and B keeps its token until the project holds it.
8. **Given** a daemon with both switches on and a project with a Jira connection and a GitHub
   remote, **When** the upgrade migrates, **Then** its tracker is *Jira*, and its project card shows
   once that GitHub issues were turned off for it by the upgrade and can be chosen instead.

---

### User Story 3 - No tracker setting left at daemon level (Priority: P2)

A user looking for where to set up Jira or GitHub issues finds it only under the project. The
*Integrations* group of a daemon linked to an orchestrator no longer has *GitHub issues* or *Jira*
switches or Jira token fields (a daemon in local mode keeps them: see *Edge Cases*).

**Why this priority**: two places to set the same thing is the confusion the issue reports; it
matters once US1 and US2 work.

**Independent Test**: open Settings, confirm *Integrations* has no GitHub issues switch, no Jira
switch and no Jira token field, and that each project card has an *Issue tracker* group.

**Acceptance Scenarios**:

1. **Given** the upgraded web client, **When** the user opens Settings, **Then** the tracker choice,
   its connection details and its credential appear only in each project's *Issue tracker* group.
2. **Given** a project's *Jira* connection fields that today sit in its *Jira* group, **When** the
   user opens the project's card, **Then** they are in the *Issue tracker* group, shown only while
   *Jira* is chosen.
3. **Given** a session's agent creating a worktree from an issue through the daemon's MCP tools,
   **When** the project's tracker is *None* or a different tracker, **Then** the tool refuses with a
   reason naming the project's tracker setting, not a daemon switch.

---

### Edge Cases

- A project set to *GitHub issues* with no GitHub remote and no repository entered: the issue picker
  says the project has no GitHub repository to read and points to the *Issue tracker* group.
- A project set to *Jira* with an incomplete connection or no saved API token: the picker says which
  part is missing (as today: no connection, no token), naming the project setting.
- Switching a project from *Jira* to *GitHub issues* or *None* keeps its Jira connection and
  credential stored (hidden), so switching back does not need them typed again; deleting the project
  removes them, as other project credentials are removed today.
- Existing worktrees made from issues of the previous tracker keep their issue link and the last
  status read; that tracker is not read again for the project (FR-010). Only new worktrees use the
  new choice.
- A repository entered as a URL, `owner/name`, or with trailing `.git`: accepted as one repository;
  anything else is refused with the reason, and nothing is saved.
- A daemon older than this feature, linked to an upgraded orchestrator, keeps using its own switches
  and Jira tokens until it is upgraded; the project's settings page says the daemon is too old to
  follow the project's tracker setting.
- A daemon not linked to any orchestrator (local mode) has no project registry: it keeps today's
  behavior, its own *GitHub issues* and *Jira* switches and its own Jira tokens. FR-008 and US3 apply
  to daemons linked to an orchestrator only; when a local-mode daemon later links, FR-012 migrates
  its settings as for any other daemon.
- A project set to *GitHub issues* whose token cannot read the repository entered (another owner, no
  access): the picker says the token has no access to that repository, naming the project's token
  mapping and repository as the settings to fix.
- Two windows save the tracker settings of two different projects at the same time: both saves are
  kept. Two windows save the same project's tracker settings: the later save wins whole (no mix of
  the two), and the other window shows the saved values at its next reload of the project list.
- A worktree being created from an issue while its project's tracker is changed: the creation that
  already started finishes with the issue it picked; the next dialog follows the new setting.
- The *Issue tracker* group works the same in every browser the web client supports and on a narrow
  (phone) screen, where its fields stack in one column; the choice is reachable by keyboard and
  named for a screen reader.
- An empty or whitespace-only field is treated as not entered; a *Jira* choice saved with an empty
  site, key or email is refused with the missing field named.
- A project whose saved Jira token is refused by Jira: the picker says the token was refused, as
  today, and the project's *Issue tracker* group offers to replace it.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Each project MUST have an issue tracker setting with exactly one of the values
  *GitHub issues*, *Jira* or *None*; a project cannot use GitHub issues and Jira at the same time.
- **FR-002**: A project's tracker setting, connection details and credential reference MUST be stored
  with the project, held once for the project whatever number of daemons it is placed on, and MUST
  NOT be read from any daemon-level or global setting.
- **FR-003**: For *GitHub issues*, the project MUST allow an optional repository (`owner/name` on the
  same GitHub host as the project's remote); empty means the repository of the project's GitHub
  remote. Issues MUST be read with the project's mapped named token when it has one; otherwise with
  the token declared for the owner of the repository read (the entered repository's owner, or the
  remote's), by today's owner rule.
- **FR-004**: For *Jira*, the project MUST hold the Jira site, project key, account email and link
  base URL (the fields the project's *Jira* group holds today) and a Jira API token as the project's
  credential.
- **FR-005**: The Jira API token MUST be entered once per project and be usable on every daemon the
  project is placed on, without entering it on a daemon. The orchestrator MUST keep the token and hand
  it to a daemon only for the work of that project that needs it, as it does named GitHub tokens; a
  linked daemon MUST NOT write it to disk.
- **FR-006**: A credential MUST be write-only in the UI: once saved the field is cleared, and the page
  shows only whether one is saved, never its value. It MUST never be written to a log.
- **FR-007**: The web client's settings MUST show an *Issue tracker* group in each project's card,
  with the tracker choice and the fields of the chosen tracker, and a save button for the group.
  A refused save MUST show the reason in that group and store nothing.
- **FR-008**: The web client's settings MUST NOT show a *GitHub issues* switch, a *Jira* switch or
  Jira token fields at daemon level for a daemon linked to an orchestrator (a daemon in local mode
  keeps them: see *Edge Cases*). The *Pull request status* switch and the *Branch type from issue
  label* mapping are not part of this feature and stay where they are.
- **FR-009**: The *New worktree* dialog MUST offer *From a GitHub issue* only for a project set to
  *GitHub issues*, and *From a Jira ticket* only for a project set to *Jira*.
- **FR-010**: The daemon's MCP worktree tools, issue lists, issue status reads and any other reader
  of issues MUST follow the project's tracker setting, and MUST NOT read a tracker the project has
  not chosen.
- **FR-011**: When a tracker cannot be read, the reason shown MUST name the project setting to fix
  (no tracker chosen, no repository, incomplete connection, no credential) instead of a daemon switch.
- **FR-012**: On upgrade, each project with no tracker setting yet MUST get one from the daemon
  settings of every daemon placing it, whatever order they link in: *Jira* when any of them had Jira
  on and the project had a Jira connection; *GitHub issues* when any of them had GitHub issues on and
  the project has a GitHub remote; *Jira* when both hold, with a one-time notice on the project's
  card that GitHub issues were turned off by the upgrade; *None* when neither holds. A setting the
  migration chose MAY be changed by a daemon that migrates later by this same rule, applied to what
  every placing daemon has reported so far (so *None* may become *GitHub issues* or *Jira*, and
  *GitHub issues* may become *Jira* with the notice); a setting the user saved is never changed by the migration. The Jira connection
  and link base URL MUST be carried over unchanged. When the project holds no Jira API token, the
  token saved on any placing daemon MUST become the project's Jira credential.
- **FR-013**: The migration MUST be idempotent and resumable: a cut link or a restart retries it, and
  nothing is imported twice. A daemon MUST go on holding its own Jira API token for a project until
  the project holds a Jira credential, and MUST stop holding it after that; it MUST stop following
  its own tracker switches only once its projects' settings were migrated.
- **FR-014**: Changing one project's tracker setting MUST NOT change another project's tracker
  setting, connection, credential or issue lists.
- **FR-015**: A project's stored tracker connection and credential MUST be kept when the user switches
  to another tracker, and removed with the project when it is deleted (named in the delete
  confirmation, as other project credentials are).
- **FR-016**: Changing a project's tracker setting MUST need the same role as changing its other
  settings (Owner); anyone signed in MAY see the choice and the non-secret fields.
- **FR-017**: The user guide (web client settings, projects and worktrees, orchestrator mode, daemon
  configuration) MUST describe the per-project setting, the migration and its fallback, and MUST NOT
  describe the removed daemon switches as current.

### Key Entities

- **Project issue tracker setting**: belongs to one project. Holds the tracker kind (GitHub issues,
  Jira, None), the connection details of each kind the project has set, and whether the setting was
  chosen by the migration or saved by a user (FR-012).
- **GitHub issues connection**: an optional repository (`owner/name`); the credential is the
  project's existing GitHub token choice.
- **Jira connection**: site, project key, account email, link base URL, and a reference to the
  project's Jira API token.
- **Project Jira credential**: the Jira API token of one project; secret, write-only.
- **Migration state**: per daemon, whether its tracker switches and Jira tokens were taken into its
  projects' settings, so the step is not repeated.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With two projects on one daemon, one set to *Jira* and one to *GitHub issues*, each
  project's *New worktree* dialog offers only its own tracker, in 100% of runs of the acceptance test.
- **SC-002**: A user sets up a tracker for a project from its settings card alone, with zero visits to
  daemon-level or global settings.
- **SC-003**: After the upgrade, every project that listed Jira tickets or GitHub issues before it
  lists the same open items of each tracker it keeps by FR-012, with no setting re-entered; a project
  that loses a tracker by FR-012 says so on its card in 100% of cases.
- **SC-004**: Changing one project's tracker setting leaves 100% of the other projects' tracker
  settings and issue lists unchanged.
- **SC-005**: A project placed on two daemons needs its Jira API token entered once, not once per
  daemon.

## Assumptions

- The web client is the only settings UI; the desktop app it replaced (#2061) is not updated.
- The orchestrator's project registry, which already holds each project's Jira connection, Jira link
  base URL and GitHub token mapping, is where per-project settings live; daemons get a project's
  settings with its work, as they get the Jira connection today.
- GitHub issues and pull request status stay separate: the *Pull request status* switch stays a
  daemon setting, and pull requests are always read from the project's own remote.
- The label-to-branch-type mapping stays a daemon setting; making it per project is out of scope.
- GitHub hosts other than the project's own remote host, and trackers other than GitHub issues and
  Jira Cloud, are out of scope.
- A GitHub repository override reads issues only; worktrees, branches and pull requests stay in the
  project's own repository.
