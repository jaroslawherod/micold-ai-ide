# Tools for the AI in your sessions

Every Claude Code and GitHub Copilot session the application starts can see your project the way the
sidebar shows it: which worktrees exist, which branches are free, and which sessions are running
where. It can also create, rename and delete a worktree, create, start, stop, interrupt and delete
a session, and read and type into another session of the project. The requests that stop or remove
something wait for you to allow them first, and you decide in Settings whether sessions may read
and type into each other. The session service provides this through a small tool server named
`micold`, and each session is connected to it automatically. You do not install or configure
anything.

Ask the assistant in a session something like *"which worktrees does this project have?"* or *"is
anyone else working on the `parser` branch?"* and it answers from the same list you see. Ask it to
*"create a worktree for `feat-login` and start a Claude Code session there that fixes the login
form"*, and the new worktree and session appear in every open window within a couple of seconds.

## What the assistant can do

These tools only read. None of them changes anything.

| Tool | What it answers |
|---|---|
| `whoami` | Which session is asking, its project, the worktree it runs in, and its AI CLI. The worker of a task also gets its `task`: the `id`, the `phase` and `waiting`, which is what the task waits for, or `null`. For a place in IMPLEMENT, `waiting` has the `position` that the [board](coordinators.md) shows. When the task cannot be read, `task` is `{"state": "unknown"}` with a `note`: ask again. |
| `list_worktrees` | The project's worktrees as the sidebar lists them: `default` (the project folder itself) first, then each worktree with its branch, its health (`clean`, `missing` or `prunable`), whether the application created it, how many sessions it hosts and, for one an assistant created, its `parent` and `parent_state`. `parent` narrows the list to one worktree's direct children |
| `list_branches` | Every local and remote-tracking branch, the worktree it is checked out in, and, when a new worktree could not use it, the same explanation the new-worktree dialog gives |
| `list_sessions` | The project's sessions with their label, AI CLI, state, activity and worktree. The calling session is marked. A session that another session started also names that session (`origin`) and whether it still exists (`origin_state`: `known` or `removed`); sessions you started carry neither. A session in a worktree that has a parent also carries `parent` and `parent_state` (see [Which worktree created this one](#which-worktree-created-this-one-parent)), whichever session started it. It can be narrowed to one worktree |
| `get_session` | One session. A session that failed to start includes the reason; a session another session started names it in `origin` and `origin_state`; both tools give the worktree's `parent` and `parent_state` too |
| `list_resumable_sessions` | Sessions the AI CLIs recorded for this project that the application does not list yet, newest first, with the worktree each ran in and whether it can be resumed (`resumable` or `unresumable`, with the reason). It takes `limit` (1 to 200, 50 unless given), `offset` and an optional `worktree`. It only reads (so a Default session may call it), and it touches none of the CLIs' files. `total` counts at most the 200 newest sessions, and `provider` names the AI CLI by its tool name, such as `claude_code`. Resuming one is done in the app |
| `read_session_output` | The most recent lines of another session's terminal, as plain text: 200 lines unless the assistant asks for a different number, and never more than 2,000. See [Reading and typing into other sessions](#reading-and-typing-into-other-sessions) |
| `neighbourhood` | Where the calling session stands, in one call: its own worktree and sessions, its parent worktree (with `state`, `known` or `removed`, and `recorded`, which is `false` when no parent was recorded and `default` is taken as the parent) and the parent's sessions, its siblings and its direct children, each with its sessions as `list_sessions` gives them. A `note` says when the parent is implicit, was removed, or when the session runs in `default`, which has no parent; in `default` the children that have no recorded parent are marked `implicit`. Every answer carries `max_depth`, the maximum depth in force, and `session`, the caller's own `depth` and `role`; the session's own worktree, its parent (a removed one too), each sibling, each child and each listed session carry their `depth` and `role` (`coordinator` or `worker`, as stored when it was created; see [How deep a tree of worktrees can grow](#how-deep-a-tree-of-worktrees-can-grow)). It lists only what the session [can see](#which-worktrees-a-session-can-see) |
| `start_capacity` | Whether this daemon can start one more session now, without starting anything: its cap, the live sessions, the free worker slots, and `admit` with the `reason` a refusal would give (see [Asking whether a start would be admitted](#asking-whether-a-start-would-be-admitted)). Any session may call it. A coordinator can name a `project` (see [Asking about a project](#asking-about-a-project)) |

Every worktree is listed, as it is in the sidebar; no name hides one.

These tools make changes, exactly as the sidebar does:

| Tool | What it does |
|---|---|
| `create_worktree` | Creates a worktree for a branch, as the new-worktree dialog does: under `.claude/worktrees/`, named after the branch unless a name is given. By default it makes a new branch; `existing_local` checks out a branch that exists and is free, and `track_remote` tracks a remote branch. Instead of a branch, it can take a `type`, a `ticket` and a `name`, as the new-worktree form does (see below); a worktree for an issue should be created this way, or with `github_issue`, so that it carries the issue reference; a `github_issue` call also reports what blocks the issue and its other relationships (see below). With `ai_cli`, `prompt` or `structured` it also creates the worktree's one session in the same call (see below) |
| `rename_worktree` | Gives a worktree a new name in the sidebar, as the sidebar's rename does. Its folder and branch stay as they are. The name cannot be empty, and `default` (the project folder) cannot be renamed |
| `adopt_worktree` | Gives a worktree that has no parent, or whose parent was removed, a parent, after you allow it. Only a session in the project folder can ask. See [Giving a worktree a parent](#giving-a-worktree-a-parent-adopt_worktree) |
| `create_session` | Creates a session in a worktree (or in `default`, the project folder) and starts it. It runs the AI CLI the assistant names, or Claude Code when it names none. It can also be given a first prompt to type into the new session. A worktree is bound to one session: when it already has one, the call fails with a conflict that names the worktree's main session (its name and id), says that `start_session` on that id brings it back; nothing is created. An assistant cannot ask for a second session: `allow_additional_session: true` (optional, default false) is refused by policy (`refused_by_policy`), whether or not the worktree already has a session |
| `start_session` | Starts a session that is idle, failed, or waiting to be resumed, as **Start** in the sidebar does: a session that was running when the service last stopped resumes its conversation. Every window shows it starting, then running. A session that is already starting, running or restarting is left as it is, and the result says which it is. Starting a session while another session of its worktree is starting or running fails with a conflict that names the running one (its name and id) and says to stop it first; nothing is started. `allow_additional_session: true` (optional, default false) is refused by policy for an assistant. Policy and every other check still apply |
| `send_session_input` | Types text into another session and submits it once, as if you had typed it there and pressed Enter. See [Reading and typing into other sessions](#reading-and-typing-into-other-sessions) |
| `report_review_comment` | Reports the outcome of one comment of a review you sent the session: applied, or answered with a reply saying why not. See [Reporting on review comments](#reporting-on-review-comments) |
| `send_parent_input` | Types text into the calling session's parent, without a session id, as `send_session_input` does. See [Messaging the parent](#messaging-the-parent) |

### Called by a coordinator

A coordinator's `create_worktree` and `create_session` name the project (`project / worktree`
refs) and go through the orchestrator, which places the worker; see
[coordinators](coordinators.md#working-in-selected-projects). A project of several repositories
gives one workspace folder with a worktree per repository
([projects](projects.md#a-workspace-of-several-repositories)). A worker's own call to either tool
is refused, and a project outside the selection is refused `project_not_assigned`.

Where each worker gets a pod of its own ([A pod for each worker](coordinators.md#a-pod-for-each-worker)), the call does not wait
for the worker: it answers within 10 seconds with the `ref` and the `state` `starting`. A `worker_started` message says when the
session runs. Until then a tool that needs the session, such as `send_session_input`, is refused `starting`. `delete_worktree` on a unit that is starting cancels the start; on
one that runs it ends the session, and the answer says `released`, `kept` (with the unsaved work) or `checking`.

### Starting the worktree's session with it

A worktree's session is defined when the worktree starts. Give `create_worktree` an `ai_cli` (one
of the AI CLIs `create_session` accepts), a `prompt`, or both, with either form of the call, and the
worktree and its one session are created together:

- `ai_cli`: the session's AI CLI. With only a `prompt` it is Claude Code.
- `prompt`: the session's first input, typed once the CLI is ready, as for `create_session`.

The result is the worktree's row plus `session` (its id), `lifecycle` and, when a `prompt` was
given, `prompt_delivered` (and `prompt_reason` when it was not typed), exactly as `create_session`
returns them. The session runs in the new worktree, also when the caller runs in the project folder
(`default`).

If the AI CLI is not available where the session would run, the call fails with the reason and
creates nothing: no worktree and no session. If the worktree is created and its session cannot be,
the error names the worktree, which then has no session; `create_session` starts its one. Without
`ai_cli` and `prompt` the call is as it always was: a worktree with no session, to which
`create_session` adds its one session. A worktree holds at most one session, so a `create_session`
for it after this one is refused with a conflict that names the existing session.

### Creating a worktree from a type, ticket and name

`create_worktree` takes either a literal `branch` (with `mode`, `remote` and an optional directory
`name`) or the inputs of the new-worktree form, never both:

- `type`: one of `feat`, `fix`, `chore`, `docs`, `refactor`, `test`, `build`, `ci`, `perf`, `style`.
- `ticket`: optional; a reference such as `#123` or `ABC-123`. Blank means none. It is what puts
  the issue into the worktree's short branch on its sidebar row and makes the issue filter find it.
- `github_issue`: optional; the number of an open issue in the project's GitHub repository (see
  below).
- `name`: the description. Without a `branch` it is the description, not the folder name.

The branch and folder are built exactly as the form builds them: type `fix`, ticket `#123` and name
`login crash` give the branch `fix/123_login-crash` in the folder `fix-123_login-crash`, with the
short branch `fix/123` on its sidebar row. Without a ticket there is no ticket part. The result lists the
worktree and also its `branch`, `directory`, `type` and (when there is one) `ticket`. A derived
branch that already exists is refused, and nothing is created: use `branch` with `mode` to reuse
it.

When a worktree is for an issue or ticket, an agent should include the issue reference in its name:
pass `ticket` (with `type` and `name`) or `github_issue`, which name the branch
`${type}/${ticket}_${name}` and the folder `${type}-${ticket}_${name}`. A literal `branch` that does
not carry the `_` boundary gets no issue tag and is missed by the issue filter. The tool's own
description and the server's `initialize` instructions tell the agent the same.

With `github_issue`, the issue fills in what you leave out, as picking it in the form does: the
ticket is the issue number, the name is its title (cut to fit, as the form cuts it) and the type
comes from the first entry of the label-to-type mapping in Settings that matches one of its labels,
ignoring case. A `type`, `ticket` or `name` you pass replaces the one from the issue. If no label
maps to a type and you pass no `type`, the call is refused with "Select a type". The lookup uses
your existing GitHub sign-in (the `gh` command) and sends only the repository and the issue number;
it happens only when `github_issue` is passed, so every other call works offline and signed out.
While **Offer GitHub issues when creating worktrees** is off in Settings (GitHub), a call with
`github_issue` is refused with `invalid_input`, naming the switch and pointing to `branch`, or `type`,
`ticket` and `name`; it makes no GitHub request and creates nothing. Calls without it are unchanged.
It is refused, and nothing is created, with the same explanation the form gives, when the issue is
closed, is a pull request or does not exist, the project has no GitHub remote, `gh` is not
installed or not signed in, the sign-in cannot see the repository, GitHub cannot be reached or its
rate limit is reached, or GitHub does not answer within 10 seconds.

### What a `github_issue` call reports

When a `github_issue` call creates the worktree, its result also carries an `issue` object, so the
agent knows what it is starting on. It holds the issue's `number` and, for each kind the issue has,
that kind's data:

- `blocked_by` (with how many of the blockers are still `open`) and `blocking`;
- `parent` and `sub_issues` (with how many are `closed` of the `total`);
- `labels`, `assignees`, `milestone`, and `projects` with each project's non-empty field values;
- `closing_pull_requests` and `linked_pull_requests`, each with its state: open, draft, merged or
  closed.

A kind the issue does not have is left out, so an issue with none of them reports only its number.
`blocked: true` appears when at least one blocking issue is still open. Being blocked is reported,
never enforced: the worktree is created all the same.

Each list shows at most 20 items. `more` says how many are not shown, and `hidden` how many your
sign-in cannot see (they still count in the total). When the linked pull requests could not all be
counted in time, `total_is_lower_bound` says the total is at least that many.

A kind your sign-in cannot read (projects need the `read:project` scope) is listed under
`not_readable` with the reason, and the other kinds are still reported. When nothing could be read
at all (GitHub cannot be reached, its rate limit is reached, or it does not answer within 10
seconds), the object holds only the number and a `details_error` sentence; the worktree is still
created. The details are read beside the lookup, so the call waits for them at most 10 seconds
after the read starts, and usually not beyond the time the worktree takes to create. A call without
`github_issue` reads nothing more, and a refused call carries no `issue` object.

The name `default` is reserved for the project folder: a worktree cannot be created under it, in any
tool or in the app, whether it comes from the branch, a `name` or the form, whatever its capitals. The
call is refused with `invalid_input` naming the reservation and nothing is created. A folder already
named `default` under `.claude/worktrees/` (made by hand before this rule) is left alone, but the
tools never treat it as a child, sibling or parent: `default` always means the project folder.

A request the dialog would refuse is refused the same way, with the dialog's own explanation: a
branch that already exists or is checked out elsewhere, a name the naming rules reject, or a branch
name git does not accept. Nothing is created when a request fails. When several requests race for
the same branch, one succeeds and the others are told the branch is taken.

A session running in the project folder itself (`default`) can create a worktree, so an assistant
there can hand work to a worktree of its own instead of doing it in your project folder. It can
also rename and delete worktrees: a rename takes effect at once, and a deletion asks you first in
the app, as any worktree deletion does, and is refused while the worktree has running sessions
unless the assistant asks to stop them. It can still list everything and create, start, stop and
delete sessions.

### Which worktree created this one (`parent`)

Each worktree an assistant creates records the worktree whose session created it, its parent: a
session in worktree `W` makes `W` the parent, and a session in the project folder makes `default`
the parent. `create_worktree` takes an optional `parent` to name another: `default` or the folder
name of a worktree of this project. A parent that is neither is refused with `invalid_input`, and
nothing is created. If the calling session's own worktree cannot be found, the new worktree has no
parent. A worktree you create in the app, or one that existed before this feature, has none. A
recorded parent that still exists never changes; the only way to give a worktree a parent later is
[`adopt_worktree`](#giving-a-worktree-a-parent-adopt_worktree), which asks you.

`list_worktrees` shows `parent` and `parent_state` on every worktree that has one (both are left
out otherwise). `parent_state` is `known`, or `removed` once the parent worktree was deleted; then
`parent` keeps the parent's last name. Pass `parent` to `list_worktrees` to list only that
worktree's direct children (`default` is allowed; a name that is not a worktree gives an empty
list). The parent also decides what a session can see: see
[Which worktrees a session can see](#which-worktrees-a-session-can-see).

The link is recorded as soon as the worktree exists, before the session of a `create_worktree` call
with `ai_cli` or `prompt` starts, so that session sees its parent from its first tool call. A worktree
that cannot be created gets no link; one created whose link cannot be written is reported, keeps no
session, and stays.

A parent follows its worktree through a rename of either one and through a restart of the app.
Deleting a parent, in the app or with `delete_worktree`, does not delete or change its children:
they report `parent_state: "removed"`. They are not handed to a worktree created later under the
same name; that is a new worktree with no children. One residual case: a worktree removed and
re-added under the same name outside the app (with `git`) between two refreshes of the list looks
like the same worktree, so its children keep it as their parent.

### Giving a worktree a parent (`adopt_worktree`)

An assistant that runs other worktrees acts only on those that name its own worktree as `parent`. A
worktree with no parent, or whose parent was removed, is therefore not messaged, resumed or cleaned
up by the assistant that started it. If you want one to
belong to a parent again, tell an assistant running in the project folder, for example "make
`supervisor` the parent of `feat-x`". It calls `adopt_worktree` with the `worktree` and the `parent`
(`default` or another worktree's folder name).

You are asked every time, whatever the settings say. The dialog names the session that asks, the
worktree and the parent. An assistant can rename a worktree, so when a name differs from the
worktree's folder, the dialog shows the folder on its own line; the project folder is always called
"the project folder", never by a name. Allow it only if you want both of these:

- the parent's sessions can read the worktree's sessions and act on the worktree;
- the worktree's sessions can read and act on the parent, and on the other worktrees that have the
  same parent (see [Which worktrees a session can see](#which-worktrees-a-session-can-see)).

Nothing in the app takes a parent away again, except deleting the parent.

The worktrees below the adopted one move with it. These calls are refused without asking you:

- from a session that does not run in the project folder (`refused_by_policy`);
- for a worktree whose parent still exists (`conflict`), or for `default` (`invalid_input`);
- with a parent that does not exist, that is the worktree itself, or that is below it
  (`invalid_input`);
- when the worktree, or one below it, would be
  [too deep](#how-deep-a-tree-of-worktrees-can-grow) (`depth_limit`).

If the parent is deleted while the dialog is open, nothing is recorded, even if another worktree has
its name by then (`conflict`).

A worktree that is being created below the adopted one at that moment gets the depth of the new
place. If that is too deep, the worktree exists but the `create_worktree` call fails with
`depth_limit`, no session starts in it, and the assistant is told to delete it.

### Requests that wait for you

These tools stop or remove something, or give one worktree a say over another, so each request waits
until you allow it:

| Tool | What it does once you allow it |
|---|---|
| `stop_session` | Stops a session (another one, or the assistant's own, see below): its processes end, every window shows it idle, and its conversation can be resumed later with `start_session`. A session that is already stopped is left as it is, and nobody is asked |
| `interrupt_session` | Types **Ctrl-C** into another running session, as if you pressed it in its terminal, or, for a structured session, stops its turn in progress. The session keeps running. A session that is not running is refused, and nobody is asked |
| `delete_session` | Removes a session (another one, or the assistant's own), as removing it from the sidebar does |
| `delete_worktree` | Deletes a worktree and, unless the assistant asks to keep it, its branch. A worktree with running sessions is refused, naming them, unless the assistant asks to stop them (`stop_sessions`); nobody is asked then |
| `adopt_worktree` | Gives a worktree without a parent one, so the sessions of each can act on the other. See [Giving a worktree a parent](#giving-a-worktree-a-parent-adopt_worktree) |

When the assistant asks, **every open window** shows a dialog naming the session that asks, what it
wants to do, and to what, on whichever page the window has open: the overview, a coordinator's page
or Settings. It stays there while you move between them. **Confirm** does it; **Deny** refuses it,
and the assistant is told you declined. Escape or a click outside the dialog counts as Deny. The
first answer from any window counts, and the dialog closes in every other window. If you are in
another dialog at that moment (say, halfway through a new-worktree form), the request shows over it,
and what you typed there is still there after you answer.

Nothing changes until you allow it. The request fails with *needs confirmation* if no window is open
to ask. It fails with *not found* if the session or worktree, or the session that asked, goes away
while the dialog is open; the dialog then closes by itself. If the assistant gives up waiting during
those first 60 seconds (its session is stopped, or it cancels the request), the dialog closes and
nothing is done.

#### Answering after the 60 seconds

The assistant waits 60 seconds for your answer. If you have not answered by then, it is told the
request is still open (*needs confirmation*, outcome `pending`) and given the request's number, and
the dialog stays open, also in windows you open later: you can still answer it for another 10
minutes. After that the request expires and the dialog closes.

Once the 60 seconds have passed, the dialog says *The agent is no longer waiting. It will apply your
answer when it asks again.* and shows how long it stays open (*Expires in 9:59.*), counting down to
zero. Confirm and Deny keep their labels: Confirm does not run the operation at that moment, it
allows it for when the assistant repeats the call. The dialog closes in every window when you
answer in one of them.

An answer given after the 60 seconds does nothing by itself. The operation runs only when the
assistant repeats the same call with that number (`confirmation_id`), as its tools tell it to; if you
have not answered yet, the repeated call waits up to another 60 seconds. If you declined, the
repeated call is told so. An allow is used once: a later repeat, or one after the 10 minutes, is told
the request expired, and only a new call without the number asks you again.

#### What the assistant is told

A request that is not performed because of the dialog fails with one of five outcomes, each with its
own message and, except the third, the request's number:

| Outcome | What happened |
|---|---|
| `declined` | You denied it (*refused by policy*); nothing was done. Also told to an assistant that repeats the call after you denied it late |
| `pending` | You had not answered within 60 seconds (*needs confirmation*); the dialog stays open for 10 minutes and the assistant may repeat the call |
| `expired` | Nobody answered within the 10 minutes, or your allow was already used (*needs confirmation*); only a new call asks you again |
| `no_window` | No window was open to ask (*needs confirmation*); no dialog was shown and there is no number |
| `target_gone` | The session or worktree, or the session that asked, went away while the request was open (*not found*); the dialog closes |

If the session or worktree a dialog is about, or the session that asked, goes away, a dialog kept open
after the 60 seconds closes too.

If the target changed between the dialog and the repeated call (the terminal session you were asked
to interrupt or type into was restarted, the turn you were asked to interrupt ended, the parent resolves to another session, or the worktree now has other uncommitted files or
unpushed commits than the dialog listed, or the parent to give a worktree is gone or is another worktree of that name), nothing is done and the assistant has to ask again, so you
see the dialog for what it would really do.

Requests that would be refused anyway never show a dialog. A session cannot interrupt itself, or
read or type into itself.

The dialog for `delete_worktree` also lists what the deletion would lose: the worktree's changed and
untracked files, and its commits that are on no remote branch (the branch's upstream, when it has
one). It shows the first 50 of each and counts the rest. A worktree with nothing to lose shows no
list. If git cannot be read, the dialog says so, and you can still decide. This holds for any
worktree an assistant asks to delete, not only its own.

A session can delete the worktree it runs in with `delete_worktree`, after you allow it. The dialog
says the session is asking to delete its own worktree and that the session ends. The assistant gets
the answer `scheduled` first, then the session stops and the worktree is removed. If the removal
fails, the app shows a notice that names the worktree and the reason, and the daemon log records it.
Deny, or no answer within 60 seconds, leaves the worktree and the session untouched.

A session can also stop or delete itself with `stop_session` or `delete_session`, leaving out the
session id or giving its own. The dialog names the session as both the one that asks and the one
affected. The assistant gets the answer `scheduled` first, then the session stops (it stays
resumable) or is deleted. A session running in the project folder can do this too; no worktree is
touched. Deny, or no answer within 60 seconds, leaves the session running.

### Sub-agent runs

The app registers for Claude Code's `SubagentStart` and `SubagentStop` events in each Claude Code
session it starts, and records each sub-agent run on the session that owns it: the run's id, its
kind and whether it is still going. The record is kept across restarts of the service, and a run
still going at that point is marked stopped. A report that names no run, or comes for a session the
app does not know, is ignored. Sub-agent runs do not change the session's activity: a sub-agent
finishing is not the end of the session's turn. Background sessions started with `claude --bg` are
not reported this way and are not recognised.

Which sessions the app can tell are agent work depends on the AI CLI:

| AI CLI | Native signal the app uses |
|---|---|
| Claude Code | `SubagentStart` and `SubagentStop`, registered in each session the app starts |
| GitHub Copilot | None known: no sub-agent event has been confirmed in its event log, so none is recorded |
| Pi Coding Agent, Codex, OpenCode | None: they offer no such signal, so every session is shown as your own |
| Claude Code started with `claude --bg` | Not covered: not reported through these events |

The app never guesses from a worktree's name, its branch or when it appeared.

`origin` and `parent` are separate: `origin` says which session started a session, and `parent`
says which worktree created a worktree. A session reports its own `origin` and, from its worktree,
the `parent`; neither is worked out from the other, so a session that was resumed or cleared keeps
the `parent` of its worktree.

### The first prompt

Without a prompt, `create_session` (and `create_worktree`, when `ai_cli` or `prompt` makes it start
a session) types the daemon's default prompt template (`default_prompt_template`, changed with
[`update_settings`](enrolling-daemons.md#requests-to-the-client-api)); a project's own **Default prompt** is only for
sessions started in the web client. The template is filled in for the worktree: its issue
reference, branch, type and name, and the issue's title and body when GitHub answers within 5
seconds (otherwise those two stay empty). A prompt you pass always wins, and the template is then
not used. With no template set nothing is typed, and a template alone never makes `create_worktree`
start a session.

When `create_session` is given a prompt, it waits until the new session's AI CLI is ready to take
it, types it in, and submits it once. A prompt of several lines arrives as one message. How the
service knows the CLI is ready depends on the CLI:

| AI CLI | Ready when |
|---|---|
| Claude Code | Its screen has shown something and then stopped changing for 1.5 seconds |
| Pi Coding Agent | Pi reports that its session has started, through the activity reporter the application loads into it. |
| GitHub Copilot | Its screen has shown something and then stopped changing for 1.5 seconds |
| Codex, OpenCode | Their screen has shown something and then stopped changing for 1.5 seconds |

Claude Code, GitHub Copilot and Codex ask whether you trust a folder the first time they run in it. The
service never answers that question for you: before it waits, it reads the CLI's own record of the
folders you trust (it never changes it), and if the CLI would ask, the prompt is not typed. The
session starts and waits at the question for you. **Trust the project in that CLI first**: run
Claude Code, Copilot or Codex once in the project folder and accept its question. Worktrees inside
the project are then trusted too, and first prompts arrive. Pi and OpenCode ask no such question.

The service waits at most 60 seconds from the request. If the CLI is not ready by then, the session
failed to start, or the CLI would ask about trusting the folder, the prompt is not typed at all,
not even later. The result says `prompt_delivered: false`, and `prompt_reason` says which of these
happened. The session itself is still there; type into it yourself or ask the assistant to try
again.

If the AI CLI is one a session would not find in the target directory, `create_session` fails and
leaves no session behind. The reply gives the same reason and action a person is shown, for example
that "Source a script before each session" is off, or that the startup script was not found. See
When a CLI isn't installed.

### Choosing the model, effort and permission mode

`create_session`, and `create_worktree` when it starts a session, take four optional arguments that
choose how the new session starts, as the new-session dialog does:

- `model`: a model name its CLI accepts (such as `haiku`), or `default` for the CLI's own.
- `effort`: `low`, `medium`, `high`, `xhigh`, `max`, or `default`.

In a coordinator's `create_worktree` and `start_task`, a `model` or `effort` that is not given is the
[workers' default](coordinators.md#choosing-the-model-and-effort) chosen for that coordinator. Where
no model was chosen there either, the worker runs on the default model for workers in **Settings**, and
without one on the CLI's own. An explicit `default` is always the CLI's own.
- `permission_mode`: `auto`, `default`, `accept_edits`, `plan` or `bypass`.
- `confirm_bypass`: must be `true` with `permission_mode: "bypass"`, which never asks before using a
  tool; the call is refused without it. With any other mode it has no effect.

Any of `model`, `effort` and `permission_mode` makes the session a structured session (Claude Code
only: another AI CLI is refused, and nothing is created). Without `permission_mode` it starts in
`auto`, the structured default. A bad value is refused with the accepted ones listed, before any
worktree or session exists. Values are the lowercase names above, matched exactly. A refusal
leaves nothing; a `create_worktree` whose session then cannot be created or configured leaves the
worktree without a session, as for any session failure above. `confirm_bypass` is the calling
agent's acknowledgement, not a person's consent. The result adds `permission_mode`, `model` and `effort` as the session
holds them. The log line names the picks (`model=`, `effort=`, `permission_mode=`,
`structured=`, and `bypass=true` for a bypass session).

### Structured or terminal

A Claude Code session that `create_session` or `create_worktree` creates is a structured session,
in permission mode `auto`, unless the call passes `structured: false`, which makes it a terminal
session as before. Other AI CLIs start in a terminal. `structured` is an optional boolean on both
tools: a value that is not a boolean is refused, as is `structured: false` together with `model`,
`effort` or `permission_mode` (those choose how a structured session starts), and `structured: true`
for an AI CLI with no structured mode. Like `ai_cli` and `prompt`, `structured` alone makes
`create_worktree` start the worktree's session. When the account cannot use `auto`, the session
falls back to `default` at its start and shows the same notice as a session created in the web
client.

### One session per worktree is a binding

A worktree, or `default`, holds one session, and an assistant cannot add another. `create_session`
for a worktree that has a session is refused with the conflict described in the table above, and it
names the session to bring back with `start_session`, so two assistants cannot end up editing the
same files. `allow_additional_session: true` is refused by policy (`refused_by_policy`) for an
assistant, whether or not the worktree has a session, on every call; a value that is not a boolean
is an input error.

The binding survives a stop and start, a resume and a `/clear`: the session keeps its id and its
worktree, and a second `create_session` for that worktree is still refused. When you start a second
session yourself in an occupied worktree, the app asks you to confirm; that choice stays yours.

The first session of a worktree is its **main session**; a session created with
`allow_additional_session: true` beside it is a helper. The conflict names the main session.
`list_sessions` rows do not mark which session is main, and the listing order does not indicate
it. Only you change which session is main, from the app.

### Sessions cannot enter or add worktrees

A Claude Code session the app launches cannot call its `EnterWorktree` tool, and it cannot run
`git worktree add`, including `git -C <dir> worktree add`. Both are denied with a message. The
check reads the command text, so a command built by a script or a shell wrapper it cannot see
through can slip past it. The route is the one above: `create_worktree`, which stays available, then
`create_session` for the new worktree.

A successful `create_worktree` result carries a `next_step` field, repeated as the last line of the
result text: do not work in the new worktree from this session, and hand the work to a dedicated
session with `create_session` for that worktree.

It also carries a `setup` field, which says whether the project's setup command started in the new
worktree:

| `setup` | Meaning |
|---|---|
| `"started"` | The project's setup command is running in the new worktree. Ask the user to read its output. |
| `"none"` | The project has no setup command. |
| `"already running"` | A setup run was already in progress in that worktree. |

Nothing waits for setup: the worktree is created, and a session in it can start, while setup still
runs, and a setup that fails never fails the call.

## Reading and typing into other sessions

An assistant can read what another session of the same project shows, and type into it. This is
how one session hands work to another: it starts a session with a prompt, reads its terminal to see
how far it got, and sends it the next instruction.

`read_session_output` returns the last lines of the other session's AI CLI terminal, oldest first,
as the text you would read there: no colours and no control codes. It reads the AI CLI's terminal
even while you have one of the session's shell terminals open instead. The result says whether
older lines exist beyond the ones returned. One result holds at most 16 KiB of text: the newest is
kept, and a single line longer than that keeps its end.

`send_session_input` types the text into the other session's AI CLI and submits it once. Text of
several lines arrives as one message. The text cannot be empty or only line breaks, and it cannot
hold control characters such as Ctrl-C or Escape: an assistant that wants to interrupt another
session uses `interrupt_session`, which asks you first.

A structured session has no terminal, and the same tools work on it through its transcript.
`read_session_output` returns the transcript's last lines as plain text: each message sent to it
starts with `> `, the assistant's answers read as written, and each tool call shows as
`[tool <name>]`; thinking and tool results are left out. `send_session_input` sends the text as one
message, as if you had typed it in the transcript: while a turn is still running it waits in the
session's queue. `interrupt_session` stops the turn in progress, as the transcript's stop button
does; a structured session with no turn in progress is refused.

Both need the other session to be running; otherwise they fail and name `start_session`. Neither
works on the assistant's own session. Nothing is typed into a session whose AI CLI has not yet been
told to trust the project folder, because the text's Enter would answer that question for you:
the request fails and says to trust the project in that CLI first.

**Always allowed, and only where the session can see.** Reading and typing need no setting and ask
you nothing. An older daemon may still ask you before each message, or refuse.

**Only within the worktrees a session can see.** A session reads and types only into sessions of
the worktrees [it can see](#which-worktrees-a-session-can-see); another one is "not found". To reach
a session outside that set, an assistant asks its parent, which can see it or can ask its own
parent in turn: the parent passes the message on with its own `send_session_input`. No tool offers
a direct route around the rule, so sessions never communicate outside their own scope.

### Messaging the parent

`send_parent_input` takes only the text. It types it into a session of the calling session's
parent worktree (the implicit `default` for a worktree with no recorded parent) and the result
names the session it reached (`session`) and the parent worktree (`parent_worktree`).

When the parent worktree has several sessions, the message goes to the first one that is running,
in the order the project lists its sessions (the order they were created, resumed or adopted in,
which a restart keeps). So repeated messages reach the same session while it runs.

Nothing is typed, and the request says why, when the session runs in `default` (it has no
parent), when the parent worktree was removed, or when no session of the parent worktree is
running (the parent worktree is named; it says "only shell sessions" when the parent has no AI CLI
session at all). Everything else is as for `send_session_input`: the folder-trust check and the one
submission apply in the same way.

## Messages between a coordinator and its workers

A session that a [coordinator](coordinators.md) started (a *worker*) and the coordinator's own
session talk through messages the orchestrator stores. A message outlives a restart of either
session and of the orchestrator, and each one is read once.

| Tool | Who calls it | What it does |
|---|---|---|
| `ask_coordinator` | a worker | Asks its coordinator a question: `subject`, `body`, and optionally `options` to pick from. Returns the question's `request_id`; asking again with the same `request_id` and the same text returns the same question. |
| `report_done` | a worker | Reports the unit finished: `outcome` is `succeeded` or `failed`, with a `body` and optionally the pull requests (`prs`, each a `number` and, when the project has several repositories, its `repository`). |
| `read_inbox` | both | Returns what has not been acknowledged yet, oldest first: answers and events for a worker; questions, dones, events and notices for the coordinator. Pass the ids you handled in `ack`. |
| `answer_question` | the coordinator | Answers a question with `text` or one of its `option`s. |
| `escalate_question` | the coordinator | Flags a question for you; the coordinator may still answer it. |
| `close_unit` | the coordinator | Ends a worker's unit: its state becomes `done`. One that is still starting is cancelled. The place of the worker is free once nothing in it is unsaved. `lost` in the answer says that its workspace was gone, with what was not pushed. The runtime closes the unit of a queued task that is done by itself, once its hand-off is over; a call before that cancels the hand-off. `session` is the worker's session, or the `unit` that `list_queue` shows, also when the worker stopped or its worktree was deleted. When the unit belongs to a queued task that is over by then, a worker session that still runs is stopped once its turn ends. |

A worker that calls a coordinator's tool, or a coordinator that calls `ask_coordinator` or
`report_done`, is refused (`worker_answer`, `coordinator_ask`).

### The coordinator's task queue

A coordinator keeps a queue of tasks, each for one of its projects. The runtime starts a task
by itself only when it [runs first](coordinators.md#put-a-task-on-hold-or-run-one-first) or its project has auto-start; else the coordinator calls `start_task` when it wants one running. A started task moves through
the phases of its project's [board](coordinators.md#board) by what happens to it; no tool moves it.

| Tool | Who calls it | What it does |
|---|---|---|
| `enqueue_task` | the coordinator | Adds a task: `project`, `title`, and the `brief` the worker starts with; `after` names a task it comes after; `issue` (`number`, optional `repository`) the GitHub issue it works on. |
| `list_queue` | the coordinator | Lists the queue top first, each task with its `phase`, what its [`worker` does now](#what-a-worker-does-now), `blocks`, what it is `waiting` for, `on_hold`, `waits_for_room`, `slot_released`, `first`, `after`, project and unit; `boards` gives each project's count and limit per phase (`phases.<phase>`, with the tasks it does not count, such as `released`), its rules and the global cap. |
| `start_task` | the coordinator | Starts a worker for a `task` in TODO with its brief as the first prompt; returns its `unit`, with the `state` `starting` when the worker gets a pod of its own. |
| `reorder_task` | the coordinator | Moves a `task` in TODO to `position`; starts nothing. |
| `set_task_after` | the coordinator | Sets or clears the task a `task` comes after, also when it already started; a task that was blocked by it goes on. |
| `cancel_task` | the coordinator | Cancels a `task` in TODO, or one whose worker is still starting. |
| `hold_task` | the coordinator, when you asked for it | Puts a `task` [on hold](coordinators.md#put-a-task-on-hold-or-run-one-first): its worker stops and its room is free. |
| `resume_task` | the coordinator, when you asked for it | Takes the hold of a `task` away; its worker goes on once there is room and is told by the runtime. |
| `run_task_first` | the coordinator, when you asked for it | Runs a `task` before all others, and puts the tasks in `hold` on hold for it. Without `hold` and without room nothing changes: the answer has `needs_choice`, and `room` with what is full and which tasks have it, so that the coordinator asks you which to hold. `hold: []` marks the task without holding one. |
| `clear_task_first` | the coordinator, when you asked for it | Takes that mark away. Tasks that were put on hold for it stay on hold. |
| `record_plan` | the worker of a task | Stores its `plan` (at most 16 KiB) and answers the `phase` the task is in now: `implement`, or still `plan` when something holds it. What that is stands in `waiting` (for a place in IMPLEMENT with the `position` in the line), `blocks` (an open question, for example) and `on_hold`, as in `list_queue`. `next` says it in words, with what to do now. |
| `report_plan_invalid` | the worker of a task, or the coordinator | Says that the recorded plan does not hold, with the `reason` (at most 4 KiB; a coordinator also names the `task`): the task goes back to PLAN and needs a new plan. |
| `report_not_ready` | the worker of a task | Says, before a plan is recorded, that the task does not say enough to be done, with 1 to 20 texts in `missing` (each at most 1 KiB, together 12 KiB): the task goes back to TODO, the worker's unit is closed and its session ends. A repeat gets the same answer. See [A task that is not ready](project-flows.md#a-task-that-is-not-ready). |
| `report_hand_off` | the worker of a finished task | Reports the hand-off that the runtime asked for once the task is Done: `outcome` is `finished` or `left`, and `body` (at most 8 KiB) says how each acceptance line was checked and what is left. The runtime then reads the issue itself and closes the unit. A repeat gets the same answer. See [After the merge](project-flows.md#after-the-merge). |

A task starts in PLAN, or in IMPLEMENT when its issue has the fast-path label. In PLAN the worker
records its plan before it changes code. The task then goes to IMPLEMENT when that phase has room;
when it had to wait, the worker ends its turn, and once the task has its place a `phase_open` event tells it to go
on. The worker gets a line in its session for that event, also after its session was away or stopped, and one
more line when it then rests for 30 seconds without reading the event. A worker whose task moved at once did
not wait: it gets the usual line, which is not repeated. `report_pr` moves the task to CI, and
green checks move it to REVIEW/SHIP. While a task is in CI or REVIEW/SHIP its worker's session is
stopped, so end the turn after `report_pr`. Ask your questions before it: an answer reaches a stopped
worker only when its task comes back. `list_queue` gives each task's `auto_fix`: the value `in_force` (`on` or `off`) and the user's
`override` (`default`, `on` or `off`). No tool sets either. While it is off, failed checks and conflicts
do not return the task: its `blocks` hold `go_ahead`, the user is asked, and the worker waits. The
answer of `report_pr` and each `returned` and `resumed` event have the `rule` in force, one sentence;
the latest one wins. When changes are requested, and when checks fail or the pull
request conflicts while the value is on or the user picked **Go on**, the task goes back to IMPLEMENT, the session resumes, and one `returned` event
gives the cause, each pull request with its failing checks and their links or the review, and the
count of failed attempts; fix it, push, and call `report_pr` again. After the user's **Go on** the
event has `go_ahead: {"by": "user"}`, and a `prs` entry with `cleared: false` was not handed over, so
leave it. The runtime reads the pull
request anew for that report: with the same failed checks and nothing new it is refused
`checks_still_failed`, naming them, and with the same conflict `conflict_not_resolved`. For a conflict
the event names the base branch of the pull request in `prs[].base`: merge it into your branch, without a
rebase or a force push, and resolve the conflict. Failed checks and a conflict found together come in one
event with both steps. A conflict that appears while the worker is at work comes in the same event, and
the task stays in IMPLEMENT. After the third failure the user is asked and the task is blocked
`bounce_limit` until the user answers, or until a new report's checks have passed: then the question
closes, a `bounce_question_closed` event tells the coordinator, and the task goes to CI. A pull
request without any check does not count here, also in a project that counts it as green. Only the
user answers, on the coordinator's page under **Chat** or **Needs you**: the
question is marked `user_only` in `read_inbox`, and a coordinator's `answer_question` for it is refused
`user_only`. Do not ask it in the chat, that answer does not reach the runtime. Do not merge the pull request of a
task yourself: the runtime merges it after the owner's approval, or at once in a project that needs
none ([Approval and merge](coordinators.md#approval-and-merge)). `list_queue` says which with
`require_approval`, and shows what a task waits for. The coordinator gets `item_decided` with the
decision, the note and the outcome, `review_waiting` once when a task waits long, and
`merged_without_approval` when somebody else merged it. A `returned` event for requested changes
carries the user's `note`. A task is done when its pull requests merged, or when its worker
reports `succeeded` without a pull request.

A task can ship in several pull requests, one after another. The worker says with `more_follows` in
`report_pr` that more follow the one it reports. When that one merges, the task does not end: it goes
back to IMPLEMENT, waiting for room there if it must, and a `returned` event with the cause
`part_merged` names the merged pull requests. The worker brings its workspace up to the base branch and
opens the next one, which needs its own approval. The word of the latest report decides: `more_follows`
given says so, the first report of a pull request without it says that nothing follows, and a repeated
one without it says nothing. A `report_done` with `succeeded` also says that nothing follows. The task
is done once its last pull request merges, or when the worker reports `succeeded` with all of them
merged. Until then no list calls its unit ready to close. A task on hold stays on hold and goes on after
the resume.

`start_task` is refused `unknown_task`, `task_running`, `task_finished`, `task_blocked`,
`task_waiting` (naming the task it comes after, which is not in CI yet), `project_not_assigned` (the
task becomes blocked until the project is selected again) or `no_capacity` (the task stays in TODO).
A `no_capacity` for a full phase says which one in `full`: `phase`, `count` and `limit`, or
`global_cap` for the limit over all projects; without `full`, no machine has room. After a
`no_capacity`, wait: once there is room, a `capacity_free` event arrives in `read_inbox` naming the
tasks that could start and the phase each would enter. It is taken back when it is out of date and
is not sent twice for the same offer ([Withdrawn events](#withdrawn-events)). Only a coordinator
refused for capacity is told; one whose start failed for another cause is not. A task that comes after one that fails or is
cancelled becomes blocked. One `item_blocked` event per cause tells the coordinator: `dependency`,
`bounce_limit`, `worker_failed`, `worker_stopped`, `workspace_lost`, `pr_closed` or `go_ahead`. The blocks
`unreachable` and `waiting_for_room` come as `worker_unreachable` and `worker_waiting_for_room` instead. A worker
counts as stopped when two looks about 10 seconds apart find its session stopped. When a pull request still has no check
after 10 minutes, one `no_checks` event says so.

A task whose worker is dead for 15 minutes (`worker_failed`, `worker_stopped`, `workspace_lost` or
`unreachable`) gives up its place. It keeps its `phase` and `blocks`, has `slot_released: true`, and
`phases.<phase>.released` counts it instead of `n`. Its worker, worktree and pull request stay, and the freed
place is told with `capacity_free` as any other. Once the worker runs again, the task takes a place when there
is room; until then it has `waits_for_room: true`.

A task on hold is refused `on_hold` by `start_task`, and by `start_session` for its worker. What a coordinator sends to such
a worker, or answers it, is kept: the call says `on_hold: true`, or `waits_for_room: true` after the resume, and the
worker reads it when the task goes on. A worker's own calls about its task are refused `on_hold` too: it stops and
waits. `kept_for_first`, from `start_task`, `create_worktree` or `start_capacity`, means that the free room is kept for a
task that runs first; wait, as after `no_capacity`.

| Event | Who reads it | Means |
|---|---|---|
| `resumed` | the worker | its task was on hold and goes on: since when, who held it, whether a turn was cut off, what changed meanwhile and what to do `next` |
| `task_on_hold`, `task_resumed` | the coordinator | a user gave that order. A held task is not dead: it is not restarted, replaced or closed |
| `task_first`, `task_first_removed` | the coordinator | a user marked a task to run first, with the tasks `held` for it, or took the mark away |
| `not_ready` | the coordinator | a worker found that the task lacks what is `missing`: it is in TODO again and does not start by itself. Have the issue completed, then call `start_task`; for a task without an issue queue a new one |
| `issue_left_open` | the coordinator | the hand-off of a task that is Done ended, and its `issue` is open, or could not be read (`unknown`): see to what is left, with a new task if it is work. Told once |
| `hand_off_given_up` | the coordinator | the worker of a task that is Done did not finish its hand-off, with the `reason`: check the acceptance lines and close the issue yourself. Told once |
| `answer_undelivered` | the coordinator | a worker did not read what was sent to it. Without a `text` it could not be told of your answer, which stays in its inbox: do as `next` says. With the `text` its task is **Done** and the hand-off is over: for more work, make a new task. Told once for each |
| `still_on_hold` | the coordinator | the first task is over or lost its mark, and these tasks are still on hold for it: ask the user whether they go on |
| `item_unblocked` | the coordinator | a worker that had failed or stopped runs again: the `cause` that went, and in `still_blocked` the causes that still block the task. Do not close its unit |
| `item_blocked` with `go_ahead` | the coordinator | a task waits for the user's go-ahead: tell the user that the question is under **Needs you**; only the user answers it. Told once while the task waits |
| `go_ahead_ended` | the coordinator | that wait is over, with its `outcome`: `go_on`, `cleared`, `new_commit`, `setting_on`, `changes_requested` or `ended`. Nothing waits for the user there. **Leave it** does not end the wait and is not told |

A worker with a pod of its own starts in the background: `start_task` answers `starting` at once, and exactly one of these
messages follows in `read_inbox`. Do not start the task again before it.

| Event | Means |
|---|---|
| `worker_started` | the worker runs and has its brief |
| `worker_start_failed` | no worker could be made; the task is in TODO again with the `cause`. No `capacity_free` names it until you start it again: do that when the cause is cured |
| `worker_no_room` | the cluster had no room; the task is in TODO again. Wait for the `capacity_free` that names it |

A `worker_kept` event says that a worker that is over still has unsaved work, and lists it: its place is not free until the work is
pushed or a user discards it. `no_capacity` also comes when no place for a worker is free, or while a coordinator waits for one.
`removed` says that the coordinator itself is being removed.

What becomes of the pod of a running worker is told with one message each. A restart of the pod that ends in time is told only when it cut off
a turn, as `worker_interrupted`: else the worker goes on with its files and its conversation. A worker on a daemon that holds
several is told as `worker_unreachable` and `worker_back` too.

| Event | Means |
|---|---|
| `worker_unreachable` | the pod does not answer; the work is kept there and the worker goes on when it is back. Do not start its task again and do not close its unit |
| `worker_waiting_for_room` | the pod has to start again with a larger size that a user confirmed, and the cluster has no room for it. It comes instead of `worker_unreachable`, and the same holds |
| `worker_back` | the pod answers again, also a new one with another size, and the worker goes on, from where it was; `worker_interrupted` follows when its turn was cut off |
| `worker_lost` | the pod's volume is gone, or a user discarded it: what was not pushed is lost, the unit is stopped and the task is blocked with `workspace_lost`. Look at what is on the `branch`, close the unit, and enqueue the rest again |

After the loss of the coordinator's own pod, the first prompt of its new session lists the workers in pods of their own as running.

A worker has none of the coordinator's tools
(`worker_queue`), and a coordinator records no plan (`coordinator_record_plan`) and does not report a task as not
ready (`coordinator_not_ready`).

#### What a worker does now

`list_queue` shows `worker` for each open task that has one: its `state`, whether it is `parked` (its task waits for checks, a
review or room, and no process runs), and whether it is `interrupted`, since `interrupted_at`.

| `state` | Means |
|---|---|
| `working` | it is in a turn, or an agent run of it is running |
| `waiting` | it waits for the answer to a question, or stands at a permission prompt |
| `idle` | it is in no turn and asks nothing |
| `starting` | its pod or its session starts |
| `unreachable` | its pod or its daemon does not answer |
| `waiting_for_room` | its next pod is larger than the last one and the cluster has no room for it |
| `stopped` | its session does not run: it is parked, was stopped or failed |
| `lost` | its workspace is gone |

`interrupted` means that a restart of its pod, its daemon or its CLI cut off a turn. The worker is back with its conversation but
does nothing until it is sent a prompt; the runtime sends none by itself.

The coordinator does not have to look: each change that needs it comes once in `read_inbox`, and a line tells it to read.
[Being told a message is waiting](#being-told-a-message-is-waiting) says when each of them wakes it.
Beside the messages above these are:

| Event | Means |
|---|---|
| `worker_interrupted` | a restart cut off the worker's turn: send it on with `send_session_input`. When the pod failed, it has the `reason`, as `worker_failed` has it, and the time of the failure in `at`, and no `worker_failed` comes beside it |
| `worker_idle` | the worker ended its turn, its task in PLAN or IMPLEMENT is unfinished and it has no question open: read its last output, then answer it or send it on |
| `worker_waiting` | the worker stands at a permission prompt or a question for the user |
| `worker_question` | the worker ended its turn with a question in its text and has none open; `question` is what it wrote. Answer it with `send_session_input`, as there is no open question for `answer_question`, and ask the user when the decision is the user's. It comes at once and in place of `worker_idle` |
| `stuck` | the worker was silent in its turn for 15 minutes, with no subagent running and, in a structured session, no tool call running. It comes once for each silence and is [withdrawn](#withdrawn-events) when the silence is over. After 15 minutes more the runtime restarts it, and the `worker_interrupted` that follows names that restart in its `cause` |
| `context_full` | the worker's context is nearly full |
| `escalated` | a worker without a task failed for good; with one, `item_blocked` says so |

`worker_interrupted`, `worker_idle` and `worker_waiting` come when the state lasted 30 seconds and nobody sent the worker anything
meanwhile. `worker_question` does not wait. `compacted`, which says that a worker
shortened its context, does not wake the coordinator by itself.

### How workers are doing, and what they run with

A coordinator reads why a worker failed, and proposes a change of how the workers of a project run. Only a user can
confirm one: [When a worker needs more](coordinators.md#when-a-worker-needs-more).

| Tool | Does |
|---|---|
| `get_worker_diagnostics {unit}` | how one of its workers is doing, also one that ended: `status`, `last_failure`, `restarts`, memory (now, peak, limit and request), processor use, free disk, how the start-up script ended with the last 4 KiB of its output, and each setting with its source. A variable that the project's repository sets in `.claude/settings.json` is marked `not_in_effect`. `unknown` was never measured, `unavailable` cannot be told here |
| `list_worker_settings {project, before?}` | what the next workers of the project get, the allowed range, how the start-up script ran last (`script`), which variables the project's repository sets itself and which additions it has by the same name (`not_in_effect`), the evidence of the last 30 days, the open proposals and the changes, 50 at a time |
| `propose_worker_setting {project, setting, value \| remove, reason, evidence?, user_asked?}` | puts a change of `memory`, `memory_request`, `cpu`, `model`, `effort`, `startup_script`, `env:<name>`, `instructions`, `skill:<name>`, `hook:<name>` or `mcp_server:<name>` before the user and returns at once. The last four are added to what the repository has: instructions and a skill are the whole text (of a `SKILL.md`), a hook is `{"hooks": {<event>: [...]}}` with commands for a POSIX `sh`, a server is its entry of `.mcp.json`. A text or a variable that holds a credential, a variable that the product sets, and an addition that names permission rules are refused. Each text or value has at most 64 KiB, and what the user reads is the whole of it and its difference from the one of now. A larger size needs the ids of `evidence` from `list_worker_settings`, or `user_asked` when a user asked for it in the chat |
| `withdraw_worker_proposal {proposal}` | takes back its own open proposal |

| Event | Means |
|---|---|
| `worker_failed` | a worker's pod failed; `reason` is `out_of_memory`, `error`, `evicted` or `could_not_start`. The worker comes back by itself. When the failure cut off a turn and the worker is back within 50 seconds, `worker_interrupted` tells it instead. It is not the `worker_failed` that `item_blocked` names as a cause |
| `worker_script_failed` | the project's start-up script failed or ran out of time in a worker's pod; `result` and `exit_code` say how. The worker's session starts all the same. Told once until the script changes, whichever worker it was |
| `worker_proposal_answered` | what became of a proposal: `confirmed`, `declined` with the user's `note`, `outdated` with why, or `replaced` by another coordinator's |

`memory` is the memory limit and `memory_request` what a node keeps free for the worker, at most `memory` (#3110). While nobody set a
request it is the limit, and its `source` is `memory_limit`. A request above the limit in force is refused `above_memory_limit`, and a
limit below the project's own request `below_memory_request`: propose the other one first. A request that came to be above the limit
is cut to it, with the `mark` `cut_to_memory_limit`. A larger `memory_request` needs evidence of the kind `out_of_memory` or
`evicted_for_memory` under the request in force; `memory_use` counts for the limit only. Each piece of evidence that names memory says
the request that the worker had, `request_in_force`, which is `unknown` when nobody could tell. An eviction for want of memory
has the `reason` `evicted` in the events, and its `cause` says so.

No tool confirms, declines or reverts. When a project has a confirmed model or effort, `create_worktree` and
`create_session` that ask for another one are refused `project_value`: leave the field out, or propose the change.

#### When a report is refused for its steps

`report_pr`, `watch_pr` with a `task` and `report_done` compare the commit of each pull request with the steps of `check` and `review` of
[the task's flow](project-flows.md#how-a-flow-runs). What each step did is what the worker told the flow program, and no proof.

| Code | What it means | What to do |
|---|---|---|
| `steps_missing` | Steps have not passed for the pull request's commit; the text names each with what is known of it. The task stays in IMPLEMENT | A worker runs them with the flow program, pushes the commit they passed for and reports again; for a step that cannot pass it calls `ask_coordinator` first. A coordinator answers the worker, or calls `close_unit` and queues the work again once the flow is corrected |
| `pr_commit_unread` | GitHub did not tell the pull request's commit. Nothing was reported | Report again in a minute |
| `steps_unread` | The worker's host did not say which steps ran, or is not connected. Nothing was reported | The same; a coordinator once the worker is connected |

`report_done` is not refused for missing steps: each entry of its answer's `prs` has a `pr_link` (`linked`, `not_linked` or `refused`), and a
refused one its `missing` steps. The report is stored, and the task goes on once that pull request is accepted by `report_pr` or closed: a
success whose pull requests were all refused ends the task once each of them is closed or merged. One of another branch than the task's
is not waited for: a success that names no other ends the task about 20 seconds later, unless the right one is reported before. With `pr_commit_unread` or
`steps_unread` a call with `succeeded` is refused as a whole and stores nothing; one with `failed` is stored, and the pull requests that
could not be read are `not_linked`.

While a refusal stands, an accepted report of another pull request names it in `next`, `list_queue` has it in the task's
`refused_reports`, and the `unreported_pr` and `worker_idle` events name the missing steps.

### Pull requests the runtime watches

The runtime watches each pull request once, for every party that cares, and tells them when it
changes; no agent reads GitHub for it.

When a worker ends its turn with its task in IMPLEMENT and no open pull request reported, the runtime
looks for an open pull request on the task's branch and monitors it, so `get_pr` answers. That is all
it does: the task keeps its phase and nothing is made ready or merged until `report_pr`. For one that
is ready for review the worker gets one `unreported_pr` event that tells it to report it, once for
each pull request; a draft sends it nothing. A worker that does not react is told of to the
coordinator as `worker_idle`. Left as they are: a pull request from a fork, on another branch or on
the default branch, one that another coordinator watches, a task that has a reported open pull request (also one that came back from CI: report again), a task
on hold, paused for a dependency or with an open question,
and a worker that stands at a prompt, was cut off in its turn, runs a background agent or ended its
turn with a question in its text (`worker_question`).

| Tool | Who calls it | What it does |
|---|---|---|
| `report_pr` | a worker | Links the worker's pull request `number` to its unit; `repository` names the repository when the project has several, and `more_follows` says whether more pull requests of the task follow this one. Answers the task's `phase` (or how it ended), its `blocks`, what it is `waiting` for and what to do `next`. |
| `watch_pr` | the coordinator | Watches a pull request of a selected `project` (`number`, optional `repository`) that no unit reported; `task` links it to a started task, as its worker's report would. |
| `list_prs` | the coordinator | Lists its watched pull requests: state, CI, the failing checks, review, page and each linked unit (by its ref) with `ready_to_close`. |
| `get_pr` | the coordinator | The same for one `project`, `number` and optional `repository`. |

When CI fails, a reviewer asks for changes, or the pull request merges or closes, each linked worker
gets one message and the coordinator one notice, read through `read_inbox` (`ci_failed`,
`review_changes`, `pr_merged`, `pr_closed`). The worker of a queued task gets `returned` in place of
`ci_failed` and `review_changes`. Reading the same state again sends nothing. When GitHub
cannot be read (no token for the repository, no access, a refused token, the request limit) CI shows
`unknown` with that reason and the coordinator gets one `pr_unreadable` notice. The runtime closes
the unit of a queued task that is done, whoever merged its pull request. Another unit whose latest
pull request in each repository merged is *ready to close*; it is done only when the coordinator
calls `close_unit`. `report_done` may list pull requests in `prs`; each is linked the same way.

Refusals: `invalid_pr` (a number below 1), `unknown_repository` (the project has no such
repository), `not_in_unit` (a repository of the project that the worker's unit does not hold, or, for
`watch_pr` with a `task`, a pull request of another project),
`pr_watched_elsewhere` (another coordinator watches it), `unknown_pr` (`get_pr` of one not
watched), `wrong_phase` (the task is in PLAN: `record_plan` comes first), `coordinator_report_pr`
and `worker_pr` (the other role's tool).

### CI on the default branch

While a coordinator runs, the runtime also watches GitHub Actions on the default branch of each GitHub
repository of its selected projects. Nobody has to ask for it. The coordinator gets one message per
change through `read_inbox`; a worker gets none.

| Event | Means |
|---|---|
| `main_ci_failed` | a workflow fails on the default branch. It names the `workflow` (by its file as long as its runs do not give its name: when it sets `run-name`, or when all of them were scheduled or started by hand), the `run` with its number and page, the `commit` and up to 20 `failed_jobs`, with the number of the others in `more_failed_jobs`. A job with `new: true` is one you were not told of before; a job whose `name` is `null` stands for a run that failed without a failed job, as one that could not start. `already_failing` says that you were told before that this workflow fails |
| `main_ci_recovered` | each job of the workflow that was failing has passed since, in the `run` named or an earlier one. A later failure is told again |

A run that GitHub shows as cancelled counts as failed when one of its jobs failed or timed out, and its cancelled jobs
are among the `failed_jobs`. So a job that hits its time limit is told when the workflow has a job that fails for it, such as a
summary job that always runs; so is a run that somebody stops by hand while such a job fails.

The runtime starts no fix: the coordinator looks at the run and decides. An event comes within about a
minute of the end of the run.

No event comes for:

- the same failure again: the next run fails in the same jobs or in fewer, a run started again fails again, or the
  orchestrator starts again. A job that newly breaks is told with one more `main_ci_failed`. When
  another branch becomes the default branch, the runtime begins anew within about 5 minutes, and a failure that is
  still there is told once more;
- a run that waits, is in progress, was skipped, or was cancelled without a failed job, as one that a newer push replaced. A run that passes without having run the
  broken job is no recovery;
- a workflow that does not run on pushes, such as a nightly one of its own, and runs of pull requests;
- a failure that was over before the coordinator was told of it;
- a job that failed more than 24 hours before the runtime first read the repository and that no run has run since,
  unless the newest run with a result is that one;
- a broken job that was renamed or removed: no later run proves that it passes, so its `main_ci_recovered` does
  not come;
- a repository that is not on GitHub, or CI outside GitHub Actions;
- a repository that was renamed or moved on GitHub, until the project has its new address.

When GitHub cannot be read, no event comes, what is known stays, and the reason is in the orchestrator's log; a failure
that is still there afterwards is told then. The project's token must be allowed to read *Actions*
([GitHub access and Git author](projects.md#github-access-and-git-author)).

### GitHub issues

A coordinator reads and writes the issues of its selected projects without a token of its own: the
orchestrator asks GitHub with the project's.
[Reading and writing GitHub issues](coordinators.md#reading-and-writing-github-issues) says when you
are asked and what the limits are.

| Tool | Arguments | Answer |
|---|---|---|
| `list_issues` | `project`, `repository`, `search` | the open issues, newest update first, `total_open` and `complete` |
| `get_issue` | `project`, `number`, `repository` | title, text, state, labels, page, `comments` and `comments_total` |
| `create_issue` | `project`, `title`, `body`, `repository`, `confirmation_id` | `repository`, `number` and `url` |
| `comment_on_issue` | `project`, `number`, `body`, `repository`, `confirmation_id` | `repository`, `number` (the issue's) and `url` (the comment's) |

`repository` is needed when the project has several. `confirmation_id` is for repeating a call whose
request is still open, as for the other tools that ask you.

Refusals: `project_not_assigned`, `invalid_argument` (no repository named and the project has several,
a repository that is not on github.com, or a title over 256 or a text over 65,536 characters),
`unknown_repository`, `access_missing` (the project has no usable token for the repository),
`not_found` (no such issue, one that was transferred to another repository, or a pull request),
`github_refused` (GitHub's reason follows; after a repository was renamed or transferred its issues are
still read, but a write is refused until its address in the project is corrected),
`github_unavailable` (no answer to a read, or the request limit), `issue_unknown` (no answer to a
write: it may have been made) and `worker_issues` (a worker called; it has `gh`).

### Being told a message is waiting

The orchestrator types one line into the reader's session, telling it to call `read_inbox`. If the
line cannot be typed (the session is not running), the message stays stored and the next `read_inbox`
returns it.

**A worker** gets the line when a message arrives. It gets at most one until it acknowledges what is
waiting, so ten messages are one line, not ten.

**A coordinator** is woken only when it can act, since each time it reads its whole conversation again:

- *At once* when somebody waits for it.
- *Within about a minute* when it has something to do or to decide: the line comes 60 seconds after
  the first such event, and tells of everything that arrived meanwhile.
- *Not by itself* when it has nothing to do. It reads the event the next time that something wakes it,
  and is woken for it after 30 minutes at the latest.

Both times are fixed. The line counts all messages in the inbox, and `read_inbox` returns all of them at
any time, also those that have not woken the coordinator yet. What it returned wakes nobody any more, and it stays
in the inbox until it is acknowledged.

After a line no other follows until the coordinator calls `read_inbox`, with one exception. The line is typed once
more when the session was restarted, or when the coordinator is in no turn for 30 seconds and still has messages that it did
not read, or that it read and did not acknowledge. An event that does not wake it by itself is left out of that once it was read.

<!-- coordinator-events:start -->

| Message | Wakes the coordinator | When it comes |
|---|---|---|
| A question of a worker, or of the runtime for the user | at once | a worker calls `ask_coordinator`, or the runtime asks the user about a task |
| A worker's done | at once | a worker calls `report_done` |
| A notice | at once | an answer came after its worker had reported done |
| `worker_question` | at once | a worker ended its turn with a question in its text |
| `worker_waiting` | at once | a worker stands at a prompt |
| `worker_idle` | at once | a worker ended its turn with its task unfinished |
| `worker_interrupted` | at once | a worker's turn was cut off |
| `not_ready` | at once | a worker found that its task lacks something |
| `answer_undelivered` | at once | what was sent to a worker did not reach it |
| `escalated` | at once | a worker without a task failed for good |
| `worker_lost` | at once | a worker's workspace is gone |
| `main_ci_failed` | at once | a workflow fails on the default branch |
| `main_ci_recovered` | at once | the failing jobs of a workflow passed again |
| `rules_changed` | at once | the user changed the implementation rules |
| `state_changed` | at once | the user changed a file of the state area |
| `capacity_free` | within about a minute | there is room for a task that waits |
| `stuck` | within about a minute | a worker is silent in its turn |
| `context_full` | within about a minute | a worker's context is nearly full |
| `item_blocked` | within about a minute | a task cannot go on |
| `ci_failed` | within about a minute | the checks of a pull request failed |
| `review_changes` | within about a minute | a reviewer asks for changes |
| `pr_merged` | within about a minute | a pull request was merged |
| `pr_closed` | within about a minute | a pull request was closed without a merge |
| `pr_unreadable` | within about a minute | GitHub cannot be read |
| `no_checks` | within about a minute | a pull request has no checks |
| `review_waiting` | within about a minute | a task waits long for its review |
| `item_decided` | within about a minute | the user decided about a task |
| `merged_without_approval` | within about a minute | a pull request was merged past the approval |
| `bounce_question_closed` | within about a minute | the user need not answer about failed checks any more |
| `still_on_hold` | within about a minute | tasks are still on hold for a first task that is over |
| `issue_left_open` | within about a minute | the issue of a finished task is still open |
| `hand_off_given_up` | within about a minute | a worker did not finish the hand-off of its finished task |
| `auto_start_failed` | within about a minute | a task could not be started by itself |
| `worker_start_failed` | within about a minute | a worker could not be made |
| `worker_failed` | within about a minute | a worker stopped with an error |
| `worker_script_failed` | within about a minute | the start-up script of a worker failed |
| `worker_kept` | within about a minute | a worker that is over still has unsaved work |
| `worker_unreachable` | within about a minute | a worker does not answer |
| `worker_waiting_for_room` | within about a minute | a worker waits for room to start again |
| `worker_proposal_answered` | within about a minute | a proposal for a worker setting was answered |
| `worker_back`, its session did not resume | within about a minute | a worker answers again and has to be sent on |
| `worker_back`, it goes on | not by itself | a worker answers again and goes on by itself |
| `worker_no_room` without a task | within about a minute | there was no room for a worker that you made yourself |
| `worker_no_room` with a task | not by itself | there was no room, and the task is in TODO again; `capacity_free` follows |
| `worker_started` | not by itself | a worker runs and has its brief |
| `worker_put_away` | not by itself | a worker that is not needed now was put away |
| `compacted` | not by itself | a worker shortened its context |
| `auto_started` | not by itself | a task was started by itself |
| `item_unblocked` | not by itself | a task that was blocked goes on |
| `task_on_hold` | not by itself | a user put a task on hold |
| `task_resumed` | not by itself | a user resumed a task |
| `task_first` | not by itself | a user marked a task to run before all others |
| `task_first_removed` | not by itself | a user took that mark away |
| `go_ahead_ended` | not by itself | a task waits for the user's go-ahead no more |

<!-- coordinator-events:end -->

#### Withdrawn events

The runtime takes back a `stuck` or a `capacity_free` that is out of date before the coordinator has
acknowledged it. `read_inbox` no longer returns it, no line counts it, and acknowledging it succeeds
and changes nothing. The history keeps it, with the time it was withdrawn. An inbox can therefore be
empty after a line was typed.

- `stuck` is withdrawn when the worker does something, when its session ends or is started again, or
  when its unit is closed. One silence gives one `stuck`, also over a restart of the orchestrator.
- `capacity_free` is withdrawn when none of the tasks it names can be started any more. When there is
  room again, a new one is sent.

A `capacity_free` is not sent again when it would offer nothing new: it names only tasks, each in the
same phase, that one earlier `capacity_free` named; the coordinator acknowledged that one while one of its tasks
could be started; since then it called no `start_task`; and the tasks became startable again only
because room went away and came back. Anything else, for example one more task or a task released
from hold, gives a new event. A withdrawn event counts as never sent.

### Who answers first

You can answer a question from the web client too (the *Needs you* inbox). The first answer, yours
or the coordinator's, is the one stored; a later answer is refused `already_answered`, naming who
answered and what. The question for a worker's go-ahead is yours alone, and takes **Go on** or
**Leave it** only. An answer that arrives after the worker reported done goes to the coordinator as
a *notice* rather than to the worker, unless the worker still has the hand-off of its finished task to do. Once that
is over the answer is refused `task_finished`.

When a worker's session ends, or its coordinator is removed, its open questions close as *asker
gone*: an answer is refused `question_closed`, and you can dismiss the question from the inbox.

A worker whose session or machine is gone is shown *stopped*. One whose session is no longer on its
machine stops within a minute, as does one whose machine was removed from the list of machines. One
whose machine is offline stops only when it stays away for over 15 minutes, so a restarted pod has
time to come back. Until then its session tools are refused `unit_unreachable`, afterwards
`unit_ended`. When the machine is back and the worker's session was interrupted, the coordinator's
`start_session` resumes it.

#### Asking about a project

A coordinator can name one of its projects: `start_capacity {"project": "app"}` answers whether
`start_task` would start work on it now, by the same checks in the same order, on whichever host
would take it. It starts nothing:

```json
{"admit": false, "reason": "access_missing",
 "message": "project app cannot start work: ...",
 "access": {"repositories": [{"repository": "app", "token": "missing", "reason": "none"}],
            "author": "present"}}
```

| Field | Means |
|---|---|
| `admit` | `true` when a start would go through |
| `reason`, `message` | `null` and absent, or the code and the text a start would be refused with |
| `access` | what the project gives a worker: for each repository its `token`, and the `author`, each `present`, `missing` or `not_verified` (GitHub gave no answer, or no host can take the work). A missing token has its `reason` and, when it is about certain tokens, their `names`; see [What a worker needs](coordinators.md#what-a-worker-needs) |

A project outside the selection is refused `project_not_assigned`; a worker that names a project is
refused `worker_queue`.

### Refusal codes

| Code | Meaning |
|---|---|
| `already_answered` | someone answered first; the message says who and what |
| `question_closed` | the asker is gone, or the question was dismissed |
| `too_large` | the subject is over 200 bytes or the body over 16 KiB; the texts of `missing` are over 12 KiB together |
| `invalid_argument` | a required field is missing or blank (`invalid_answer` in the web client: give exactly one of a text and an option) |
| `request_mismatch` | the `request_id` was used before with other content |
| `not_found` | no such question, unit or coordinator |
| `unit_ended` | the worker's session is gone; start a new worker, or `close_unit` one that reported done, unless its task is Done: the runtime closes that one |
| `unit_unreachable` | the worker's machine does not answer now; try again later |
| `unknown_task` | no such task in the coordinator's queue |
| `task_running`, `task_finished` | the task already started, or is done, failed or cancelled. From `send_session_input` and `answer_question`: the task of the worker is **Done** and its hand-off is over, so nobody would read the message, and nothing was stored; for more work, make a new task |
| `task_blocked`, `task_waiting` | the task is blocked, or comes after a task that is not in CI yet |
| `on_hold`, `waits_for_room` | the user put the task on hold; it was resumed and waits for a free place |
| `kept_for_first` | the free room is kept for a task that runs first |
| `flow_mistakes` | the project's flow files have mistakes; the message has each with its file and line ([Project flows](project-flows.md)) |
| `flow_unreadable` | the flow files, the issue's labels or a default branch could not be read; try again later |
| `daemon_too_old` | no host that could take the task runs project flows yet; the message names the release it needs |
| `flow_refused` | no host that could take the task takes its project's flow; the message has what the host said, and the task stays in TODO |
| `held_dependency` | a task in `hold` is one that the first task comes after |
| `checks_still_failed` | the reported pull request still has the failed checks it came back for; push a fix first |
| `conflict_not_resolved` | the reported pull request still conflicts with its base, and nothing new was pushed; merge the base branch into yours (no rebase, no force push), resolve the conflict and push first |
| `user_only` | only the user answers whether a worker goes on after its checks failed too often, or may fix failed checks or a conflict, on the coordinator's page under **Chat** or **Needs you** |
| `empty_plan`, `wrong_phase` | a blank plan; the task is not in the phase this call belongs to, for `report_not_ready` also when it has a plan already |
| `no_hand_off` | the runtime did not ask this worker for a hand-off, or it is over |
| `dependency_cycle` | `after` would make the task wait for itself |
| `empty_brief`, `queue_full` | a blank brief; the queue already holds 200 unfinished tasks |
| `worker_queue` | a worker called a tool that only a coordinator has: one of the queue, of the diagnostics or of the worker settings |
| `not_found` (a worker's diagnostics) | the unit is another coordinator's, or its pod is released |
| `needs_evidence` | a larger size without evidence of a worker that had the value in force |
| `out_of_range` | below the smallest limit or above double the value in force; the message has the range |
| `declined_before` | a user declined this change, and nothing newer speaks for it |
| `unknown_value`, `not_changeable` | no such value; a setting that no proposal can change, or an addition that names permission rules |
| `no_change` | the value is already in force |
| `project_value` | the project has a confirmed model or effort, and the start asks for another |

You answer only from the web client: no daemon and no tool can answer or dismiss a question on your
behalf.

## Reporting on review comments

When you send a review from the Review tab
(Sending a review), each comment in the message carries a
reference such as `C-1a2b3c4d`. The session answers a comment with `report_review_comment`:

| Argument | What it is |
|---|---|
| `comment` | The comment's reference from the review message |
| `outcome` | `applied` when it made the change, `answered` when it did not and the reply says why |
| `reply` | What it did, or why not. Required for `answered`, optional for `applied`; at most 20,000 characters |

The comment's card then shows **Applied** or **Answered** and the reply, in every window open on the
project and after a restart
(Statuses and replies). A later report on the same
comment replaces the outcome and the reply.

A session reports only on its own entry's comments: a session in a worktree on that worktree's
comments, and a session in the project folder on the Default entry's. A report changes only the
comment's status and reply, so it never waits for you to allow it. It is refused, and nothing
changes, when:

- the reference is malformed, the outcome is neither value, an `answered` report has no reply, or
  the reply is over 20,000 characters;
- the comment belongs to another worktree;
- no comment has that reference (it may have been cleared or discarded);
- the comment is in a send that has not finished delivering;
- the comment is still a draft, never sent to the session.

The log records the reference of each report, never the reply.

## What it can see

**Its own project, and nothing else.** A session's assistant sees the worktrees, branches and
sessions of the project it runs in. Another project's sessions are reported as "not found", exactly
as a session that does not exist is, so an assistant cannot even learn that another project has one.

### Which worktrees a session can see

A session in `default` sees every worktree and session of the project. A session in any other
worktree sees only the worktrees related to its own by parent: its own, its parent, its siblings
(the worktrees with the same parent) and its direct children, and the sessions in them.

A worktree you made by hand, or any worktree with no recorded parent, counts as a child of
`default` for this. Its session therefore sees `default`, the other worktrees whose parent is
`default` (recorded or not) as its siblings, and its own children. It does not see a worktree whose
parent is another worktree. Siblings are mutual: a worktree whose recorded parent is `default` sees
the unparented ones too. This changes what a session can see only; no parent is recorded for the
worktree, and listings still leave `parent` out for it. A worktree whose parent was removed has no
parent to see, and no siblings. A session whose own worktree no longer exists sees only itself.

Everything else is reported as "not found", exactly as one that does not exist is, in every tool
that lists, reads or addresses a session or worktree: `list_worktrees`, `list_sessions`,
`get_session`, `list_resumable_sessions`, `read_session_output`, `send_session_input`,
`interrupt_session`, `start_session`, `stop_session`, `create_session`, `rename_worktree` and
`delete_worktree`. Listings leave it out, and `list_branches` does not name such a worktree as the
place a branch is checked out.
`create_worktree` takes an explicit `parent` only from the same set, so a session outside `default`
cannot name `default` or an unrelated worktree: that is refused with `invalid_input` and nothing is
created. The permission settings below still apply on top.

Each session connects with its own key. The key is created when the session starts, stops working
when the session is deleted (directly or with its worktree), and is never reused after the service
restarts. The tool server listens only on your own computer (`127.0.0.1`) and refuses a request
without a valid key; the key file is readable only by you.

The sessions run in the daemon's pod, and so does the tool server: it listens inside the pod, its port
is not published, and nothing outside the pod can reach it.

### How deep a tree of worktrees can grow

Each worktree has a depth: the project root (`default`) is 0, a worktree created from it is 1, a
worktree created from that one is 2, and so on. A worktree with no recorded parent counts as depth 1.
The daemon setting `session.max_depth` caps the depth (default 3, from 1 to 4; see
[daemon configuration](daemon-configuration.md#session-and-network)).

- `create_worktree` is refused with `depth_limit` when the new worktree would be deeper than the
  maximum, whether its parent is the caller's own worktree or one named with `parent`. Nothing is
  created: no branch, no directory, no recorded parent. The message names the depth, the maximum
  and `session.max_depth`, and tells the assistant to hand the work to its parent session
  (`send_parent_input`) instead.
- `create_session` is refused with `depth_limit` in a worktree deeper than the maximum. That
  happens only to worktrees made before the maximum was lowered: they stay, with their sessions,
  and `start_session` and resuming still work in them.
- The limit binds the agent tools only, for every caller, the session in `default` too. What you
  do in the app is never refused for depth.

Each session and each worktree also has a role, `coordinator` or `worker`. The daemon stores the
role and the depth when it creates the session or the worktree, and does not work them out again, so
lowering `session.max_depth` moves no stored role or depth. One thing moves a stored depth: when you
allow an [`adopt_worktree`](#giving-a-worktree-a-parent-adopt_worktree), the worktree, those below it
and their sessions get the depth of their new place, and keep their roles. It is refused with
`depth_limit` when any of them would be deeper than the maximum. An agent cannot choose it: `create_worktree`,
`create_session` and `start_session` take no role or depth, and one passed anyway is ignored. Every
create stores `worker` for now, and so does the app; `default` is depth 0 and a `worker`. Sessions
and worktrees made before the role was stored read as `worker` at the depth they had. The role does
not stop a call: only the depth limit does. `neighbourhood` reports the maximum, the session's own
depth and role, and the depth and role of every worktree and session it lists, so a session learns
where it stands in the call it already makes, without walking up the chain. A removed parent keeps
the depth it had, one above its child.

### Role rules

Each role has rules, set per rule under `[session.role_rules]` in the daemon configuration. A rule
is `warn` by default: the call goes through and the daemon logs what would be refused. Set to
`block`, the call fails `refused_by_policy` with the rule's code in `code` (the message starts with
it too), and nothing is created or changed.

| Code | Refuses |
|---|---|
| `worker_create_session` | a worker's `create_session` |
| `worker_create_worktree` | a worker's `create_worktree` |
| `worker_delete` | a worker's `delete_session` or `delete_worktree` of another session or worktree (its own stays allowed) |
| `worker_stop` | a worker's `stop_session` of another session (its own stays allowed) |
| `worker_interrupt` | a worker's `interrupt_session` |
| `coordinator_write_repo` | a coordinator's tool that writes repository files or pushes; no tool does today |
| `agent_parent` | an explicit `parent` on `create_worktree`, from any agent (not on `adopt_worktree`: there you choose the parent) |

Every session is a `worker` for now, so blocking a worker rule binds the session in `default` too.

### Asking whether a start would be admitted

Before it starts a session, a coordinator can ask the daemon whether there is room. `start_capacity`
without arguments is open to every session, changes nothing and is not itself held back by the
start gate. It answers from the same figures and the same decision that `create_session` and a
session-starting `create_worktree` refuse by, so for the same readings the two agree. The answer is
advisory: memory, load and the live sessions can change before the start:

```json
{"mode": "warn", "cap": 3, "live_workers": 2, "live_coordinators": 1,
 "free_workers": 1, "admit": true, "reason": null}
```

| Field | Means |
|---|---|
| `mode` | the start gate's setting, `warn` (the current default; a later release switches it to `block`) or `block`, from `[session.start_gate]` |
| `cap` | how many workers the daemon's memory holds; `null` when the daemon cannot read its memory limit |
| `live_workers`, `live_coordinators` | the AI CLI sessions running or starting in this daemon, by role (every session is a `worker` for now, so `live_coordinators` is `0`) |
| `free_workers` | how many more workers fit under the cap (memory and load are judged by `admit` only); `null` with no `cap` |
| `admit` | `true` when a worker start passes the cap, memory and load checks |
| `reason` | `null`, or why `admit` is `false`: the text a refusal carries after `no_capacity: ` |

Where each worker gets a pod of its own, a coordinator's `start_capacity` also has `places`, with the `limit` of places and how many
are `taken` ([Places](daemon-templates.md#places)), and `hold` with its cause while a coordinator waits for room.

In `warn` mode `admit` is still the decision's verdict: a start that is not admitted goes through
and the daemon logs it. Without a memory limit only the load check runs.


### Refusal codes

Every failed call carries, beside `category` and `message` under `structuredContent.error`, a
stable `code` and a `next` line saying what to do instead. A failure with no more specific code
carries its category's name as its code (`not_found`, `invalid_input`, `conflict`,
`refused_by_policy`, `needs_confirmation`, `service_error`, `depth_limit`; `depth_limit` is both a
category and the only code for it). The more specific codes are the role rules above and:

| Code | Category | Means |
|---|---|---|
| `depth_limit` | `depth_limit` | the worktree would be deeper than `session.max_depth` |
| `no_capacity` | `service_error` | the start gate, in `block` mode, found no capacity to start another session: workers at the daemon's cap, or memory or load short |
| `project_not_assigned` | `refused_by_policy` | a coordinator's `create_worktree` names a project that is not in its selection; nothing was created. Ask the user to add the project to the coordinator |
| `access_missing` | `refused_by_policy` | the project has no usable GitHub token or no Git author for a worker; nothing was created. `access` lists every missing item ([What a worker needs](coordinators.md#what-a-worker-needs)) |
| `several_repositories` | `refused_by_policy` | workers run in pods of their own, and the project has several repositories, or only one that is another project's, which such a worker cannot work on yet; nothing was created |
| `no_repository_url` | `refused_by_policy` | a repository of the project has no github.com URL that a new pod can clone; nothing was created. Ask the user to set it in the project's settings |
| `no_template`, `retention_keep` | `refused_by_policy` | the [daemon template](daemon-templates.md) cannot make a pod for a worker; nothing was created. The administrator of the installation has to change it |
| `starting` | `conflict` | the worker is starting and its session does not run yet; wait for its `worker_started` message |
| `removed` | `refused_by_policy` | the coordinator is being removed; nothing was created |
| `invalid_argument` | `invalid_input` | a coordinator call's argument is missing or not one non-empty string |
| `internal` | `service_error` | the orchestrator could not carry out an allowed coordinator call: retry later |
| `mcp_only` | `refused_by_policy` | the [`micold` command](#from-the-shell-the-micold-command) was used for a tool that asks you over MCP; nothing was done. Call the MCP tool that `next` names |
| `not_connected` | `service_error` | the `micold` command found no way to Micold's tools in this session; nothing was called |
| `outcome_unknown` | `service_error` | the `micold` command got no complete answer; the change may have been made. Look before repeating the call |
| `output_not_written` | `service_error` | the result of the `micold` command could not be written, for example to a full disk. A call was made all the same: do not repeat one that changes something |


## From the shell: the `micold` command

A connected assistant can also call its Micold tools from its shell, with the command `micold`. Use it
when only a part of a long answer matters: the assistant passes the answer to a filter or a script, and
only what that prints enters its context. It is also handy to combine or repeat calls. For one small call,
the MCP tool is as good. The assistant is told about the command when its session starts.

```sh
micold                                        # how to use it
micold tools                                  # every tool with a short description
micold tools create_worktree                  # one tool's description and inputs
micold call list_sessions | grep -o '"label":"[^"]*"'
micold call get_session '{"session":"6f1c..."}'
micold call send_session_input - < input.json  # the inputs from a file, for long texts
```

The inputs are one JSON object, in one quoted argument or on standard input with `-`. Claude Code asks
about a here-document (`- <<'EOF'`) that holds JSON, whatever the command is; a file avoids that.

A success prints one JSON document on standard output, the same as the tool's MCP answer. Anything else
leaves standard output empty and prints the refusal on standard error, as
`{"error": {"category", "code", "message", "next"}}`.

| Exit status | Means |
|---|---|
| `0` | Success |
| `1` | A refusal or an error, also when the session is not connected or the command line is wrong |
| `3` | You can still answer the dialog: repeat the call with the `confirmation_id` the refusal names |

The command waits up to 120 seconds for an answer. The AI CLI's own time limit for shell commands can end it
earlier; a dialog that had no answer yet then closes and nothing is done.

### What the command may do

It acts as the session it runs in. The [role rules](#role-rules), the
[requests that wait for you](#requests-that-wait-for-you) and the [log](#what-the-log-records) are the same
as for an MCP call. The assistant may run it without a permission question, as it may use the MCP tools; what
it runs beside the command, such as `jq`, stays under the session's own rules.

**Some tools work over MCP only.** When a coordinator's rules say that a tool
[always asks](daemon-configuration.md#coordinator), Claude Code asks you about the MCP call. It cannot see which
tool a shell command calls, so the command refuses such a tool with the code `mcp_only`, unless Micold shows a
dialog of its own for it. With the built-in rules these are `delete_worktree`, `close_unit` and
`cancel_task` in a coordinator's session, and none in other sessions.

**Your own rules for the MCP tools do not cover the command.** A rule such as `mcp__micold__create_session` in
your Claude Code or Copilot settings, or a sub-agent's list of tools, says nothing about the shell. So:

- A tool that you deny or want to be asked about over MCP can still be called with the command.
- A sub-agent that has a shell can use the command, also when its list has no Micold tool.

To withhold the command, write a rule for the shell: deny `Bash(micold:*)` in Claude Code's settings, or give
Copilot the arguments `--deny-tool` and `shell(micold:*)` (`args` of the [AI CLI's configuration](daemon-configuration.md)). To withhold single tools, withhold the command and keep your
rules for the MCP tools.

### Where it does not work

In a regular terminal, in a session of an AI CLI that is [not connected](#which-sessions-are-connected), and in
a session that started without its tools, the command ends with status `1` and the code `not_connected`. It
never offers the tools of your other MCP servers.

## Which sessions are connected

| AI CLI | Connected |
|---|---|
| Claude Code | Yes |
| GitHub Copilot | Yes |
| Pi Coding Agent | No: Pi has no support for tool servers of this kind (MCP) |
| Codex | No: the app does not connect it to its tool server yet; the log line says `no per-launch tool-server binding was verified for Codex` |
| OpenCode | No: the app does not connect it to its tool server yet; the log line says `no per-launch tool-server binding was verified for OpenCode` |
| Regular terminal | No: there is no assistant to connect |

A session that is not connected works exactly as before. The session service writes one line to
its log saying why, for example `no tool server: Pi has no MCP support`.

## One tool server per daemon, one project across daemons

Each session service (daemon) runs its own tool server over its own worktrees and sessions. Its
tools act on that daemon alone, except for reading sessions: when the daemon is connected to an
orchestrator and other daemons of the same project are too, the AI sees the sessions of all of them.

- `list_sessions` returns the sessions of every daemon of the project. Each row names its
  `daemon`, and its `ref` is prefixed with the daemon: `host-1:3f2a...`. Give that `ref` back
  unchanged to `get_session` or `read_session_output` to read a session on another daemon.
- A ref with no prefix, or with the prefix of the daemon the AI runs on, is a session of that
  daemon, as before.
- The result carries an `unreachable` list: a daemon of the project that is offline, out of date or
  did not answer in time, with the reason. The rows of the other daemons are still there. The list
  is empty when every daemon answered.
- Only daemons that hold the same project (the same identity) are reached. A session of another
  project, or a prefix naming a daemon that is not of the project, is `not_found`.
- Reading another session's output needs no setting, as on one daemon.

Without an orchestrator, the tools behave as before: refs carry no prefix and there is no
`unreachable` list. Creating, stopping and deleting still act on the daemon the AI runs on.

## Your configuration is left alone

The application never writes to your own Claude Code or Copilot configuration. Each session is
started with a few extra arguments pointing it at a per-session file in the session service's own
data directory. Your own MCP servers keep working beside `micold`, and nothing is left in your files
when you stop using the application.

The assistant is allowed to use the `micold` tools without asking you each time. They reach
nothing outside the project the session already works in, and they change only what you could
change from the sidebar. The same holds for the [`micold` command](#from-the-shell-the-micold-command): it is
allowed, and Copilot is told of it, with arguments and variables of the session alone.

## What the log records

The session service writes one line to its log for every change an assistant asks for, whether it
succeeds or not: the calling session, the tool, what it acted on (a branch, worktree or session), and
`ok` or why it failed. For example:

```text
INFO micold::mcp: tool call caller=6f1c… op=create_worktree target=feat-login outcome=ok
```

When a request went through a dialog (except one you allowed within the 60 seconds), the line also gives the
request's number (`confirmation=`) and how it ended (`confirmation_outcome=`: `pending`, `declined`,
`expired`, `target_gone` or `allowed`).

A prompt, and anything else an assistant types into a session, is never written to the log.

## If you already have a server named `micold`

If your own configuration already defines an MCP server named `micold` — in `~/.claude.json` (or
`$CLAUDE_CONFIG_DIR/.claude.json`), in the project's `.mcp.json`, or in Copilot's
`~/.copilot/mcp-config.json` — the application does not override it. The session starts without the
application's tools, and the service log names the file:

```text
no tool server: a server named "micold" is already configured in /home/you/.claude.json
```

Rename your server to connect the session again; the change applies from the session's next start.
