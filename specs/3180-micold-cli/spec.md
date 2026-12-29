# Feature Specification: Let agents use Micold's tools from a `micold` command line

**Feature Branch**: `claude/project-thread-ywf7eq` (spec number = issue number)

**Created**: 2026-12-29

**Status**: Closed 2026-12-29 — shipped in the one PR of #3180, with spec, plan, tasks and build

**Input**: Issue #3180 "Let agents use Micold's tools from a `micold` command line". Its goal: "Agents reach Micold only through one MCP call at a
time, so every result enters their context in full. An agent should also be able to run Micold's tools from a shell command, so it can filter, combine
and script results and read only what it needs. This is a starting point beside MCP, not a replacement." jaro: "add cli as start point".

**Builds on**: #034 (the tool server and its per-session binding), #942 (permission prompts), #2349 (late confirmations), #2816 (GitHub issue tools),
#2888 (a coordinator's permission rules). All are on main.

## Terms

- **Tool**: one of Micold's MCP tools that a session is offered, except the permission prompt tool.
- **MCP call**: a call of a tool the way the agent makes it today. **Command call**: the same call made by running `micold`.
- **Connected session**: a session whose AI CLI Micold connected to its tool server when it started (today Claude Code and GitHub Copilot; see
  "Which sessions are connected" in the user guide). **Binding**: what Micold gave that session to reach the tool server, with the session's credential.
- **Result**, **refusal**: the structured answer of a call that succeeded, and of one that failed (`category`, `code`, `message`, `next` and the
  optional details, as the user guide lists them). A **pending** refusal is `needs_confirmation` with outcome `pending`: the user can still answer.
- **Tool with a dialog**: a tool for which Micold itself shows the user a dialog in every open window before each change it makes (`stop_session`,
  `interrupt_session`, `delete_session`, `delete_worktree`, `adopt_worktree`). `create_issue` and `comment_on_issue` are not among them: their dialog
  covers later writes too. A coordinator's
  `delete_worktree` that the orchestrator serves shows no such dialog: in that session it is not a tool with a dialog.
- **Always-ask tool**: a tool that the permission rules Micold writes for a session always ask about; today only a coordinator's session has such rules.
  Built in are `stop_session`, `interrupt_session` and `delete_session`, which have a dialog, and `delete_worktree`, `close_unit` and `cancel_task`,
  which have none in a coordinator's session. The daemon configuration can set another list. An **MCP-only tool** is an always-ask tool without a dialog.

## Clarifications

### Session 2026-12-29

- Q: Must a command call obey the rules that the user or the project wrote for Micold's MCP tools in the AI CLI's own configuration, and a sub-agent's
  tool list? → A: No; the user guide says so. Micold's role rules, confirmations and the refusals of FR-013 still apply (FR-014). _(jaro, 2026-12-29:
  "No, document the gap")_
- Q: Does a tool that the `[coordinator] allow` list leaves out become a tool that asks? → A: No. Every connected session starts with all of Micold's
  tools allowed, so only the always-ask list matters to the command (FR-013). _(agent-resolved: crates/micold-core/src/platform/mcp/binding.rs#plan)_
- Q: What if `[coordinator] ask` holds one rule for several or all of Micold's tools, or the session is in a mode that never asks? → A: The rule counts
  for each tool it covers, in every mode (FR-013). _(agent-resolved: docs/user-guide/daemon-configuration.md#coordinator, "Rules that always ask")_
- Q: Does the rule that every coordinator shell command naming `ledger.md` asks also hold for the command? → A: Yes, unchanged: the runtime owns that
  file and a shell line can write to it (FR-012). _(agent-resolved: crates/micold-core/src/coordination/coordinator_permissions.rs#defaults)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Read only the part of a result that matters (Priority: P1)

An agent wants one fact from a long answer, for example which sessions are idle. It runs `micold` in its shell, passes the result to a filter, and only
the filter's output enters its context. It sets nothing up: the command is there, knows the session and is allowed.

**Why this priority**: it is the reason for the feature. With this story alone every tool is usable from the shell and results stop filling contexts.

**Independent Test**: start a session, let its agent run a read tool through the command into a filter, and compare the unfiltered command output with
the answer of the matching MCP call.

**Acceptance Scenarios**:

1. **Given** a new connected session, **When** its agent runs the command for a tool that only reads, **Then** standard output holds one JSON document
   equal to the structured result of the same MCP call, nothing else, and the exit status is the one for success.
2. **Given** the same session, **When** the agent pipes that output to a JSON filter, **Then** the agent's shell shows only what the filter printed.
3. **Given** a connected session of each AI CLI that Micold connects, in its default permission mode, **When** the agent runs the command alone,
   **Then** the command runs without a permission question, as an MCP call does.
4. **Given** a tool whose inputs hold text with quotes, line breaks and non-ASCII characters, **When** the agent passes them through the command,
   **Then** the tool receives the text unchanged.
5. **Given** a call that is refused, **When** the agent runs the command, **Then** standard output is empty, standard error holds the refusal, and the
   exit status is the one for a refusal or error.

---

### User Story 2 - The same rules hold as over MCP (Priority: P1)

The user relies on role rules, on dialogs before something is stopped or deleted, on the coordinator's always-ask rules and on the log. An agent that
uses the command meets each of them; the command is not a way around them. One thing differs: an MCP-only tool is refused by the command, because only
the MCP call can ask the user about it. Rules that the user wrote for the MCP tools in the AI CLI itself are not among the rules that hold (FR-014).

**Why this priority**: without it the feature opens a hole. It ships together with story 1.

**Independent Test**: for a session, make the same refused, confirmed and changing calls by MCP and by command, and compare answers, dialogs and log lines.

**Acceptance Scenarios**:

1. **Given** a role rule set to `block`, **When** a worker runs the command for a call that rule refuses, **Then** it gets the refusal that the MCP call
   gets, and nothing changes.
2. **Given** an open window, **When** a worker's agent asks to delete a worktree through the command, **Then** the same dialog appears;
   Confirm deletes the worktree and the command exits with success; Deny changes nothing and the command exits with the status for a refusal.
3. **Given** a dialog nobody answers within 60 seconds, **When** the command returns, **Then** its exit status is the one for a pending confirmation,
   different from both others, and the refusal it prints holds the request's number. **When** the user then confirms and the agent repeats the call with
   that number, by command or by MCP, **Then** the operation is performed once.
4. **Given** a changing call made through the command, **When** it ends, **Then** the log holds for it what it holds for the MCP call: one line with the caller, tool, target and
   outcome, or none where the MCP call logs none (a coordinator's calls that the orchestrator serves).
5. **Given** a coordinator's session with the built-in rules, **When** its agent runs the command for an MCP-only tool (`delete_worktree`, `close_unit` or `cancel_task`),
   however it writes the call, **Then** the tool does not run, no dialog appears, the refusal has a code of its own and names the MCP call to use, and
   the exit status is the one for a refusal. **When** the agent then makes that MCP call, **Then** the user is asked as today.
6. **Given** a session, **When** anyone looks for its credential in the command's arguments, its output, its error output, its help or the logs,
   **Then** it is not there, also when the call failed.

---

### User Story 3 - Find the command and the right tool (Priority: P2)

An agent that starts in a connected session learns that the command exists and when to prefer it to an MCP call. With the command it lists the tools,
looks up one tool's inputs, and calls it. A tool added to Micold later appears with no further work.

**Why this priority**: an agent that does not know of the command does not use it; but one that is told by a prompt can already use stories 1 and 2.

**Independent Test**: in a new session compare the tools the command lists with those offered over MCP, show one tool's inputs, and read what the
session was told at its start.

**Acceptance Scenarios**:

1. **Given** a connected session, **When** its agent lists the tools with the command, **Then** the names are exactly the tools offered over MCP to that
   session, without the permission prompt tool, each with the first sentence of its description, as one JSON document.
2. **Given** a tool's name, **When** the agent asks the command for that tool, **Then** it prints the tool's full description and its inputs, with types
   and which are required, as offered over MCP, as one JSON document.
3. **Given** a tool added to Micold's catalogue, **When** a session starts, **Then** the command lists, describes and calls it without a change to the
   command.
4. **Given** a connected session, **When** it starts, **Then** its agent has been told, before its first tool call, that the command exists, how to list
   the tools, and that it is worth using to filter, combine or repeat calls, while a single small call is as well made over MCP.
5. **Given** a session that is not connected, **When** it starts, **Then** its agent is told nothing about the command.

---

### User Story 4 - A clear answer where the command cannot work (Priority: P3)

Someone runs `micold` in a regular terminal, in a session of an AI CLI that Micold does not connect, or in a session that started without its tools. The
command says that this session has no access to Micold's tools, and scripts notice.

**Why this priority**: it prevents confusion but adds no ability.

**Independent Test**: run the command in a regular terminal of the application and in a session without a binding, and read message and exit status.

**Acceptance Scenarios**:

1. **Given** a session without a binding, **When** `micold` lists, describes or calls a tool, **Then** standard output is empty, standard error says that
   this session is not connected to Micold's tools, and the exit status is the one for a refusal or error.
2. **Given** a session whose tool server cannot be reached or no longer accepts its credential, **When** the command runs, **Then** it says so within
   10 seconds, with that exit status, and does not hang.

### Edge Cases

- **No input**: `micold` alone, or a request for help, prints how to use it, the exit statuses and an example on standard output and ends with the
  status for success, also in a session without a binding. A call with an empty tool name is an error. A tool that needs no inputs is called without
  giving any.
- **Wrong input**: an unknown tool or input that is not valid is an error, not a success; the tool's own validation messages are passed on. Input that is
  not readable at all is refused before anything is called. A call larger than an MCP call may be is refused with a message.
- **The permission prompt tool** is neither listed nor callable; the command answers as for an unknown tool.
- **Interrupted command**: when the command is stopped while a dialog waits for its first answer, the dialog closes and nothing is done, as when an agent
  gives up an MCP call. An operation the user already allowed runs on.
- **No answer in time**: the command waits at least as long as a terminal session's MCP call may take (120 seconds). When no answer comes, it says that
  the outcome is unknown and that the change may have been made, with the status for a refusal or error. It never repeats a call by itself.
- **A session that stops or deletes itself** through the command gets the `scheduled` answer printed, and the command has ended, before its session ends.
- **Concurrency**: several command calls of one session at the same time, or together with MCP calls, and calls of several sessions, each get their own
  answer. Two sessions in one daemon each act as themselves; a command started in one session never acts as another.
- **A broken pipe**: when the reader of the output stops early (`head`), the call still counts once and the command ends without a crash message.
- **Large results** arrive complete: the command does not shorten them.
- **Restart or resume**: a session that was restarted, resumed or restored has a working command again without a step by the user. A shell or script of
  the same session left over from before acts as that session or gets the message of story 4; it never acts as another session. After the session was
  removed it gets the message of story 4.
- **A `micold` program of the user's own**: in the sessions that Micold starts, the name finds Micold's command, as `gh` finds Micold's `gh`.
- **The command could not be put in place**: the session starts and its MCP tools work as today; its agent is not told of a command that is not there.
- **Session kinds**: terminal and structured sessions, coordinators and workers, and workers in pods of their own behave the same.
- **Browser differences** do not apply: nothing in the web client changes; the confirmation dialogs are the existing ones.

## Requirements *(mandatory)*

### Functional Requirements

**The command**

- **FR-001**: Every session that Micold starts MUST find a command named `micold` in its shell without an installation or setup step, in the local stack
  and in every other daemon.
- **FR-002**: The command MUST be able to list the tools offered to the calling session, to show one tool's description and inputs, and to call any of
  them, except that it refuses to call an MCP-only tool (FR-013). List, description and offer MUST come from the same source as the MCP offer, so that a
  new, changed or removed tool needs no change to the command.
- **FR-003**: The command MUST NOT list or call the permission prompt tool, nor tools of relayed or third-party MCP servers.
- **FR-004**: Every input a tool accepts over MCP MUST be possible through the command, with text arriving unchanged. It MUST be possible to give the
  inputs without putting them in the command's arguments, for long texts.
- **FR-005**: The command MUST print its own usage, with the exit statuses and at least one example of filtering a result.

**Output and exit status**

- **FR-006**: After a success, standard output MUST hold exactly one JSON document, complete. For a call it is equal to the structured result of the
  matching MCP call. For the list it holds, for each tool, its name and short description: the first sentence of its description. For one tool it holds
  the name, the full description and the inputs, as the MCP offer gives them. Only the usage text (FR-005) is plain text.
- **FR-007**: After a list, a description or a call that did not succeed, standard output MUST be empty and standard error MUST hold the refusal with every
  field that the MCP call's refusal has, readable by a program. An error of the command itself (such as wrong usage or no binding) MUST have the same form.
- **FR-008**: The exit status MUST be zero for success only, and MUST tell three outcomes apart: success (also of a list, a description, a request for help
  and `micold` alone); a refusal or error of any kind (also a missing binding, an unreachable server and wrong usage); a pending confirmation. The user
  guide and the usage text MUST name the values.
- **FR-009**: The command MUST wait for an answer at least as long as a terminal session's MCP call may take, and MUST NOT repeat a call by itself. A
  missing answer MUST be reported as an unknown outcome, not as a failure to act.

**Rules, confirmations and log**

- **FR-010**: A command call MUST act as the calling session and go through the same role rules, visibility, policy, confirmation dialogs, follow-ups by
  number and audit log as an MCP call, with the same answers, except for an MCP-only tool (FR-013). A pending request MAY be followed up by either way.
- **FR-011**: The command MUST take the credential from the session's existing binding. The credential MUST NOT appear in the arguments of any process, in
  an environment value, in the command's output, error output or help, or in a log, and MUST NOT become readable by another user than today.
- **FR-012**: In a new connected session, running the command MUST need no permission question that the same MCP call would not need, for each AI CLI that
  Micold connects. What the agent's shell runs beside the command (a filter, a script) stays under the session's own rules.
  Shell rules that Micold writes for a coordinator stay as they are: a command line that names `ledger.md` still asks, as every shell command does there.
- **FR-013**: The command MUST obey the always-ask rules in force for the session: those that Micold writes, or those that the daemon configuration sets
  in their place (`[coordinator] ask`). An always-ask tool with a dialog MUST be called, and its dialog is the question to the user. An MCP-only tool MUST
  be refused before anything is done, without a dialog, with a code of its own and a `next` that names the MCP call to use, and the refusal is logged as
  other refusals are. This MUST hold whatever form the command line takes, a script or a variable in place of the tool's name included,
  and in every permission mode of the session. An always-ask rule that covers more than one tool, such as one for all of Micold's tools, counts for each
  tool it covers.
- **FR-014**: Rules that the user or the project wrote for Micold's MCP tools (`mcp__micold__…`) in the AI CLI's own configuration, and a sub-agent's list
  of allowed tools, do not bind the command: a command call is not refused because of them, and is not asked about. Role rules, dialogs and the refusals of
  FR-013 bind it all the same. A rule for shell commands that covers `micold` applies as to any shell command. The user guide MUST say that a rule for the
  MCP tools does not cover the command, that a sub-agent with a shell can use it, and which shell rule withholds the command.

**Telling the agent**

- **FR-015**: The agent of a connected session MUST be told at its start that the command exists, how to list the tools, and when it is worth using. The
  text MUST add at most 120 words to what a session is told, and MUST NOT appear in a session that is not connected or has no command.
  When the session's own instructions leave no room for the text, the session starts without it (FR-017).
- **FR-016**: Without a usable binding the command MUST say in one message that this session is not connected to Micold's tools, and end with the status
  for a refusal or error.

**Unchanged, documented and proven**

- **FR-017**: The MCP tools, their names, inputs, answers and permissions MUST stay as they are; a session that never runs the command MUST behave as before.
- **FR-018**: The user guide MUST describe the command in the same change: what it is for, listing, showing and calling, output, exit statuses, how it is
  allowed, which tools it refuses and why (MCP-only tools), what else it does not cover, and where it is not available.
- **FR-019**: An end-to-end test over a real orchestrator, daemon and session process MUST have a session's own process call Micold through the command,
  found and allowed as a session finds it, and compare the answer with the MCP call's. It MUST also cover one refusal, one confirmation, one MCP-only
  tool and a session without a binding.
- **FR-020**: That no permission question appears (FR-012) MUST be proven with the real programs, not with a stand-in. For Claude Code, an automated test
  MUST have the real program, started as Micold starts a session and in its default permission mode, run the command through its shell tool, with only the
  model replaced, and see the result without a permission request. For GitHub Copilot, an automated test MUST check the permission that Micold starts the
  session with, and a run of the real program with that permission MUST be recorded in the pull request; if no signed-in Copilot is at hand, the pull
  request and the user guide MUST say that this was not run.

### Out of Scope

- Removing or changing MCP tools; new tools; changes of roles or role rules.
- The permission prompt tool, and third-party and relayed MCP servers.
- A JavaScript or Python library.
- A command for people outside a session, for example on the user's own computer, and a sign-in of its own.
- Connecting AI CLIs that Micold does not connect today (Pi, Codex, OpenCode).
- Allowing other shell programs, such as `jq`, on behalf of the session.
- Changes to the web client.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For 100% of the tools offered to a session, the command lists the tool and shows its inputs, and a call reaches it, except for the MCP-only
  tools, of which 100% are refused with the MCP call to use (with the built-in rules: none in a worker's session, three in a coordinator's). With one more
  tool in the catalogue this holds without another change.
- **SC-002**: For a list of 50 sessions of which the agent needs one name, the text that enters the agent's context through the command and a filter is at
  most 5% of the text that the MCP call adds.
- **SC-003**: In a new session of each connected AI CLI, the first run of the command succeeds with zero setup steps and zero permission questions (for
  GitHub Copilot, measured by the recorded run of FR-020, or reported as not measured).
- **SC-004**: Of the calls that a role rule refuses, that need a confirmation, or that always ask, zero go through by command that would not go through
  by MCP, and every changing call leaves the log lines that the MCP call leaves (a refusal of FR-013 leaves one).
- **SC-005**: A search for the credential in the process list, the command's output and the logs, during and after successful and failed calls, finds none.
- **SC-006**: A command call takes at most half a second longer than the matching MCP call.
- **SC-007**: A script can tell success, refusal or error, and pending confirmation apart by the exit status alone in 100% of the cases in this spec.

## Assumptions

- "Same result" means the structured result. An MCP answer also carries that result as text; where a tool gives a next step, it is a field of the result.
- A failed call leaves standard output empty, because the exit status of a command inside a pipe is usually lost: the filter then sees no result instead
  of a refusal that looks like one.
- A command call is a call of the application's own tool server. A session in the project folder that creates a worktree with it therefore stays within
  constitution Principle III, whose exception is about that tool server; no rule changes.
- A session's binding is already readable by the session's own processes, so the command gives an agent no access that it did not have.
- Whether the shell of an AI CLI needs its own time limit raised for a call that waits for a dialog is for the plan; the dialog's 60 seconds are within
  the usual limit of two minutes.
- The feature is one build milestone: a session needs the command, its permission and the rules around it together.
