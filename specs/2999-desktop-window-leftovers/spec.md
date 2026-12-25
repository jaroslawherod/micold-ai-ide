# Feature Specification: Remove settings, messages and daemon state left from desktop windows

**Feature Branch**: `claude/project-thread-43moxk` (spec number = issue number)

**Created**: 2026-12-25

**Status**: Draft

**Input**: Issue #2999, from the architecture review the owner approved on 2026-12-25 (step R2): "The daemon was built to
serve several desktop windows directly. It still stores their preferences, accepts messages nothing sends any more and tracks
which window shows what. The Notifications switch in a daemon's settings does nothing. The user should see only settings that
work, and the daemon should hold only what the web client and the agent tools need."

**Depends on**: #2998 (closed). **Followed by**: #3001, which gives the web client screens for the messages kept here.

## Terms

- **Product client**: something this repository ships that talks to a daemon in normal use. Today that is the orchestrator,
  which serves the web client. A test, a test double and a debugging tool are not product clients.
- **Agent tools**: the tools a daemon offers to the AI in a session (list, read, type into, create sessions and worktrees).
- **Daemon protocol**: the messages of the link between an orchestrator and a daemon, in both directions.
- **Sender**: product code that creates and sends a message. Code that only recognises a received message is not a sender,
  and neither is a test.
- **Allow list**: the short list of messages that are kept although nothing sends them, each with a reason.
- **Settings file**: the `settings.json` a daemon that is not stateless keeps in its data directory.
- **Stateless daemon**: a daemon whose data was moved to its orchestrator, so that it keeps no settings file.
- **Removed setting**: a setting named in FR-004, FR-005 or FR-006.
- **Needs you flag**: the mark the web client puts on a session that waits for the user and is not in view.

## Background: what exists today (verified in the tree, main 7017fed)

- The orchestrator is the only product client. Of the 131 messages a daemon link can carry towards a daemon, 41 are never sent
  by any product code, and two more (`OrchList`, `Goodbye`) are only recognised by the orchestrator, never sent. In the other
  direction four messages have no sender: `SessionTitleChanged`, `SessionBell`, `SessionExited` and `PeerHidden`.
- The web client changes ten settings of a daemon: pull requests, GitHub issues, Jira, worktree guard, notifications, saving
  terminal history, the default first prompt, and the three of the environment include. The issue label mapping, and a project's
  Jira connection and Jira base URL, are set by messages or fields of their own. No product client can change any other setting.
- The Notifications switch only decides whether a desktop window's claim to show a notification is granted. No product client
  makes such a claim. Browser notifications come from the *Needs you* flag, which does not depend on the switch.
- The time after which a turn counts as a "long task" only picks the kind of a desktop notification. It changes nothing else.
- The *Needs you* flag depends on what a web user has open. The orchestrator relays that by a message of its own, which stays.
- The setup command of a project is held by the orchestrator and sent with each run. The copy in the settings file is not read.
- An orchestrator links daemons of its own protocol version and older ones down to a fixed minimum. It refuses a newer daemon.
- Not every daemon keeps a settings file. A daemon whose data was moved to its orchestrator is *stateless*: when it starts under
  an orchestrator it deletes its `settings.json` and runs on defaults plus what the orchestrator sends it. Only a daemon that has
  not completed that move keeps, and starts on, a settings file.
- A daemon that saves its settings keeps the top-level keys of the file that it does not know. Without more, a removed setting
  would stay in the file for ever.

## Clarifications

### Session 2026-12-25

The issue leaves the fate of the settings without a control to this spec. The rule: a fixed value, unless a product client can
already set it. None can, so none becomes an orchestrator setting. Each fixed value is today's default, so a daemon whose
settings were never changed from a desktop window behaves as before.

- Q: Which value does each setting that still has an effect get? → A: the table in FR-006.
- Q: Does a fixed value widen what agents may do on a daemon whose file says otherwise? → A: Yes, in one case. A file with
  cross-session access "Off" or "Confirm each send" is "Auto" from now on. So is a file with a value the daemon does not
  recognise, for example one edited by hand, which reads as "Off" today. Accepted: only the desktop application or a hand edit
  could write such a value, and the orchestrator never offered it. The owner confirmed on 2026-12-25 that agents' access to other
  sessions is always "Auto".
  Agents still reach only the worktrees their session can see. The release notes say so (FR-017).
- Q: Does the long-task time become a fixed value too? → A: No, it goes. With desktop notifications gone it has no effect.
- Q: Does the line that names the default agent stay in the web client? → A: Yes. It is information, not a control, and it
  stays true. The new-session dialog keeps preselecting that agent.
- Q: The stored setup commands are not in the review's list. In or out? → A: In. Nothing reads them, and the issue's scope is
  "stored settings nothing reads".
- Q: Does anything of #2492 go here? → A: The clone message goes: the review ties it to the retired runtimes, they are gone,
  and it still exists. The stored daemon registry keys and the refusal of retired keys stay untouched.
- Q: What happens to the removed keys in an existing settings file? → A: The daemon's first save drops all of them. Until then
  the file is left as it is. Keys the daemon does not know, and the keys #2492 owns, are kept as today.
- Q: `Goodbye` has no sender either. In or out? → A: It stays on the allow list with `OrchList`: a direct client ends its session
  with it, and the route for direct clients is not in this change.
- Q: How many pull requests? → A: One, with design and code (owner's wish).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Only settings that work (Priority: P1)

A user opens Settings › Daemons in the web client. Every switch there changes something. The Notifications switch, which never
did, is gone, and nothing else about the page or about browser notifications has changed.

**Why this priority**: it is the only part a user sees, and it removes a control that misleads.

**Independent Test**: open the settings of an online daemon, compare the switches with the user guide, then let a session wait
for the user while the page is hidden and see the browser notification.

**Acceptance Scenarios**:

1. **Given** an online daemon, **When** the user opens Settings › Daemons, **Then** its card shows the switches *worktree
   guard* and *save terminal history* and no Notifications switch, in English and in Polish.
2. **Given** the user allowed notifications in the browser and the page is hidden, **When** a session comes to wait for the
   user, **Then** the session gets its *Needs you* flag and the browser shows one notification, as before.
3. **Given** a daemon whose settings file had desktop notifications turned off, **When** a session on it comes to wait for the
   user, **Then** scenario 2 holds in the same way.
4. **Given** the user guide, **When** a user looks up a daemon's settings, **Then** it names every setting shown and no setting
   that was removed.

---

### User Story 2 - An existing daemon keeps running (Priority: P1)

An operator upgrades. A daemon that keeps a settings file starts on the file it wrote before the change. It keeps the settings
that remain and ignores the rest. A stateless daemon starts as before. Nobody edits a file.

**Why this priority**: a daemon that does not start, or that loses its settings, costs the user their work environment.

**Independent Test**: start a daemon on a settings file written by the version before the change, with every setting at a value
other than its default, and read its settings through the orchestrator.

**Acceptance Scenarios**:

1. **Given** a settings file written before the change, with every remaining setting at a value other than its default, **When**
   the daemon starts, **Then** it starts, links, and reports each remaining setting with the stored value.
2. **Given** the same file with every removed setting at a value other than its default, **When** the daemon runs, **Then** it
   behaves by FR-006, not by the stored values.
3. **Given** a daemon that runs on such a file, **When** the user changes a remaining setting and the daemon restarts, **Then**
   the change and all other remaining settings are kept.
4. **Given** a file in which a removed setting holds a value of the wrong type, **When** the daemon starts, **Then** it starts
   and the remaining settings are kept.
5. **Given** scenario 3, **When** the daemon has saved the change, **Then** its settings file holds no removed setting, and still
   holds every key the daemon does not know and the keys #2492 owns.
6. **Given** an orchestrator of this version and a daemon of the version before it, **When** the daemon links, **Then** the user
   can open its sessions, read its settings and change each remaining one.

---

### User Story 3 - The daemon holds only what is used (Priority: P2)

A developer reads or changes the daemon. Every message it accepts has a sender, or is on a short list that says why it is kept.
There is no state about desktop windows. A message that loses its last sender, or is added without one, fails a check before it
is merged.

**Why this priority**: it is the bulk of the work and keeps the leftovers from coming back, but users do not see it.

**Independent Test**: run the check on the tree, then again after adding a message that nothing sends.

**Acceptance Scenarios**:

1. **Given** the finished change, **When** the check runs, **Then** it passes, and its allow list holds only messages that FR-009 and FR-010
   permit.
2. **Given** a message without a sender that is not on the allow list, **When** the check runs, **Then** it fails and names it.
3. **Given** a message that only a test creates, or that product code only recognises, **When** the check runs, **Then** it counts
   as having no sender.
4. **Given** an allow-list entry whose message has a sender or no longer exists, or an entry without a reason, **When** the check
   runs, **Then** it fails and names the entry.
5. **Given** a pull request that changes the protocol, **When** its checks run, **Then** this check is among them and blocks the
   merge when it fails.

---

### User Story 4 - Sessions, terminals and agent tools work as before (Priority: P1)

A user works in several sessions at once: opens terminals, restarts a session, answers a permission request, lets agents work in
other sessions. None of this changes.

**Why this priority**: the removed messages share code with these paths. A regression here outweighs the whole cleanup.

**Independent Test**: the existing end-to-end tests for terminals, restarts, streams and agent tools pass, with no expectation
weakened.

**Acceptance Scenarios**:

1. **Given** two browsers that show terminals of the same daemon, **When** both type and resize, **Then** each sees the output of
   its terminals, and neither pushes the other out.
2. **Given** a running session, **When** the user restarts it, or the daemon restarts, **Then** it comes back as before.
3. **Given** an agent in a session, **When** it lists, reads, types into, interrupts or creates sessions, **Then** each call
   answers as before on a daemon with default settings.
4. **Given** a daemon test that watched a session as a desktop window did, **When** the change is done, **Then** it checks the same
   behaviour by the messages the orchestrator uses.

### Edge Cases

- **No settings file, or an empty one**: the daemon starts with the defaults, as before.
- **A file that still holds a retired runtime key** (#2492): refused with the same message as before. This change adds no refusal.
- **Going back to the previous version**: that version starts on the file. When this version has saved it, the removed settings
  read as their defaults; when it never saved, they still have their old values.
- **A stateless daemon**: it has no settings file, so it starts on the defaults, with the fixed values of FR-006, plus what the
  orchestrator sends.
- **A settings page loaded before the upgrade**: a flip of its Notifications switch changes nothing and breaks nothing; after a
  reload the switch is gone.
- **An older daemon with a removed setting at another value**: it keeps acting on its own stored value until it is upgraded. It
  may report another default agent, plan usage off or another warning percentage; the orchestrator keeps showing and using what
  the daemon reports. The link and its other settings work.
- **A daemon receives a removed message** (from something that is not a product client): it is treated as any unknown message is
  today. No other session or link is affected.
- **Two users change different settings of one daemon at the same time**: both changes are kept, as before.
- **The same session open in two browsers**: it is in view as long as one of them shows it, so it gets no *Needs you* flag.
- **Browser differences**: the settings page is the same on a phone and a desktop browser. A browser without notifications
  behaves as before.

## Requirements *(mandatory)*

### Functional Requirements

**Settings the user sees**

- **FR-001**: The web client MUST NOT show the Notifications switch of a daemon, and the interface between the web client and the
  orchestrator MUST NOT carry that setting. Its texts go from every language.
- **FR-002**: Browser notifications and the *Needs you* flag MUST work as before, whatever a daemon's settings file says.
- **FR-003**: These settings MUST stay, with their stored values and their effect: pull requests, GitHub issues, Jira, worktree
  guard, saving terminal history, the default first prompt, the environment include (switch, path, timeout), the issue label
  mapping, and each project's Jira connection and Jira base URL.

**Settings that go**

- **FR-004**: The daemon MUST NOT store, read or report these settings, which nothing acts on: theme, reduced motion, suggestion
  chips, raw events, folded origins, open filter, open composer options, dismissed offers, review single keys, diff layout, and
  the stored setup commands. The web client's own theme and display choices, kept in the browser, are not affected.
- **FR-005**: The daemon MUST NOT store, read or report the desktop notification switch, the notification kinds and the long-task
  time, nor sort a finished turn into a notification kind.
- **FR-006**: These settings MUST become fixed values that no file and no message can change:

  | Setting | Fixed value |
  |---|---|
  | Terminal lines a daemon keeps per session | 10 000 |
  | Activity component loaded into Pi sessions | on |
  | Agent tools offered to new sessions | on |
  | Agents read and type into other sessions they can see | allowed, without asking ("Auto") |
  | Agent of a new session when none is chosen | Claude Code |
  | Claude plan usage read and shown | on |
  | Plan usage warning | at 80 percent |

- **FR-007**: A daemon that keeps a settings file MUST start on one written before this change, keep every setting of FR-003, and
  ignore every removed setting whatever its value or type. It MUST NOT need a migration step. Its first save MUST drop every
  removed setting from the file and keep the keys it does not know and those #2492 owns. A stateless daemon MUST start as before.

**Messages**

- **FR-008**: These messages, their handling and the daemon state only they used MUST be removed:
  - *Windows*: `Attach`, `Detach`, `SetViewedSession`, `SetViewedTerminals`, `SetPaneLayout`, `ScrollbackRequest`,
    `TerminalColorScheme`, `AttentionClaim`, `SessionReveal`, `ProjectActivate`, `SshHostAliases`.
  - *Diagnostics and stream ends*: `LogLocationRequest`, `RecentErrorsRequest`, `SetLogLevel`, `SetupOutputUnwatch`,
    `TerminalLogClose`.
  - *Old pod set-up*: `RepoClone`.
  - *No web screen*: `SessionSetMain`, `SessionInterrupt`, `SessionAttachProcess`, `SessionCloseShell`, `SessionRestartShell`,
    `SessionSwitchKind`, `ProjectRename`, `BranchPreflight`, `RemoteList`, `MergedBranchCheck`, `AttachDiscover`, `AttachApply`,
    `WorktreeInclude`, `WorktreeExclude`, `WorktreeRefresh`, `RunGroupCreate`, `RunGroupPick`, `RunGroupDismiss`.
- **FR-009**: These messages MUST stay, on the allow list, each with its reason: `TurnInterrupt`, `QueueEdit`, `QueueRemove`,
  `QueueTake`, `QueueRelease` and `PermissionInput` (the web client gets their screens in #3001), and `OrchList` and
  `Goodbye` (a direct client's list request and its end of session, parts of the route for direct clients, which is not in this
  change). `LinkPong` stays and needs
  no entry: the daemon sends it.
- **FR-010**: A message from a daemon that nothing sends once FR-005 and FR-008 are done MUST be removed too: the answers to removed
  messages, the notices meant for desktop windows, and messages that already had no sender. An exception is one that a daemon of
  a still supported older version sends and the orchestrator acts on; it goes on the allow list with that reason.
- **FR-011**: Where the agent tools, the web client or the daemon itself use the behaviour behind a removed message (such as
  interrupting a session from an agent tool), that behaviour MUST stay.
- **FR-012**: A daemon MUST NOT keep a record of which desktop window shows, holds or last focused what. It MUST still know which
  sessions web users have in view, which the *Needs you* flag needs.
- **FR-013**: An orchestrator of this version MUST link and serve every daemon version it accepted before this change, and the
  supported minimum version MUST NOT rise.

**Check and tests**

- **FR-014**: An automated check MUST fail, naming the message, when a message of the daemon protocol, in either direction, has no
  sender and is not on the allow list. It MUST fail for an allow-list entry that has a sender, names no message or gives no reason.
  It MUST run on every pull request that can change its result, and block the merge.
- **FR-015**: Daemon tests that watched a session by removed messages MUST check the same behaviour by the messages the
  orchestrator uses. A test may be deleted only when the behaviour it checks is removed by this spec.
- **FR-016**: An end-to-end test MUST start a real daemon on a settings file as the version before this change wrote it, and check
  scenarios 1 to 3 and 5 of User Story 2 through the orchestrator. That daemon MUST NOT have moved its data to the orchestrator,
  or it would delete the file at start.

**Documentation**

- **FR-017**: The user guide and the daemon documentation MUST NOT describe a removed setting as something the user can change, and
  MUST state the fixed values a user can notice. No message on screen or in a tool's answer may send the user to a removed
  setting. The release notes MUST list the removed switch and the fixed values, and name the
  cross-session case, an unrecognised or hand-edited value included.

### Key Entities

- **Settings file**: what a daemon stores about itself. After the change: the settings of FR-003, and the keys #2492 owns.
- **Protocol message**: one kind of message on the daemon link, with a direction and a sender, or an allow-list entry.
- **Allow-list entry**: a message name and the reason it is kept without a sender.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Every control a user can change in a daemon's settings has an effect: 0 without one (today 1).
- **SC-002**: 100% of the daemons that started before the upgrade start after it with no manual step, and each one that keeps a
  settings file has every remaining setting unchanged.
- **SC-003**: The number of daemon messages without a sender falls from 43 to at most 8 in the direction of the daemon, and each of
  those has a written reason.
- **SC-004**: A message added without a sender is refused on its pull request every time, with its name in the output.
- **SC-005**: All existing end-to-end tests for terminals, session restarts and agent tools pass with no expectation changed.

## Out of Scope

- Screens for stopping a turn, the message queue and a permission request's whole input: #3001. Their code stays.
- The runtime settings and code of #2492: the stored daemon registry keys and the refusal of retired keys.
- The orchestrator's route for direct clients, `OrchList` and `Goodbye` included.
- Daemon messages that are sent but that the orchestrator does not act on, unless FR-010 removes them.
- New controls, in the web client or the orchestrator, for any fixed value.

## Assumptions

- The settings a desktop window left at another value than the default are few, and falling back to the default is acceptable for
  each. The one with a safety side is decided in *Clarifications*.
- The orchestrator is upgraded before or together with its daemons, as today: it already refuses a daemon newer than itself.
- The part of the daemon that turns terminal output into text stays, because the agent tools read a session through it.
