# The Micold session daemon

Micold runs your AI-CLI and terminal sessions in a small background service — the **daemon** — that
is separate from the app window. The window (the *client*) is a thin viewer: it draws the terminal
and sends your keystrokes, but it does not own the running process. That separation is what makes
the guarantees below possible.

You never start the daemon yourself. The first time the app needs it, it launches one automatically,
and it keeps running in the background afterward — through closing and reopening windows, and for as
long as you keep using the app. When nobody has been connected for half an hour it stops itself; the
next thing you open starts a new one. Both halves are described below.

## What survives, and what doesn't (User Story 1)

A session is a running process (your AI CLI — `claude`, `copilot`, `pi`, `codex` or `opencode` — or a shell) plus the
interpreted screen it has produced. Both live in the daemon, so:

| You do this | What happens to your sessions |
|---|---|
| **Close the app window** | Every session keeps running. Output keeps being produced and recorded. |
| **The app window crashes** | Same — the sessions are in a different process, untouched. |
| **Rebuild / reinstall the app and relaunch** | The new window reconnects to the *same* daemon and finds every session where it left off. |
| **Reopen a session after any of the above** | You get the **current** screen immediately (a snapshot, not a replay), with scrollback covering the whole time you were away. |
| **Log out / end your login session** | This stops a daemon running directly on your computer, and its sessions become interrupted-resumable. To keep sessions across a logout, run the service [in a container](user-guide/sandboxed-daemon.md#keeping-the-sandbox-running). |
| **Walk away for half an hour** | With no window connected for 30 continuous minutes the daemon stops itself, and its sessions become interrupted-resumable. Reopening the app starts a fresh one — see [below](#it-stops-itself-when-nobody-has-used-it-for-30-minutes). |

Concretely, if you start a long-running build or an AI CLI session that is working through a task,
close the window, and come back ten minutes later, the session is still `Running`, the screen shows
the latest output, and scrolling back shows what happened while you were gone — with no gaps and no
duplicated lines.

### Scrollback is bounded

The daemon keeps a fixed amount of scrollback per session (a configurable line limit). Once a
session produces more than that, the **oldest** lines are discarded first — this happens even while
no window is open, so a chatty session left running for days cannot grow without bound. When you
scroll back, the app fetches history from the daemon on demand; you are never holding the entire
history in the window. If you scroll past the oldest retained line, the view simply stops there
rather than inventing content.

What the app asks for is **the rows a scroll reveals**, plus a screenful of margin in the direction
you are travelling — not everything between there and the live tail. That distinction is the whole
of how fast scrolling back feels: a request sized by how *far* you have scrolled grows as you go, so
the deeper you went the longer the pane stayed blank, and a fast gesture left the daemon working
long after you stopped. A request sized by the viewport costs the same at line 4,000 as at line 40.
The app also remembers what it has already asked for, so a gesture sends one request per screenful
of travel rather than one per wheel notch.

### Why reattach is instant

When a window reattaches, the daemon sends one **snapshot** of the current screen rather than
replaying every update that happened while you were away. From then on it streams only what actually
changes — typically a line or two per update, even while output is scrolling quickly. That is what
keeps reopening a busy session fast regardless of how long it ran unattended.

## What is *not* guaranteed

- **A machine reboot or power loss** stops everything, including the daemon. Sessions do not survive
  a reboot (the processes are gone); when you next launch the app, it starts a fresh daemon.
- The daemon persists the *catalog* (your projects, worktrees, and session identities) to disk, so
  those reappear after a reboot — but a session's live process and its on-screen scrollback do not.

## How it stops, and what it saves first

The service stops in an orderly way in two cases: when it stops itself after 30 minutes with no
window connected, and when it is asked to stop: `SIGTERM`, `SIGINT` or `SIGHUP`
(**Restart service**, logout and a reboot). Both run the same unwind: it stops accepting connections,
**saves the terminal history of every running AI CLI terminal** (one file each, written in parallel,
all of it bounded at 3 seconds so a stuck disk cannot keep the service from stopping), marks the
sessions interrupted-resumable, ends their processes, and only then releases the endpoint. A terminal
with no output since its last save is not written again. After the restart, starting a session shows
everything it held above the "session restarted at" line. A kill without warning (`SIGKILL`, a crash,
a power loss) runs none of this; the periodic save bounds that loss to the last minute.

## It stops itself when nobody has used it for 30 minutes

The service outlives your windows, but not indefinitely. **If no window has been connected for 30
continuous minutes, it stops itself.** Nothing you do brings it back manually — the next time you
open the app, it starts a fresh one, the same way it started the first.

What the timer measures is deliberately narrow: **whether any window is connected, and nothing else.**

- Closing your last window starts the clock. Opening a window — any window, on any project — stops
  it, and closing that one starts it over from zero.
- **A session that is still running does not hold the service up.** This is the part worth knowing:
  leave an agent working and close the window, come back an hour later, and the service will have
  stopped. It is not a bug and it is not lost work — see below.
- Time your machine spends asleep counts. A laptop closed for the night comes back to a service that
  has already stopped, rather than one that stops half an hour after you wake it.

### What happens to a session that was running

Before anything is shut down, every live session is recorded as **interrupted-resumable** — the same
state described under [interrupted-resumable sessions](#interrupted-resumable-sessions-after-any-service-restart)
further down, and reached by the same path an ordinary service restart takes. Opening the session resumes the conversation where it left off.

When the next service starts it resumes, on its own, every session that was running, except one you
stopped. Each keeps its id and worktree. A session is resumed at most 3 times by restarts that follow
each other without it staying up for 10 seconds; after that it shows as failed instead of looping.
After a restart that followed an out-of-memory kill, sessions start one at a time while memory allows
and the rest wait. Sessions an out-of-memory kill took are flagged as lost to OOM. Set
`auto_resume_on_restart = false` under `[daemon]` to get the earlier behavior (every session
interrupted-resumable until you open it), and `resume_max_attempts` to change the 3. The 60-second
target (SC-003) is exercised by the `auto_resume` tests, not measured on a small host.

A session that was running but was not resumed says why: the MCP `list_sessions` and `get_session`
rows carry `resume: skipped: <reason>` (auto-resume off, no conversation found, or the launch refused). A session whose resume budget is spent, or that waits for memory, is reported through its lifecycle and failure reason instead.
The note lives in memory and clears at the next daemon start.

### Why 30 minutes, and why it is not a setting

A background service running for nobody costs memory and battery on a machine you have walked away
from. Thirty minutes is long enough that stepping out for coffee, or closing a window to open another,
never costs you a restart; short enough that an overnight machine is not hosting an idle service until
morning.

It is not configurable, and that is a deliberate omission rather than a missing feature: the value
answers "how long should this machine keep a service running for nobody?", which is not a question
you have the information to answer better than the default — and every answer anyone would pick is
this one. Restarting is cheap and automatic, so nothing is lost by picking the shorter side.

The one place the answer differs is a service running **in a container**, where the container runtime
owns the process lifetime; see [running the session service in a container](user-guide/sandboxed-daemon.md).

### If you click just as it is stopping

You can catch the service at the exact moment it decides to go. The app handles this itself: a
connection that fails because the service is on its way out is retried a second later, and on the
direct placement that retry starts a fresh service. You may briefly see the reconnecting banner. You
will not see an error for it — an error only appears if the problem outlasts that retry, which means
it is a real one.

## Attaching, driving, and the activity badges (User Story 2)

Opening a project **attaches** the window to it: the window starts drawing that project's sessions
and sending your keystrokes to them. Closing the window, or switching away, **detaches** — the
sessions keep running in the daemon (that is User Story 1); detaching only stops the *drawing*.
Because the terminal lives in the daemon, scrolling, selecting text, and resizing the pane are all
handled inside the window against the grid it already has — they cost no round trip to the daemon and
stay responsive even while a session is producing output quickly.

### The activity dot

Every session in the sidebar carries a small **activity dot** next to its name, so you can tell at a
glance what each one is doing without opening it:

| Dot | Meaning |
|---|---|
| **Filled, accent** | **Working** — the agent is actively doing something. |
| **Filled, attention** | **Awaiting input** — the agent's turn ended and it is likely waiting for you. |
| _(no dot)_ | **Unknown** — the daemon has no signal yet (see below). This is deliberate, not a bug. |
| **Hollow** | **Ended** — the session's process has finished. |

The important, and unusual, one is **Unknown shows nothing**. The daemon derives activity from what
the AI CLI itself reports at each turn boundary — the authoritative "I started a turn / I finished a
turn" signal — not from guessing based on how quiet the terminal is (which was measured and does not
work: a session can sit silent for half a minute mid-task). So if that signal isn't reaching the
daemon — you ran a bare CLI outside the app, or the CLI is configured not to emit it — the daemon
reports **Unknown** rather than inventing an "idle" or "needs you" cue it can't stand behind. **A
blank dot means "I don't know", never "nothing is happening."**

"Awaiting input" is a *strong hint*, not a guarantee: a turn can end and then continue on its own
(auto-continuation, or a hook that resumes it), so treat the attention dot as "probably your turn,"
not a hard stop.

### How the daemon knows (and what it never sees)

Each CLI reports differently, and the daemon takes each one's own mechanism rather than a common
guess:

- **Claude Code posts to a loopback listener.** The daemon points each `claude` session at a small
  **loopback-only** listener — bound to `127.0.0.1` on a random port, reachable only from your own
  machine — and `claude` posts a one-line notice to it at each turn boundary. Each session gets its
  own unguessable token; a request without it is refused. It is wired up through a per-session
  settings file the daemon writes, so **your own `claude` configuration is never modified**.
- **GitHub Copilot writes an event log.** `copilot` appends a line to its own session event file as
  it works, and the daemon reads the bytes appended since it last looked, woken by the operating
  system's file-change notification. Nothing is polled on a timer, and no work at all is scheduled
  for an idle session.

Either way the listener or the reader does exactly one thing — report a session's activity — and can
touch nothing else: not your projects, not session input, not the catalog. The notices are never
written to a log (they can carry file paths and prompt metadata). A session the app merely
*discovered* on disk is never watched at all; its dot stays blank until you start it.

The session **title** shown in the sidebar comes from the same terminal stream: the AI CLI
continuously sets the terminal title to the session's generated name, and the daemon reads it
directly and pushes it to every window — replacing an older approach that repeatedly re-scanned a
transcript file. A leading status glyph (the little spinner) is stripped before display; the title
text itself is treated as untrusted and length-bounded. For a session found on disk rather than
started here, there is no live terminal to read, so the title comes from the CLI's own record of the
conversation — `claude`'s transcript or `copilot`'s session state — if it has written one yet.

### The second loopback listener: tools for the AI in a session

Beside the activity listener the daemon binds a **second loopback-only listener**, the tool server
named `micold` (feature 034). It is also on `127.0.0.1`, on its own random port, chosen when the
daemon starts. Where the activity listener only receives notices, this one answers requests: the AI
CLI in a session asks it which worktrees and sessions the project has, and asks it to create,
start, stop or delete them. [Tools for the AI in your sessions](user-guide/agent-tools.md) lists
every tool and what you are asked to confirm.

The two listeners share nothing but the address family:

| | Activity listener | Tool server |
|---|---|---|
| Who calls it | Claude Code's hooks | The MCP client in Claude Code and GitHub Copilot |
| What it does | Records a session's activity | Reads and changes the session's own project, through the same operations a window uses |
| Credential | One token per session, in a per-session settings file | One key per session, in a per-session file under `mcp/` in the daemon's data directory, readable only by you |
| When it is refused | No valid token | No valid key (`401`); the key stops working when its session is deleted, and no key outlives a daemon restart |

A key names one session, so the daemon knows which session is asking and limits every answer to
that session's project. Each session's file is passed to its CLI as an argument, so **your own
Claude Code and Copilot configuration is never modified**. Turning off **Let AI sessions manage
worktrees and sessions** in Settings stops new sessions from being given a key; the listener stays
bound for the sessions that already have one. Every change a session asks for is written to the
log as one line (the caller, the tool, its target and the outcome), never with a prompt or typed
text in it.

When the daemon runs in a container, both listeners are the container's own loopback: neither port
is published, and nothing on your machine outside the container can reach them.

#### Permission prompts of structured sessions (#942, in progress)

The tool server also serves a structured Claude session's **permission prompts**. Such a session
is started with `--permission-prompt-tool mcp__micold__permission_prompt`, so when Claude wants to
use a tool your rules do not allow outright, its CLI calls the tool `permission_prompt` instead of
refusing. Only a structured session's key is offered that tool, and only that session can raise a
request of its own; a terminal session's key is offered nothing new, and its call of the tool
fails as an unknown tool. A structured session's key file gives the CLI the longest wait Node
allows for each call (`2147483647` ms) instead of the usual 120 s, because the daemon holds the
call open until someone answers and never times it out itself.

Each call becomes a **pending request** of that session, kept in memory only:

- Every connected window is sent `PermissionRequested` (the tool, up to 64 KiB of its input, the
  tool call it belongs to, and whether it is a tool request, a plan approval or a question), and a
  window that connects while requests are pending is sent each of them once, with its handshake.
  `PermissionInput` fetches the whole input of a request whose preview was cut.
- The first `PermissionDecision` from any window is the answer the CLI gets, and every window is
  sent `PermissionResolved`. A decision for a request that is no longer pending, belongs to another
  session, does not fit its kind, or leaves a question unanswered is refused with `OperationError`
  and changes nothing. The deny message, the plan note and the answers are never logged.
- **Always allow** also gives the session a rule for that exact request (the same command, file
  path, web host, or tool), which the daemon applies itself to later identical calls of the same
  session; no Claude settings file is written.
- A call the daemon cannot read is denied at once and logged by its tool name, without its input.
  A call whose CLI hangs up is withdrawn from every window.

Until windows can show and answer these requests, the prompts are **off**: a structured session is
started with `--allow-dangerously-skip-permissions` but without the prompt tool, and behaves as
before. Only the daemon's tests turn them on (`DaemonState::set_permission_prompts`); the switch is
never saved.

**Auto mode (#2206).** A structured Claude session can run in **Auto**, the CLI's own permission
mode `auto`, where its classifier approves routine requests and hands the rest to the prompt tool, so
they reach you as the permission cards above. Auto is one more value of the session's permission mode
(Default, Accept edits, Plan, Bypass, Auto): it is chosen when the session is created (the orchestrator's
`create_session` takes `permission_mode`), or switched to at any time with `set_permission_mode`, which
asks the running CLI and keeps the mode only when the CLI accepts it, as for every mode. Every launch
of an Auto session (first start, restart, resume, daemon restart) passes `--permission-mode auto`
beside `--allow-dangerously-skip-permissions` and the prompt tool; Default still passes no mode. A
session recorded before Auto keeps its stored mode: nothing rewrites a Default to Auto.

- **Fallback to Default.** The account, the organisation's settings or the model may not allow Auto, and
  the CLI then starts in Default. When the `init` of a launch in Auto reports `default`, the daemon
  follows it (stored and shown mode Default), sets the session's `auto_unavailable` flag, which the
  session summary and the client API's session row carry, and logs it. The session asks as in Default,
  and later launches carry no `--permission-mode` until the user switches to Auto again. Choosing
  any mode clears the flag. A `default` from a later `status` line, and a switch the CLI refuses or
  answers with `default`, are not a fallback: the answer and the shown mode are the feedback.
- **Reports.** The CLI's report `auto` maps to Auto and is followed like any mode; `dontAsk`,
  `manual` and unknown names change nothing and are logged once per session.
- **Terminals and old daemons.** A terminal session cannot be given Auto (or any non-Default mode):
  its create is refused with the permission-mode sentence of #942 and writes no record. A daemon that
  does not announce the capability `permission-auto/1` (protocol 108) is never sent Auto: the
  orchestrator refuses an explicit Auto create or switch for it with `daemon_needs_upgrade`.

#### Slash commands of structured sessions (#943, in progress)

Each time the daemon starts a structured Claude session's CLI, the first line it writes to the
CLI's input is an `initialize` control request, before any message. The daemon does not wait for
the answer. When it comes, it is kept as one `CommandsReported` note in the session's event history,
at the place where the answer arrived: the commands the CLI offers (name, description, argument
hint, aliases, built-in or not) and the models it offers. Windows receive the note like any other
event, and a window that connects later gets it with the rest of the history. The raw answer is not
kept beside the note. A refused answer, or no answer, adds nothing, and the session runs and takes
messages as before. Each start asks again, and the latest note is the one that counts.

A `SessionUserMessage` that starts with `/` and a command name is sent to the CLI as typed, as
one user message, like any other text, with these exceptions:

- `/model`, with or without a model name, is refused with `OperationError` ("/model is handled by
  the app"). The app's model picker handles it.
- A terminal-only command is refused with `OperationError` ("/<name> needs the terminal"). These are
  `/config` (and its alias `/settings`), `/mcp`, `/agents`, `/login` and `/logout`, plus any command
  the CLI itself marks as terminal-only in its session init.

The daemon reads the session's command list from the latest session init and `CommandsReported`
note its event history holds. A refused command never reaches the CLI. It is not queued behind a
turn in progress and leaves no `UserSent` note. A `QueueEdit` that would turn a queued message into such a command is refused with the same sentence,
and the message keeps its text. The same rules apply to a session's first prompt. A prompt sent
before the CLI's session init has arrived is checked against the documented list above only.

A session's model is chosen with `SetSessionModel { req, session, model }`, where `model` is
`Default` (the CLI's own default) or a model name. The choice is saved with the session, and every
later launch of it, structured or terminal, starts the CLI with `--model <name>` (nothing for
`Default`). Every resume names the session's conversation with `--resume`. What happens to the
running CLI depends on the session:

- **Running and idle.** The daemon writes one `set_model` control request to the CLI and waits up
  to 10 seconds for the answer. The process keeps running and keeps the conversation. If the CLI
  accepts, the choice is saved, every window gets the new catalog, a `ModelChanged` note with the
  model the CLI named goes into the event history, and the request is answered `OperationOk`. If
  the CLI refuses, or does not answer, the request is answered `OperationError` with the CLI's
  reason, and the choice stays as it was.
- **Running a turn.** The choice is saved and answered `OperationOk` at once. The turn in progress
  is not interrupted. The `set_model` request is written when the turn's result arrives, or just
  before the next message if one is sent first. The CLI's answer becomes a `ModelChanged` note, or a
  `ModelRefused` note with its reason, in which case the choice goes back to what it was, unless
  another pick came since. A later pick during the same turn replaces the earlier one.
- **Not running.** The choice is saved and answered `OperationOk`. The next launch uses it.
- **A terminal session.** The choice is saved for the next launch and the request is answered
  `OperationError` ("Model switching is for structured sessions; the choice is used at the next
  structured launch").

Of two picks sent one after the other, the second wins: it is written to the CLI second, and an
earlier pick accepted after it does not replace it in the catalog. A model name is one word of at
most 128 bytes that does not start with `-`. A frame with any other name does not decode.

A Claude Code session's reasoning effort is chosen with `SetSessionEffort { req, session, effort }`,
where `effort` is `Default` (Claude Code's own default, and the user's own Claude Code settings) or a
level such as `low`, `medium`, `high`, `xhigh` or `max`. A level is one word of at most 16
lowercase letters, never `default`, `auto` or `ultracode`; a frame with any other level does not
decode. The choice is saved with the session and listed in its summary (`SessionSummary.effort`),
so every window shows it within a second. Every later launch of the session, structured or
terminal, after a restart, a daemon restart or a switch of kind, starts the CLI with
`--effort <level>` after `--model`. A launch names no level for `Default`, and none when the models
the CLI last reported for the session (in `CommandsReported`, kept in the event history) say the
session's model does not support effort or does not list the level. Claude Code's default applies
then, and a stored choice never stops a launch. What happens depends on the session:

- **Running and idle.** The daemon writes one `apply_flag_settings` control request,
  `{"settings":{"effortLevel":"<level>"}}`, or `null` for `Default` or a level the model does not
  take, and waits up to 10 seconds for the answer. The process keeps running and keeps the
  conversation. If the CLI accepts, the choice is saved, every window gets the new catalog, an
  `EffortChanged` note goes into the event history, and the request is answered `OperationOk`. If
  the CLI refuses, does not answer, or ends first, the request is answered `OperationError` with
  the reason, and the choice stays as it was.
- **Running a turn.** The choice is saved, every window gets the new catalog, and the request is
  answered `OperationOk` at once. The turn in progress is not interrupted and keeps its level. The
  `apply_flag_settings` request is written when the turn's result arrives, or just before the next
  message if one is sent first, and always after a `set_model` request picked during the same turn.
  A later pick during the same turn replaces the earlier one, so only the last is written. The
  CLI's answer becomes an `EffortChanged` note, or an `EffortRefused` note with its reason, in which
  case the choice goes back to what it was, unless another pick came since. A pending permission
  request is left pending.
- **Not running.** The choice is saved, an `EffortChanged` note naming the saved choice goes into
  the event history, and the request is answered `OperationOk`. The next launch uses it. A pick of
  the choice already saved writes no note, and a late answer to an earlier pick never replaces it.
- **A terminal session.** The choice is saved for the next launch and the request is answered
  `OperationError` (`Refused`, "Effort is changed from the structured view; the choice is used at
  the next launch").
- **Another CLI.** The request is answered `OperationError` (`Refused`, "Reasoning effort is for
  Claude Code sessions"). Nothing is saved. An unknown session is `NotFound`.

As with models, of two picks sent one after the other the second wins. Each session has its own
choice: a pick never reaches another session's CLI.

The level the CLI should use depends on the model too. When the CLI accepts a model change, or
refuses one deferred past a turn, the daemon works out the level for the model the CLI now has and
the saved choice. When it differs from the level last sent, the daemon writes an
`apply_flag_settings` request with it: `null` when the new model does not take the chosen level,
the level again on a model that does. It is written at once when the session is idle; a model
picked during a turn has it written at the turn's end, right after the `set_model` request. This
re-apply adds no note: the choice did not change. With the choice `Default`, a model change writes
nothing.

After a `/clear` in a structured session, the CLI starts a new conversation and names it in its
next session init. The daemon saves that conversation with the session, and every later launch
resumes it, after a restart and after a daemon restart. The session keeps its
own id. A session that never cleared resumes its own id. The transcript of the new conversation is
never listed as a second session. A `/clear` typed into a terminal session is not seen: a later
launch resumes the last conversation the structured session saved.

A Claude Code session can switch between a terminal session and a structured session with
`SessionSwitchKind { req, session, to, command, confirmed }`. Only the daemon's catalog changes a
session's kind, and only this way. The daemon ends the session's CLI as `SessionStop` does, then
starts it in the other kind under the same session id, in the same folder, with the same terminals
and sandbox:

- **Conversation.** The new launch resumes the session's conversation (the one a `/clear` started,
  if any). A session whose CLI never recorded a conversation starts a new one. If the resume fails,
  the failure is reported as any failed start is, and the session keeps the new kind, so it can be
  switched back.
- **Model and mode.** Both launches carry the session's model choice. A structured launch carries
  its permission mode; a terminal launch carries none.
- **Kind.** The new kind is saved and goes out to every window in the next catalog. After a daemon
  restart the session comes back in the kind it last had.
- **History.** The event history is kept, and saved under **Save terminal history**, while the
  session is a terminal session. A `KindSwitched` note marks each switch, after the last event of
  the process that ended. What happens in the terminal is not added to it.
- **Queue.** A queue the session has is put on hold and is not delivered while the session is a
  terminal session, or after the switch back, until **Send queued**. A `SessionUserMessage` sent
  while a switch runs is queued on hold too. Neither process receives it.
- **Command.** With `command` set, a switch to terminal types that command into the terminal once
  the CLI is ready for input, as a session's first prompt is typed. Only a terminal-only command is
  allowed (`/mcp`, `/login` and the others listed above).

The request is answered `OperationOk` once the new kind's process has started (or failed to), when
the session already has kind `to`, or when a switch to `to` is already running, so two windows
asking at once switch it once. It is refused with `OperationError` when:

- the session runs another CLI (`Refused`);
- a switch the other way is running (`Refused`);
- `command` is set for a switch to structured, or is not a terminal-only command (`InvalidInput`);
- `confirmed` is false and work is in progress: a turn is running, a permission request is pending,
  or the terminal CLI reports it is working (`NeedsConfirmation`, with a sentence saying what would
  end). Nothing changes. Sent again with `confirmed: true`, the switch ends that work.

## Project and worktree operations run through the daemon (User Story 3)

Adding or renaming a project, creating, renaming, or deleting a worktree, and creating or deleting a
session are all performed by the **daemon**, not the window. The daemon is the single writer of your
saved catalog (`projects.json`), which removes a whole class of problems that two processes writing
the same file at once could cause. In practice this changes three things you can see:

- **Failures are specific and actionable.** When a git operation can't complete — a branch name that
  already exists, a worktree directory that collides, a locked worktree you asked to delete — the app
  tells you exactly what went wrong, with git's own message included where relevant. A delete stops
  the worktree's sessions first. A locked worktree is refused with nothing stopped; on any other git
  failure the sessions are left stopped, not archived, and you can resume them. Deleting a worktree
  also kills long-lived programs first launched from its sessions, such as a build server or an
  editor.

- **Changes propagate to every window.** Because the daemon owns the catalog and pushes updates, a
  second window open on the same projects sees a new worktree, a rename, or a removed session appear
  on its own — you don't refresh anything.

- **An interrupted request never leaves you guessing.** Each operation is sent to the daemon and
  applied atomically before it replies. If the connection drops after you submit but before the reply
  arrives, the app tells you the outcome is **unknown** rather than pretending it succeeded or
  failed — and when it reconnects, it reads the daemon's authoritative state so the window settles on
  what actually happened.

Every session the daemon spawns — a fresh session, one resumed after a restart, a crash respawn, or
a regular-terminal shell instance — resolves the environment-include setting (the same "source my
`~/.bashrc`" mechanism from Settings) in that session's own project/worktree directory, exactly as a
session opened from a running window would. This holds even for sessions the daemon starts entirely
on its own, with no window attached — a crash respawn sees the same environment a fresh launch would.

A couple of current limitations worth knowing:

- Deleting a worktree keeps its git **branch** (only the worktree directory is removed), so a delete
  is always recoverable.
- The scrollback limit in Settings is applied by the daemon; other Settings are still saved locally.

## Reading a location's git changes (#2098)

Two read-only requests serve the web client's Changes view. Neither writes to the repository: the
daemon runs only read-side git commands, never refreshes the index, and answers from the checkout it
owns.

- `ChangeList { project, worktree }` answers the checked-out branch, what the files are compared
  with (the merge-base with the default branch, `unknown` with the reason when there is none, or
  `HEAD` for the project root and for a repository with no commit), how many commits the branch is
  ahead of and behind that base, and the changed files: path, old path of a rename, status, whether
  untracked, added and removed lines, binary and large. `worktree` is the worktree's directory name;
  `None` is the project root. The answer carries at most **1000 files**, sorted by path, plus `total`
  and `omitted` counts.
- `ChangeDiff { project, worktree, path, from, force_large }` answers one file's unified hunks, or
  `binary`, `not_utf8`, `mode_only`, or `too_large` with its line counts. A diff over the size limits
  is sent only when `force_large` is set. A path the request names must be relative: an absolute path
  or one with a `..` part is refused.

A refusal is an `OperationError` of kind `Refused` whose `detail` is `not_a_repository`,
`git_failed`, `invalid_path` or `worktree_dir_gone` (the catalog lists the worktree but its directory
is gone). An unknown project or worktree is `NotFound`. These need protocol version 92.

`ReviewRead { project, worktree_dir }` (protocol 94) answers an entry's review comments, whether a
send is open and its reviewed marks, as `OperationResult::Review`, without the client attaching;
an entry with nothing answers empty lists, an unknown project or worktree `NotFound`. It writes and
pushes nothing; edits stay `ReviewEdit`.
`ChangeIds { project, worktree }` (protocol 95) answers the change id of every changed file of a
location, over the same scope as `ChangeList`: what a reviewed mark (`SetReviewed`) is made on.
`PrChanges { project, number }` (protocol 96) answers a pull request's files as `ChangeList` rows
with each file's change id, from the diff this machine's own `gh` reads; refused as `ReviewStatus`,
plus `pr_too_large` and `github_disabled` (pull request status off).
`PrHead { project, worktree, number }` and `PrFileDiff { project, worktree, number, path, force_large }`
(protocol 97) answer a pull request of the worktree's branch as a review send names it (title, head
branch, state, head commit) and one file's diff with that head; refused as `PrChanges`, plus
`not_found` (no such worktree with a branch), `pr_not_found`, `not_in_pr`, `pr_moved` (pushed to
between the head and diff reads) and `diff_too_large`.

`StartupScriptGet` and `StartupScriptSet { script }` (protocol 101, #2061 M6a3b; announced as the
link capability `startup-edit/1`, and sent to no daemon without it) read and write the
`[startup]` table of the configuration file the daemon started with, answered
`OperationResult::StartupScript { editable, script }`. A write keeps every other key, comment and
`startup.env_file`; an inline script is written owner-only to `web-startup.sh` beside the file; the file keeps its
mode (written through a symlink, no directory mode changed); `script: None` removes the table (refused `env_file_set` while `env_file` is set). The new file is checked as the
daemon loads it, its files included, before it replaces the old one (a refusal puts the inline script
back), and the daemon looks at it at once so `restart_needed` shows; the
script never runs on save. Refused `not_editable` (no configuration file, or a container or pod
daemon, whose file its provisioning builds), `invalid_startup` (blank or over 64 KiB inline text, a
relative path or shell, a missing script file, or a `startup` key that would not load),
`config_invalid` (a key outside `startup` would not load) or `io_failed`. The file keeps its mode
and owner.

## Daemon id, qualified refs and the routed envelope (#1723)

A later orchestrator (#1722) talks to several daemons at once, so every object a daemon reports says
which daemon owns it. The byte-level contract is `specs/orchestrator/contracts/routed-envelope.md`;
this section is the summary.

- **Daemon id.** Lowercase text, 1 to 63 chars, `[a-z0-9][a-z0-9._-]*`, set with `[daemon] id` in
  the daemon's configuration (default `local`). An invalid id is rejected where it is decoded.
- **Qualified refs.** `SessionSummary`, `WorktreeSnapshot` and `ProjectSnapshot` carry `daemon`; a
  session is named by (`daemon`, session id), a worktree by (`daemon`, project, directory name).
- **The routed envelope.** A frame of kind `2` wraps one `ClientMsg` as `{target, conn, seq, msg}`:
  the daemon it is for, a logical connection id, a sequence number (carried as is; ordering and
  resume are #1730) and the message. The handshake stays plain; a link switches to routed frames
  after `Welcome`.
- **Rejection rule.** An envelope with no or an invalid `target`, with an envelope inside `msg`, or
  that is malformed is rejected before `msg` is read and delivers nothing. A row whose `daemon`
  differs from the target is refused by the orchestrator (`RoutedEnvelope::owns`). A routed frame
  on a plain connection, or the reverse, is a codec error (`WrongRouting`).
- **Protocol number.** Version 78 added the qualified rows and the envelope; project identity moved
  it to 80 (79 retired the git credential grants). A daemon and a client on different versions
  refuse each other and the refusal names both. Version 84 (#1732) added the read-only content
  request below.
- **Reading a session's content (protocol 84).** `ClientMsg::ReadStructuredEvents { project,
  session }` asks for a structured session's history once. It takes no attachment, lock or view,
  so it works while another client holds the project and never displaces it (`Attach` would be refused
  `ProjectBusy`). The daemon answers with the history as `live: false` `StructuredEvents` messages
  (the first carries `omitted`; an empty history is one empty message) and pushes nothing
  afterwards, or with `StructuredEventsRefused { session, reason }`: `NotFound` (no such session in
  that project) or `TerminalSession` (not a structured session). Orchestrator and daemons upgrade
  together; the handshake reports a mismatch as `NeedsUpdate`.
- **Following a session's content (protocol 87, #2061).** The same request with `follow: true`
  also pushes each later event to that connection as a `live: true` `StructuredEvents` message,
  still without an attachment, until the connection ends or it follows the session again. The
  orchestrator uses it for the web client's live transcript.
- **"Same project".** `ProjectSnapshot.identity` is how daemons declare they serve one project, so
  the orchestrator never reads a daemon's filesystem. The daemon derives it: the `micold.projectId`
  git config value if set (`override:<value>`), else the normalised `origin` remote (first remote if
  none is `origin`; scheme, user and port dropped, `host:o/r` written `host/o/r`, host lowercased,
  trailing `/` and `.git` removed: `remote:host/o/r`; a remote that is a local path counts as no remote), else `local:<daemon id>:<project path>`.
  Reason: a remote names the repository the same way from every machine, while a path does not.
  Failure case: hosts that differ only by port, or two unrelated repositories that share a remote,
  are merged; set `micold.projectId` to separate them. A repository with no remote is never merged
  with another.

## Sessions are supervised even with no window open (User Story 4)

Because a session's process lives in the daemon, the daemon can watch over it whether or not a window
is attached — and it does. The behaviour is **identical** attended and unattended: closing the window
never changes how a session's exit is handled.

- **A crash restarts automatically.** If a session's process exits unexpectedly (a nonzero exit or a
  signal — a crash, an out-of-memory kill), the daemon relaunches it. For an AI CLI session that
  means resuming the same conversation — the app asks that CLI to resume the session id it owns —
  so a crash mid-task is recovered on its own.

- **A normal exit just stops it.** If the process ends cleanly — you quit the AI CLI, or a shell
  `exit` — the session is left **stopped**, not restarted. Reopening it starts it again on demand.

- **A crash *loop* gives up, loudly.** If a session keeps crashing, the daemon retries a bounded
  number of times (three consecutive restarts) and then settles it in a **Failed** state instead of
  restarting forever. Failed carries a sentence saying how many attempts were spent and what the
  last exit was — `Gave up after 3 restart attempts — last exit: exit status 1.` The terminal pane
  shows that sentence in place of the output it has none of, beside the `restart` control that
  resolves it, and the status bar under it reads `failed after 3 attempts`. A window that attaches
  after the loop ended is shown both, so a loop that ran while nobody was watching is not reduced to
  the word `failed`. It survives until the daemon itself stops (the state is held in memory, not
  written to disk), and you can restart the session manually once you've addressed the cause. This
  is the same limit whether or not a window was open while it was crashing.

- **Teardown reaps the whole process tree.** Closing or deleting a session terminates not just its
  top-level process but any helpers it spawned, so nothing is orphaned in the background.

**A recovered session heals.** A restart that *survives* — the new process is still running on the
next supervision check, rather than crashing again immediately — returns the session to a normal
running state and **resets the crash-loop counter**. So repeated crashes only add up while they are
happening back-to-back; an occasional crash that recovers cleanly never creeps toward the give-up
limit over the session's lifetime. Only a genuine tight loop (crash, restart, crash again before it
could survive a check) exhausts the budget and settles `Failed`.

## One window per project, with deliberate takeover (User Story 5)

Because the sessions live in the daemon, more than one app window can talk to it at once. To keep two
windows from fighting over the same terminal, a project may be **attached** to only one window at a
time. This is per-project, not global: you can have several windows open, each on a different project,
all fully live and never interfering with one another.

- **A second window on the same project is refused — with an offer, not a wall.** If you open a
  window on a project another window already holds, attachment is refused with a message naming the
  current holder and how long it has held it, and offering to **take over**. Nothing happens to the
  other window until you confirm. The refused window says the project is already open elsewhere —
  not that anything was taken from it, which is the other case below and a different sentence.

- **Takeover is deliberate and non-destructive.** When you confirm, the new window becomes the holder
  and the previous one is **displaced**: it shows a banner saying another window took over, stops
  sending input, and goes read-only for that project — but it does **not** close, and its other
  projects are untouched. A "Take over" button on that banner claims the project back the same way,
  displacing whoever holds it now.

- **A holder that goes away frees the project automatically.** If the window holding a project simply
  closes — or crashes — the project becomes attachable again with no ceremony and no service restart.
  The next window to ask for it just gets it.

- **A window never displaces itself.** A window whose connection dies reconnects on its own, and for
  a moment the service can be holding the project for a connection that no longer exists — the
  window's own. Both the refusal and the displacement name the *window* that holds it, not just the
  build, so a window recognises its own superseded connection and simply reclaims the project.
  Nothing is shown and nothing is asked, because there is no other window to ask about. Two
  genuinely different windows of the same build are still two windows, and still displace each
  other.

### Detecting a dead connection

An ordinary close sends a clean disconnect, so the daemon frees the project at once. A **half-open**
connection is trickier: if a window's machine loses power or its network drops, no disconnect ever
arrives and the socket would otherwise sit there forever, with the window still showing the last
screen as though it were live. To prevent that, the window sends a lightweight keepalive probe every
few seconds and expects a prompt reply; if the service goes silent past a short deadline, the window
declares itself **disconnected within ten seconds**, stops presenting the stale screen as live, and
shows a banner. It then reconnects on its own in the background, and on reconnect re-reads the
service's authoritative state rather than replaying whatever it missed — so the window always settles
on what is actually true, never on a guess.

### Trying it with a second window

To see the exclusivity behaviour, launch a second app instance pointed at the same project while the
first is open: the second is refused with the takeover offer. Confirm the takeover and watch the first
window drop to its read-only "taken over" banner while the second becomes live. Close the second, and
the first can take the project back from its banner. Two instances on two *different* projects, by
contrast, both stay fully live.

## A version mismatch fails loudly, and recovers (User Story 6)

The window and the service talk over a versioned contract. When you rebuild and relaunch the app but
an **older service is still running** from before the rebuild, the two no longer agree on the
contract — and rather than misbehave subtly, the window refuses to connect and tells you exactly what
happened.

- **The diagnostic names both sides.** The banner says the running service speaks one contract
  version while this app speaks another, and includes the service's build string — enough to see at a
  glance that a stale service is the problem.

- **One click fixes it.** The banner offers **Restart service**. Choosing it stops the old service
  and lets the app start a fresh one that matches, then reconnects — no command to type, no manual
  process hunting. Because a mismatched window can't even complete the handshake, the app stops the
  old service directly rather than asking it politely.

- **Your sessions survive the restart; live processes do not.** Restarting the service stops the
  processes it was hosting, and the banner says so plainly. But the sessions themselves are durable:
  after the restart they come back in the **interrupted-resumable** state below, ready to continue.

### After installing an update

Installing an updated package replaces the service binary on disk, but not the copy already running
in memory — that only happens when something actually restarts it. Most releases don't change the
version-mismatch contract above (only wire-breaking changes do), so they show a different, milder
banner instead: **"A newer session service is installed."** It names both builds and offers the same
**Restart service** action, but doesn't warn about sessions being put at risk — the two builds still
speak the same contract, so nothing is actually incompatible, only stale. Until you restart it (or log
out, or reboot), the service keeps running the version it was already running, even though the app you
just relaunched is newer.

### Interrupted-resumable sessions after any service restart

Whenever the service starts and finds sessions that were running when it last stopped — whether from
the version-mismatch restart above, a crash, or a reboot — it does **not** relaunch them. Doing so
would make an agent take action you never asked for. Instead each such session is shown in a distinct
**interrupted-resumable** state:

- It is visibly different from a *running* session and from one you *deliberately stopped* — you can
  tell at a glance which sessions were mid-flight when the service went down.
- Nothing restarts on its own. A single explicit action (opening the session) resumes it, continuing
  the prior conversation exactly where it left off.

This is the safety guarantee behind the whole restart story: **a service restart can never cause an
agent to do anything without you asking.**

## Cloning a repository: `RepoClone` (feature 686)

`ClientMsg::RepoClone { url, dest }` (protocol 51) asks the daemon to make sure `dest` holds a clone
of `url`: it clones into `.partial-<name>-<rand>` beside `dest` and renames on success, so a failure
leaves nothing behind, and it fetches when `dest` already exists. The answer is
`DaemonMsg::RepoCloned { dest }` or `DaemonMsg::RepoCloneFailed { dest, failure }` with the failure
classified as authentication, a full disk, an unreachable remote or other. Git never prompts
(`GIT_TERMINAL_PROMPT=0`). `dest` must lie under `storage.clone_root` of the daemon's configuration file (`/data/repos` in a
Kubernetes pod; a daemon without it refuses every clone, and the refusal names the key; the old
`MICOLD_REPOS_ROOT` variable is ignored). Two requests for one `dest` run one after the other.

## Scoped git credentials (feature 1002, #1530)

A sandboxed daemon (in a container or a pod) holds no git identity of the user. Its credential
helper (`micold-daemon git-credential`) chooses the token for a repository from the daemon's
configuration at git time; the pasted tokens are checked and stored by the application's Settings.
The grant messages (`GitCredentialGrant`, `GitCredentialRevoke`, `GitCredentialTargets`) were retired
in protocol 79 (the current version is 80). The token is never logged (`SecretToken`'s `Debug` is redacted) and never written
where git could keep it.

## Orchestrator mode (#1724)

`micold-daemon orchestrator` starts the same binary as a registry of daemons instead of a session
host. It binds its own local socket (`orchestrator.sock`, beside the daemon's), accepts daemon links
and lists them. It hosts no session: it builds no session state, starts no supervisor and spawns no
PTY or child process. `micold-daemon` with no argument (or any other first argument) is the daemon,
unchanged.

A daemon opens a link with a version-stable JSON *announcement* (id, kind, name, protocol version,
capabilities, optional tenant), the orchestrator answers with a verdict, and on `Accepted` the link
continues with the usual `Hello`/`Welcome` handshake. The orchestrator then lists the daemon with
these fields: `id`, `kind`, `name`, `protocol_version`, `capabilities`, `health`, `last_seen` (unix
seconds) and `tenant` (`default` when the daemon announces none). A connection whose first frame is
`{ "query": "list" }` is answered with `{ "daemons": [...], "orchestrator_version": N }`, sorted by
id, and closed. The orchestrator hosts no session: a client (a connection whose first frame is a
plain `Hello`, protocol 83) sends routed frames naming a daemon, and the orchestrator relays them
over that daemon's link, as opaque bytes, to a virtual client connection the daemon serves with
its ordinary connection code, and relays the answers and streams back. A request naming an unknown,
`needs-update` or offline daemon is refused with that reason; a request in flight when the link
drops is answered `OutcomeUnknown`, and the conversation ends `daemon-offline`. The wire shapes are
in `specs/1724-orchestrator-registry-daemon-link/contracts/link.md` and
`specs/orchestrator/contracts/client-routing.md`.

The orchestrator pings each link with `LinkPing { nonce }` every 3 s when the link is idle; the
daemon answers `LinkPong { nonce }` (protocol 81). Any frame counts as an answer. A link silent for
9 s (checked every second) is listed `offline` with `last_seen` left at its last answer; the entry and
its link stay, and the next frame of any kind brings it back `online` and advances `last_seen`. Other
daemons are unaffected.

A daemon whose protocol version differs from the orchestrator's, older or newer, is refused with
`Refused { reason: "version_mismatch", orchestrator_version, daemon_version, message }`; the message
names both numbers (`daemon <id> speaks protocol version 81; this orchestrator speaks 82`). Its id
is listed `needs-update`, and the record then carries `orchestrator_version` beside its own
`protocol_version`. A daemon on the current number whose `Hello` carries another schema hash is
refused at `Hello` and listed the same way. A refusal for the build (`BuildMismatch`) or for
authentication leaves the registry unchanged. A mismatch never overwrites an id that has a live link:
the claim is refused and that record and link stay as they were. If the id's link is open but silent
(`offline`), the silent link is closed and the record becomes `needs-update`. A `needs-update`
daemon that links again on the current version becomes `online`.

One daemon id has at most one live link (FR-007). A second link that claims an id whose link is
open and answering is refused with `Refused { reason: "already_linked", ... }` (`a link for daemon
<id> is already open`); the first link and its record are untouched. A claim is accepted, and
replaces the old link once its `Hello` is confirmed, when the old link's transport has closed (at
once: the id does not wait for the deadline, though the record still turns `offline` at it if no
new link arrives), when the old link is open but silent (`offline`: it is then closed), or when the
id has no link. An accepted announcement *reserves* the id until its `Hello`: for up to 9 s
(`LIVENESS_DEADLINE`) a rival claim is refused `already_linked`, and a link that sends no `Hello` in
that time, or closes, releases the id with no record change. If a silent old link answers while a
new link's reservation is pending, the old link keeps the id and the new one is closed. Claims are
taken under one lock, so of two daemons claiming one id at the same moment exactly one is accepted.

The registry is saved to `orchestrator/registry.json` under the data directory
(`{ "version": 1, "daemons": [...] }`, owner-only) after every change, whole: it is written to a
temporary file, synced and renamed over the old one, so a crash leaves the old registry or the new
one, never part of either. Saves go through one saver that skips a snapshot older than the last one
it wrote. A failed save is logged to stderr (`orchestrator registry <path> could not be saved:
<reason>; the previous file is kept`); the registry in memory stays right, links keep working and
the next change saves again. At start the file is loaded: an absent file is an empty registry, and
every saved daemon is listed `offline` (a saved `needs-update` too) until it links again, when its
record is updated in place. A file that cannot be read or parsed fails the start with exit status 1
and `orchestrator registry <path> is unreadable: <reason>`; the file is left untouched. The
orchestrator keeps no session state: sessions stay on their daemons, which keep running them while
the orchestrator is down.

The orchestrator never dials a daemon (FR-008): daemons dial it. Its one connect is a start-up probe
of its own socket (`singleton::acquire`), to refuse a second orchestrator on the same path. Three tests
hold that. A source scan (`tests/orchestrator/no_outbound.rs`, every platform) fails on a whole-word
`connect`, `Stream::connect`, `open_pipe` or `dial`, a `connect_*` helper, or a path into a dialing
module under the orchestrator's source directories, allowing only that probe (and the pure, I/O-free retry rules of `orchestrator/dial.rs`, #1725, which a second test keeps free of I/O). On Linux
(`tests/orchestrator/netns.rs`) the link and heartbeat tests re-run under `unshare -rn`, a network
namespace with no interface up, and again under `strace -e trace=connect`, which must show a connect to
`orchestrator.sock` and to nothing else. Those runs skip, saying why, where unprivileged user
namespaces or `strace` are unavailable.

## Linking to an orchestrator (#1725)

A daemon with `[orchestrator_link] enabled = true` dials the orchestrator and is listed `online` there.
The orchestrator never dials a daemon; this is the daemon's side of that link.

For a host daemon the dial goes straight to the local orchestrator socket:
`socket` from the table, else `orchestrator.sock` beside the daemon's own socket. The daemon runs one
background task, started once its listener is bound and never awaited, so a client is served as fast as
without it. The task:

1. connects (an absent or closed endpoint is not an error: it waits and tries again);
2. writes the announcement (id, kind, name, protocol version, capabilities) and reads the verdict;
3. sends `Hello` and reads `Welcome`;
4. answers each `LinkPing` with a `LinkPong` of the same nonce. Any frame it receives counts as proof
   of life; nine seconds of silence, an end of stream or an error is a lost link.

A container, SSH-host or pod daemon dials `orchestrator.sock` in its pinned runtime directory
(`/tmp/micold-<uid>`, beside the socket `remote bridge` uses), and the holder of the SSH connection to
it forwards that socket to the orchestrator's own (`ProvisionOptions.link`, a `LinkRequest` naming the
local socket). The start sequence's start step (`provision::start_step`) then:

1. for a user-config reach, runs `ssh -G` and refuses the link when it fails or shows a
   `localforward`, `remoteforward` or `dynamicforward` line: `ClearAllForwardings` cannot be scoped to
   all but one `-R`, so dropping it would open those too (a pinned reach uses `-F none` and skips this);
2. runs `micold-daemon remote prepare-link` (`argv::prepare_link`), which resolves the pinned
   endpoint, creates or verifies the directory (`0700`, owner; never repaired), removes
   `orchestrator.sock` whatever listens there, and prints its path;
3. builds `argv::LinkForward` from that path and the local socket (both absolute, no `:`, whitespace
   or control character) and opens the bridge with `argv::bridge_with_link`: the bridge's argv plus
   `-o ExitOnForwardFailure=yes -R <remote>:<local>`, without `ClearAllForwardings`, and no other
   forward. `argv::Forward` has two shapes only, the install relay and the link.

Any refusal fails the start as `FailureCause::LinkForward` with its sentence; a forward the remote
sshd will not bind (`AllowStreamLocalForwarding no`) ends the bridge with ssh's `remote port
forwarding failed`, reported the same way with ssh's text. The connection is never opened without the
forward. The client sets the request on every SSH, container and pod connection of a Unix client. The
forward needs a Unix remote (feature 489); `packaging/basic/sshd_config` sets
`AllowStreamLocalForwarding remote` and `StreamLocalBindUnlink yes`.

A lost link is dialled again without a restart, after 1, 2, 4, 8, then 15 seconds (the delay of the
SSH reconnect). The first delay after a lost link may grow by up to 20 %. A refusal waits 15 seconds
(plus up to 20 %) and does not grow that delay. The task logs a state change once (`orchestrator link
up`, `orchestrator link lost`, a refusal with its reason, `orchestrator link not linked` when a
refused daemon's orchestrator goes away), never every retry. It reads only the
configuration and holds no lock a session waits on, so an orchestrator outage never touches a session.

The refusals a dialer meets are `VersionMismatch` and `AlreadyLinked` in the verdict, and a
`DaemonMsg::Refused` after `Accepted` (`HelloRefused`); each waits the capped delay with its jitter
(`RetryPolicy::after_refusal`) and leaves the connect backoff where it was. The task's status cell
(`orchestrator_link::LinkState`) holds the status, the refusal's sentence, when the status was entered
(a retry refused the same way keeps the first time) and how many dials reached the endpoint.
`runtime_status` mirrors it into `status.json` as an optional `link` object, `{ "state", "since",
"detail" }` (`ssh::status::LinkStatusReport`; `STATUS_VERSION` is unchanged and an older file without
it still parses). `state` is a word (`not-linked`, `linking`, `linked`, `refused-version-mismatch`,
`refused-already-linked`, `refused-hello`), not an enum, so a reader meets a newer state without
refusing the file. `micold-daemon remote status` prints the JSON line on stdout, which the client
parses, and the state with its detail in words on stderr.

While the orchestrator is down or restarting, every session keeps running and producing output and
every client stays connected: the link is the only thing that ends, and the daemon logs
`orchestrator link lost` once. When the orchestrator listens again the daemon links by itself, with
no restart, within 16 seconds (the 15-second capped delay plus the dial). An orchestrator restarted
on the same registry lists the daemon as the record it restored, `offline` until the re-dial and then
`online`: the old link ended with the old process, so the claim is not refused as already linked and
no second record appears.

The orchestrator's own sends during the handshake (the verdict, `Welcome`, a `Hello` refusal) are
bounded by the same 9-second deadline as its pings (`send_bounded` in `orchestrator/link.rs`). A dialer
that keeps the connection open and stops reading is dropped at the deadline, and the id it reserved
is free for the next claim.

### Resumable conns (#1730, protocol 98)

A lost link no longer ends the orchestrator's routed conns. Each direction of a conn numbers its
frames densely from 1 (`RoutedHeader.seq`) and its sender keeps them in a bounded backlog
(`micold_core::fleet::resume::Backlog`, 65,536 frames or 64 MiB) until the receiver
acknowledges them with `LinkAck { conn, seq }`, at most every second or every 256 frames. On loss
both sides park the conns for `RESUME_WINDOW` (15 minutes): the daemon's virtual conns keep serving
(their output is numbered and kept, so a session never waits on the network), and the
orchestrator's hub keeps each route and queues what its client sends. The next link's announcement
carries `streams`, one `ConnPosition { conn, oldest_seq, next_seq, inbound_last, ended }` per
parked conn; after `Welcome` the orchestrator answers `LinkResume { conns }` with the last seq it
received on each conn it still holds. Each side then resends what the other lacks; when the daemon's
backlog no longer reaches back far enough it first sends `StreamGap { frames, bytes }` on the conn,
which the orchestrator forwards to the client (`stream_gap` on `/api/ws`). A conn only one side holds
is closed (daemon) or ended `daemon-offline` (orchestrator). Past the window the orchestrator ends
the routes as it did at loss before: `OutcomeUnknown` for each pending request, then
`StreamEnded(DaemonOffline)`. The contract is `specs/1730-tls-websocket-resumable-link/contracts/resume.md`;
the `orchestrator_resume` suite cuts the link, on the Unix socket and on the mTLS WebSocket, with a proxy that stalls without closing; its ignored tests (`--include-ignored`) run a 5-minute outage and the 20 x 60 s soak.

A daemon behind a forward is reachable only while the connection that holds it is open. When the
app's `ssh` ends (closed, killed, or the network gone), the orchestrator's end of the link closes and
the record is `offline` within 10 seconds (the 9-second heartbeat deadline plus the 1-second check);
the daemon's end ends too, by the end of the stream or at the same deadline, and the daemon logs
`orchestrator link lost` once and keeps running, sessions and all. While the forward is down its dials
find a stale `orchestrator.sock` (the dead session's, nothing accepting) or none: that is a connect
failure (`dial_address` gives `Ok(None)` or an error), not a refusal, so the state stays `not-linked`,
no attempt is counted, nothing is logged per retry, and the delay grows 1, 2, 4, 8, 15 seconds to its
cap. Reopening the connection runs `prepare-link` again, which removes whatever socket is there (even
one an old `sshd` session still holds after the app's `ssh` was killed with `SIGKILL`), and the next
dial links: `online` within 16 seconds (the capped delay plus the handshake), the same daemon process,
the same record. The `ssh_real_link` suite measures both bounds against a real `sshd`, after a
`SIGTERM` and after a `SIGKILL` with an immediate reopen.

### The TLS WebSocket carrier (#1730)

A daemon whose `[orchestrator]` table holds `cert_file` and `key_file` links over a TLS WebSocket
instead of the local socket: TCP to the `url`'s host and port (443 by default), TLS 1.2 or 1.3 on
rustls with the `ring` provider, trusting only `ca_file` and presenting its certificate, then
`GET /link` with `Sec-WebSocket-Protocol: micold-link` (any other path is a 404, a missing
subprotocol a 400). Binary messages carry the link's byte stream, so the length-delimited link
protocol above runs over it unchanged: preamble, verdict, `Hello`/`Welcome`, resume, pings, acks and
routed frames. A Text message or a Close ends the carrier as a lost link.

The orchestrator's `[link_listener]` requires a client certificate chaining to `client_ca_file`.
It reads the identity from the certificate (#1729 issues to this profile):

- daemon id: exactly one subject-alternative-name URI `urn:micold:daemon:<id>`;
- tenant: at most one URI `urn:micold:tenant:<id>`;
- serial: the certificate serial, lower-case hex without leading zeros.

Between the preamble and `Accepted` it refuses, in order: a certificate naming no identity
(`certificate_identity`), an announced id or tenant other than the certificate's
(`identity_mismatch`, `tenant_mismatch`), and a serial its revocation source reports
(`revoked`); then the version and `AlreadyLinked` checks run as before. Each refusal is logged with
the daemon id and serial. The record's id and tenant are the certificate's. The revocation source is
an interface with an empty default until the CA's store is wired to it.

The daemon's `remote status` tells a certificate failure apart from an unreachable orchestrator:
`state` `tls-failed` with `reason` `expired`, `unknown-ca`, `hostname-mismatch`, `revoked`,
`bad-credentials` or `other`, and `carrier` `tls-websocket`. A TLS failure waits the refusal delay
(15 s, jittered) before the next dial; an unreachable orchestrator the connect backoff (1, 2, 4, 8,
15 s). Certificate, key and CA files are read at every dial and, on the orchestrator, again whenever
one changes on disk.

## Memory sampler and the memory message (#2383)

The daemon samples its cgroup's `memory.current`, `memory.max` and `memory.events` and logs the
deltas of `oom`, `oom_kill` and `max` (target `micold_daemon::memory`). It pushes `DaemonMsg::Memory`
when `percent_used`, the event counters or availability change, and answers `ClientMsg::MemoryRequest`
with the same message. The orchestrator relays it as the `memory` field of `daemon_details`, and the
web client shows a warning above 85% (see [the web client guide](user-guide/web-client.md)). Without
cgroup files the snapshot is `None`: logged once, no error shown.

## Finding the logs and recent errors

When something misbehaves, the overflow menu's **"Session service diagnostics"** asks the service two
things and shows the answers:

- **Where it logs.** Depending on how it was started, the service logs to your terminal or to a
  size-capped rotating file under your user data directory — the diagnostic tells you which, and the
  file path when it's a file.
- **Its recent errors.** A short list of the most recent warnings and errors the service recorded, so
  you can see what went wrong without hunting through a log file.

Logs never contain terminal output or anything you typed — sessions are referenced by identity and
state only, so credentials and code in a session are never written to a log. Total log size is
hard-capped, so the log can't grow without bound even if the service runs for weeks.

## The start script's files (#1533)

When the configuration has a `[startup]` table, the daemon runs the script before it listens and
keeps these files in its data directory (user guide: *The daemon configuration file*):

- `startup-result.json`: how this start's run went (`Ok`, `Skipped`, `Warned` or `Failed`, the reason,
  the last 200 lines of output). Deleted at the start of each run and rewritten before the daemon
  listens or exits, so it always describes this start. The output may contain secrets the script
  prints. Mode `0600`.
- `startup.done`: `{"hash": ...}`, written after a successful run with `run = "once_per_container"`.
  The hash covers the shell path, the script and the `env_file`. Mode `0600`.
- `startup.lock`: held while a start reads the record and runs, so a second start waits.
- `startup-env.json`: the names (never the values) of the variables the script exported. Mode `0600`.
- `startup-env.dump`, `startup-env.before`: transient dumps of the environment, removed after the run.

## Surviving logout: run the service in a container

Closing the window always leaves your sessions running — that is the whole point of the daemon. A
full **logout** is different: when your login session ends, the system tears down what you were
running, and a session service running *directly on your computer* goes with it. Its sessions are
not lost; they come back as **interrupted-resumable** the next time you open the app, exactly as
after any other service restart (see [Interrupted-resumable sessions](#interrupted-resumable-sessions-after-any-service-restart)).

**A service running directly on your computer does not survive logout, on any platform.** The app
does not offer to make it. A container daemon's form in Settings → Daemons still has a *Keep sessions running after I
sign out* checkbox, but it is the **container's** setting: with the direct placement selected the
control says plainly that it cannot be honoured there, rather than quietly doing nothing.

### What to do instead

Run the session service **in a container**. A container runtime is a service the platform already
keeps running across logout and reboot, so a sandbox with its keep-running setting on comes back on
its own. Turn it on in Settings → Daemons; see
[Running the session service in a container](user-guide/sandboxed-daemon.md) for what it can and
cannot see, which runtimes work, and what to do when it will not start.

That is the supported way to keep sessions across a logout, and the only one.

### Why the direct placement no longer offers it

An earlier release did offer it on Linux, through a menu item that registered the service with your
own `systemd --user` manager (`loginctl enable-linger`, then a socket unit). That registration made
the *service manager* a second thing that could start the daemon — which is exactly what this
release removes: the app is now the only thing that ever starts a session service. A promise that
depended on the registration could not outlive it.

If you enabled that option on a previous release, there is nothing to undo by hand. The upgrade
removes the unit files, and the app clears the leftover per-user enablement the first time you open
it, without asking.

## Where the service runs (feature 027)

The daemon has a **placement**: where it runs. Until this feature there was only one, and it was
assumed rather than described.

This section is the *model*. For turning the container placement on, what it can and cannot see,
which runtimes work, and what to do when it will not start, see
[Running the session service in a container](user-guide/sandboxed-daemon.md); the switch itself
lives in Settings → Daemons, described in
Settings.

| Placement | What it is | Reached over |
|---|---|---|
| **On this computer** (default) | A detached host process, spawned by the app on a cold start | A Unix socket in a `0700` directory |
| **In a container** | A container on this machine, seeing only your registered projects | An SSH connection to the container's sshd on a loopback port (feature 806; before it, loopback TCP with a shared secret) |
| **On another computer** | A daemon on an SSH host you own (feature 489) | An SSH connection to the host |

The last row is why the model exists as a model. Adding the variant now costs one `match` arm per
site and forces every placement-dependent decision to be *stated*; adding it later would mean finding
every place the host process was assumed by omission.

Feature 491 turns the placement into a **registry**: the app keeps a list of daemons, at most one on
this computer and any number in containers, each with its own connection, and every worktree is bound
to one of them. A daemon that is stopped or unreachable affects only the worktrees bound to it. The
single placement above is the one-entry case of that list, and an upgrade migrates it to exactly that.
See [Running a host daemon and container daemons
together](user-guide/sandboxed-daemon.md#running-a-host-daemon-and-container-daemons-together).

### Why the container is not reached over a socket

A bind-mounted Unix socket does not survive Docker Desktop's file sharing on macOS or Windows — that
layer passes file *contents*, not socket semantics. Socket-only would therefore mean Linux-only. So
the sandbox listens on loopback TCP, which every platform forwards the same way.

That transport carries none of the protection a `0700` directory gives: any local process can connect
to a loopback port. What replaces it is a shared secret, generated per sandbox start, written `0600`
and bind-mounted read-only into the container. The guarantee moves from "you cannot reach it" to "you
cannot answer for it", and the filesystem permission is still what enforces it. This is why the wire
protocol grew an authenticated handshake — version 6 when the sandbox landed, version 7 after the
repository-root query the container placement also needed (below), version 9 after a window became
nameable on the wire so it could stop displacing itself, and version 10 after Pi joined the AI CLIs
a frame can name. It is version 60 today: the later bumps are listed beside `PROTOCOL_VERSION` in
`crates/micold-core/src/platform/protocol/version.rs`. Version 43 gives every session summary the agent runs
its AI CLI reported against it (`agents`); version 46 removes worktree provenance and the worktree
attach messages (`user_created`, `AttachItem::Worktree`, `NeedsWorktreeAttach`); version 47 gives every session summary the session that spawned it (`origin`). Version 21 lets a window report the session it
has in view (`WindowView`) and gives every session summary its count of attention events
(`attention_seq`); version 22 adds the pull request switch (`pr_status_enabled`) and the
merged-branch question (`MergedBranchCheck`); version 23 lets a window claim an attention event
(`AttentionClaim`) and the service grant it once (`AttentionGranted`); version 24 gives every
session summary whether it is unread (`unread`); version 25 lets a window ask for a session to be
shown after a click on its notification (`SessionReveal`), which the service forwards to one
window (`RevealSession`); version 26 adds the Wayland activation token of the click
(`activation`) to both, which the service forwards unread; version 27 adds the Desktop notifications switch
(`desktop_notifications`) to the service's settings. Version 30 adds `SessionRestart`, the AI CLI's
manual restart, which the service handles as `SessionStart` after re-sourcing the session's
environment-include script. Version 56 adds the GitHub issues switch (`github_issues_enabled`) to the
service's settings; while it is off the MCP `create_worktree` refuses `github_issue` before any GitHub
request. Version 60 adds each project's Jira base URL (`jira_base_urls` on the service's settings,
keyed as the project's Jira connection is) and the one-project change that sets or clears it
(`SettingsSet.jira_base_url`). The service owns the map: it merges each change into the map in the
settings file inside its write, so two windows saving different projects keep both, and pushes the
merged map to every window. It never reads the values otherwise; a stored value that no longer parses
is dropped when the file is read and never sent.

### The lifecycle

Enabling the sandbox does not start it on the spot; the next launch does. From then on each start
runs: **probe** the runtime → **acquire** the image → **adopt or create** the container → **start**
it → provision and connect (see [Provisioning a daemon behind SSH](#provisioning-a-daemon-behind-ssh-feature-806)).

The adopt step matters more than it looks. A sandbox outlives the app by design, so on almost every
start there is already a container with our name. It is reused if it is ours, started if it is ours
and stopped, and **replaced** if it was built from a different image or a different source tree —
replaced rather than accumulated beside, because a second container would leave the first holding the
control port and the state directory.

### What it does not do

It never falls back. A sandbox that will not start is an error with a cause and a remedy, and running
without it is a choice the user makes for that occurrence — never a substitution the app performs
because the alternative was easier. If the app ever silently connected to a host process after a
sandbox failed, the feature would be gone and nothing would report it.

### Who answers "is this a git repository?"

With the service in a container, the app can no longer answer that question for itself: the folder
you picked is a host path, and the app's own `git` sees a machine the sessions do not run on. So the
question goes to whoever can see the folder the way the sessions will — the service — over the wire
(`RepoRootQuery`/`RepoRoot`, the addition that moved the protocol to version 7). On the default
placement nothing changes: the app still answers locally, because there it *is* the machine that
runs the sessions.

### State

The service's data directory — `projects.json`, per-project state, logs — is mounted from your own
data directory rather than kept inside a runtime-managed volume. Two reasons: the app has to read the
registered project list *before* the sandbox exists in order to know what to mount, and your data
stays somewhere you can see and back up.

---

*This document covers the daemon feature end to end (User Stories 1–7), plus feature 027's placement
model.*

## The remote helper (feature 489)

`micold-daemon remote bridge` is what the client runs over `ssh` on a remote host: it connects its
stdin and stdout to the host's own daemon endpoint, starting the daemon first when none listens, and
writes nothing to stdout but relayed bytes. `micold-daemon remote prune --keep <n>` removes older
build directories under `~/.micold/remote/`. Neither opens a network port.

## Provisioning a daemon behind SSH (feature 806)

A container daemon no longer runs from an image built per app version. It starts from the **basic
image**, and the client puts the daemon in it over SSH, the way it does for a remote host (feature
489). One sequence, `micold_core::fleet::provision`, serves every target that has an SSH server: a container
today, a 489 remote host, and the Kubernetes pod of #686 (the module names no container runtime).

### The sequence

A target is described by a `ProvisionTarget` (how to reach it, who owns it: `Ownership::AppOwned` or
`Ownership::UserHost`, and `Egress`). `provision::run` then runs these steps in order and emits a
`ProvisionEvent` as each is entered, with the percent while copying; the daemon's row shows them
live:

| `Step` | Row text | Notes |
|---|---|---|
| `Acquire`, `CreateContainer` | getting the image, starting the container | run by the container runtime before the hand-over; same event sink |
| `Reach` | connecting to the SSH server | the only step that repeats, and only while the server is "not up yet", inside its bound |
| `Probe` | checking the daemon build | |
| `Copy` | copying the daemon | only when the target lacks this client's build; a warm start copies nothing |
| `InstallAiClis` | installing the AI CLIs | app-owned targets only; never on a user's host |
| `Start`, `VersionCheck` | starting the daemon, checking the daemon version | handshake, then version comparison |

Failure is a `ProvisionFailure { step, cause, output }` whose reason text is the same for every
target. A CLI that fails to install is a `ProvisionWarning`, not a failure: the daemon still starts
and offers only the CLIs that installed. Every step has a bound (`StepBounds`) and honours a
`CancelToken`. What the attempt created is recorded in an `AttemptLedger` and `rollback` removes it
when the start fails or is cancelled; a daemon found already running is never rolled back.

Pinned reach (`-F none`, `IdentitiesOnly=yes`, `IdentityAgent=none`) never reads the user's SSH
configuration or agent. A container's key pair is made per daemon (`DaemonKeys`).

### AI CLIs and the install relay

The AI CLIs are npm packages at pinned versions (`AiCliTable`), installed under the target's state
directory and recorded in `ai-clis/offered.json` (selected ∩ installed), which is what the daemon
offers. The user picks the CLIs per daemon. When the daemon's network setting forbids outbound
traffic, the install runs through `Egress::Relay`: a client-loopback HTTP `CONNECT` proxy, open for
one install command and reached by the target over an SSH `-R` forward, that allows only the pinned
registry (`registry.npmjs.org:443`). If the relay cannot open, the cause is `PostureBlocksDownload`.

### The basic image

`packaging/basic/` (its README is the contract) builds an image with `sshd` on port 2222 (key auth
only), Node 24 and `npm`, `git`, and the tools a session needs. It carries **no** daemon, AI CLI or
credential: the host and authorized keys are mounted read-only at run time. Because the daemon is
copied in, one image serves every client version. `basic-image.yml` publishes it on merge;
`BASIC_IMAGE` in `crates/micold-core/src/fleet/sandbox/basic_image.rs` pins it by digest and
`scripts/basic-image-hash.sh --check` reports `DRIFT` when the tree changed without a new pin. An
image of the user's own works when it runs an SSH server on the same terms.

Its entrypoint starts the last provisioned daemon in the background, runs sshd, and on stop first
stops every daemon (so they save terminal history), then sshd. A container started before 806 stays
on the released image until it is restarted with no sessions running; stored settings migrate on
read.
