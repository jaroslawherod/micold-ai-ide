# The web client and the local stack

The web client shows your daemons and their sessions in a browser, from a real orchestrator, in
English or Polish. Use it to watch sessions and read what they said; it does not run sessions.

## Start everything in a local Kubernetes cluster

```sh
mise run local-stack
```

This needs `docker` (or `podman`; set `MICOLD_CONTAINER_RUNTIME` to choose), `kind`, `kubectl`, `helm` and `helmfile` (`scripts/dev/install-kube-tools.sh kind kubectl helm helmfile`
installs the last four at the versions the project uses). It creates a kind cluster named
`micold-local` and runs in it:

| What | Address on this computer |
|---|---|
| The orchestrator's client API, keeping its state in Postgres | `ws://127.0.0.1:8730/api/ws` |
| The web client | `http://127.0.0.1:8731` |
| Postgres | none; only the orchestrator uses it |
| The daemon provisioner (backend `crd`) and one daemon listener: provisioned daemons you add run in pods of their own from the `default` [daemon template](daemon-templates.md) (`micold-daemon:local`, 8 places). The script applies the chart's `crds/` before every release and makes the CA and link Secrets once | none |

The first run builds the orchestrator and web client images, which takes several minutes; later
runs reuse the build cache. The stack starts with no project. Open `http://127.0.0.1:8731`, choose **Sign in with Local
orchestrator** and add a project. The daemon it is on [is made by itself](provisioned-daemons.md#the-daemon-that-is-made-by-itself): it starts in
a pod of its own and is online once it has linked to the orchestrator. The stack runs no fixed daemons (#2838).

Each daemon pod is bounded by its template: in the local stack (`daemonTemplates.default.roles` in
`deploy/environments/local/micold.yaml`) a coordinator's pod and that of the daemon made by itself have 500m CPU and 8Gi of memory each, and a worker's 1 CPU and
2Gi, requests equal to limits. A daemon whose sessions (a large build, say) pass the memory limit is stopped by the
cluster and restarted, taking its running sessions with it: raise the limit for such work
([Daemon templates](daemon-templates.md)). The orchestrator container has no requests or limits.

The template has 8 places, so beside the daemon made by itself one coordinator and 6 workers run at once. Their pods request 7 CPUs and 28 GiB of
memory, so allow about 9 CPUs and 30 GiB for the container runtime with the rest of the cluster. With less, the stack
still works: a pod that does not fit waits, and its task goes back to **Todo**. A second coordinator takes a place and
8 GiB. When you work with coordinators only, [stop the daemon made by itself](provisioned-daemons.md#stopping-one): it stays
stopped and gives its memory back.

The command returns once the stack is up, and the stack keeps running in the cluster. Both
addresses are published by the cluster itself, on `127.0.0.1` only, so nothing has to stay open in
a terminal, and they answer again after a pod is restarted. Running the command again reuses the
cluster, rebuilds the images and restarts the pods on them, and the web client lists the same
projects, worktrees and sessions as before. Only one copy of the command runs at a time; a second
one says `another local-stack is running; stop it first` and changes nothing. To stop the stack,
run `mise run local-stack-down`.

The ports are set when the cluster is created. A cluster that does not publish them (one made
before this version, or with other ports) is refused: run `mise run local-stack-down`, which keeps
your data, then the command again.

Programs in other pods of this local cluster can also reach the API. Every request still needs a
sign-in token.

All state (Postgres, the orchestrator's data and each daemon's worktrees and sessions) lives in a
directory on this computer, mounted into the cluster:
`${XDG_DATA_HOME:-~/.local/share}/micold/local-stack`. Set `MICOLD_LOCAL_DATA_DIR` to use another
one. A kept cluster made for another directory, or before this directory existed, is refused with
a message to delete it first.

- `MICOLD_LOCAL_DAEMONS` is no longer supported: the stack runs no fixed daemons, so any value is refused before the
  cluster is touched. Coordinators and the daemon made by itself get their own pods. Old `daemon-pvc-<i>`
  data directories are left alone.
- `MICOLD_LOCAL_EPHEMERAL=1` makes the command stay, and delete the cluster when you press
  `Ctrl+C` (the data directory stays).
- `MICOLD_LOCAL_KEEP` is ignored: keeping the cluster is now the default.
- After a reboot the cluster's node is stopped: run the command again and it starts the node and
  waits for it to be ready. If the node does not become ready, the command says so and keeps your
  data.
- If the cluster is deleted (by hand, by a kind upgrade, or a container runtime reset), run the
  command again: it creates a new cluster that mounts the same data directory, so Postgres data,
  worktrees and sessions are back.
  What comes back is the newest database dump in `dumps/` in the data directory. `local-stack-down`
  (and an ephemeral stop) writes a dump first and notes it in `dumps/LAST_DOWN`; if that dump is
  not the newest, the command warns that it is restoring a periodic snapshot and how old it is. A
  snapshot is taken every 10 minutes, so after a cluster that was deleted without `local-stack-down`
  you lose at most the last 10 minutes of changes. If the node is stopped (after a reboot),
  `local-stack-down` starts it first. It refuses, and deletes nothing, when the node does not become
  ready or the cluster holds a database it cannot dump (no database pod). If restoring
  the dump fails, the orchestrator is left stopped; run `mise run local-stack-down` (it does not dump
  the half-restored database) and then the command again.
- [Coordinators](coordinators.md) keep their pods' volumes too, each in `instance-pvc/<claim>/volume` in the data directory: the Claude
  Code sign-in, clones, worktrees, conversations and sessions of a coordinator and its workers are back after the command runs again,
  after a reboot, and after `local-stack-down`. A cluster made before this version still holds those
  volumes inside its node. `local-stack-down` copies them into the data directory the cluster mounts (not another one that
  `MICOLD_LOCAL_DATA_DIR` names by then) first, and refuses, deleting nothing, when it
  cannot; delete such a cluster in another way and they are lost.

### What daemon pods can reach

The pods that agents work in are limited on the network from the first start: they reach DNS, the orchestrator and public addresses on port 443, and not your
home network, the database or each other. [Limit coordinator and worker
pods](kubernetes-install.md#limit-coordinator-and-worker-pods) has the rules and what they do not stop. To let them reach a service in your
network, or to turn the limit off, write a file `network-policy.yaml` into the data directory, also before the first start:

```yaml
enabled: true          # false turns the limit off
exceptions:
  - cidr: 192.168.1.20/32
    ports: [443]
```

Leave out what you do not want to change. The entries of `exceptions` are the ones of the guide above. Run `mise run local-stack` to apply
the file; it is read at every start and never changed. A file that is not valid stops the start with a message, and a running stack goes on as
it was. `mise run local-stack-reset` deletes the file with the rest of the data directory.

Each start tries whether the limit works and prints one of these lines after the addresses. A warning does not stop the start.

| Line | It means |
|---|---|
| `network       daemon pods are restricted (checked)` | the limit works |
| `network       daemon pods are not restricted: turned off in <file>` | your file turned it off; nothing was tried |
| `WARNING: daemon pods are not restricted: …` | a pod with the daemons' label reached another pod: the policy was deleted (start the stack again), or your file opens port 8080 of the pods |
| `WARNING: the network check did not work, so it is not known whether daemon pods are restricted: …` | the check itself failed, for example because its image could not be fetched; try again |

To try it at any time:

```sh
mise run local-stack-policy   # exit status 1 with either warning
```

### Change what a daemon pod gets

The `default` daemon template sets the CPU and memory of coordinator and worker pods and how many
daemons may run (`maxInstances`); [daemon templates](daemon-templates.md) lists its fields. Change it
in the running stack:

```sh
kubectl --context kind-micold-local -n micold edit daemontemplate default
```

`mise run local-stack` keeps what you changed when it upgrades the stack: your values win over the
ones of `deploy/environments/local/micold.yaml`. The changes are kept in the cluster, so
`local-stack-down` and `local-stack-reset` discard them. A field that you remove is restored from
`micold.yaml`, except a `limits` removed beside an edited request. If you edit `allowedSecrets`, a
Claude sign-in saved later is not added to it.

On a running stack the upgrade restarts the orchestrator first and loads the new daemon image only
after it, so an upgrade that fails leaves the daemons on the old image. Fix what it reported and run
`mise run local-stack` again.

### Remove the local stack

Remove the cluster, or the cluster and its data, with:

```sh
mise run local-stack-down    # deletes the cluster; the data directory stays, and the next run starts from it
mise run local-stack-reset   # deletes the cluster and the data directory: the next run starts empty
```

Both take the same one-at-a-time lock (not while the command is still running) and exit 0 when there is
nothing to remove; `local-stack-reset` prints `removed <dir>` or `nothing to remove at <dir>`. It
needs no `sudo`: files the pods wrote belong to their users, so it removes them inside a container
run by your container runtime. With podman (or docker absent), set
`MICOLD_CONTAINER_RUNTIME=podman` for these commands as for `mise run local-stack`. It refuses a
data directory of `/`, your home directory, or a path ending in `/`. If something is still left,
it exits 1 and names the path.

To use other ports on this computer, set `MICOLD_LOCAL_API_PORT` and `MICOLD_LOCAL_WEB_PORT`.

Before the cluster is created, or its stopped node started, both ports are checked. If one is
already in use, the command names the port and, where it can tell, the process holding it, and
exits without creating or starting anything. Stop the program or choose other ports (for a kept
cluster, after `mise run local-stack-down`):

```sh
MICOLD_LOCAL_API_PORT=9730 MICOLD_LOCAL_WEB_PORT=9731 mise run local-stack
```

The web client is built for the API port you choose, and the orchestrator allows the web client's
origin on the web port you choose, so nothing needs editing by hand.

If a tool is missing, the command names it and exits without creating anything.

### When something does not work

With the stack running, `mise run doctor` checks it and prints one `OK` or `PROBLEM` line per check,
in plain words: the pods, Claude Code in each daemon (installed, a writable home, signed in), the
daemon's and orchestrator's recent warnings and errors, the daemons online and their AI CLIs, and
whether each project's GitHub issues can be read. It exits 1 when it finds a problem; paste its
output when asking for help. `MICOLD_DOCTOR_SESSION=1 mise run doctor` also creates a worktree and
starts a structured Claude Code session in it with a short first prompt, as **New worktree** from an
issue does, and prints what the transcript shows (it uses a little of your Claude plan, and keeps
the worktree).

Claude Code in each daemon must be signed in once: every daemon keeps its own sign-in. A provisioned daemon
runs in the pod `micold-<id>` (`kubectl --context kind-micold-local -n micold get pods` lists them):

```sh
kubectl --context kind-micold-local -n micold exec -it pod/micold-<id> -c daemon -- claude auth login
```

`mise run doctor` reports each daemon by name and names the ones that are not signed in.

Coordinator pods, which the stack starts on demand, have no shell of yours to
sign in from and their volume starts empty. They use a long-lived token instead: run `claude
setup-token` once, save the token it prints in `~/.local/share/micold/local-stack/secrets/claude-token`
(mode 600; under `MICOLD_LOCAL_DATA_DIR` when set) and run `mise run local-stack` again. The stack
stores it as the Secret `micold-signin-claude`, and each coordinator pod hands it to Claude Code as
`CLAUDE_CODE_OAUTH_TOKEN`. Without the file the stack says so at start, and those pods answer
`Not logged in`.

## Developing the web client

`mise run web` starts the Expo dev server against the mock API, with no cluster and no orchestrator.
The real stack is the cluster above; the web client's browser tests also run against the mock API.

## Reading a session

Select a session in the list to open it. An agent session started as a **structured transcript**
(below) shows its transcript; a terminal session opens in its terminal instead (below).

The [top bar](#the-top-app-bar) shows a back arrow to the Overview, where the session is (*project ›
worktree › session*) and the session's state. The project name goes to the Overview and the worktree
name opens that worktree's changes. The **details** control (ⓘ) holds the session's model and effort,
and for a structured session its tokens, cost, tool calls, subagents and the **Raw events** switch.
**Rename worktree** and **End session** are in the bar's ⋮ menu.

### As a viewer

Someone with the **Viewer** role reads a session but does not change it. The transcript shows and
updates live, as it does for anyone, but there is no composer below it (no prompt field and no model,
effort or mode chips), the bar's ⋮ menu has no session actions (no **Rename worktree** or **End session**), and a
permission prompt or a question shows as information with no **Allow** or **Deny**. A terminal
session shows the notice *You are a viewer: you can read this session, but not use its terminal*
instead of the terminal; no terminal is opened for a viewer. A viewer sees that a turn has not
stopped, the waiting messages and whether they are on hold, and can open a cut permission request
with **Show all of it**, but has no **Stop**, **Send now**, **Send queued**, edit, take back or remove. Until the client knows the role (just
after it connects) it shows the session the same way.

The rest of the app is read only too. The sidebar and the drawer offer no **New session** button or
Alt+N shortcut, no new worktree, **Add project**, project **Setup** or **Forget** action, and no setup
status on a worktree row; the Overview's empty state has no **New session** or **Add project** button.
The Changes view shows the diffs, but has no review bar (no **Send to session**), no **Mark reviewed**,
no review drawer and no way to add a line comment. **Settings** opens (the back control works) and
shows the notice *You are a viewer: you can read sessions, but settings are only for people who may
change things* in place of its sections.

When the owner changes your role, an open session shows or hides these controls within about five
seconds, without a reload: raised to **Operator**, the composer, actions and the app-wide controls appear; lowered to
**Viewer**, they vanish. An **Owner** or **Operator** sees the session as described above. The roles
are in [Orchestrator mode](orchestrator-mode.md#manage-people-owner-only).

## Structured agent sessions

Every new Claude Code session runs as a structured transcript instead of a terminal: in **New
session**, pick **claude_code** among the **Agent** choices, then **Start**. There is no checkbox: the New session button, the
new-session shortcut and a worktree started from an issue all start a structured session. Other
providers, and **Terminal** (a plain shell), start in a terminal. A terminal Claude Code session is
still available to API clients, which send `structured: false` on `create_session`. Sessions you
already had keep the kind they were created with.

- **Not signed in**: when Claude Code on the daemon is not signed in, its reply says `Not logged in`
  and the transcript adds how to sign it in (`claude auth login` on the daemon's machine), which a
  structured transcript cannot do itself, with a link to the guide's setup section (Claude Code
  routes). To see it before you start a session, see
  [the daemon configuration file](daemon-configuration.md#seeing-whether-claude-code-is-signed-in).
- **A start that failed**: a session whose start failed shows **This session did not start:** with
  the daemon's reason (the CLI not installed, its folder gone, or what the CLI said when it exited).

- **Transcript**: the session reads as a conversation, shown as the messages arrive, without a reload.
  Your prompts sit in a bubble at the end of the line; the agent's replies start at the other end
  beside one Micold avatar for each run of replies, with no "You" or "Assistant" caption lines
  (screen readers still hear whose message it is). The conversation is as wide as its pane, as the
  prompt box is: tables, code blocks and tool cards use all of it, while paragraphs and lists keep a
  readable width at the start side. Status lines are muted. A long entry may be shortened, and the client says so.
- **Formatting**: the agent's replies, your own prompts and the plan on a permission card render
  markdown: headings, bold, italic, strikethrough, inline code, code blocks, quotes, nested and
  numbered lists, task lists with their checked state, and tables. A wide table or a long code line
  scrolls sideways. Raw HTML shows as the text it is and never runs. Only `http`, `https` and
  `mailto` links open, each in a new tab that cannot reach back into the client; any other link
  shows as plain text. Images are never loaded: an image shows as its description, with a link to
  its address when that is an `http` or `https` one.
- **Code blocks**: each code block has a **Copy** button that copies the code exactly as written,
  without the fence lines, and then says **Copied.** Where the browser refuses the clipboard, as it
  may when you reach the client over plain `http` on a LAN address, the button says so instead:
  select the code and copy it yourself. A finished block in one of these languages is colored:
  shell (`bash`, `sh`, `shell`, `zsh`), TypeScript, JavaScript, JSON, Rust, Python, YAML, TOML and
  INI, diff, Go, HTML and XML, CSS, SQL and Markdown, also under their usual short names (`ts`,
  `py`, `golang`, `jsonc` and the like). A block still being written, a block with no or another
  language, and a block over 20,000 characters stay plain.
- **While the agent writes**: a reply grows in place, and the parts already shown stay where they
  are. An open code block grows as code, without its fence characters. A link or an emphasis shows
  as typed, such as `[text](http://ex` or `**word`, until it is complete, then as a link or in bold.
  A table's header row shows as text until the dashed line under it arrives.
- **Tool cards**: each tool call and its result are one card with the tool's name, a one-line summary
  of what it was asked to do, and a status: **Running** while the result has not arrived, **Done**, or
  **Failed** when the result is an error (an icon and the word, not colour alone). Cards start
  folded, except a failed one: it opens itself, so you see what went wrong. Select a card, or focus it
  and press **Enter**, to open it and read the input and the result as written, or to fold it again; a
  card you opened or folded yourself stays that way. A result whose call is not shown, such as one older than the entries drawn, is a card of
  its own, and a call that never gets a result stays visible.
- **Prompt**: write in the **Prompt** box under the transcript and press **Enter** or choose
  **Send**; **Alt+Enter** (**Option+Enter** on a Mac) or **Shift+Enter** adds a new line, and the hint
  above the box names the keys for your system while the field has the focus. On a touch-only device Enter adds a new line and only
  **Send** sends. The box stays at the bottom of the session pane while the transcript scrolls above
  it, and the transcript follows the newest reply until you scroll up to read (scroll back down, or send,
  to follow again). This holds in a window 600 px or wider whose session pane is 600 px or taller; in a
  narrower window, or a shorter pane, the page scrolls as a whole. The box empties once the daemon took
  the prompt; if it was refused, the text stays and the client says why. A session that is not running,
  as every session is after the daemon restarts, is resumed by the prompt you send it; if it does not
  start, the client says so and the session shows why.
- **Earlier messages**: with the caret on the first line of the box, **Up** shows the last message sent
  to this session. Until you edit a shown message or move the caret in it, **Up** and **Down** keep
  stepping to older and newer ones, however many lines it has; **Down** ends on what you had typed. Change
  a shown message if you like and send it as any other. Once you edited it or moved the caret, **Up**
  steps on from the first line of the box and **Down** from the last. With text selected, with **Shift**,
  **Ctrl**, **Alt** or **Cmd** held, or on any line where the arrows do not step, they move the caret as in
  any text field. Where a long line wraps, one more press may be needed. The messages are those in the
  session's transcript, so they are there after a reload too, and include what others sent to it. Attached
  pictures stay as they are.
- **Large editor**: choose **Large editor** beside **Send** to edit the prompt in a tall dialog. **Done**
  (or **Ctrl+Enter** / **Cmd+Enter**) puts the text back in the box; **Cancel** (or **Escape**) leaves
  the box as it was. Only the text is in the dialog; attached pictures stay where they are.
- **Slash commands**: while the box holds only `/` and a name, a list shows Claude Code's own commands
  that start with it: `/clear`, `/compact`, `/context`, `/init` and `/usage`. The arrow keys move the
  highlight; **Enter** or **Tab** (or a click) fills `/<name> `; **Escape** closes the list. The client
  does not know a session's own command list, so only these are offered, and any other text is sent
  as written. Commands that need Claude Code's terminal (`/config`, `/mcp`, `/agents`, `/login`,
  `/logout`) are listed with the reason, fill nothing, and are not sent.
- **Lost connection**: prompts cannot be sent while disconnected, and a banner above the conversation
  says so; what was already shown stays readable. The same banner says why a transcript could not be
  opened. Once the
  connection is back, the transcript is read again from the daemon and continues live.
- **Daemon gone, session ended**: when the session's daemon goes offline the transcript says it has
  ended; it opens again when the daemon is back. A session ended elsewhere leaves the list.
- **Stopping a turn**: while the agent works, the message box has **Stop** beside **Send**. It asks the
  agent to end its turn; the session, the conversation and the running agent stay. The message box
  says **Stopping…** until the turn ends, in every window that shows the session, and the transcript then
  says **The turn was stopped before it finished.**, also after a reload. A permission request the
  turn was waiting on can no longer be answered. If the turn has not ended after 10 seconds, a notice
  says **The turn has not stopped yet.** and offers **Stop again** or **Stop the session**. The
  second ends the agent's process but keeps the session, its conversation and the waiting messages;
  your next message starts the agent again. Nothing stops the session on its own. In a coordinator's
  own chat only **Stop again** is offered, because a coordinator whose session ends gets a new one,
  without the conversation.
- **Waiting messages**: a message sent while the agent works waits its turn, and is not yet in the
  transcript. A card above the composer lists the waiting messages in order, with the names of their
  pictures, in every window that shows the session. Each row has these actions; where the card is narrow, as on a
  phone, **Send now** stays on the row and the others are in its **More actions** menu:
  - **Send now**: the agent gets this message during its turn (see **Send now** below).
  - **Edit message**: change the text, or drop pictures, then **Save**. The message keeps its place
    and the agent gets the new text. A save that leaves no text and no picture, or makes a command
    that cannot be sent, is refused. If the message was sent or removed meanwhile, the card says so
    and keeps what you typed until you choose **Discard**.
  - **Take back into the prompt**: the message leaves the queue, and its text and pictures become
    your draft. This works only while the prompt is empty, so no draft is overwritten; until the
    message arrives the prompt cannot be sent. If no answer
    comes and the message has left the queue, its text is put in the prompt with a notice that it may
    have been sent already, naming any pictures that were not returned.
  - **Remove message**: it is never sent. You are asked to confirm.

  A long queue scrolls inside the card. On a phone's coordinator desk, and
  wherever there is little height, the card starts folded to its header, and on a very short screen with a waiting item above the chat its list shows only once the
  item is answered.
- **Send now**: a busy agent need not finish its turn before it reads your message. Press **Send
  now** on a waiting message, or **Send all now** above the list when two or more wait. Nothing is
  interrupted: the command that runs goes on to its end, and the agent receives the message at its
  next pause, before it starts another command.
  - Until then the message is shown above the waiting ones, under a line that says when the agent
    receives it: when its current command finishes, at its next pause, next, or after its current
    turn. It can no longer be edited, taken back or removed. Once received, it leaves the card and is
    in the transcript, once.
  - **Send all now** keeps the order of the queue, and each message stays a message of its own. A
    message you send later waits as usual.
  - If the turn ends without another pause, or you press **Stop**, the agent receives the message next,
    before any waiting one.
  - A slash command such as `/compact` can only be sent between turns: during a turn its row says so and
    has no **Send now**, and **Send all now** leaves it waiting.
  - With the queue on hold, **Send now** sends that one message and the others stay on hold. If no turn
    is open, it starts one at once.
  - If the agent's process ends before it received the message, nothing is lost and nothing is sent
    twice on its own: the message waits again, ahead of the others and on hold, marked **The worker may
    not have received this message.** Edit it, remove it or send it again.

  **Send now** is offered only while the agent runs, and needs a background service that knows it:
  with an older one, messages wait for the end of the turn as before.
- **Interrupt and send now**: when the message cannot wait for the running command to finish, choose
  **Interrupt and send now** from the message's **More actions** menu, on a waiting message or on one
  sent now and not yet received. A warning says that the command or subagent that runs now is
  cancelled and that its unfinished work may be lost, and that a permission request or question
  waiting for your answer is withdrawn. Nothing happens until you press **Interrupt and send**;
  **Cancel** changes nothing.
  - The turn is stopped and marked in the transcript, the session stays, and the agent receives that
    message next, before the waiting ones. The other waiting messages go **On hold**, as after
    **Stop**.
  - If the turn ended while the warning was open, nothing is interrupted and the card says so; a
    waiting message keeps waiting.
  - It is offered only while the agent works, and needs a background service that knows it. A message
    that the current turn was started for, and that says the agent receives it next, has no menu:
    there is nothing to interrupt for it.
- **Queue on hold**: stopping a turn, or the agent stopping, puts the waiting messages **On hold**:
  none is sent on its own. A new message you write and send is answered first and the queue stays on hold.
  Press **Send queued** to release it: the waiting messages go out in order, one per turn. While the
  agent is not running there is no **Send queued**; send a message to start it again first. Editing,
  taking back and removing work as before. After the background service restarts, waiting messages
  are shown again, on hold, if **Save terminal history** is on; otherwise the queue is empty.
- **Permission prompts**: when the agent asks before running a tool, a card shows under that tool
  call with what it wants to run. Choose **Allow**, **Always allow** (when offered; the card says
  which rule it adds for the session) or **Deny**, optionally with a message for the agent. A plan
  offers **Approve and accept edits**, **Approve** or **Keep planning**; questions take one choice
  each, then **Answer**, or **Decline**. Once answered, here or in another window, the card says how
  it ended and the agent continues. A prompt the agent no longer needs says so.
  A card that waits for you is marked **Needs your answer** and has a colored edge, thicker on its
  start side. Its buttons sit at the end of the card, with **Allow**, **Approve and accept
  edits** or **Answer** last.
  A long input shows as a preview, with **The input is cut.** and **Show all of it** while the
  request waits. That opens the whole input in a read-only dialog, which you can scroll to its end;
  closing it leaves your answer and your note as they were. If the request has been answered or
  withdrawn meanwhile, the dialog says that the input is gone; if it cannot be loaded, it says that
  the preview is cut and offers **Try again**.
- **Subagent runs in the transcript**: a subagent the agent starts shows as one group line under its
  call: its type, how many entries it has and its state (running, finished, failed, or ended when
  the CLI exited). **Show the run** opens its entries; **Hide the run** folds them. A permission
  card from inside a subagent shows under the group line even while it is folded.
- **The message box**: one box at the foot of the pane, as wide as the pane, with nothing below it; the
  conversation above keeps its reading width. In a coordinator's session its prompt names the coordinator.
  Under the field is one row: **Attach**, **Commands**, **Mode**, **Effort** and **Model** at its start, the
  large editor and the round **Send** arrow at its end; the row wraps where it needs to. Where the box is narrower than
  600 px the row is **More actions** (+), **Model**, which shows only its value (such as *Default*), and **Send**: the
  + menu holds the rest, and **Mode** and **Effort** open their choices in its place. What the box has to say (a
  failed send, a refused file, the pictures you attached, the list of commands, the send keys) is above it and
  scrolls when there is little room, so the box stays where it is.
- **Effort**: the **Effort** chip (in the + menu of a narrow box) names how hard the agent reasons and opens the
  choices: **Default** (the agent's own), **Low**, **Medium**, **High**, **Extra high** or **Max**.
  **Escape** closes the choices without changing anything. The choice is kept with the session and
  every window shows it.
- **Model**: the **Model** chip names the model the session runs on and opens the choices: **Default**
  (Claude Code's own), **Sonnet**, **Opus** or **Haiku**; a name set elsewhere, such as a full model
  name, shows as is and is listed too. Once Claude Code has reported the models it accepts, the
  chip lists those instead, by the names it gave. The chip shows the model with its version, such
  as **Sonnet 5.5** or **Sonnet 5.6**, read from the full model id Claude Code reports (also for
  **Default**); an id it cannot read is shown as it is. The choice is kept with the session, also after a restart, and
  applies from the next turn: a turn already running finishes on the model it started with. Every
  window shows the change. If the change is refused, the chip says the model was not changed and why,
  and keeps naming the session's model. A choice made while a turn runs is accepted at once; if Claude
  Code refuses it when the turn ends, the chip goes back to the previous model without a message.
  The last choice, **Other model…**, opens a dialog for any model name: one word, not starting with
  `-`, at most 128 bytes; a name that breaks the rule shows why and cannot be confirmed, and
  nothing is sent. The transcript marks each change (**Model: Sonnet 5.5**) and each refusal
  (**Model gpt-9 not used: …**). With the client in Polish the chip reads **Model: ...** and the
  default is **Domyślny**.
- **`/model` and `/effort`**: typed in the message box and sent (Enter or **Send**), they are handled
  by Micold and never reach the agent. Alone, `/model` or `/effort` opens that chip's choices.
  `/model opus` or `/effort high` picks without opening anything: `/model` takes any name that
  **Other model…** takes, and `default`; `/effort` takes `default`, `low`, `medium`, `high`, `xhigh`
  or `max`. A name or level that is not valid shows why and stays in the box. The command list does
  not offer these two.
- **Permission mode and Auto**: a structured Claude session runs in one permission mode: **Auto**,
  **Default** (asks as your rules say), **Accept edits**, **Plan** or **Bypass** (never asks). **A new
  structured session starts in Auto**, so it can run unattended without Bypass: Claude's own
  classifier approves routine requests (reading files, edits and commands that are clearly safe) and
  blocks the risky ones, which then reach you as the permission cards above.
  - **Choosing at the start**: in **New session**, once **claude_code** is picked, a **Permission
    mode** dropdown shows **Auto** with its one-line description; open it to see the five modes and pick
    another to start the session in it (**Bypass** asks first). The list is not shown for a terminal session, which has no
    permission mode.
  - **Changing it later**: the **Mode** chip (in the + menu of a narrow box) names the
    session's mode; choose another from its list at any time. The change takes effect for the next
    request without a restart and without losing the conversation, and every window shows it. If the
    change is refused, the chip says the mode was not changed and why.
  - **Bypass asks first**: choosing **Bypass**, in the dialog or on the chip, opens a confirmation
    saying that Claude will then run every tool, edit and command without asking; **Use Bypass**
    confirms and **Cancel** (or **Escape**) leaves the mode as it was. Bypass is never the default.
  - **When Auto is not available**: if your account, your organisation's settings or the model do not
    allow Auto, Claude Code starts in Default instead. The session then shows the mode **Default** and
    a notice, "Auto is not available for this session ...", and it asks before using tools until you
    pick a mode again. A daemon that predates Auto refuses a session started in Auto, saying to update it or
    choose another mode.
  - **Existing sessions** keep the mode they have; only sessions created after this change start in
    Auto. A session you set to Default stays in Default when it is restarted or resumed.
  - **Polish**: with the client in Polish the mode names are **Auto**, **Domyślny**, **Akceptuj
    edycje**, **Plan** and **Bypass**, the list is **Tryb uprawnień**, the chip reads **Tryb: ...**, and the
    confirmation and the notice are in Polish too.
  - **Choosing the model at the start**: for a Claude Code session the dialog also has a **Model**
    dropdown, **Default** preselected, with **Sonnet**, **Opus**, **Haiku** and **Other model…**. The
    session's first prompt runs on the model you picked.
  - **Web API**: a client of the API picks the mode with `permission_mode` on `create_session`
    (`auto`, `default`, `accept_edits`, `plan` or `bypass`) and changes a running session's with
    `set_permission_mode`; a `create_session` of a Claude session (structured unless it sends
    `structured: false`) that names none starts in Auto
    on a daemon that supports it, in Default on one that does not. The session's row carries
    `auto_unavailable` after a fallback, and choosing a mode clears it. A client sets a session's
    model with `set_model`: a name such as `sonnet`, `opus` or `haiku`, or none for Claude Code's
    default. The session's row carries `model`, absent for the default, and `provider`, the id `list_providers` uses, for a structured session. `create_session` takes `model` too, stored before the first launch (refused `invalid_model`, `not_structured` for a terminal or another provider's session, and `daemon_outdated` for an older daemon). Transcript entries `model_changed` and `model_refused` mark each change. `transcript_opened` carries
    `models` (the list Claude Code reported: `value`, `display_name`, `description`) and
    `resolved_model` (the full id the session runs, from `system/init` or an accepted change);
    `transcript_models` pushes both again when either changes.
- Every signed-in user may start sessions, send prompts, answer permission prompts, set the permission mode, set effort and set the model.
- **Usage and subagents**: the top bar's **details** control shows the session's tokens (input and
  output), cost, tool calls and number of subagents so far; above the conversation are the subagents
  the agent started, with their state (running or finished). They show as a tree: each subagent with the type and description the agent gave it,
  and a subagent's own subagents indented under it. A subagent the agent started in the background
  stays **running** after the turn that started it ends, until the agent's CLI reports it finished;
  so do the subagents it starts. If the agent's
  CLI stops in the middle of a turn, the transcript says so, and no subagent is shown running. If
  the CLI stops while the session is idle, a background subagent still going shows "ended: the CLI
  exited", since it stopped with the CLI. A background subagent the agent was refused, such as a
  denied permission, shows "failed" and is never shown running.
- **Subagent runs**: what a subagent writes and runs does not mix into the main conversation. It is
  folded under the agent's call that started it; choose **Show the run** to open it and **Hide the
  run** to fold it again. The permission prompts of a run's tool calls show under its **Show the
  run** line, open or folded, so a question is never hidden. A run shows finished once its result
  arrives or the agent's turn ends (for example when you interrupt it), and while the transcript is
  closed.
- **State and figures**: the top bar shows the session's state (**Running** while a turn is in
  progress, **Idle** while none is, **Needs your answer**, **Ended** or **Disconnected**; each has an
  icon and a word, never colour alone) and, where there is room, the cost and tool calls.
- **Raw events**: turn on **Raw events** in the bar's details to also see the agent's
  thinking and the lines the CLI wrote that the transcript does not otherwise show, such as the
  session start and compaction markers. Each raw line starts collapsed under **Raw event**; **Show
  details** shows it exactly as the CLI wrote it. Turning the switch on or off reads the transcript
  again. The switch is off each time a session is opened. Subagent runs fold the same way with the
  switch on: a subagent's thinking and raw lines stay under its run. An orchestrator from before
  this switch ignores it: the transcript stays as it was, with nothing more shown.
- **Pictures**: choose **Attach** (in the + menu of a narrow box) to pick pictures, or drop them on the prompt box. PNG, JPEG, GIF
  and WebP are accepted (judged by their content, not the file name); a message carries at most 20
  pictures, each at most 3,750,000 bytes (about 3.6 MiB), and at most 9 MiB together. Each shows as a
  chip you can remove before sending. A file that does not fit is refused with a line naming it and
  why (for example "notes.txt was not attached: it is not a PNG, JPEG, GIF or WebP picture"); the
  others stay attached. If the daemon refuses the pictures on send, they stay in the box and the
  client says so.

## The Overview

The Overview is the page of **All sessions**, one press from the [coordinator desk](coordinators.md#in-the-web-client) the app opens
on. The top bar has the filters **All**, **Needs you**, **Errors**, **Working** and **Idle**, each with
its count; where there is too little room they are one control that names the chosen filter. **All**
lists the groups in that order, each with the worktree cards whose most urgent session is in it; another
filter lists only its group. Each card is as tall as its sessions make it, and the next one stacks under the
shortest column. Stopped sessions count as idle, and a group with no card is left out. When
a session changes state the card moves to its new group and the counts change, without a reload.
Sessions of an offline daemon stay on their (dimmed) cards but are not counted; a line says how many.

- **A session line** on a card opens that session.
- **The card** itself (anywhere outside its session lines and its count) opens that worktree's changes.
- **The count** in the card's top corner appears when two or more of the worktree's sessions are
  running in parallel (working or waiting for you); pressing it opens that worktree's Runs screen.
- **Keyboard**: **Tab** moves through each card and each of its session lines with a visible focus
  ring; **Enter** or **Space** opens what has focus.
- With no session at all, the Overview says so and offers **New session** and **Add project**. With no daemon online it says
  [why](#while-no-daemon-is-online) instead.

## While no daemon is online

A daemon runs your projects and sessions. Where the orchestrator makes daemons, you do nothing for it: on a new install
[one is made by itself](provisioned-daemons.md#the-daemon-that-is-made-by-itself). While none is online, the Overview, the
coordinator desk, **Add project**, **New session** and the parts of Settings that need one say which of these holds (the
desk says nothing while the daemon of the coordinator it shows is online):

- **Waiting for Micold's workspace**: a daemon is being made or is starting, or one that ran is not linked right now. The page
  becomes usable by itself when it is connected; there is no need to reload.
- **Micold could not start its workspace**, with the reason: the start failed and is tried again by itself, with pauses of up
  to 15 minutes. When the reason names the configuration, such as the image or the storage class, the person who runs
  the install corrects it there.
- **No daemon is connected**: the one there is was stopped, one that its operator runs is not linked, or this install makes
  none by itself. The person who runs the install connects one: [a daemon you run yourself](enrolling-daemons.md), or a
  request to [start the stopped one](provisioned-daemons.md#starting-one).

A daemon that was not seen for 30 days leaves the list by itself
([what that means](enrolling-daemons.md#daemons-that-are-gone-for-30-days)).

## A worktree's runs

The Runs screen lists one worktree's sessions in two groups: **Running in parallel** (working or
waiting for you) and **Not running** (idle, errored or stopped), each with its count. It opens at
`?runs=<worktree>` in the address, so reload and Back/Forward return to it; the arrow at its top
goes back to the Overview.

**Opening it**: when two or more of a worktree's sessions are running in parallel, its Overview card
and its sidebar row show that number as a small count. Press the count to open the Runs screen. The
count follows the sessions as they start and finish and disappears at one or none; sessions on an
offline daemon are not counted, and a card or row showing last-known data has no count. Pressing the
count does not open the card's changes or select the sidebar row. With the keyboard, **Tab** reaches
the card's count, right after the card itself.

- **A row** shows the session's name, its kind (structured or terminal), its state and, when it has
  one, its effort. A session in error is marked with the word **Error** and a cross, so it is not
  mistaken for an idle or stopped one. Pressing a row (or **Enter** or **Space** on it) opens that
  session.
- A session whose daemon cannot be reached stays in the list, marked **Unavailable**, cannot be
  opened, and never counts as running.
- A note at the top says the list shows the sessions the daemon is tracking now: older sessions are
  not shown.
- A worktree with no session says so and offers **New session**.

Rows move between the groups as soon as a session changes state, without a reload.

## The sidebar tree

The sidebar lists each daemon, its projects, their worktrees and the sessions in each. A **D**, **P** or
**W** badge marks a daemon, a project or a worktree, and the line under the tree says so; the rows
under a worktree are its sessions.

## Sessions that need you

A session needs you when it is waiting for you (a permission prompt, a question, a finished turn) or
the daemon flagged it for your attention. Two kinds of session are held to less. A stopped session does
not need you. A coordinator's worker needs you only while it waits for your own answer (a permission
prompt or a question) or its files are kept for your decision: a finished turn reads **Idle**, not
**Waiting for you**. A worker whose pod is unreachable is not counted; the offline note and the
coordinator desk show it. The **Needs you** filter and group of the
Overview and the **Needs attention** list above the sidebar all count the same sessions, and the
session open in your pane is never one of them. On the coordinator desk **All sessions** says how many wait.

The **Needs attention** list says how many sessions there are and shows the first three, so that the
tree below stays in view; **Show N more** lists them all, and **Show fewer** shortens the list again.

Flagged sessions also carry a **Needs you** flag on their sidebar row and run row, by the same rule. Choose **Allow notifications**
(there, or at the end of "Needs you" on the coordinator desk) once to get a browser notification when a
session that is not in view is flagged, or a worker starts to wait for you; clicking it opens that session.
A worker's question is announced once, by the question's own notification.

The web client tells the orchestrator which session it shows, so the daemon reads it: the flag
clears when the session is open in a browser window that has focus, and no new **Needs you** is
raised for it while you look at it. A window without focus (another window or tab, or a minimised
one) reports nothing, and the session is flagged again the next time it needs you. Two windows each
report their own session. A worker that waits for you, or whose files are kept, keeps its flag while you
look at it: the flag goes when the wait ends.

## Starting, typing in and ending sessions

- **Start from a worktree**: every worktree row in the sidebar, the project's **default worktree**
  too, has a **New session in** *worktree* button (a plus) beside **Show changes**, on the row of a
  worktree on an online daemon that exists on disk (a locked worktree has it; a missing or prunable
  one, and the rows of an offline daemon, do not). It opens the dialog on its **Details** step for
  that worktree, so activate it and press **Start**. With the keyboard, focus the row, press
  **Shift+F10** (or the context-menu key) and **Enter**.
- **Start from the dialog**: **New session** above the list opens it on the **Picker** step. **Search
  locations** lists only the worktrees whose project, worktree or branch name contains the text (case
  does not matter); the one you have picked stays listed. A **Recent** group comes first with the worktree
  you selected in the sidebar, else the one of the session you have open, already picked; with neither,
  the first usable worktree is picked and there is no Recent group. Below it each project is a group
  showing its daemon, and each row shows the worktree, its branch and its number of sessions; the Recent row also shows its project, and every row's spoken name includes the project. A worktree
  whose folder is missing or can be pruned is listed with its status but cannot be picked. Only
  worktrees on an online daemon are listed; if the one you picked goes offline or is deleted it stays
  as **Unavailable** and **Next** stays off until you pick another. **Down** and **Up** move the pick
  through the rows, **Enter** in the search box (or **Next**) goes on, so a branch name, **Down** and
  **Enter** need no pointer. **+ New worktree… (project)** starts the new-worktree dialog for the picked
  (or only, else the Recent worktree's) project; the link names it.
- **Details**: the step shows the worktree (project / worktree, branch and daemon) with **Change** to
  go back to the list with it still picked, then the **Agent** as one row of choices (the agents the
  daemon offers, then **Terminal**), starting on the daemon's default (shown under the daemon in
  **Settings**), or **Terminal** when it has none. A structured agent also shows the **Permission mode**
  list with the description of the chosen mode; every agent has an optional **First prompt**. It fits
  a 1280 x 720 window without scrolling. **Start** waits until the daemon has answered; the new
  session appears in the list and opens.
- **Dialogs and Escape**: **Escape** closes the dialog on top, as its **Cancel** or **Close** would.
  A dialog busy with a request (its **Cancel** greyed out) stays open until the request ends.
- **Type**: a terminal session shows a live terminal in a framed box. Until output arrives the box
  says **Connecting…** while the connection opens, then **No output yet**, or why the connection was
  refused. Click it and type; what you type goes to the
  session, and its output appears as it is produced, colours and cursor movement included. When the
  window changes size, the session is told the new size, so full-screen programs redraw to fit.
- **Scrollback**: opening a session (or reloading the page) shows the output the daemon still holds,
  then continues live. The daemon keeps the last **4 MiB** of a running session's output, in memory
  only; the browser keeps **10 000 lines** of scrollback. Older output is dropped, and where a part was
  skipped the terminal shows a line saying how many bytes were dropped.
- **Paste**: paste with the browser's own paste (Ctrl+V, the context menu), Ctrl+Shift+V, or
  **Paste** in the top bar's ⋮ menu. The pasted text reaches the session as one write; programs that
  ask for bracketed paste get it bracketed. If the browser refuses clipboard access, the client says so.
- **Links**: a web address (`http://` or `https://`) in a terminal's output is a link: click it to
  open it in a new browser tab. The page opened gets no access back to the client.
- **Side by side**: on a terminal session, choose **Side by side** and pick another terminal
  session to show both in two columns. The session you opened is the active pane (outlined, and
  the one the top bar's name and actions belong to); click into the other pane, or its **Switch
  to** button, to make it the active one. **One pane** goes back to one terminal. Opening any other
  session shows it alone; coming back to one of the two shows both again.
- **Dropping files**: dropping a file onto a terminal does not paste its
  path, because a browser does not tell the page where a dropped file lives. Paste a path as text
  instead.
- **Switching sessions**: choosing another session in the list shows it at once; a terminal you
  return to is the same one, with its screen and scrollback as you left it, and its output
  continues from where it stopped, with none repeated or lost. The last eight terminals you
  viewed are kept this way, also when you open the Overview or Settings in between; an older one is
  opened again from the daemon's retained output. Signing out, ending the session or a change of
  daemon clears a kept terminal.
- **Daemon needs an update**: a terminal whose daemon needs an update says so, instead of "Connection
  lost", and opens once the daemon is updated.
- **Dialogs**: a dialog (such as **End session**) always sits above the terminal, with no terminal
  text drawn over it.
- **Rename worktree**: choose **Rename worktree** in the top bar's ⋮ menu on a session to give it a name; clear the name to go back to its
  label, or **Untitled session**. The name belongs to the session's location (its worktree), so
  sessions in the same worktree share it. A session at the project root cannot
  be renamed.
- **Lost connection**: the terminal says it is reconnecting, and typing while the connection is
  down is not sent: the client says so instead. Once it is back, the terminal resumes where it left
  off, or shows how many bytes were dropped if the daemon no longer holds them. The same happens
  while the session's daemon is offline.
- **Typing while the terminal opens**: keys typed in a terminal that is still opening (for example
  right after you switch back to it) are held and sent, in order, once it opens. If it fails to open,
  or the connection drops first, or more than 64 KiB was typed, the terminal says the input was not
  sent. It is never dropped silently.
- **Process restarted**: when a session's process crashes and the daemon restarts it, the terminal
  clears and shows the new process; it does not end.
- **Busy**: if the daemon stops taking a session's input, the terminal says the daemon is busy and
  takes no more input, so no command arrives with part of it missing. Switch to another session and
  back to reopen it.
- **End**: choose **End session** in the top bar's ⋮ menu (**More session actions**) and confirm. The process stops on the
  daemon and the session leaves the list; **Cancel** keeps it running. An ended session takes no more
  input and shows its exit status.
- **Refusals**: when the daemon refuses a request (for example you may not use that daemon, or the
  session has already ended), the client shows why, in your language.
- **Daemons that need an update**: a daemon older than the orchestrator is listed as **Needs update**.
  It is not online, so sessions cannot be started on it until it is updated.

## Projects and worktrees

**Add project** in the sidebar adds a git repository on a daemon. Pick the daemon (when more than
one is online) and type the repository's absolute path as the daemon's machine sees it. The path must
be the root of a git repository; anything else is refused with a reason, and the form stays open. The
project and its worktrees then appear in the sidebar.

### Add a project by GitHub URL

**Add project** opens on **GitHub URL**: paste `https://github.com/owner/repo` or
`git@github.com:owner/repo.git` and the daemon clones it into its clone folder (`storage.clone_root`
in the daemon's settings). Pick **Path on the daemon** for the path form above. Another host, a
port, credentials or extra path in the URL are refused with a reason; a daemon with no clone folder
says so, and the form stays open.

The project appears at once with **Cloning owner/repo…** under its name; it gets worktrees and
sessions only once the clone is ready. A clone that fails says why (the repository does not exist
or the daemon cannot see it, GitHub unreachable, disk full, interrupted), with **Retry** to clone it
again and **Remove** to drop it. Removing a cloning or cloned project deletes its clone folder; a
project added by path keeps its files. A private repository needs the daemon's own GitHub sign-in.

**New worktree**, the icon button on a project's row, creates a worktree under `.claude/worktrees/` in it:

- **New branch**: type a name; the branch starts at the repository's current `HEAD`.
- **Existing branch**: type to narrow the project's local and remote branches, then pick one. A
  branch already checked out in another worktree is listed but cannot be picked. A remote branch
  gets a local branch that tracks it.
- **From a GitHub issue**: pick one of the project's open issues; type to narrow them by title or
  number (when the project has more open issues than the daemon holds, the search asks GitHub). The
  branch is named from the issue, `<type>/<number>_<title>` (for example
  `fix/42_login-crashes-on-an-empty-password`; the type comes from the label: `bug` → `fix`,
  `documentation` → `docs`, otherwise `feat`), and you can change it before you create it.
- **From a Jira ticket**: pick one of the open tickets of the project's Jira connection; type to
  narrow them by summary or key (when the daemon could not hold them all, the search asks Jira). The
  branch is named `<type>/<key>_<summary>` (for example
  `fix/abc-7_login-fails`; the type comes from the ticket's issue type or labels as for an issue), and
  you can change it.

  Jira is read by the daemon that owns the project, with the project's Jira connection from that
  daemon's settings and the API token in a file on the daemon's machine
  (`<data dir>/jira/<project id>.token`); the web client never sees the
  token. When Jira cannot be read the picker says why: Jira turned off on the daemon, no Jira
  connection for the project, no token file, the token refused, no access, offline, rate-limited, no
  answer in time, or an address that is not Jira Cloud.

Creating a worktree can take a few minutes when the repository runs setup scripts or has
submodules; the dialog says so while it waits. When it is done, the New session dialog opens on its **Details** step for the
new worktree.

In the sidebar, in the Overview and in the New session dialog a project's own (first) worktree reads
**default worktree**, not the project's name. The worktree of the session you have open, or have just
started, is expanded with that session selected; the other worktrees keep how you left them, and a
worktree you close by hand stays closed until you open a session elsewhere. On a phone, the worktree
you pick in the navigation drawer is still the one **New session** opens on after the drawer closes,
until you open a session in another worktree or reload; closing the drawer with Escape, a tap outside it or the browser's Back keeps the pick. A link `?session=…` to a session the sidebar
has not listed yet is kept, and the session opens once it appears.

When you choose an agent there (not **Terminal**), the **First prompt** field of the **Details** step shows the daemon's
default prompt template (`default_prompt_template` in [its settings](enrolling-daemons.md#requests-to-the-client-api)), or
the project's own **Default prompt** when it has one, filled in for the new worktree: its issue or ticket number and
title, branch, type and name, and for a GitHub issue its body as plain text (a Jira ticket has none). Change it as you
like; **Start** sends exactly what the field holds. Leave it empty to send nothing. With no template on the daemon, and in
a worktree that already existed, the field starts empty. The issue's title and body are filled in only while the branch
keeps the name made from the issue. A **Structured transcript** session gets the prompt as its first message at once, and
it shows once at the top of the transcript. In a terminal the prompt is typed once the agent is ready for input; it is not
typed when the agent would first ask whether to trust the folder, or when it is not ready within the daemon's first-prompt
wait. No prompt is sent when the session fails to start. The daemon's log says why (see [agent tools](agent-tools.md),
*The first prompt*).

A worktree that is not in a normal state shows it beside its name: **folder missing** (its
directory is gone), **locked**, or **can be pruned**.

Each worktree with a pull request shows it under its name: its number and state, its checks
(running, passing or failing), its review decision and a merge conflict. A worktree named from an
issue that has since been closed says so.

GitHub is read with the GitHub token mapped to the project or declared for its repository's owner;
the web client never sees the token. Pull request status is on by default: a project with a token
shows it without any switch being flipped, and a project without one sends nothing to GitHub. It can
be turned off in the daemon's settings, and then the project says **PR status off** (not that its
worktrees have no pull request). When the daemon cannot read GitHub (no `gh`, not signed in, no GitHub remote, offline,
rate-limited) the issue list and the project say why instead (**GitHub status unavailable: …**). The
status is read again every few minutes, not after a refusal that would only repeat (no `gh`, no
GitHub remote, GitHub issues off) until the project's worktrees change.

**Forget**, in the ⋮ menu of a project's row, removes it from the list after you confirm. Its running sessions stop.
No files on disk are removed: the repository and its worktrees stay where they are, and you can add
the project again later.

### Project setup

**Setup**, in the ⋮ menu of a project's row in the sidebar, opens its setup dialog. The **Setup command** is a shell command that
prepares a worktree, for example `mise trust && mise install`. **Save** keeps it, **Clear** removes
it. Once saved, the daemon runs it in every new worktree you create, in the background, and each
worktree in the dialog lists its state: *Not run*, *Setting up…*, *Set up*, *Setup failed*, *Setup
stopped* or *Setup interrupted* (the daemon stopped while it ran).

**Run** runs the command in that worktree (or the project folder) now; it is refused while a run is
already going there. **Stop** ends the run and everything it started. **Output** shows the latest
run's output as it arrives, ending with how the run ended; a run that failed also shows an alert on
its worktree. The orchestrator keeps the saved command, so it is still there after the orchestrator or
the daemon restarts, and it is sent to the daemon again before a run or a new worktree.

The sidebar tags a worktree's row *Setting up…* while its setup runs and *Setup failed* after a run
failed. When a run fails while the page is open, the browser shows one notification (once you allowed
notifications); clicking it opens the project's setup dialog. A run that had already failed when the
page opened is tagged but not notified.

### Checking a repository's changes

The **Changes** icon button on a worktree's row in the sidebar, and on the project's root row
("Default"), opens that location's changes. There is no separate "Changes" line under the row.
Where there is room (the page beside the navigation drawer is 760 px or wider), they open in a panel
on the right, beside the Overview or the open session, which stays in view; the panel's header says
how many files changed, and the **✕** at its end closes it. In a narrower window they fill the page, and the back arrow gets you
back to where you were. The view has its own address (`?changes=…`, after `?session=…` when a session
is beside it), so the browser's Back closes it too.

The header shows the branch, what it is compared with, and the pull request and checks badge as the
sidebar shows it, including "PR status off" and a refused status read. A worktree is compared with the
default branch at the point it left it, and shows how many commits it is ahead of and behind that
branch. The project root has no base: it lists its uncommitted and untracked changes against `HEAD`,
with no ahead or behind. When the default branch cannot be found, the header says so and the list is
against `HEAD`.

Below it is one row per changed file, sorted by path: its status (added, modified, deleted, renamed),
the lines added and removed, and a mark for an untracked, binary or large file. A renamed file shows
its old and new path. When more files changed than the list holds, a note says how many are not
listed. A location with no changes says "No changes." and that **Refresh** reads the files again.

The view opens on the first file, its diff already shown. In the panel the list is above the diff.
Where the view fills the page: at 600 px or wider the list and the diff sit side by side; narrower,
the list comes first with the first file marked, and tapping a file opens its diff as a level of its
own (`&file=…`), with a back arrow, and the browser's Back, returning to the list. Select another file,
with the pointer or with the arrow keys and Enter, to read its diff:
hunks with the old and new line numbers, added lines marked `+` and removed lines `-`. An untracked
file is shown as all added lines. A binary or non-UTF-8 file is marked as such and shows no content. A
diff over the size limits is not shown until you choose **Show anyway**. The whole view is in English
and Polish and works with the keyboard alone.

**Refresh** (the circular-arrow icon), beside the title, reads the list, the header and the open diff again, for instance after an
agent has worked. When the selected file no longer has changes, it is deselected and a note says so.

When the location's daemon is offline, the view says so. If a list was already shown, it stays on
screen marked as the last list read, which may be out of date, and an open diff is marked the same way;
the next Refresh after the daemon is back replaces them. When a Refresh fails for another reason, the
last list stays beside the message. A read that fails says why in its own words: the location no longer exists, it is
not a git repository, the worktree's directory was removed, a git command failed, or the daemon took
too long to answer. Without access to the project, the read is refused as the other project reads are.

### Reviewing the changes

The Changes view is also where you review a location's working tree and hand your comments to its
agent. A bar under the header says how many of the listed files you have reviewed and how many draft
comments are waiting.

- **Reviewed marks.** **Mark reviewed**, above the selected file's diff, marks the file reviewed on the
  change it has now; its row then says "reviewed". When the file changes again, the row says "changed
  since review" and the button becomes **Mark reviewed again**. **Unmark reviewed** removes the mark.
- **Line comments.** Each line of a diff has a **+** button ("Comment on new line 12", or "old line"
  for a removed line). It opens a box under the line; **Save comment** adds a draft on that line. A
  file's comments show under the line they are on, with their state (Draft, Sent, Applied, Answered)
  and the agent's reply once it reported one. A draft can be edited or deleted; a sent comment can
  not. A comment whose line is no longer in the diff is listed above it under "Comments on lines not
  in this diff", so none is hidden.
- **Send to session** types the working tree's drafts into the location's session as one review
  prompt; they then show as Sent. It is off when there are no drafts or while a send is running
  ("Sending the review to the session…"). **Clear sent** removes the comments already sent.

**Refresh** reads the comments and marks again with the list. When the daemon refuses a change (the
file has no change to mark, the daemon is busy, ...), the bar says why and nothing changes.

#### Reviewing a pull request

When the worktree's branch has a pull request (its PR badge shows in the header), a switch above the
header picks **Working tree** or **Pull request #n**. On the pull request the list is the pull
request's changed files, read from GitHub by the daemon, and the header names the pull request and,
once a file is open, the commit its diff was read at ("Diff read at commit 1a2b3c4"). Marks, line
comments, **Send to session** and **Clear sent** work as above, on the pull request's own comments
and marks: each source keeps its own, and a comment is tied to the commit its line was read at.

If the pull request was pushed to while a diff was loading, the view asks you to read it again
(**Refresh**). With pull request status turned off on the daemon there is no switch, and the header
says "PR status off"; if it is turned off while a pull request is shown, the list says so. When the
branch no longer has the pull request (or has another one), the view goes back to the working tree.

#### Review comments drawer and hand marks

**Comments (n)** above the file list opens a drawer with every review comment of the location,
grouped by source (the working tree, then each pull request) and file. **Open** goes to the
comment's file, on its source, and marks its card; it is off for a pull request the location does
not have now, and says so when the file is no longer among the changed files. A comment that was
sent can be marked **applied** or **answered** by hand when you handled it yourself (an answer
needs your reply text). **Discard drafts** removes one source's drafts after a second press; sent
comments stay.

To comment on several lines, press the **+** of the first line, then hold **Shift** and press the
**+** of the last line (same side, same hunk). The comment then reads "new lines 2–4".

## The top app bar

A slim bar, 48 px tall, runs across the top of every page once you are signed in. It is the only header:
the desk, a session and **All sessions** have none of their own. From the start edge it holds:

- **The navigation icon** (☰). In a window 600 px or wider it collapses the navigation drawer to a
  narrow rail and expands it again; the client remembers your choice in this browser, so the rail
  stays after a reload until you expand it. Its tooltip says what it will do (**Hide navigation** or
  **Show navigation**). Narrower, it opens the drawer over the page (see *On a phone*).
- **Micold**, the app's mark and name, one link (**Micold home**) that opens the coordinator desk from anywhere:
  the Overview, an open session or a worktree's Changes. On the desk itself it changes nothing.
- **What the screen is**: on the desk the coordinator's name, its state and the views **Chat**, **Board** and
  **Workers**; on a session the way back, *project › worktree › session* and the state; on **All sessions**
  the title and the filters.
- At the end, as far as the screen has them: how many items need you, cost and tool calls, **details** (ⓘ) and
  the ⋮ menu of actions.
- **Settings** (the gear icon), which opens the Settings page, and **Account** (the person icon), whose menu
  offers **Sign out**. Signing out ends the session and shows the sign-in page. **Esc**, or a click outside the
  menu, closes it and returns the keyboard to the icon.

The bar stays one line. When room runs out it gives up, in this order: the product's name, cost and tool
calls (still in the details), the Settings and Account buttons (into the ⋮ menu), the path before the
title; then it cuts the title, drops the words **Needs you** beside the count, and last makes the views or
filters one control. Below 600 px the views, Settings and Sign out are in the ⋮ menu, and the state is its
icon. Where the path is given up, **details** (ⓘ) says it and the ⋮ menu has its links: the project, and
**Show changes of** the worktree.

Every icon button shows its name in a tooltip when you point at it or reach it with Tab, and on a
long press on a touch screen. When content scrolls under the bar, the bar takes a slightly darker
tone so you can see where the page continues.

## The navigation drawer

In a window 600 px or wider a page has a navigation drawer at its start edge, 300 px wide, on
a slightly different tone from the page, with a thin line between them. On the coordinator desk it holds the
[list of coordinators](coordinators.md#in-the-web-client). In **All sessions** it holds, from the top:

- **New session**, a floating action button with a plus icon. It opens the New session dialog on its
  list, with the worktree selected in the tree picked if there is one. While no daemon is online it is greyed out and
  its tooltip says why.
- **Coordinators**, which leads back to the coordinator desk and counts what waits for you on the coordinators.
- **Overview**, which shows the Overview; it is highlighted while the Overview is shown.
- A **filter** box: type part of a project's name, a worktree's name or branch, or a session's name, and
  the tree shows only the rows that match, with the rows above them opened so you can see where they
  are. With nothing matching it says *No matches*. Clearing the box (the ✕ in it) brings back the tree
  as you had opened and closed it.
- The **Needs attention** list and the project tree, which scroll while the button, **Overview** and
  the filter stay in place. The row of the session you open is always shown: the worktree it is in,
  and those above it, open by themselves. Closing one again afterwards is kept.
- **Add project**, at the end of the tree.

### Resizing and collapsing the drawer

Drag the drawer's end edge (the pointer becomes a resize arrow there) to make it between 240 and
480 px wide. With the keyboard, Tab to the edge (*Resize navigation*): **Right** widens it and **Left**
narrows it by 16 px (swapped in a right-to-left language), **Home** and **End** go to the narrowest
and the widest. The client remembers the width in this browser.

The navigation icon collapses the drawer to a rail 80 px wide holding, from the top, **New session**
as a plus-only button, **Coordinators**, **Overview**, and an expand button (**Show navigation**) at its foot. On the
desk it holds an icon for each coordinator, with its badge, **All sessions** with the number that wait for you, and
a [mark for the connection](coordinators.md#connection-and-plan-usage). The one you are on
is filled, icon and name together. The page
takes the room the drawer gave up. To reach the filter, the tree or **Add project**, expand the rail
again with that button or the navigation icon: the drawer comes back at the width you left it.

### The sidebar tree

The tree lists each daemon, its projects, each project's worktrees and each worktree's sessions.
Worktrees sit under the worktree they were created from; the project's main folder (its `default`
worktree) is at the top, and a worktree whose origin is not known, or no longer exists, sits directly
under it. A worktree row lists its sessions first, then the worktrees made from it. At first the
daemons, the projects and each project's main folder are open; the rest are closed until you open
them. Rows of an offline daemon are greyed but you can still move to them.

The tree is one Tab stop: Tab moves into it, on the row you last had, and the next Tab leaves it.
Inside it:

- **Up / Down** move to the previous / next row shown.
- **Right** opens a closed row, or moves to the first row inside an open one; **Left** closes an open
  row, or moves to the row it sits in. (In a right-to-left language the two swap.)
- **Home / End** go to the first / last row.
- **Enter** opens a session, selects a worktree (New session then starts there), and opens or closes a
  daemon or project.
- **Shift+F10** (or the context-menu key) moves to the first button on the row; **Escape** returns to
  the row.

A project's row shows its full name, wrapping to more lines when it is long. **New worktree** is the
icon button on it; **Setup** and **Forget** are in its ⋮ menu. A worktree's row has a **Changes** icon
button that opens its changes.

Settings is not in the drawer; it is the gear in the top app bar. With the keyboard, Tab runs through
the top app bar, then the drawer or the rail (New session first), then the page.

Headers and Overview cards show their actions as icon buttons. Each has a name that screen readers
read and a tooltip on hover, focus and long press. Actions you need less often, or that cannot be
undone, sit in a ⋮ menu: a session's **Rename worktree** and **End session**, for instance. Regions of
the page sit on different tones in light and dark: the drawer, the page, the cards on it, and any
open menu or dialog.

## On a phone

Below 600 px the app opens on the [coordinator desk in one column](coordinators.md#on-a-phone-and-in-a-narrow-window). **All sessions**, in
the drawer behind the navigation icon, shows one level at a time:

- The **list level** is the Overview. **New session** floats at its bottom end corner; the list
  leaves room for it, so it never covers the last card.
- Tapping a session or a worktree's changes opens the **detail level** in its place, under the
  [top bar](#the-top-app-bar). The back arrow in the bar, or the browser's Back, returns to the
  list where you had scrolled to. The detail level has no New session button.
- **The navigation icon** opens the drawer over a dimmed page: **Coordinators**, **Overview**, the tree and **Add
  project**. The keyboard moves to **Coordinators** and stays in the drawer. Choosing one of them, a
  session or a worktree's **Changes** closes it and shows that; **Esc**, a tap on the dimmed page or
  the browser's Back closes it without going anywhere and returns the keyboard to the navigation icon.

Widening the window past 600 px keeps what you had open, with the drawer beside it.

## Signing in

The sign-in page shows one card in the middle of the window, at most 400 px wide (the full width less
a margin on a phone), with a button per sign-in provider the orchestrator offers. It has no language
picker: before you have chosen a language in Settings, it follows your browser's language (Polish
for a browser set to Polish, English otherwise).

On a Micold the owner has set up for sign-in, the buttons are **Sign in with GitHub** and **Sign in with
Google**, and only the providers the owner configured appear. Pick one, approve at the provider, and you
land signed in on the page you asked for. An invite link opens the same page with `?invite=<token>`: use it
the first time, with the account the owner invited. Your session lasts until you sign out; the page renews
it quietly, and a reload keeps you signed in. Nothing about your session is kept in the page's storage.

When the sign-in does not work, the card says why, in your language, with **Try again**:

| Message | What it means |
|---|---|
| *… signed you in, but this account has not been invited* | The provider accepted you, but the owner has not invited this account. Ask the owner for an invite. |
| *This invite is not valid for …* | The invite is expired, already used, or was made for another account or email. Ask for a new one. |
| *The sign-in with … was cancelled* | You cancelled at the provider. **Try again** starts over. |
| *The sign-in expired or was already used* | The sign-in took too long, or the page was reloaded after it finished; also shown when a signed-in session ends. Sign in again. |
| *Too many sign-in attempts* | Wait a minute. |
| *This account has been removed from this Micold* | The owner removed it. |
| *The sign-in with … failed* | The provider or the connection failed. Check the connection and try again. |

A Micold with no provider set up shows *Sign-in is not set up*; on the owner's own machine, **Sign in with
Local orchestrator** takes the one-time link the orchestrator prints.

## Keyboard shortcuts

Press **?** anywhere outside a text field to see every shortcut in a sheet; **Esc** closes it.

| Keys | Does |
|---|---|
| **?** | Shows the shortcut sheet |
| **Alt+N** (**Option+N** on a Mac) | Opens the New session dialog |
| **Alt+Down / Alt+Up** (**Option** on a Mac) | Opens the next / previous session |
| **Enter** | Sends the message in the composer |
| **Alt+Enter** (**Option+Enter** on a Mac), **Shift+Enter** | Adds a new line in the composer |
| **Up / Down** | In the composer, shows the previous message sent to the session from the first line / the next one from the last line; a message shown this way steps on from any line until you edit it or move the caret. Otherwise moves the caret |
| **Esc** | Closes the topmost dialog or menu |

**?**, **Alt+N** and **Alt+Down / Alt+Up** do nothing while a text field has the keyboard or a dialog,
menu or the phone's drawer is open, so they never take a character you are typing. **Alt+N** is the
key marked N whatever your keyboard layout; **AltGr+N**, which types a letter such as *ń* on some
layouts, does not open New session. Tooltips name the shortcut of the control they describe: **New
session** shows *(Alt+N)*. With no daemon online, **Alt+N**
opens no dialog and a short message says [why](#while-no-daemon-is-online). In a terminal that has the keyboard, **?** and **Alt+N**
go to the terminal, not to the page.

## Right-to-left pages

When the page is set to right-to-left (`dir=rtl` on the page, or an RTL language), the layout
mirrors: the navigation drawer and the collapsed rail sit on the right with the content to their left,
the drawer's resize handle is on its left edge (drag it left to widen), the phone's drawer slides in
from the right, the breadcrumb and back arrows read right to left, and the keys that depend on a
side swap: **Left** widens the drawer and opens a tree row, **Right** narrows it and closes one.

## Moving between sessions

- **Back and Forward.** Each session you open, and the Overview, is an entry in the browser's
  history (the address shows `/sessions?session=<id>`; an older address without `/sessions` still works), so the browser's Back and Forward buttons return to
  the sessions you opened before. A session reached this way does
  not take the keyboard: press Tab or click the terminal to type in it. A copied address opens the
  same session, after sign-in if needed; one that has ended opens the Overview.
- **Alt+Down / Alt+Up** open the next / previous session in the sidebar tree's order (a worktree's
  sessions, then those of the worktrees made from it), also from the
  terminal; not while a text field or a dialog has the keyboard. The open session's row is
  highlighted in the sidebar.
- **Where you are.** The top bar shows a session's project and worktree (and daemon, with more than
  one) before its name.
- **Status.** At the foot of the sidebar, one line shows whether the client is connected, how many daemons are online
  and the plan usage; press it for every daemon and limit window. It is the same line as on the coordinator desk
  ([connection and plan usage](coordinators.md#connection-and-plan-usage)). Nothing lies under the page.

## Coordinators

The app opens on the coordinator desk, and each coordinator has its own address (`/coordinator?id=…`). What the
desk shows and how to work with it: [Coordinators in the web client](coordinators.md#in-the-web-client), with
its [workers](coordinators.md#workers), its [board](coordinators.md#board), where you
[approve a task, ask for changes or reject it](coordinators.md#approval-and-merge), the
[pull requests](coordinators.md#pull-requests) and [what needs you](coordinators.md#needs-you). A project's
repositories are in Settings › Projects ([Projects and their repositories](projects.md)).

How many tokens a task, a worker, a session, a project or a coordinator used, and on what, is on its [Token use](token-use.md) page.

## Settings

**Settings** in the top app bar opens the Settings page. It fills the whole window: the navigation
drawer and the top app bar are not shown. The arrow at the top left (**Close settings**) returns to
the page you came from, or to the coordinator desk when you opened Settings from its address; the browser's
**Back** does the same. The page has its own address (`/settings`, with the section in `?section=`,
for example `/settings?section=tokens`), so you can bookmark a section; opening it opens that
section's tab.

Under the title is a row of tabs, one per section: Account, Appearance, Projects, Coordinators,
Integrations and Tokens, and Users for an owner. The page shows the section of the selected tab and no other.
The section fills the width, with its groups in columns; below 600 px everything is one column. Each group is a
block under its own divider and title, so you see where one ends and the next starts, and a screen reader lists
it as a named region. The row stays in place while a section scrolls, and scrolls sideways when the window is
narrow.

A section is loaded when you open its tab for the first time, not when you open Settings. Each part that waits
shows a small mark with what is loading (*Loading Users…*); you can open another tab meanwhile. A part that could
not be read says why in the same place (*Users unavailable: …*): open another tab and come back to ask again, or press
**Retry loading …** where it is offered. A tab you come back to shows what it has at once. Only the project list
also checks by itself ([Projects](#projects)).

What you typed and did not save stays while you switch between tabs, and a tab you come back to is where you
left it. Leaving Settings or reloading the page drops unsaved text. However many tabs you open, one **Back**
leaves Settings.

With the keyboard, Tab goes to the selected tab, and the next Tab to its section. Left and Right move along the
tabs (round at the ends), Home and End go to the first and the last, and Enter or Space opens the one you are on.

### Projects

One card per project, with its name and identity at the top; the arrow at its right hides and shows
its groups. The groups are **Repository and branch**, **Token it uses** (map it to one of your named
GitHub tokens, or **None** to fall back to the token of the repository's owner), **Git author**,
**Jira**, **Default prompt**, **Board limits** ([what they do](projects.md#the-limits-of-a-projects-board); the [approval before a merge](coordinators.md#approval-and-merge) is there too), **Environment variables** and **Placements** (the daemons that may run it, with its folder
on each). Each group has its own save button and saves on its own: when a save is refused, the
reason shows in that group, and what you typed in the other groups stays. A project no daemon has
any more says **Placed nowhere** and offers to delete it, after a confirmation naming the credentials
that go with it. **Add a project by its identity**, at the end, adds one the sidebar does not have.

**Default prompt** is the text a new session in that project starts from, **in place of** the daemon's default first prompt (it
does not add to it). It may hold the placeholders `{issue}`, `{issue_title}`, `{issue_body}`, `{branch}`, `{type}` and `{name}`;
write a literal brace as `{{` or `}}`. A count beside the box shows its length against the limit (8000 characters).
**Save default prompt** stores it; a text with an unknown placeholder, a lone brace or too many characters is refused with
the reason shown and nothing is stored. **Clear default prompt** removes it, and the daemon's default first prompt applies
again. Only the users who may change the project's other settings can change it.

The project list follows the sidebar: it loads when you open the Projects tab, reloads when a project is
added or forgotten (in this window or another), and checks again every 5 seconds while its tab is the
one shown and at once when you come back to it. When it cannot be read it says so and offers
**Retry loading projects**, instead of saying there are no projects.

### Account

Who you are signed in as, and **Sign out**.

### Appearance

- **Language.** English or Polski. Each language is named in its own language, whatever language the
  client is in. The whole client switches at once, and the choice is kept in this browser, so it
  survives a reload. This is the only place to choose the language.
- **Theme.** **System** (the default) follows your operating system's light or dark setting, and
  changes with it while the page is open; **Light** and **Dark** fix it. The client changes colour at
  once, and the choice is kept in this browser.

### Integrations

For each online daemon:

- **Switches.** Pull request status, GitHub issues and Jira, each saved on the daemon as you flip it.
  Pull request status is on until you turn it off. It reads each worktree's pull request from GitHub
  (state, checks, review and merge conflicts) about every 3 minutes while the project is shown, and
  its changed files when you open them. It sends the repository name, branch names and the project's
  GitHub token; a project without a token sends nothing. A daemon that had it off only because that
  was the old default now has it on: turn it off again if you want it off.
  While pull request status is off, the section says **PR status off** (and the sidebar says so under
  each project): nothing is wrong, the daemon just does not read pull requests.
- **Branch type from issue label.** The daemon's mapping from an issue label to a branch type
  (`bug` to `fix`, and so on). The first label an issue or ticket has that is in the list picks the
  type of the worktree branch made from it; the New worktree dialog reads this mapping from the
  daemon. A type is one of `feat`, `fix`, `chore`, `docs`, `refactor`, `test`, `build`, `ci`, `perf`
  and `style`; a label may appear once.
- **Jira tokens.** With Jira on, paste a project's Jira API token to save it on the daemon's
  machine, or remove it. The token is sent one way: the field is cleared once saved, and the page
  never shows it again, only whether one is saved.

### Tokens

The orchestrator's own named GitHub tokens, then each online daemon's GitHub token:

- **GitHub token.** A daemon with no `gh` sign-in of its own, such as the one the local stack runs in
  the cluster, cannot clone a private repository or push. Paste a fine-grained GitHub token for the
  repositories it works on and switch on **Use the stored GitHub token for git and gh**: the daemon's
  git, `gh` and add by URL then use it for github.com (for add by URL it replaces the daemon's `gh`
  sign-in while it is on; git and `gh` in sessions need the daemon to run with a configuration file,
  as the local stack's does). The option is off until you turn it on. The
  token is saved on the daemon's machine (a file only its user can read) and is sent one way: the
  field is cleared once saved, and the page never shows it again, only whether one is saved. It is
  never written to a log. Anyone who can read that machine's files can read the token, so give it
  only the access the daemon needs (contents read and write on those repositories). Remove it here
  to stop using it. A token a daemon's own configuration file names for a repository still wins for
  that repository.

The GitHub API address, the container name and the GitHub tokens option of a Kubernetes deployment
(which delivers stored GitHub tokens into the pod) are daemon configuration and are not
changed from the web client.

### Users

Only an owner has this section; for an operator there is no **Users** tab, and
opening `/settings?section=users` says that only an owner can manage users (the orchestrator refuses
the list to anyone else); a viewer has no tabs at all. The tab lists every active user with their name, when they were added, their
role (**Owner**, **Operator** or **Viewer**) and each sign-in they have linked: the provider, the email
the provider reported when it did, and **not verified** when the provider did not confirm the email.
Below 600 px each user is a card.

- **Change a role.** Pick another role in the user's row. It applies at the user's next message.
- **Remove a user.** **Remove** asks first, naming the user. Confirming ends their open sessions at
  once and they cannot sign in again unless they are invited again.
- **The last owner.** Demoting or removing the only owner is refused with "The last owner cannot be
  changed." and nothing changes. If another owner changed the same user a moment earlier, the
  list is read again and you see how it stands.

## The connection

The list follows the orchestrator live: a session created, renamed or ended appears within about two
seconds, with no reload.

- **Connecting to the orchestrator**: the first connection is opening.
- **Connection lost, reconnecting (attempt N)**: the client retries with growing pauses and picks up
  where it left off, so no change is missed and none is shown twice. If the orchestrator restarted
  or the gap is too large, the client loads the whole list again instead.
- **Cannot reach the orchestrator**: after eight failed attempts the client stops and shows
  **Retry**. Check that the orchestrator is running, then choose **Retry**.

A session whose daemon cannot be reached stays in the list marked **Unreachable**, and returns to
normal when the daemon reconnects.

## Which pages may connect

The orchestrator accepts the API connection only from the web addresses it is told to allow. The
local stack allows its own web client. For another setup, start the orchestrator with
`--api-addr 127.0.0.1:<port>` and one `--allow-origin <scheme>://<host>:<port>` for each page
address (or the `MICOLD_ORCHESTRATOR_API_ADDR` and `MICOLD_ORCHESTRATOR_ALLOW_ORIGINS` variables, the
latter comma separated). A page from any other address is refused. The API address must be a
loopback address until encrypted connections are supported.

## Pointing the client elsewhere

The web client connects to the orchestrator address set when it was built:
`EXPO_PUBLIC_ORCHESTRATOR_URL`, which defaults to `ws://127.0.0.1:8730/api/ws`. Set it before
`mise run client-web` to build for another address.

## Trying the client without an orchestrator

`mise run client-web-mock` starts the client against built-in sample data, with no orchestrator. It
is for design and testing work, not for your real sessions.

## Language

Choose English or Polski in **Settings › Appearance**; every message of the client is translated.
Until you choose, the client follows your browser's language.

## The memory warning

When a daemon uses more than 85% of the memory limit of the cgroup it runs in, the sidebar shows a
warning under that daemon's name: `Memory is nearly full on <daemon>: <percent>% of <limit> MiB in
use.` Free memory by stopping sessions or builds you do not need; the warning goes away once use
falls to 85% or below. The figure is read from the orchestrator every 30 seconds.

A daemon that has no cgroup memory figures shows no
warning and no error.

### Sessions after a daemon restart

When a daemon restarts, it resumes the sessions that were running, with the same id and worktree.
Two things can show on a session's row in the sidebar:

- **Waiting for memory.** The daemon holds a session back while the host has too little free memory
  to start it, and starts it once memory frees up. Nothing to do; the badge goes away on its own.
- **Lost to an out-of-memory kill.** The kernel killed the session's process because the cgroup ran
  out of memory. Choose the dismiss button on the row to clear the marker. The marker also clears
  when the session ends normally, and it stays through further daemon restarts until you dismiss it.
