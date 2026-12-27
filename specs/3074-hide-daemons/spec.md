# Feature Specification: Hide Daemons from Settings and Forget Stale Ones

**Feature Branch**: `claude/project-thread-srqe3q`

**Created**: 2026-12-27

**Status**: Draft

**Input**: User description: "remove daemon section from settings as that should be transparent for end user. Automaticlly forget daemons after 30 days" (issue #3074)

## Background: what exists today

- Settings has a **Daemons** section. It lists the connected daemons (Reconnect, Forget, Revoke, sign-in
  state with **Check again**, certificate, and once after an upgrade a notice that names the environment
  variables sessions no longer get), holds the enrollment tokens, the **Provisioned daemons** card (Add, Start, Stop,
  Edit, Replace, Remove) and, per online daemon, its own settings (worktree guard, terminal history,
  default prompt, environment script, start script, default variable list).
- A fresh install has no daemon. Until the owner adds one in that section and presses Start, nobody can add
  a project or start a session: the client says "No daemon is online. Start one…".
- A daemon that never comes back stays listed until someone presses Forget.
- Where the orchestrator makes daemons from a daemon template, a new coordinator and each of its workers get
  daemons of their own without anyone adding them. Elsewhere, and for coordinators and workers started before
  that, their sessions run on a daemon that someone chose, which may be a user's daemon.
- A start that does not link in time deletes the daemon's pod, and with the default storage setting its volume
  too, also when the daemon had worked before. The start of a daemon whose certificate expired keeps it.
  Stopping a start under way deletes both as well.
- A daemon's certificate lasts a day by default, a week at most, and is renewed only while the daemon is
  linked. One made by the orchestrator gets a new certificate by itself when it runs again. A self-run one
  stays refused until an operator enrolls it again, and then it has a new id.

## Clarifications

### Session 2026-12-27

- Q: When the only user's daemon that the orchestrator made is stopped, stale or forgotten, is it started again, is
  a new one made, or does it stay stopped? → A: It is started again on its volume, which holds the user's projects
  and conversations. A new one is made only when it is barred or removed. An install that wants no daemon turns
  provisioning off. _(agent-resolved: issue #3074; docs/user-guide/provisioned-daemons.md#stopping-one)_
- Q: How long does a stop that a person asks for through the client API hold? → A: One hour, then the daemon is
  started again when no other user's daemon is online or starting. Editing a daemon needs it stopped, so it cannot
  start at once. _(agent-resolved: docs/user-guide/provisioned-daemons.md#editing-a-daemon)_
- Q: What happens to a daemon that the orchestrator made when its volume is gone or was emptied? → A:
  It can never link again, so it is barred, and a new one is made.
  _(agent-resolved: docs/user-guide/daemon-templates.md#template-changes)_
- Q: Does the orchestrator rebuild a user's daemon it made whose version it does not support? → A: Yes, by itself
  and on the same volume. Such a daemon is not linked, so Replace already counts it as running no session, and a
  template change already restarts daemons unasked. Interrupted sessions are recovered as after any restart.
  _(agent-resolved: docs/user-guide/daemon-templates.md#template-changes;
  crates/micold-orchestrator/src/platform/runtime.rs#SessionProbe)_

## Terms

- **Daemon**: the program that runs sessions, one per pod.
- **Listed**: shown to a user of the web client as a connected or offline daemon.
- **User's daemon**: a daemon that is not made for a coordinator or a worker. It is either **made by the
  orchestrator** (provisioned, whether a person added it or the orchestrator did so by itself) or **self-run**
  (an operator installs and enrolls it).
- **Provisioning offered**: the install is set up so that the orchestrator can create daemons, and says so.
- **Seen**: a daemon is seen whenever it is linked and answers, and whenever it dials the orchestrator with a
  valid identity, also when it is then refused because its version does not match.
- **Forget**: what the Forget action does today: the daemon leaves the list with its projects and
  sessions, and what the orchestrator kept about it for its projects goes. The daemon's volume, its conversations
  and its certificate are untouched, and it is listed again if it links again.
- **Stale**: not seen for 30 days (30 times 24 hours) or more.
- **Enrolled**: the daemon was given its certificate, which is on its volume. Each id enrolls once, before its
  first link; one that enrolled need not have linked.
- **Barred**: can never link again under its id: its access was revoked, it is of a removed runtime, a person
  removed it, or the orchestrator made it, it had enrolled, and its volume is gone or was emptied, so that nothing
  holds its identity.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Start working on a fresh install without adding a daemon (Priority: P1)

A person installs micold with provisioning on, signs in and adds a project. The orchestrator has already made
and started a daemon, so the person starts a session without knowing that daemons exist.

**Why this priority**: Settings is the only place in the client to add a daemon. Without this story, removing
the section makes every fresh install unusable, so it must ship before or with story 2.

**Independent Test**: Start an orchestrator with provisioning on and empty storage, sign in, wait, add a
project and start a session, with no daemon request sent by the client.

**Acceptance Scenarios**:

1. **Given** a fresh install with provisioning offered and no daemon, **When** the orchestrator starts and
   nobody does anything, **Then** one user's daemon is made and started, and shows online once it has linked.
2. **Given** scenario 1's daemon is online, **When** the user adds a project and starts a session, **Then**
   both work, and at no point did the user add, start or name a daemon.
3. **Given** the daemon is still starting, **When** the user opens the client or tries to add a project,
   **Then** the client says that it is being prepared and becomes usable without a reload when it is online.
4. **Given** the start failed (for example, the image cannot be pulled), **When** the user opens the client,
   **Then** it says that the start failed, with the recorded cause, and that it is tried again; **and when**
   the cause is fixed, **then** a later try succeeds without anyone pressing anything.
5. **Given** an install that already has a user's daemon (made by the orchestrator or self-run) that is
   online or not yet stale, **When** the orchestrator starts, **Then** no further daemon is made; also when it
   is self-run and its certificate has expired.
6. **Given** the only daemons are a coordinator's or its workers', **When** the orchestrator looks,
   **Then** it still makes a user's daemon.
7. **Given** provisioning is not offered, **When** the orchestrator starts with no daemon, **Then** none is
   made, and the client says that no daemon is connected and that the person who runs this install connects
   one, without naming a place in the client to do it.
8. **Given** an upgraded install whose only user's daemon was added by a person and whose start failed, **When**
   the orchestrator starts, **Then** that daemon's start is tried again and no second one is made.
9. **Given** the only user's daemon is starting, **When** the orchestrator restarts, **Then** the same daemon's
   start is tried again without anyone pressing anything, and no second one is made.
10. **Given** a user's daemon that has linked and holds a project with a conversation, **When** starts that the
    orchestrator makes by itself fail several times and a later one succeeds, **Then** the project and the
    conversation are there, also with the default storage setting; **and** the same holds when a person stopped
    one of those starts while it was under way.
11. **Given** the only user's daemon was made by the orchestrator and a person stopped it through the API, **When**
    an hour has passed, **Then** it is started again with its projects and conversations and no second one is
    made; **and** within that hour it stays stopped and can be edited.
12. **Given** an install whose only user's daemon was made by the orchestrator and was stopped more than an hour
    before the upgrade, or was forgotten as stale, **When** the orchestrator runs, **Then** the same daemon is
    started again and its projects and conversations are there.
13. **Given** a user's daemon that the orchestrator made, whose version is not supported after an upgrade, **When**
    it dials, **Then** it is rebuilt on the configured image without anyone pressing anything and is online with
    its projects and conversations.
14. **Given** the only user's daemon was made by the orchestrator and is barred, **When** the orchestrator looks,
    **Then** a new one is made and started, and the barred one's volume is not deleted.
15. **Given** a fresh install where the first start of the daemon that the orchestrator made enrolls it but fails
    before it links (it is too slow, or its version is not supported), **When** later tries run and the cause is
    gone, **Then** the same daemon links on the volume of the first start, and no second one is made.

---

### User Story 2 - Settings without daemons (Priority: P1)

A person opens Settings and sees only things that concern them: account, appearance, projects, coordinators,
integrations, tokens and, for an owner, users.

**Why this priority**: It is what the user asked for.

**Independent Test**: Open Settings as an owner, an operator and a viewer, and look for the section, its
controls and any text that sends the person to it.

**Acceptance Scenarios**:

1. **Given** any role and any number of daemons, **When** Settings is open, **Then** neither the section list
   nor the page has a Daemons section, and none of its controls (add, start, stop, edit, replace, remove,
   reconnect, forget, revoke, enrollment tokens, per-daemon settings) is anywhere in the client.
2. **Given** an old bookmark or link to the Daemons section, **When** it is opened, **Then** Settings opens
   at its first section with no error and no empty page.
3. **Given** a daemon whose per-daemon settings were changed before the upgrade, **When** the section is gone,
   **Then** the saved values still apply.
4. **Given** the other Settings sections that have a part per online daemon (Integrations, Tokens), **When**
   they are opened, **Then** they work as before.
5. **Given** the user documentation, **When** a reader looks up adding, enrolling, revoking, replacing or
   configuring a daemon, or whether Claude Code is signed in on it, **Then** the text names a way that still
   exists and never Settings > Daemons.
6. **Given** a daemon on which Claude Code is not signed in, **When** a user sends a prompt in a session on it,
   **Then** the transcript says so and how to sign in, as today.

---

### User Story 3 - Stale daemons go away by themselves (Priority: P2)

A daemon that has been gone for a month disappears from the client. If it ever comes back, it is there again.

**Why this priority**: With the section gone nobody can press Forget, but a leftover offline daemon only
clutters the list; it blocks nothing.

**Independent Test**: With a clock the test controls, let one daemon go unseen for 30 days and another for 29,
look at the list, then let the first dial in again.

**Acceptance Scenarios**:

1. **Given** a user's daemon last seen 30 days ago, **When** the next check runs, **Then** it, its projects
   and its sessions are gone from every open client without a reload.
2. **Given** a daemon last seen 29 days ago, **When** checks run, **Then** it stays listed as offline.
3. **Given** a forgotten daemon that the orchestrator made, **When** it is started and links again, **Then** it
   is listed again under the same id with its projects and sessions, although its certificate had expired, and
   it is not forgotten again until it is unseen for another 30 days.
4. **Given** a forgotten daemon, **When** its storage and certificate are inspected, **Then** its volume and
   conversations are there and its certificate is not revoked.
5. **Given** the orchestrator itself was off for more than 30 days, **When** it starts and the daemons link
   within an hour, **Then** none of them is forgotten.
6. **Given** a coordinator that exists and whose daemon, or a worker's daemon, is unseen for 30 days,
   **When** checks run, **Then** it is not forgotten; **and when** the coordinator or worker is removed,
   **then** the daemon is forgotten like any other.
7. **Given** a coordinator that exists and whose session, or a worker's unfinished one, runs on a user's daemon
   that is unseen for 30 days, **When** checks run, **Then** that daemon is not forgotten and the work does not
   count as lost because of this feature.
8. **Given** a forgotten self-run daemon whose certificate has expired, **When** it dials, **Then** it is refused
   as today and stays off the list; **and when** an operator enrolls it again, **then** it is listed as a new
   daemon, and nothing in its storage was deleted.
9. **Given** a self-run daemon whose version does not match, which dialed with a valid identity within the last 30 days
   and was refused, **When** checks run, **Then** it stays listed as needing an update.
10. **Given** a daemon that is listed and has no last-seen time, **When** fewer than 30 days have passed since it
    was first listed, or since the upgrade if it was listed before that, **Then** it is not forgotten; **and
    when** 30 days have passed, **then** it is.

### Edge Cases

- **No daemons at all, provisioning not offered**: nothing to forget and nothing to make; the client shows the
  text of story 1, scenario 7.
- **Two orchestrator replicas, or a restart during creation**: exactly one user's daemon is made.
- **A person adds a daemon through the API at the same moment**: at most one is made by the orchestrator
  itself; the person's own is never refused or renamed because of it.
- **A daemon links while it is being forgotten**: either it is not forgotten, or it is forgotten and listed
  again by that link. A linked daemon is never missing from the list, and no session on it ends.
- **A daemon with a wrong version that keeps dialing**: it is seen, so it stays listed as needing an update, until
  FR-013 has rebuilt it.
- **The install configures an image whose version is not supported**: the tries of FR-013 go on with pauses of at
  most 15 minutes until the configured image changes. The client shows the cause only when no daemon is online;
  otherwise the cause is on the daemon's record, which the client API lists, and in the audit trail.
- **A daemon listed but never linked**: its 30 days count from when it was first listed. For one listed before
  the upgrade, whose first listing nobody recorded, they count from the first start after the upgrade.
- **A stored last-seen time in the future** (the clock was wrong): not stale until 30 days after that time.
- **No free place or no resources for the new daemon**: a failed start like any other (story 1, scenario 4).
- **The owner removes the only user's daemon through the API**: none exists, so the orchestrator makes a new
  one. An install that wants none turns provisioning off.
- **A self-run daemon enrolled on a fresh install after the orchestrator made its own**: both are kept.
- **A barred daemon**, also one whose last start failed: it does not count as a user's daemon that exists, it is
  not started again, and it is forgotten when stale.
- **A self-run daemon away longer than its certificate lasts** (a machine off for a weekend): it counts as
  existing until it is stale, so the orchestrator does not make a second daemon while its operator enrolls it
  again.
- **A stale user's daemon that stays listed because a coordinator needs it**: a self-run one does not count as
  existing, so the user still gets a daemon; one the orchestrator made is started again (FR-009).
- **A link that is lost for a moment, or an orchestrator that restarts beside running daemons**: a user's daemon
  that ran counts as online for FR-009 and FR-012 until it has been away for 5 minutes, so that a second one is not
  started while the first links again.
- **A daemon recorded as running whose pod is gone** (deleted by hand, or with its node): it counts as stopped, not
  by a person.
- **Several user's daemons that could be started (failed, stopped or stale), and none online**: the orchestrator
  tries one of them, the one that was last seen most recently, or the one added last when none ever linked. One
  that a person stopped less than an hour ago is left out.
- **A daemon a person added with settings that cannot work**: its start is tried again and the cause is shown;
  when an operator edits or removes it through the API, the next try or a new daemon takes its place.
- **A person stops a start under way**: the daemon counts as stopped by that person (FR-009), not as failed.
  When the orchestrator had made that start by itself and the daemon has enrolled, its volume stays (FR-027).
- **A user has a stale daemon's session open when it is forgotten**: the client leaves it as it does today when
  a daemon is forgotten, without an error page.
- **Several browsers and roles**: every open client (Chromium, Firefox, Safari; owner, operator, viewer) shows
  the same list after a creation or a forget.

## Requirements *(mandatory)*

### Functional Requirements

**Settings**

- **FR-001**: Settings MUST have no Daemons section, in its section list or its page, for any role.
- **FR-002**: The web client MUST offer no control to add, start, stop, edit, replace, remove, reconnect,
  forget or revoke a daemon, to create or revoke an enrollment token, or to change a daemon's own settings
  that only the Daemons section showed.
- **FR-003**: An address that names the removed section MUST open Settings at its first section.
- **FR-004**: The other sections MUST keep working as they do, including their parts per online daemon.
- **FR-005**: Every daemon request that the client API has today MUST keep working with the same permissions,
  and values saved for a daemon before this change MUST keep applying.
- **FR-026**: What only the section showed about a daemon goes with it: its Claude sign-in state with **Check
  again**, its certificate, and the notice of environment variables no longer passed on. The web client shows
  none of them elsewhere. What remains is the message in the session's transcript when Claude Code is not signed
  in, the names of the variables a session received in the session's view, and the client API's requests.
- **FR-006**: The web client MUST NOT contain text, in any of its languages, that tells a user to add, start,
  enroll or configure a daemon in the client, or that sends them to Settings > Daemons.

**The orchestrator makes the user's daemon**

- **FR-007**: While provisioning is offered and no user's daemon exists, the orchestrator MUST make one and
  start it, with no request from anyone. It checks when it starts and whenever the last one ceases to exist.
- **FR-008**: A user's daemon **exists** when it is not barred and either the orchestrator made it, in whatever
  state, listed or forgotten, and nobody removed it; or it is self-run, listed and not stale. It does not matter
  who added it. A self-run one whose certificate expired still counts until it is stale. A barred daemon never
  counts, and the orchestrator does not try to start it. Daemons made for coordinators and workers do not count.
  In the first hour after the orchestrator starts, FR-007 and FR-009 treat no listed daemon as stale (FR-018).
- **FR-009**: While provisioning is offered and no other user's daemon is online or starting, the orchestrator MUST
  start again, on its volume, a user's daemon that it made, that is not barred, and that is stopped or stale,
  forgotten or not. One that a person stopped, or added and did not start, stays as it is for one hour after that
  person's last stop, add or edit of it, also when the orchestrator restarts meanwhile.
- **FR-010**: At most one daemon MUST result from FR-007 at any time, also with several orchestrator replicas,
  restarts and concurrent requests.
- **FR-011**: The daemon MUST be made with the settings the install configures for daemons; nobody is asked for
  a name, an image or a size. Its name MUST be readable and not in use.
- **FR-012**: While no other user's daemon is online or starting, a failed start of a user's daemon that the
  orchestrator made and that is not barred, whoever added it, MUST be tried again by itself, with pauses that grow
  to at most 15 minutes, until it links or someone stops or removes it; after a stop FR-009 applies. A start that
  was cut off by a restart of the orchestrator is a failed start. Each failed try leaves nothing behind that a
  failed start does not leave today, except what FR-027 keeps.
- **FR-027**: No start, retry or rebuild that the orchestrator makes by itself (FR-007, FR-009, FR-012, FR-013)
  may delete the volume of a daemon that has enrolled, also when it has never linked, whatever the storage setting
  says and however the start ends: it fails, a restart cuts it off, or a person stops it while it is under way.
  Of the ways such a start can end, none deletes it; what a person's removal, start or Replace deletes does not
  change.
- **FR-013**: When a user's daemon that the orchestrator made dials with a version the orchestrator does not
  support, the orchestrator MUST rebuild it by itself on the image the install now configures, on the same volume,
  whether or not another user's daemon is online. A rebuild that fails, or after which the version is still not
  supported, is a failed start with that cause, and is tried again with the pauses of FR-012, also while another
  is online, until it links or someone stops or removes it; after a stop FR-009 applies. A self-run daemon, and a coordinator's or worker's, are not rebuilt by this feature.
- **FR-014**: What the orchestrator does by itself under FR-007, FR-009, FR-012 and FR-013 MUST be in the audit
  trail, told apart from a person's action. Repeated tries of the same failure need not each be recorded.
- **FR-015**: Where the client has no online daemon to work with (the empty project list, adding a project,
  starting a session), it MUST say which holds: one is being prepared (also one that FR-009 or FR-013 is
  going to start); its start failed, with the recorded cause, and is tried again; or none is connected and the
  person who runs the install connects one. It MUST change by itself when the state changes.

**Forgetting**

- **FR-016**: The orchestrator MUST forget a stale daemon by itself, at the latest one hour after it becomes
  stale, with the same effect as the Forget action.
- **FR-017**: It MUST NOT forget a daemon that is linked, or that was seen less than 30 days ago. A refused dial
  with a valid identity counts as seen. For a daemon that has no last-seen time, the 30 days MUST count from when
  it was first listed, or from the first start after the upgrade if it was listed before that.
- **FR-018**: It MUST NOT forget any daemon in the first hour after it starts, so that daemons can link after
  it was off. (FR-016's hour starts after that.)
- **FR-019**: It MUST NOT forget a daemon that belongs to a coordinator or worker that still exists, nor any
  daemon, a user's included, that is recorded as running the session or the unfinished work of one: that work
  would then count as lost.
- **FR-020**: Forgetting MUST NOT delete the daemon's volume or conversations, revoke its certificate, or take
  away a way to link again that it had: a daemon made by the orchestrator can link again also when its
  certificate expired in the meantime. A self-run daemon whose certificate expired cannot, forgotten or not:
  an operator enrolls it again, and it then is a new daemon.
- **FR-021**: A forgotten daemon that links again under its id MUST be listed again and be treated as just seen.
- **FR-022**: Each automatic forget MUST be logged with the daemon's id, name and last-seen time.

**Documentation**

- **FR-023**: The user documentation MUST describe the behaviour above (a daemon is made by itself, stale ones
  are forgotten after 30 days) and MUST NOT send a reader to Settings > Daemons. This includes the
  self-run daemon example and the install guide. It MUST say that a self-run daemon that was away longer than
  its certificate lasts is enrolled again, and that it then is a new daemon; that a user's daemon the orchestrator
  made and a person stopped starts again after an hour; and that turning provisioning off is the way to have none.
- **FR-024**: For what an operator could do only in that section (make an enrollment token for a self-run
  daemon, revoke, replace, change a daemon's own settings, see and check whether Claude Code is signed in, read
  and dismiss the notice of environment variables no longer passed on), the documentation MUST name the way that
  remains: the client API request, the configuration or the message in the session, with an example for making a
  token.

**Proof**

- **FR-025**: An end-to-end test MUST cover the fresh install: a real orchestrator with provisioning on makes
  the daemon, and a project and a session follow with no daemon request. Another MUST cover that Settings has no
  Daemons section and that its old address opens Settings.

### Out of scope

- Deleting volumes or conversations, and revoking certificates, of forgotten daemons.
- Removing or changing the client API's daemon requests.
- Moving the daemon count, plan usage or other status indicators (#3069), or removing the word "daemon" and
  the daemon's name from the rest of the client (sidebar, dialogs, Integrations and Tokens).
- A setting for the 30 days, or one to switch off the automatic daemon while provisioning is on.
- A new command or screen to make enrollment tokens.
- How coordinators' and workers' daemons are made and removed. That includes removing stale ones together with
  their volume and record, which is planned separately; this feature only leaves them alone (FR-019).
- Letting a self-run daemon with an expired certificate link again without being enrolled again.
- Changing what a start or a Replace that a person asks for deletes, also when that person's start is stopped.

### Key Entities

- **Daemon record**: what the client lists: id, name, status and when it was last seen. Forgetting removes it.
- **Provisioned daemon**: what the orchestrator keeps about a daemon it made: whom for (a user, a coordinator,
  a worker), whether it should run, and how its last start went. Forgetting does not remove it, so that the daemon can link again.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a fresh install with provisioning on, whose daemon image is available in the cluster, a user
  can add a project within 5 minutes of the orchestrator's start, with 0 actions on a daemon.
- **SC-002**: 0 places in the web client and in the user documentation lead to a Daemons section in Settings.
- **SC-003**: 100% of daemons that may be forgotten and are unseen for 30 days are gone from the client within
  2 hours, if the orchestrator runs during that time; 0 daemons seen within 30 days are forgotten.
- **SC-004**: 100% of forgotten daemons that link again under their id are listed again, with their
  conversations, within 10 seconds of the link.
- **SC-005**: On every start of an existing install with an online user's daemon, 0 daemons are added.
- **SC-006**: Over any number of starts the orchestrator makes by itself, stopped ones included, 0 volumes of daemons
  that have enrolled are deleted.

## Assumptions

- The owner was told this reading of the request and did not object: the whole section goes, including the
  per-daemon settings; the API keeps the actions; forgetting deletes and revokes nothing.
- "After 30 days" means 30 days since the daemon was last seen, not since it was added.
- The daemon is made as soon as the orchestrator runs, not at the first sign-in, so that it is ready when
  the first person arrives.
- The install's daemon configuration (image, size, template) is enough to make a daemon; what a person typed
  in the add form has a default there or gets one in the plan.
- A person who runs their own daemons is an operator who can use the client API and the cluster.
- Integrations and Tokens stay per daemon in this feature, so a user with several daemons still sees their
  names there.
- A daemon that was made takes one place of the install's capacity, as one added by hand does today.
