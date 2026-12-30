# Feature Specification: Auto-compact threshold for coordinator sessions

**Feature Branch**: `task-3cb0808e` (spec number = issue number)

**Created**: 2026-12-30

**Status**: Closed 2026-12-30 — shipped in PRs #3238 (design), #3248 (M1) and the close PR (no run with a signed-in coordinator, see quickstart.md, *Results of B*)

**Input**: Issue #3229 "Auto-compact threshold for coordinator sessions". "A coordinator is a long-lived session that
wakes for every inbox message, and each wake-up re-reads its whole context. Today it compacts only at the CLI's own
limit. Wanted: a setting that makes a coordinator compact earlier." The target is about 150K tokens.

**Related**: #2891 (the workers' setting), #2940 (worker settings per project and task), #3230 (inbox wake-ups).

## Terms

- **Coordinator session**: a session that acts in the coordinator role, in the structured view or in a terminal. The
  role is the one stored when the session was created, wherever its worktree is.
- **Worker session**: a session in the worktree of a coordinator's task that does not act as a coordinator. The runtime
  starts it, or a user opens one more there. Today the workers' setting covers every session in such a worktree. A
  session there that acts as a coordinator moves to the coordinator's setting.
- **Ordinary session**: any other session, one that a user opened for their own work.
- **CLI**: the AI command-line program that runs in a session, for example Claude Code.
- **Compaction**: the CLI replaces its conversation with a summary and goes on. An **automatic** compaction starts by
  itself when the context fills. A **manual** one is asked for with the CLI's own command.
- **Compaction point**: the context size at which an automatic compaction starts.
- **Compaction variable**: an environment variable that the CLI reads to decide whether or when it compacts by itself,
  whether it names a size, a percentage or an off switch.
- **The user's compaction variable**: a compaction variable that a session starts with because of the user: from the
  daemon's configuration (for that CLI or for all sessions), from the project's environment (the variables confirmed for
  its workers included, where a session gets them), or from the daemon's own environment when the user allowed it to
  pass. What is written in the CLI's own settings is not one: Micold does not
  read those.
- **The CLI's own behaviour**: what the CLI does when Micold tells it nothing about compaction.

## Clarifications

### Session 2026-12-30

- Q: What decides at a start that a session is a coordinator? → A: The role stored when the session was created, the
  same one that gives it the coordinator's role instructions. It is known on the daemon, so a start asks nobody and
  a resume keeps it. _(agent-resolved: crates/micold-daemon/src/platform/state.rs#role_of_launch)_
- Q: Does a compaction variable of the user's count when its value is empty or means "no", for example `0`? → A: Yes.
  That it is set is enough, as for the workers' setting today; its value is not read. _(agent-resolved:
  crates/micold-core/src/sessions/auto_compact.rs#AutoCompact::apply)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A coordinator stays cheap without any setup (Priority: P1)

A user runs a coordinator for days. It wakes for every message of its workers. The user has set nothing about
compaction. The coordinator compacts near 150K tokens, not near 367K, so each wake-up reads less than half of what it
read before. After a compaction a Claude Code coordinator still knows its role, and it reads its own notes again
before it goes on.

**Why this priority**: This is the cost that the issue measured: cache reads were about 70% of the estimated cost of
one coordinator session. The default alone brings the gain to every user.

**Independent Test**: Start a coordinator on a configuration that says nothing about compaction, let its context grow,
and see at which size it compacts and what it reads next.

**Acceptance Scenarios**:

1. **Given** a configuration without a coordinator compaction setting, **When** a Claude Code coordinator starts,
   **Then** it starts with the documented default, and its automatic compaction starts near 150K tokens.
2. **Given** the same configuration, **When** the coordinator starts in a terminal instead of the structured view,
   **Then** the same default applies.
3. **Given** a coordinator that was stopped, crashed or cut off by a restart of the daemon, **When** it is resumed or
   started again, **Then** it runs with the setting in force at that moment.
4. **Given** a Claude Code coordinator that compacted, **When** it goes on, **Then** its role instructions are still in force, and
   they tell it to read `memory.md`, `decisions.md` and `notes/` of its state area again after a compaction.

---

### User Story 2 - Choose another compaction point, or the CLI's own (Priority: P2)

A user finds that their coordinator loses too much at 150K and wants it to compact later. Another user wants the old
behaviour back, or no automatic compaction at all. Each changes one setting in the daemon's configuration file. The
workers' setting stays as it is.

**Why this priority**: A default that changes a running installation needs a way back. The feature is still useful
with the default alone.

**Independent Test**: Set each mode in turn, start a coordinator after each change, and compare what it was started
with. Then write bad values and see that each is refused with a reason.

**Acceptance Scenarios**:

1. **Given** the setting is on with a threshold of the user's, **When** a coordinator starts, **Then** it starts with
   that threshold, and not with the default.
2. **Given** the setting says `default`, **When** a coordinator starts, **Then** Micold tells the CLI nothing about
   compaction, and the CLI's own behaviour applies.
3. **Given** the setting says `off`, **When** a coordinator runs, **Then** it never compacts by itself, and a manual
   compaction still works.
4. **Given** a threshold below the smallest one that is allowed, a threshold together with `default` or `off`, or an
   unknown mode, **When** the configuration is checked, **Then** it is refused, and the message names the setting and
   what is allowed.
5. **Given** a coordinator that is running, **When** the user changes the setting, **Then** the running coordinator
   goes on as it was started, and the change applies the next time it is started or resumed. The user guide says so.
6. **Given** a compaction variable of the user's, for example a percentage of 70 in the configuration for
   that CLI, **When** a coordinator starts, **Then** it starts with the user's variable alone, and this setting adds
   nothing to it.

---

### User Story 3 - Nothing else changes (Priority: P2)

A user with workers and with sessions of their own upgrades. The workers compact as they did, by the workers' setting.
Their own sessions are not touched. A coordinator on a CLI that has no such control starts as before.

**Why this priority**: The issue asks for it, and a wrong session that compacts early loses the user's context.

**Independent Test**: With a coordinator setting and a workers' setting that differ, start a worker, an ordinary
session and a coordinator on another CLI, and compare each with what it was started with before the change.

**Acceptance Scenarios**:

1. **Given** different settings for coordinators and workers, **When** a worker starts, **Then** it gets the workers'
   setting only.
2. **Given** any coordinator setting, **When** an ordinary session starts, **Then** Micold tells its CLI nothing about
   compaction.
3. **Given** a coordinator on a CLI for which no control is known, **When** it starts, **Then** it starts as before,
   without an error.

### Edge Cases

- **No table, an empty table, or a threshold without a mode**: the setting counts as on. A threshold that is not named
  is the default one. An empty setting is never an error.
- **`on` without a threshold**: the coordinator default applies. This differs from the workers' setting, where it
  leaves the CLI's own point, and the user guide says so.
- **A model whose context window is smaller than the threshold**: the coordinator starts without an error and compacts
  at the CLI's own point for that model.
- **A threshold in the workers' form (a percentage) in the coordinator's setting, or the reverse**: refused, as every
  unknown key is.
- **The configuration becomes invalid while the daemon runs**: the last good configuration stays in use, as for every
  other setting. A start of a coordinator does not fail because of it.
- **A resumed coordinator whose context is already above the threshold**: it compacts early in its next turn. Nothing
  is lost that a compaction would not lose at any other moment.
- **A size that the user chose with the CLI's own size option, in the CLI's own settings**: the coordinator's setting wins while it is
  on. With `default` the user's choice inside the CLI applies again. The user guide says so.
- **A compaction variable that the user wrote in the CLI's own settings**: Micold does not see it, and the CLI combines
  it with this setting by its own rules, so the coordinator can compact earlier or later than the threshold says, or
  not at all. The user guide says so and names `default` as the way out.
- **A compaction variable of the user's that is not the one this setting uses**: a percentage beside a token threshold
  would count twice and compact far too early. So any compaction variable of the user's puts this setting aside, also
  the default one.
- **A session that a user opens in the worktree of a coordinator's task**: it counts as a worker session and keeps the
  workers' setting, as today.
- **Several coordinators and workers at once**: each session gets the setting of its own role. The start of one never
  changes another.
- **An older CLI that does not know the control**: it starts as before and compacts at its own point.
- **A state area without `notes/`, or with an empty `memory.md`**: the coordinator goes on with what is there.
- **Browsers**: nothing is shown or changed in the client, so there is no difference between browsers.

## Requirements *(mandatory)*

### Functional Requirements

**The setting**

- **FR-001**: The daemon's configuration MUST offer a compaction setting for coordinator sessions that is separate from
  the workers' setting. Changing one MUST NOT change what the other does.
- **FR-002**: The setting MUST offer the workers' three modes: `default` (the CLI's own
  behaviour), `on` (compact by itself, at the threshold) and `off` (never compact by itself). They mean the same as for workers, except for what a missing mode and a missing
  threshold mean (FR-004).
- **FR-003**: The threshold MUST be a number of tokens and MUST mean the same number on every model whose context
  window is large enough. It is not a percentage, because a percentage gives another number on each model.
- **FR-004**: Without a mode, the setting MUST count as `on`. `on` without a threshold MUST use the default threshold.
- **FR-005**: The default threshold MUST make a Claude Code coordinator compact near 150K tokens on a model with a
  context window of 200K tokens or more.
- **FR-006**: The configuration check MUST refuse an unknown mode, a threshold that is below 100,000 tokens, and a
  threshold together with `default` or `off`. The message MUST name the setting and what is allowed. No upper limit
  applies.

**Where it applies**

- **FR-007**: The setting MUST apply to each start of a coordinator session: a new one, a resume, a start after a crash
  and a start after a restart of the daemon, in the structured view and in a terminal.
- **FR-008**: A running coordinator MUST NOT be restarted or changed when the setting changes. The change MUST apply at
  its next start.
- **FR-009**: Worker sessions MUST keep the workers' setting and its present behaviour. Ordinary sessions MUST get
  nothing from either setting.
- **FR-010**: When a coordinator would start with any compaction variable of the user's, it MUST start with the user's
  variables alone, and this setting MUST add nothing. A variable counts when it is set, whatever its value.
- **FR-011**: A coordinator on a CLI without a known control MUST start as before, without an error and without an
  added variable.
- **FR-012**: `off` MUST NOT turn off a manual compaction.

**After a compaction**

- **FR-013**: The role instructions of a Claude Code coordinator MUST still be in force after a compaction. What a
  compaction does to them on another CLI does not change.
- **FR-014**: The role instructions MUST tell the coordinator to read `memory.md`, `decisions.md` and `notes/` again
  after a compaction, as they do today for a start and a resume.

**Documentation and tests**

- **FR-015**: The user guide MUST describe the setting: its modes, the threshold and its limit, the default and the
  reason for it, how the threshold relates to the compaction point, when a change takes effect, what each CLI supports,
  what wins over it, and how to get the CLI's own behaviour back.
- **FR-016**: Automated tests MUST cover the resolution of the setting, its validation and what the CLI is started with,
  for coordinator, worker and ordinary sessions.

### Key Entities

- **Coordinator compaction setting**: one per daemon. It has a mode and, with `on`, a threshold in tokens. It applies
  to each coordinator session of that daemon.
- **Workers' compaction setting**: exists today. It has the same modes and a threshold in percent. It does not change.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With no setting, no compaction variable of the user's and nothing about compaction in the CLI's own
  settings, on a model with a context window of 200K tokens or more, a coordinator's automatic
  compaction starts at a context between 135K and 165K tokens. The one exception is a single step that itself adds more
  than that range.
- **SC-002**: The largest context that a coordinator reads again at a wake-up falls from about 367K tokens (measured in
  the issue) to at most 165K, less than half, with the same exception.
- **SC-003**: For worker and ordinary sessions, what the CLI is started with is the same before and after this change,
  in 100% of the tested combinations of role, mode and CLI.
- **SC-004**: A user gets the CLI's own behaviour back with one line in the configuration and one new start of the
  coordinator.
- **SC-005**: 100% of the bad values that FR-006 lists are refused before they are used, each with a message that names
  the setting.

## Assumptions

- The CLI starts a compaction some way below the size it is told, to keep room for the summary. For Claude Code this is
  about 33K tokens (a 400K window compacted near 367K in the issue's evidence). The default threshold is therefore a
  larger number than 150K, and the user guide explains the difference. The setting holds the number that the CLI is
  told, so it stays right when a CLI version changes that distance.
- 100,000 tokens is the smallest value that Claude Code accepts (checked with version 2.1.358), so it is the smallest
  one here.
- 150K is the issue's target. Its simulation puts the total input at about 125M tokens with that point, against 307M
  measured, without the cost of the extra compactions. It is an estimate and not a success criterion.
- The daemon already knows which session acts as a coordinator, and which worktree belongs to a task. This feature uses
  that and adds no new role.
- Claude Code gets the role instructions at each start as part of its system prompt, which a compaction does not touch
  (#2894). The other CLIs get them in front of the first prompt, so a compaction can shorten them. They have no known
  control either, so this feature does not make them compact earlier. Only the sentence about reading the notes again
  is new.
- The setting is written in the daemon's configuration file, like the workers' one. A page for it in the client is not
  asked for.

## Out of Scope

- Worker settings per project or per task (#2940). Both features share one mechanism.
- Fewer inbox wake-ups (#3230).
- A setting per coordinator, per project or per model.
- A change of the workers' threshold from percent to tokens.
- A way to change the compaction point of a coordinator that is running.
- Role instructions that survive a compaction on a CLI other than Claude Code.
- A view or a control for the setting in the client.
