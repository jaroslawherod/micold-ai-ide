# Orchestrator roles: Orca analysis and adaptation

Issue #2404, epic #2286. Analysis only: no spec, plan or code yet. Facts about Orca come from its
public docs and are cited; anything not read there is marked **unverified**.

## Which Orca

Several projects share the name. This document means **Orca by Stably**
([github.com/stablyai/orca](https://github.com/stablyai/orca), MIT, docs at
[orca.dev/docs](https://orca.dev/docs/cli/overview)): a desktop app that runs coding agents, each in
its own git worktree, with "Orca Bots" and a CLI orchestration layer. `orca-cli/orca` (a Go MCP
server with SQLite run state) is a different tool and is not analyzed. Orca's source was not
read; this is a docs-level analysis. Its orchestration feature is marked experimental in its docs.

## How Orca works

### Worktrees and sessions

- A worktree owns its files, branch and agent terminals; editor, browser and terminal tabs are
  scoped to it. The docs call this "what makes parallel agents safe"
  ([worktrees](https://orca.dev/docs/model/worktrees)).
- Worktrees can nest (parent and child). Nesting only changes how the sidebar shows them, not git
  history. Deleting a parent deletes its nested children.
- A worktree can link a GitHub PR, Linear issue, GitLab MR or Jira issue, which can set the branch
  name. Deleting a worktree removes its directory and branch after a confirmation. Automatic
  cleanup rules exist and are off by default.
- Orca does not forbid a second terminal or chat in the same worktree. A "one session per
  worktree" rule is **not stated** in the docs we read (unverified either way).

### Orchestration (coordinator and workers)

Source: [orchestration CLI](https://orca.dev/docs/cli/orchestration).

- **Run**: a durable namespace and home inbox. It does not schedule or place workers.
- **Task**: a spec with dependencies and a status of `pending`, `ready`, `dispatched`, `completed`,
  `failed` or `blocked`.
- **Dispatch**: one attempt of a task on a terminal; it holds the lifecycle authority for
  `worker_done`. States: settled, ended, destroyed. A `lost` stop reason is ambiguous, so the docs
  say to inspect the worker before retrying.
- **Message**: inbox mail of type `status`, `dispatch`, `worker_done`, `escalation`, `question` or
  `heartbeat`. Agents read mail with `check`; Orca "never types your words into a terminal agent's
  input".
- **Decision gate**: a coordinator-owned question that blocks a task until resolved. The first
  answer wins; a conflicting one fails with `answer_conflict`.
- **Roles**: only *coordinator* and *worker*. The coordinator owns the Run inbox, starts workers,
  acts on wakes, resolves gates and, if the user enables it, approves permission prompts. A worker
  runs in a dispatched terminal, must send `worker_done` exactly once with an outcome, and uses
  `ask` instead of local prompts.
- **Worktree binding**: `worker-start --worktree current | new-child | new-top-level`. A worker may
  reuse the coordinator's worktree, so binding is a choice, not a rule.
- **Limits**: nested worker depth defaults to 4; `task-update --note` is capped at 500 characters.
- **Runtime owns**: task and dispatch state, mail delivery and wakes, gate resolution, permission
  handling, persistence of ended-worker records. **Prompt owns**: a preamble delivered to each
  worker that explains how to report to the coordinator.

### Bots

Source: [bots](https://orca.dev/docs/bots), [bots security](https://orca.dev/docs/bots/security).

- A bot is a named agent with a purpose, memory and automations, kept in a folder on one computer
  and run on the user's own Claude Code or Codex. Memory is plain Markdown (`MEMORY.md`; the
  overview page also mentions a "soul" file, `SOUL.md`, whose role we did not verify).
- Triggers: chat, Slack, Linear, GitHub, schedules (hourly to RRULE), webhooks, and a read-only
  "Look around" pass. Requests from Slack, GitHub and Linear wait up to a day for the computer.
- Each job or external conversation can get its own chat. For code changes the bot hands work to a
  worker: a Claude Code or Codex session in a new worktree. Workers appear under the bot, and their
  PRs return to it.
- **State** (what the docs say): a bot "lives in a folder on one computer"; `MEMORY.md` is its
  memory, tidied nightly with review and Undo restore; chats stay in Orca; turning bots off keeps
  folders, memory and chats; local chats survive an Orca restart on macOS and Linux (tool calls in
  flight may need a retry). Backup, version history, file ownership, the full folder layout and
  moving a bot's folder to another computer are **not documented** (unverified); import from another
  bot app creates a new bot and skips login files.
- **Templates**: a bot starts from "one of 24 templates, or describe the job in plain words"
  ([bots overview](https://orca.dev/bots)); examples: bug investigation, pull request review, CI
  failures, meeting prep. Template schedules start turned off. What a template file contains
  (instructions, skills, schedules, memory seed, permissions), where templates are stored, how they
  are versioned and whether a change reaches existing bots are **not documented** in the pages
  read (unverified).
- The bot talks to the user through chat and a "Needs you" list on the bot's Home.
- Permission modes: Ask for approval, Accept edits, Approve for me, Full access. Default is Full
  access.
- **Enforced by Orca**: who may ask (checked in Orca Cloud), read-only "Look around", no tools in
  the nightly memory pass, no automatic bot creation. **Only told to the model**: approve or merge
  PRs only when asked, draft mail instead of sending, treat outside content as data. The docs
  state plainly that a model "can't be forced" to follow these.

### Projects and hosts

Source: [ways to run](https://orca.dev/docs/ways-to-run), [worktrees](https://orca.dev/docs/model/worktrees).

- **Project.** The docs show a project as a repo the user opens; worktrees hang under it. Cloud-VM
  recipes (`orca.yaml`) live in the repo and apply to the project's primary checkout. A separate
  multi-repo project page exists and was not read (unverified).
- **Hosts.** Four places a worktree can run: the local machine; an SSH target (agents and
  `git worktree` run on the remote); a Remote Orca Server (it "owns projects, worktrees, terminals
  and agent processes"; clients are UI only); a per-worktree cloud VM that "dies with the
  worktree". Modes can be mixed in one install.
- **Who places.** The **user** picks the host under "Run on" when creating a worktree. The CLI
  federated start takes `--on <host>`. No automatic choice is documented. Hosts are therefore
  **exposed**, not hidden: the user sees and names them (unverified: whether a "pick for me"
  default exists).
- **Affinity.** A worktree is bound to the host it was created on; session state lives there.
- **Failure.** SSH and server agents keep running when the laptop disconnects and the client
  reattaches. What happens to a worktree whose host is unreachable for good, and any move or
  restart on another host, is **not documented** (unverified).
- **Scheduler.** None documented: no queue, load balancing or capacity model. Orca states it does
  not sell managed hosting; all compute is the user's.
- **Bots** live in a folder on one computer and run there; workers they start are worktrees on
  hosts the same way. Whether a bot itself can move between hosts is **unverified**.

Consequence: Orca gives us the vocabulary (project, host, worktree-bound-to-host) but no placement
design to copy. The scheduler below is micold's own.

### Message and event flow

- Triggers and notifications: PR opened, check failed, webhook, schedule, "agent needs you".
  Failing checks and PR review comments can be sent back to an agent.
- Wakes and 15-second `check` heartbeats exist for coordinators. A separate event API is **not
  documented** (unverified).
- There is no documented depth, concurrency or memory cap beyond nested depth 4, and no queue or
  worktree-cleanup-after-done rule for workers (unverified; absence from docs is not proof).

### What Orca leaves to prompts

The worker preamble (how to report), the bot's purpose and memory, and the merge/approval etiquette
above. Task state, mail, gates and wakes are runtime.

## Mapping table

| Orca concept | micold today | Target |
|---|---|---|
| Bot (named agent, memory, triggers) | `orchestrator-bot` skill run by hand in the project root (`default`); ledger `.orchestrator/<bot>.md`; heartbeat via `/loop` | Daemon-owned bot record (role `bot`), registry (epic M2); the bot gets a runtime-created state area (not a project checkout) and one session; the user's only counterpart |
| Coordinator (starts workers, owns inbox) | `autopilot-supervisor` skill plus `scripts/autopilot/supervisor*.sh`, ledger `.autopilot/supervisor.md`, run in the project root | Role `supervisor`: one per epic, own worktree (child of the bot's) and one session; queue, cap and routing state in the daemon |
| Worker (one task, `worker_done` once) | `speckit-autopilot` session started with `/speckit-autopilot #<n> supervised`; reports `DONE <unit>:` by message | Role `worker`: runtime-set permissions; a typed `done` event, not a prompt convention |
| Run (inbox namespace) | none; worktree `parent` link (spec 1857) is the closest | A tree rooted at a bot; the parent chain is the namespace |
| Task and dispatch | issue plus ledger row (`queued N`, `running`, `done`) | Unit record in the daemon: issue, worktree, session, state; attempts counted |
| Message and inbox (`send`, `check`) | `send_session_input`, `send_parent_input`, `neighbourhood` (typed into the session's terminal) | Typed messages (question, answer, done, status) with ids, routed by the daemon; terminal typing only as delivery |
| Decision gate / `ask` | `Q <unit>:` text convention, `AskUserQuestion` in the bot session | Question records with a request id (epic M4); answer routes by id |
| Wakes, heartbeat, trigger events | `ScheduleWakeup` heartbeat and `supervisor-watch.sh` (polling stopgap) | Daemon events to the owning bot or supervisor (epic M7); heartbeat only as a 1 h+ fallback |
| Worktree per agent (`new-child`, nesting) | `create_worktree` with daemon-recorded `parent`; sessions may be many per worktree; bot and supervisor have none (they sit in `default`) | Every role has its own place and exactly one session, created and bound by the runtime: bot state area, supervisor and worker worktrees; parent chain bot, supervisor, worker |
| Nested depth limit (4) | prompt text, "depth" block in the child prompt (epic M1 not built) | `orchestrator.max_depth`, refused by the daemon; depth and role reported by `neighbourhood` |
| Permission modes, who-can-ask | `CrossSessionAccess` setting, confirmations for delete/stop/interrupt; skill text for the rest | Per-role policy rows in `decide` (`crates/micold-core/src/mcp/policy.rs`) |
| Worktree cleanup (off by default) | skill "Cleanup of done units" (merged, `DONE received`, owned, clean) | Daemon cleanup action after the same four checks |
| Bot memory files | `.orchestrator/<bot>.md` ledger, never committed | Store tables for state; Markdown notes remain for judgment |
| Project (repo opened in the app) | A daemon's project (a repo path); MCP tools see only the caller's project; orchestrator `projects.rs` lists projects per daemon | A project is a **place of work**, not an owner: supervisors, workers and their worktrees live in a project; the bot sits above projects and holds an assignment (permission) for each |
| Host (local, SSH, Remote Orca Server, cloud VM) | Daemon (local, SSH, container, Kubernetes), registered with the orchestrator (`orchestrator_link`, `directory.rs`) | Same daemons; a daemon registry with capacity, health and repo presence |
| User picks "Run on" | User picks a daemon when creating a session in the web client; agents create on their own daemon | Orchestrator selects the daemon when a bot, supervisor or worker is created, then starts it there; daemons are internal and transparent: no agent and no user picks, sees or manages one |
| Worktree bound to its host | Worktree lives on one daemon's disk; work orders (`work_orders.rs`) create a worktree on a named daemon | Affinity recorded: a worktree and its session belong to one daemon; a move is a new worktree from the branch |
| Host offline, agents keep running | Daemon offline keeps its rows marked unreachable (orchestrator list) | Health state drives restart or hold; restart on another daemon only from pushed state |
| Bot folder with `MEMORY.md` (on one computer) | `.orchestrator/<bot>.md` ledger on the daemon that runs the bot, never committed | Bot state repo in git, pushed to an internal git server; a lease and epoch make one daemon the writer; resume anywhere by cloning |
| Bot templates (24; contents undocumented) | none; the skill text is the template | Versioned template repo (tags); create a bot by copying a tag into its state repo; opt-in update by merge; supervisor and worker templates too, the autopilot worker first |
| Audit trail (chat history, run logs) | `.mcp` audit log; orchestrator audit table (spec 1734) | Delegation and answer entries (epic M6) |

## What micold has today

- **Parent link and scope** (spec 1857, 1945): a worktree records its creator as `parent`. A
  non-`default` session sees only its parent, siblings and children. `neighbourhood` and
  `send_parent_input` exist; `default` sees everything. No nesting limit applies.
- **Policy** (`crates/micold-core/src/mcp/policy.rs`): `decide` is pure and has rows for the
  cross-session option and for confirmations (`delete_worktree`, `stop_session`,
  `interrupt_session`, `delete_session`). It has **no per-role rows**: it knows the caller's
  project, location and provider, not a role.
- **A session has one `SessionLocation`** (`Default` or a worktree), but nothing stops several
  sessions in one worktree, and the bot or supervisor in `default` is not bound to a worktree at
  all.
- **Everything else is prompt and shell**: the cap (`supervisor.sh cap`, memory-derived), the gate,
  the queue, the question route table, recovery classification, ownership checks
  (`runs-of-parent.sh`), context reset, cleanup and the heartbeat.
- **Orchestrator** (`crates/micold-daemon/src/orchestrator/`) already has a store, authz with
  roles for users (owner, operator, viewer; spec 1734) and a feed; it has no bot, unit or question
  tables.

## What to adapt, and how

1. **Keep Orca's split: durable state in the runtime, behavior guidance in a short preamble.**
   Orca's own security page shows the failure mode of the alternative: prompt-only rules are not
   enforced. micold's lessons say the same (OOM restarts, a bot editing files).
2. **Three roles, not two.** Orca has coordinator and worker. micold adds the *supervisor* level
   (one epic) between the bot and workers, with the bot as the sole voice to the user. The bot
   corresponds to Orca's bot plus the top of its Run; the supervisor is Orca's coordinator.
3. **Bind a session to exactly one worktree.** Orca allows `--worktree current`; micold forbids it.
   The binding is stored at session creation and checked on every tool call.
4. **Typed messages, not typed text.** Orca agents poll `check`; micold agents are terminals that
   take typed input. Keep delivery by terminal input, but make the message a daemon record
   (id, kind, from, to) so a resumed or cleared session still gets its answer.
5. **Adopt Orca's `worker_done` exactly-once rule** as a daemon-side `done` that closes the unit,
   starts the cleanup checks and frees the slot. The worker no longer has to be trusted to send it
   to the right place.
6. **Adopt gates with a single winner** (first answer kept, conflicts refused) for questions that a
   supervisor and the user could both answer.
7. **Do not adopt**: Orca's Full-access default, its cloud trigger relay, bot-per-computer
   residence, and `--worktree current`. Triggers from Slack or GitHub are out of scope for #2286.
8. **Keep in prompts** only what needs judgment: splitting an epic into units, deciding whether a
   supervisor may answer a question (never scope, cost, credentials, security), what to report.

## Projects, daemons and placement

Hierarchy (user requirement, latest): the **bot is the top-level entity** and is not owned by a
project. A bot creates **supervisors and workers in different projects**; each gets its own
worktree, in the project it works on, and exactly one session. The projects a bot may act in are
its **assignment** (a permission), not its parent. Tree: bot, then supervisor or worker, then
worktree and session; every node except the bot has a project.

**Placement is a runtime decision.** The orchestrator assigns the bot, every supervisor and every
worker to a daemon. The agent never chooses, names or learns its daemon: tools take no daemon
argument, and `whoami` and `neighbourhood` do not report one beyond what scope needs.

### What the daemon registry needs

- Per daemon: id, online state and last heartbeat, memory limit and use (the cgroup figures
  `supervisor.sh cap` reads today), count of live sessions, load, and a capacity cap derived from
  them (rules 2 and 3 below).
- Per project and daemon: whether the daemon holds the repo (a clone), at which path, and the
  branches it has. A project may live on several daemons; a daemon may hold several projects.
- Per daemon: opt-in or opt-out per project (epic M3 already plans "each project can opt out"), so
  a daemon can refuse a project it should not run.
- The orchestrator already keeps a registry and drops or marks offline daemons (spec 2061,
  `orchestrator/directory.rs`) and sends work orders that create a worktree or clone by URL on a
  named daemon (`work_orders.rs`, spec 2126). Capacity, health scoring and repo presence are not
  there.

### What the scheduler needs

- **Inputs:** unit (project, role, issue), registry facts above, current placements, the queue.
- **Rule order:** daemons that hold or may clone the repo; healthy; under cap and above the memory
  threshold; then least loaded. A tie breaks on the bot's own daemon to keep a tree together
  (a preference, not a rule; open question 9).
- **Output:** a placement written before the effect (write-ahead), a refusal with a reason, or a
  queue position. The queue (rule 4) becomes per daemon and global: a unit waits for a slot
  anywhere eligible.
- **Whole-tree rule:** a supervisor needs its parent's events and scope. The parent link spans
  daemons, so the message router (rule 10) and the scope check in `neighbourhood` must work across
  daemons through the orchestrator. Today scope is per daemon and per project.

### Affinity, move and restart

- A worktree and its session belong to **one daemon** for life: the checkout, branch state and
  terminal live on that disk. Orca is the same (a worktree is bound to its creation host).
- **Restart on the same daemon** is the default: resume the session in the same worktree.
- **Daemon lost for good:** the unit's work is on that disk. The scheduler may create a new
  worktree on another daemon from the **pushed** branch and start a worker there with the unit's
  ledger; unpushed work is lost, so a worker must push often. This is a new unit attempt, not a
  moved session. The old worktree is orphaned and reported, never adopted (rule 8).
- A **bot** moves by its state repo (clone on the new daemon, context reset as the resume point, lease
  and epoch fencing; see *Bot state area*). A **supervisor** is cheap to move once its ledger is
  in the store (epic M5); until then it is bound like a worker.
- No live migration of a running session. Orca documents none either (unverified).

### Selecting a daemon and starting there (transparent to the user)

Daemons are an internal concept. The user deals with projects, bots, supervisors, workers and
their results; no daemon name appears in the web client, MCP tool arguments or results, bot
messages, notifications or errors.

- **When:** at creation of every role instance (bot, supervisor, worker), the orchestrator selects
  the daemon, then starts the instance there. The choice is made once; afterwards affinity rules.
- **Selection policy**, in order: (1) **eligible**: the project's repo is cloned there, or the
  project allows a clone there; (2) **healthy**: recent heartbeat, not draining; (3) **capacity**:
  live sessions under the cap and memory headroom above the threshold (cgroup figures, rule 3);
  (4) **affinity**: if the unit's parent tree or an existing worktree for the unit already lives
  on a daemon, prefer it; (5) **load**: least loaded wins; ties go to the daemon that already holds
  the repo (cheaper than a clone). Rules 1 to 3 filter, 4 and 5 rank.
- **Start flow:** (a) **reserve**: write the placement and a slot on the chosen daemon (write-ahead);
  (b) **create the worktree** there (clone first if the repo is absent); (c) **start the session**
  bound to that worktree; (d) **confirm**: the daemon reports the session running and the
  placement turns `active`. A step that fails releases the reservation and retries on the next
  candidate; after the candidates run out the unit queues.
- **What the user sees instead:** the unit's state (`queued`, `starting`, `running`), never a
  place. Errors say capacity or availability: "no capacity right now, queued at position 3",
  "this project is unavailable, retrying". Support and audit keep the daemon id in logs only.
  A daemon id may appear in operator views (orchestrator admin, logs), not in the user's UI.
- **Failure and rebalancing:** a daemon that misses heartbeats is marked unhealthy and takes no
  new units. Its units are restarted as new attempts on another daemon from the **pushed**
  branch (bot: from its state repo); the old worktree is reported as an orphan and is never
  adopted. A running unit is never moved live; rebalancing happens only through new placements
  (new units go to the least loaded daemon), not by migration.
- **Orca**: exposes hosts (see *Projects and hosts*); the user picks. So transparency is a
  deliberate departure, not something to copy.

### Cross-project work (epic #2286 M3)

Today every MCP tool resolves its target inside the caller's own project (`Caller.project`,
FR-010 of spec 034), and the worktree `parent` link and scope (spec 1857) are inside one project.
Both must open up for a bot, and only for a bot.

- **Assignment as permission.** The orchestrator stores `bot_projects` (bot, project, allowed
  actions). A bot's tool call names a project; the orchestrator checks the assignment before the
  call reaches a daemon. A project may opt out of bots. An unassigned project is refused with a
  reason. Supervisors and workers get no assignment: they act only in the project they were
  created in (their own project, fixed at creation).
- **Refs.** Tool refs become `project / worktree` and **never name a daemon**; the orchestrator
  resolves the daemon from the placement record. Plain `worktree` refs keep meaning "my project".
- **Parent link across projects.** A supervisor in project B has the bot's worktree (project A, its
  home) as parent. The recorded parent must be project-qualified, and `neighbourhood` for the
  supervisor must show a parent outside its project. This is the main change to spec 1857, which
  assumes one project (**to confirm in the spec step**).
- **Questions and answers.** A worker's question goes to its supervisor (same project), then to the
  bot (any project). The message record carries `bot / project / unit` and a request id; the
  daemon routes by id, so the answer reaches the asking session whatever project, daemon or
  session id it has now. The user sees one inbox per bot, entries tagged with their project.
- **A ledger across projects.** The bot's `ledger.md` in its state repo spans projects (bot,
  project, unit); the orchestrator store keeps the registry rows for scheduling (see *Bot state area*). The interim `.orchestrator/<bot>.md`
  table gains a project column until epic M5 replaces it.
- **The bot's own place is not a project.** It has no home project: its session is bound to a
  **bot state area** (next section), not to a checkout of any repo.
- **Test (replaces the M3 test).** Two projects on different daemons; a bot with both assigned
  creates a supervisor in each; a question from a worker in each reaches the user tagged with its
  project; an answer returns to the asking session only; a third, unassigned project is refused.
  M3 moves after the placement milestones below, because it needs them.

## Bot state area (a git repo per bot)

The bot's place is a **state area**: a runtime-created worktree of the bot's own **state repo**,
bound to the bot's single session. It is not a project, not a checkout of a product repo, and
holds no product code. The state repo is versioned in git and pushed to an internal git server, so
the bot can resume on any daemon by pulling its state (user requirement).

- **Layout** (proposal), in the state repo:
  - `ledger.md`: units across projects (bot, project, unit, state, worktree ref, session, PR).
  - `tasks.md`: the goals and issues the user handed over, with queue order.
  - `activity.log`: append-only events handled (id, kind, unit, time), so a restarted bot skips
    what it did (at-least-once delivery, epic M7).
  - `memory.md`: durable facts and the user's standing decisions (Orca's `MEMORY.md` analogue).
  - `decisions.md` and `notes/`: answered questions and scratch.
  - `bot.toml`: role, assigned projects and caps, written by the runtime from the template (below).
  Today's `.orchestrator/<bot>.md` ledger is the single-project ancestor of `ledger.md`.
- **Internal git server: none exists today.** The repo has only a git credential helper that
  serves GitHub tokens from the orchestrator to a daemon's task (`git_credential.rs`, spec 2126)
  and GitHub API reads; no code hosts git repositories (checked: no `git http-backend`, Gitea or
  similar in the crates, charts or docs). Options, with the cost of each:
  1. **Orchestrator-hosted bare repos** over git smart HTTP, authenticated with the daemon's
     existing enrollment identity (the orchestrator link already authenticates every daemon, spec
     2061). Needs a small server component, storage and backup; no new account system.
  2. **A private repository on GitHub** (or the user's git host), reached with the token the
     orchestrator already hands daemons per project (spec 2126). No new server; depends on the
     host and its rate limits, and on a token that can write a state repo.
  3. **A bundled Forgejo or Gitea** in the Kubernetes chart. Complete, but a second system to
     secure and back up.
  Recommended: option 1 for the first milestone behind a small trait, so option 2 can replace it
  (open question 19).
- **One repo per bot, or one shared repo with a branch per bot?** Recommended: **one repo per
  bot**. A bot's history and size stay separate, access is per repo (a daemon gets a credential
  for the bots placed on it, nothing more), deleting a bot deletes its repo, and a shared repo
  would let one daemon's credential read every bot's memory.
- **Owner.** The orchestrator owns the server, the repo list and the credentials; it hands a
  daemon a short-lived credential for the bot's repo when it places the bot there (the shape of
  spec 2126). The daemon only clones, commits and pushes.
- **What is committed and when.** Commit on every state change the bot makes through the runtime
  (a unit started, a state changed, a question asked or answered, a decision), as a small commit
  with a structured message (`unit #N: running`). Not per tick: a tick without a change commits
  nothing. `activity.log` appends are committed with the change they record. Memory and notes
  are committed when the bot writes them. **Push** after each commit with a short debounce (about
  a few seconds, coalescing a burst), and always before a stop, a move, a context reset and a
  restart of the daemon.
- **Push failure.** A failed push (server down, token expired, rejected) never blocks the bot: the
  commit stays local, the runtime retries with backoff, marks the bot `state-unsynced` in the
  registry and notifies the user after a limit. A move is refused while unsynced unless the user
  accepts losing the unpushed commits.
- **Two daemons running one bot: single writer, lease and fence.** The orchestrator holds a
  **lease** per bot (owner daemon, epoch number, expiry), renewed on every heartbeat. Every push
  carries the epoch (in the commit trailer and checked by the server, a pre-receive hook or the
  orchestrator proxy); a push with a stale epoch is refused. A takeover (daemon lost, lease
  expired) increments the epoch, so the old daemon, if it comes back, is **fenced**: its pushes
  fail, it stops the bot's session and discards its local commits after saving them to a side
  branch for review. Branch protection forbids force-push on the bot's branch.
- **Secrets never committed.** No token, key, credential file, `.env` or connection URL in the
  state repo. Credentials reach a daemon in memory and through the credential helper only
  (spec 2126, D4); `bot.toml` holds project ids, not secrets. A server-side check (and a
  pre-commit check in the runtime) rejects secret-looking lines and files such as `*.pem`, `.env`
  and `*token*`; Orca's own import filter does the same, best effort (bots security page).
  Memory and notes are free text, so the preamble also tells the bot never to write a secret.
- **Size and history growth.** Text only, a few hundred KB working size (estimate). Commit per
  change makes many small commits: `activity.log` is rotated into dated files, and a periodic
  **squash of history older than 30 days** into one commit per week keeps clones small (the
  squash needs the lease; rewriting history is the one allowed non-fast-forward, done by the
  orchestrator only). Shallow clone (depth 1) is used when a bot moves, so history size does not
  slow a move.
- **Bot restart and context reset.** The session starts in the same worktree; the preamble tells it
  to read `ledger.md`, `tasks.md` and the activity log tail first. `/clear` drops the
  conversation, not the files, which is why state is committed before each effect.
- **Move flow (stop on A, resume on B).**
  1. The scheduler decides to move (daemon lost, draining, capacity) or the user asks.
  2. A: stop the session, commit and push (refused if unsynced, see above); release the lease.
     If A is lost, B waits for the lease to expire and then takes over with a higher epoch.
  3. Orchestrator: choose daemon B, give it a credential for the repo, increment the epoch.
  4. B: shallow clone or pull into a new state worktree; check the epoch matches.
  5. B: start the session in it with a **context reset as the resume point**: a fresh session
     (no prior conversation) plus the role preamble plus "resume from your state files".
  6. Orchestrator: mark the old area stale on A; A deletes it when it is next reachable.
  Supervisors' and workers' own worktrees do not move with the bot: they stay on their daemons,
  and the bot's ledger refers to them by id, so the bot keeps working after the move.
- **Backup and versions.** The git server is the history: every change is a commit, memory and
  decisions can be reverted by `git revert` (Orca offers Undo for memory tidy-ups; here it is the
  commit log), and the orchestrator's storage backup covers the repos
  (`docs/user-guide/orchestrator-storage.md`).
- **Relation to one session per worktree.** The rule is "one session, one runtime-made worktree".
  For the bot the worktree belongs to its state repo, not to a project. Tools that take a worktree
  ref accept the bot's own state-worktree ref for scope calls (`neighbourhood`, the parent of its
  supervisors); the area has no PR and no product branch.
- **Cost.** A few hundred KB, no product checkout: the 270 MB figure below does not apply to the bot.

## Templates

The initial state of a bot (and of a supervisor or worker) is defined by a **template**: a git
repository or a directory in one, copied into a new state repo at creation.

- **Contents of a bot template** (proposal, since Orca's are undocumented): `ledger.md` and
  `tasks.md` skeletons; a `memory.md` seed (standing rules such as "never answer scope, cost,
  credentials or security questions"); the role preamble and the skills the bot may use
  (`orchestrator-bot` reduced to judgment, see *Prompt rules*); `bot.toml` defaults: role,
  permissions (a bot cannot edit repo files, cannot create workers without a supervisor, cannot
  merge without a user approval record), default caps (live units, depth, queue), and a list of
  allowed projects left empty or given as a parameter.
- **Where templates live.** In a template repo on the internal git server (a `templates` repo,
  tags per version), seeded at install from the micold repo (`.claude/skills` and a new
  `templates/` directory). A template is therefore versioned by git tags, reviewed by pull
  request, and readable by the user. Not in the daemon (it would differ per daemon).
- **Create a bot from a template.** The orchestrator clones the template at a tag, strips its
  history, applies parameters (bot name, assigned projects, caps) to `bot.toml` and the ledger
  skeleton, makes the first commit in the new state repo with a trailer `template: <name>@<tag>`,
  and places the bot (scheduler). Parameters are validated by the orchestrator; assigned projects
  are checked against the user's permissions.
- **Template changes and existing bots.** Recommended: **opt-in update**. The bot's state records
  its template and tag. When a newer tag exists the user sees "update available"; accepting runs a
  three-way merge of the template diff into the bot's repo (a git merge from the new tag), with
  conflicts shown to the user, never auto-resolved. Memory and ledger files are marked
  user-owned and skipped by the merge. No update: `none` is the safe default and is what a bot
  created before this feature has.
- **Supervisors and workers.** Yes. A supervisor template carries its ledger and route-table
  skeleton and its preamble; the **worker template is the autopilot worker**: it carries the
  `speckit-autopilot` unit rules, the worker permissions (no session creation, no delete, no
  stop) and the done-event rule, so the worker preamble the runtime injects comes from a
  versioned template, not from a skill pasted into a prompt. The autopilot worker is the first
  template to build, because it replaces the orchestrator block that today is pasted into every
  child prompt. Supervisor and worker templates live in the same `templates` repo; their
  worktrees are product checkouts, so a template there is a set of files overlaid at creation
  (never committed to the product branch; **proposal**: kept in an ignored directory).

## Role worktrees: bot, supervisor and worker

User correction: **each** of the bot, the supervisor and the worker gets its own working area with
one session. The runtime creates and binds it when it creates the role; no agent calls
`create_worktree` for itself or for its own role. The supervisor and worker areas are git
worktrees of the project they work on. The **bot's area is a worktree of the bot's own state repo**, not of any project (below).

| | Bot state area | Supervisor worktree | Worker worktree |
|---|---|---|---|
| Holds | the bot's own data: ledger, task list, activity log, memory, notes, decisions; no code, no repo | supervisor ledger (today `.autopilot/supervisor.md`), route table, scratch, no product edits | the task's code, spec files, its autopilot ledger |
| Writes product code | never | never | yes, in its branch |
| Branch | `main` of the bot's own state repo (never a product branch) | `sup/<epic>-<n>`, never pushed (**proposal**) | `<type>/<issue>_<slug>` as today |
| Parent link | none (top of the tree); a project-less **state-worktree ref** | the bot's state area, a project-qualified ref (spec 1857 change) | the supervisor's worktree |
| Project | none (its own state repo) | the project of its epic | the project of its task, same as its supervisor's |
| Created | with the bot record, from a template, on the daemon the scheduler chose (cloned from the state repo) | when the bot starts a supervisor | when the supervisor starts a unit |
| Cleaned | when the bot is retired by the user, after its children are cleaned; the state repo is archived on the git server | when its epic is `done` and every worker is cleaned | after the four cleanup checks |

Notes:

- **Why an area at all for the bot, and why a worktree for the supervisor.** One rule: a session is
  bound to exactly one place the runtime made for it. The bot's place is a state area; the
  supervisor needs a checkout to read its epic's specs and run `gh`/git reads, so it keeps a
  worktree. Both give a `parent` link the daemon understands and scope by parent, siblings and
  children.
- **"No product edits" is structural for the bot**: its area has no repo, so there is nothing to
  edit. For the supervisor it is a git check: the branch must equal its base plus ignored files,
  verified at each event, a dirty tracked file is reported (**proposal**; a filesystem lock is out
  of scope). MCP policy rows stop a bot from opening PRs or creating a worker in itself.
- **Supervisor state** moves to the store (epic M5); its worktree then holds scratch only, so losing
  it costs nothing and a supervisor can be recreated on any daemon (see *Affinity, move and restart*).
- **Cleanup** uses the same four checks as a worker where they apply (owned, clean, handed off);
  "merged PR" does not apply, so a supervisor worktree is cleaned on epic done.
- The constitution III limit (a root session may not delete or rename worktrees) disappears for
  the bot: the runtime, not the session, creates and deletes.

### Cost of one worktree per role on a 6 GiB host

All figures are **estimates**, from this repo (9,052 tracked files, about 269 MB working tree
measured for one checkout; `.git` metadata for a worktree about 1 MB), not measurements of a
running tree.

- **Disk.** A fresh worktree is about 270 MB before any build. One supervisor plus 3 workers is
  4 checkouts, about 1.1 GB, plus the shared object store. Builds go to the shared target dir
  (`docs/development/shared-build.md`), which is the large cost and is unchanged by role
  worktrees. A supervisor never builds, so its extra cost is the 270 MB checkout only; the bot has none
  (state area). Sparse checkout for a supervisor (docs and scripts only) would cut it; not needed first.
- **Memory.** A worktree costs no memory by itself. Each session's agent process does: estimate
  300 to 500 MB resident for an idle CLI session (**unverified**, measure on the daemon). The
  cap formula today is `(limit - reserve) / per_unit = (6144 - 1536) / 1536 = 3` live units
  (`supervisor.sh cap`). Bot and supervisor sessions are live sessions too: bot plus supervisor
  is about 0.6 to 1.0 GB, leaving room for 2 workers, not 3, on 6 GiB if both stay live.
- **Consequence.** Count roles in the cap with their own, lower weight (for example bot and
  supervisor at one third of a worker), or park an idle bot or supervisor (no process, state in
  the store) and resume it on an event. Parking needs events (M7) and the store (M5); until then
  the weight rule is the interim. Open question 13.

## Prompt rules that move into the runtime

Skill files: `OB` = `.claude/skills/orchestrator-bot/SKILL.md`, `AS` =
`.claude/skills/autopilot-supervisor/SKILL.md`. Runtime owner is the proposed component.

| # | Skill file | Rule | Runtime owner | Applies to |
|---|---|---|---|---|
| 1 | OB (Inputs and limits) | Depth limit default 3, maximum 4, enforced by the child prompt | Daemon: `max_depth` check in create paths | bot, supervisor |
| 2 | OB (Delegate), AS (Start an issue) | Cap on live children, derived from the memory limit (3 on 6 GiB) | Daemon start gate (memory and count) | bot, supervisor |
| 3 | OB (Delegate), AS (Start an issue) | Resource gate before every start (cap, memory, load) | Daemon start gate; refuses `create_session` with a reason | bot, supervisor |
| 4 | OB (Queue) | Waiting units queue in start order; start the lowest on a free slot | Daemon unit queue (store) | bot, supervisor |
| 5 | OB (Queue), AS (Touches) | Hold an issue whose touched files overlap a running one | Daemon queue, using declared `Touches:` | supervisor |
| 6 | OB (Queue) | Only the user reorders or adds rows | Daemon: queue mutations accepted only from the user path | bot |
| 7 | OB, AS (Ownership) | Act only on runs whose worktree `parent` is you; check before send, interrupt, stop, delete | Daemon policy rows (partly there: scope in spec 1857); `runs-of-parent.sh` retired | all |
| 8 | OB, AS (Ownership) | Never adopt orphans; report them | Daemon lists orphans as an event to the bot | bot, supervisor |
| 9 | OB (Delegate) | Never pass `parent` to `create_worktree` | Daemon ignores or refuses `parent` from agents | all |
| 10 | OB (Questions) | Questions go up hop by hop, answers go down to the asking session only | Daemon message router with request ids | all |
| 11 | AS (Route questions) | Never answer scope, cost, credentials, security questions | Daemon tags the category; policy blocks a supervisor answer to those | supervisor, bot |
| 12 | AS (Relay) | A worker reaches only parent and siblings | Daemon scope (exists) plus role rows | worker |
| 13 | OB (Delegate) | A child at depth = limit may not create sessions | Daemon: refuse by depth | worker |
| 14 | OB (Wake and recover), AS (Recover) | Restart a dead child once, then escalate | Daemon restart ladder; event `escalated` | supervisor |
| 15 | OB (Heartbeat), AS (Watcher) | Poll for dead, idle or stuck children | Daemon events: stopped, idle, asked, done, PR changed (epic M7) | bot, supervisor |
| 16 | OB (Context reset) | Reset only an owned session, state recorded, no open question or push, fewer than 3 resets in 24 h | Daemon `reset` action with these preconditions; resends the role preamble | bot, supervisor |
| 17 | OB (Context reset) | After `/clear`, resend the orchestrator block | Daemon injects the preamble at every (re)start and after reset | all |
| 18 | OB (Cleanup) | Delete a worktree only when PR merged, `DONE` received, owned, clean | Daemon cleanup: same four checks, then `delete_worktree` | supervisor |
| 19 | OB (Every task starts as a unit) | The bot never does a task in its own session; every task is a worktree plus a child | Role policy: a bot has no repo-file edits | bot |
| 20 | OB | The bot never merges a PR the user has not approved | Policy: merge allowed only for a supervisor with a user approval record | bot, supervisor |
| 21 | OB (Inputs) | Cross-project reach is refused (today) | Daemon policy plus bot registry (epic M2, M3) | bot |
| 22 | OB (Ledger) | Write the ledger before each effect | Runtime commits the state repo before the effect and pushes (bot); store write-ahead (supervisor) | bot, supervisor |
| 23 | OB (Heartbeat) | Report in one short block, notify only on dead, asking, finished | Daemon notifications from events (existing attention path) | bot |
| 24 | AS (Restart) | A restarted supervisor re-reads state, never rebuilds the queue | Store-backed state; no file ledger to reread | supervisor |
| 25 | OB (Inputs and limits) | Projects other than this one are unreachable (today); the prompt lists assigned projects | Orchestrator: bot assignments per project (permission) and placement; supervisors and workers get one project, no daemon | bot |
| 26 | OB, AS (Delegate) | Run from the project root (`default`), start each child on this daemon | Runtime creates each role's own worktree on the daemon the scheduler chose; the agent starts a unit, not a place | bot, supervisor |

Stays in the skills: how to split a goal into units, judging which questions the evidence answers,
the wording of reports and the escalation banner.

## Runtime responsibilities per role

Common to all roles: the orchestrator selects the daemon when the instance is created and starts it
there; no role, tool result or message names a daemon; each session has a role and depth recorded at creation; the daemon injects a
short role preamble at every start, resume and reset; every tool call is checked against role
policy; every message and delegation is audited.

### Orchestrator bot (depth 0)

- Runs in **its own worktree**, created and bound by the runtime when the bot is created (see
  *Role worktrees* above). Not a project-root session.
- Is the **only** role that talks to the user: the daemon sends user notifications and questions
  only for the bot; supervisors and workers have no `AskUserQuestion` path to the user.
- Can create supervisors (and, for a single issue, a worker under a supervisor it owns); cannot
  edit repo files, run git writes or open PRs.
- Receives events: child stopped, idle, asked, done, PR changed, orphan found, escalation.
- Runtime does: the bot's state repo (commit per change, push, lease and epoch, move), its template,
  registry of bots and projects, user-facing question inbox, notifications, summary
  of units, user-approval records for merges.
- Belongs to **no project**. It holds assignments (permissions) for the projects it may act in,
  and may create supervisors and workers in any of them. It is placed on a daemon by the
  orchestrator; it never names or sees a daemon, and is restarted or moved by the scheduler.
- Its tool calls carry a project; the orchestrator authorizes each against the assignment.
  Its ledger spans projects (keyed by project and unit); its inbox shows every project's questions.

### Supervisor (depth 1)

- Bound to its own runtime-created worktree (child of the bot's) and one epic. Splits the epic into tasks, starts workers, merges after the
  user's approval, reports to the bot.
- Daemon enforces: concurrency cap and memory gate on every start, the queue and `Touches:` overlap
  hold, depth check, ownership of its own workers only, restart ladder, context reset, cleanup of
  finished worktrees after the four checks.
- Can create workers; cannot reach the user; its questions go to the bot with a request id.
- Receives the same events as the bot for its own workers.
- Asks the runtime for a worker; the scheduler picks the daemon and the supervisor learns only
  that the unit is placed, queued or refused (with a reason such as `no_capacity`).

### Worker (depth 2 or deeper only if allowed)

- Bound to exactly one worktree for exactly one task; follows `speckit-autopilot` (the unit rules
  stay prompt-level, they are judgment and file-based).
- Daemon enforces: no `create_session`, `create_worktree`, `delete_*`, `stop_*` or `interrupt_*`;
  reach is parent and siblings only; one `done` event closes the unit; its questions go to its
  parent only.
- Ends when `done` is accepted; the daemon then runs cleanup (through the supervisor's policy).
- Runs on the daemon the scheduler chose and stays there; if that daemon is lost, the unit is
  retried as a new attempt on another daemon from the pushed branch. The worker does not know.

## Gaps against epic #2286

Epic plan: `specs/2286-orchestrator-bots/plan.md`.

| Plan part | Verdict | Why |
|---|---|---|
| Bot model (bot, unit, depth, question, answer) | **Change** | Add the supervisor role between bot and worker; add the one-worktree rule; role is a daemon field, not a depth label |
| M0 skill | **Stays**, then shrinks | It is the prompt-level start; each runtime milestone deletes rules from it |
| M1 depth and roles in the daemon | **Change**: grow into the role and policy base | Depth is not enough; add role (`bot`, `supervisor`, `worker`; the plan's `lead` is renamed), session-to-worktree binding, and per-role policy rows. Everything else depends on it |
| M2 bot registry | **Stays** | Needed for several bots and projects; add supervisor and unit records |
| M3 cross-project tools | **Change** and later | Refs are `project / worktree`, never a daemon; assignment (`bot_projects`) is the permission; the parent link and `neighbourhood` become project-qualified; needs the placement milestones first; add a two-daemon test |
| Bot above projects (user requirement) | **Change** | The plan says a bot has "assigned projects" and a project can be assigned to several bots: kept as assignment, but the bot is top-level and owned by no project; the bot's own place is a project-less state area (*Bot state area*) |
| Placement (user requirement) | **Added** | Not in the plan: daemon registry with capacity and health, scheduler, affinity, restart on another daemon |
| M4 question inbox | **Stays**, extend | Add typed messages for `done` and `status`, not only questions; request ids as planned |
| Bot state in git (user requirement) | **Added** | Not in the plan: internal git server, one state repo per bot, lease and fencing, move flow, secret checks, history squash |
| Templates (user requirement) | **Added** | Not in the plan: template repo, create-from-template, opt-in update, worker and supervisor templates |
| M5 recovery | **Change** | Moves ahead of the registry for the restart ladder and cleanup; the bot's file ledger moves into its git state repo, not the store; uses M7 events |
| M6 policy | **Change**: split | Per-role action policy moves into M1; budgets and audit stay as M6 |
| M7 events | **Stays**, higher priority | It removes the heartbeat and the bot's polling; the daemon already has session lifecycle signals |
| Order (M1, M4, then M7) | **Change** | New order below: roles and binding first, then gate and queue, events, cleanup, question inbox |
| Open question 1 (bot in `default` or own worktree) | **Open**, tied to the one-worktree rule | See open questions |
| Open question 3 (overlap with #2046) | **Open** | The roles analysis reinforces sharing the tree and question model |
| Open question 5 (event to an idle bot) | **Stays open** | Proposed answer: queue and start the session |
| Not in the plan | **Added** | Start gate and queue in the daemon, cleanup, reset, supervisor role, role preambles, merge approval record |
| Bot as a project-root session (plan open question 1) | **Change** | Answered by the user: every role has its own worktree and one session, created by the runtime |
| Dropped | none | Nothing in the plan conflicts; the `lead` name is replaced by `supervisor` |

## Comparison: the design against Orca

The eight design points of the issue, each against Orca as far as its docs show. Verdicts:
**better**, **worse**, **same**, **unclear**. "Unverified" marks an Orca claim the docs did not
settle. A verdict of "better" for the design is a claim about intent: none of it is built, and
Orca ships.

### 1. A session is bound to exactly one worktree

- **Orca**: a worktree owns its files, branch and terminals; nothing forbids a second terminal or
  chat in it, and a worker may reuse the coordinator's worktree (`--worktree current`). Binding is
  a choice (unverified whether a stricter mode exists).
- **Design**: one session per worktree, enforced by the daemon at `create_session` and
  `start_session`; resume reuses the binding.
- **Verdict: better for safety, worse for flexibility.** One writer per tree removes a class of
  collisions (two agents editing one checkout) and gives every event one owner. Evidence: the
  orchestrator skills today need ownership checks (`runs-of-parent.sh`) because the binding is
  loose. The cost: a bot that only needs to read still pays for a tree, and an interactive user
  who wants a second terminal in a worktree is refused.
- **Risks**: users open a second session by habit and hit refusals; sessions that crash leave a
  worktree "occupied" until the daemon clears the binding.
- **Improvement**: refuse only a second *agent* session; allow plain shell terminals. Clear the
  binding on session end, with a stale-binding check at daemon start (milestone 2).

### 2. Three roles: bot, supervisor, worker

- **Orca**: two roles, coordinator and worker. The coordinator is both the planner and the inbox
  owner; the bot sits beside this layer and hands code work to a worker. Depth is nesting up to 4.
- **Design**: bot (top level, talks to the user), supervisor (one epic), worker (one task, ends,
  follows autopilot); role is a daemon field with policy rows.
- **Verdict: better for long epics, same for single tasks.** The supervisor separates "talk to the
  user" from "run one epic", so the bot's context does not fill with one epic's detail. Orca
  covers this by letting a coordinator nest, which works but gives no named middle role.
- **Risks**: three layers triple the hop count for a question (worker, supervisor, bot, user); a
  supervisor is a second long-lived session per epic, so memory cost grows (see point 5).
- **Improvement**: let the router answer from evidence at the supervisor and reach the bot only for
  the four escalation categories; budget supervisors at a fraction of a unit (open question 13).

### 3. The runtime provides as much as possible; the agent knows little about itself

- **Orca**: the runtime owns task and dispatch state, mail, wakes, gates and permission handling;
  the prompt owns a worker preamble. Bots rely on told-only rules for merging and mail, and the
  docs admit a model "can't be forced".
- **Design**: 26 rules move from skills to the daemon (see *Prompt rules*); a role preamble is
  injected by the runtime; the agent starts a unit, not a place.
- **Verdict: same in direction, better in scope.** Orca already does state, mail and gates in the
  runtime. The design goes further: start gate, queue, cleanup, depth, cap and merge approval are
  runtime rules, where Orca documents none of them (unverified; absence from docs is not proof).
- **Risks**: runtime rules are code, so a wrong rule blocks every bot until a release; skills can
  be edited in minutes. An agent that "knows little" is harder to debug from its transcript.
- **Improvement**: make each rule a policy row with a reason string returned to the agent, and
  ship a daemon setting to switch a rule to "warn" for rollout. Keep the judgment rules in
  skills, as listed.

### 4. The bot is top level, owned by no project, and spans projects

- **Orca**: a bot is a folder on one computer; its work lands in the app's projects. The docs show
  no per-project assignment or permission for a bot (unverified); a multi-repo project page was
  not read.
- **Design**: bot record owned by no project; `bot_projects` is the permission; supervisors and
  workers live in one project for life.
- **Verdict: better.** An explicit assignment is a permission the daemon can check, which Orca's
  Markdown-and-prompt bot cannot offer. It also fits several projects and several daemons.
- **Risks**: cross-project reach widens the blast radius of one wrong bot; a project can lose
  its bots (opt-out, open question 15); credentials differ per project.
- **Improvement**: assignment carries a mode per project (read, delegate), default delegate for no
  project until the user grants it; every cross-project call is audited (epic M6).

### 5. Each of bot, supervisor and worker has its own worktree

- **Orca**: workers get a worktree (`new-child`, `new-top-level`) or share one; the bot's folder
  is plain files, not a worktree. No per-role rule.
- **Design**: every role has its own place: the bot a state area, supervisor and worker a
  worktree each; named local branches.
- **Verdict: unclear, leaning worse on cost.** It gives clean isolation and one rule for
  everything (a place, a session, a parent), but it spends disk and memory on roles that edit
  nothing. See *Cost of one worktree per role*: a supervisor tree is about 270 MB plus one more
  session against a 6 GiB daemon with a cap of 3.
- **Risks**: disk growth per epic; checkout time before the supervisor can start; a tree that
  never changes is pure overhead; the 6 GiB limit already forces a cap of 3 live units.
- **Improvement**: start with a sparse checkout for supervisors (specs and docs only), or a
  detached state-only area (open question 1); measure before committing to full trees. Count
  bots and supervisors as a fraction in the cap.

### 6. The orchestrator selects the daemon when a role instance is created, transparently

- **Orca**: hosts are exposed. The user picks the host ("Run on"); the CLI takes `--on <host>`.
  No scheduler, queue, load balancing or capacity model is documented, and no "pick for me"
  default (unverified). A worktree stays on its host; what happens when a host is gone for good
  is not documented (unverified).
- **Design**: at creation of a bot, supervisor or worker the orchestrator selects a daemon
  (eligible repo, health, capacity and memory headroom, affinity, load), reserves, creates the
  worktree there, starts the session and confirms. Daemons are internal: the user never picks,
  sees or manages one; errors speak of capacity and availability. See *Selecting a daemon and
  starting there*.
- **Verdict: better for the user, if built; Orca does more today.** Hiding daemons removes a
  decision users cannot make well and lets a supervisor start workers alone. Orca's exposure is
  honest and simple, and it already runs SSH, server and cloud-VM hosts; ours is a design.
- **Risks**: the orchestrator is a single point of failure for starts; a stale capacity report
  places a unit on a full daemon (the daemon's own gate refuses, the scheduler retries);
  transparency makes problems harder to diagnose for the user (a slow start has no visible
  cause); restart elsewhere needs pushed work and an unpushed worktree is lost; clones cost disk
  and time on the first placement.
- **Improvement**: show the unit's *reason* in capacity terms ("waiting for memory", "cloning the
  project") so hiding the daemon does not hide the cause; keep the daemon id in logs and an
  operator view; report unpushed work as at risk at every checkpoint (open question 11); no
  user-facing pin (an operator-only override exists for debugging, open question 23).

### 7. The bot's state is a git repo, pushed to an internal server, so it can resume elsewhere

- **Orca**: `MEMORY.md` in a folder on one computer, nightly tidy with Undo; chats stay in Orca.
  Backup, history, ownership, folder layout and moving a bot to another computer are not
  documented (unverified). Requests from Slack and Linear wait up to a day for the computer.
- **Design**: one bare repo per bot on an orchestrator-hosted server; commit before each effect,
  debounced push; a lease and an epoch make one daemon the writer; move flow resets the context
  and clones elsewhere; secret check on push; history squashed when it grows.
- **Verdict: better for continuity, worse for latency and simplicity.** Versioned state that
  survives a lost daemon is something Orca does not document. Git gives history, diffs and merge
  for free, and a review trail the user can read. Orca's plain folder is simpler and has no
  network dependency.
- **Risks**:
  - Push latency: a push per effect adds a network round trip to every delegation. Debounce and
    write-ahead locally, push in the background; a push failure must not stop the bot
    (`state-unsynced`).
  - Conflicts: two daemons writing the same repo after a lease race. The lease and epoch are the
    fence; without them, git merges text files and quietly mixes two ledgers.
  - Single-writer lease: a daemon that is alive but partitioned holds the lease past its TTL;
    too short a TTL causes needless moves, too long delays recovery (open question 20).
  - The git server is another service to run, back up and secure; credentials per daemon.
  - Secrets: a ledger line can contain a token; the push check is a scan, not a proof.
  - Growth: a commit per effect makes the log large; squash policy needed.
- **Improvement**: start with a plain bare repo on the orchestrator host (open question 19), a
  fenced push (the epoch is checked by a server hook), commit per effect but push on a timer and
  at every handoff, and make the lease renewal a daemon heartbeat, not a bot action.

### 8. Bot templates define the initial worktree state

- **Orca**: 24 templates plus "describe the job"; schedules start off. Contents, storage,
  versioning and update behaviour are undocumented (unverified).
- **Design**: a versioned template repo with tags; create a bot by copying a tag into its state
  repo; opt-in update by merge; supervisor and worker templates, the autopilot worker first.
- **Verdict: same in idea, better in definition, worse in reach.** Orca ships 24 ready templates
  and a plain-words path; the design defines storage, versions and updates but has zero
  templates today.
- **Risks**: a template update that rewrites a customized bot; template drift between bots; a
  malicious or broken template running with the bot's permissions.
- **Improvement**: templates are data (instructions, skills, schedules off by default, memory
  seed), never code; update is a merge the user approves, with the diff shown; ship the
  autopilot worker template first, since it removes the pasted orchestrator block today.

## Where Orca does it better

- It runs now, including remote hosts, SSH, cloud VMs and bot triggers (Slack, Linear, GitHub,
  schedules); the design is a document.
- Its bot memory is user-editable Markdown with Undo; ours is the same idea behind more machinery.
- Its answer gate has a conflict rule (`answer_conflict`) that the design should copy (see the
  ranked list).
- Its hosts work today and the user can always see where an agent runs; ours hides daemons, so a
  stuck start needs a visible capacity reason before the user can trust it.

## Ranked improvements

1. **Roles, binding and policy first (milestones 1 to 3)**: nothing else works without the role
   field and the per-role rows; cheapest, highest effect, and they delete skill text at once.
2. **Start gate, queue and events (4, 5, 7)**: removes the heartbeat and the polling that costs
   the most today.
3. **Typed messages with ids and a conflict rule on answers (6)**: copy Orca's first-answer-wins
   gate with `answer_conflict`; it closes duplicate answers from two relays.
4. **Cleanup and reset (9, 10)**: keeps disk under the 6 GiB limit and keeps long runs alive.
5. **State repo in git, without the lease first (12, 13)**: durable bot memory with local
   write-ahead and `state-unsynced`; the lease and move (14) only when a second daemon is real.
6. **Registry and scheduler (16, 17)** with capacity-phrased errors and no user-facing daemon, then restart on another daemon (18).
7. **Templates (15)**: autopilot worker template first.
8. **Sparse or state-only supervisor tree**: decide after measuring (open question 1).

## Gaps found

- No answer to a partitioned daemon that still holds a lease (TTL, open question 20).
- No policy for template updates to a customized bot (open question 21).
- The git server is not chosen (open question 19); backup and restore of it are not designed.
- No rollout switch for runtime rules (warn mode) in the milestones (open question 22).
- No measurement of supervisor tree cost; the 270 MB figure is for one tree, not per epic.
- Orca's source was not read; its wake, retry and remote-host behavior is unverified.

## What to build first

Milestones 1 to 3 (role and depth fields, session-to-worktree binding, role policy rows), then 4
and 7 (start gate, session events). They are small, need no new service, and make every later
milestone testable. Do not start the git server, lease or scheduler (12, 14, 17) before roles and
events exist: they are the largest risk and depend on the role model. Build the state repo (12, 13)
before the lease and the scheduler, since a bot with durable state is useful on one daemon.

## Proposed milestones

Each is sized for one autopilot unit (about 5 files and 200 lines at `effort:medium`, more at
`high`), has a test named, and keeps `mise run gate` green. They amend the plan above; the spec
and plan for #2404 will refine them.

1. **Role and depth fields.** Store `role` and `depth` on session and worktree creation; setting
   `orchestrator.max_depth` refused with a reason; `neighbourhood` reports both. Test: daemon
   test for refusal and report.
2. **Session-to-worktree binding.** One session per worktree enforced at `create_session` and
   `start_session`; resume reuses the same binding. Test: second session in a worktree refused.
3. **Role policy rows.** Add `role` to `Caller`; rows in `decide`: worker cannot create sessions or
   worktrees, bot cannot write repo files or push. Test: table tests in `micold-core`.
4. **Start gate and cap in the daemon.** Port `supervisor.sh cap` and `gate` (memory, load, count)
   into a pure core function called by `create_session`. Test: table test plus refusal reason.
   Then delete the script's duplicate in the skill.
5. **Unit queue.** Store units in `queued N` order; start the lowest on a free slot; user-only
   reorder. Test: in-process daemon test.
6. **Typed messages and routing.** Message records with ids and kinds; router for question up,
   answer down, `done`; `send_parent_input` writes a record. Test: routing and resume.
7. **Session events to the owner.** Stopped, idle, asked, done delivered to the owning bot or
   supervisor with ids, at least once. Test: kill a child, assert one `stopped`. Removes the
   heartbeat from the skills.
8. **PR events.** Merged, conflicting and checks-finished events from the orchestrator side. Test:
   kind e2e with a merged PR.
9. **Restart ladder and reset.** Restart once then escalate; `reset` with the four preconditions
   and preamble re-injection. Test: daemon test with a killed child and a reset.
10. **Cleanup after done.** The four checks, then `delete_worktree`. Test: unmerged PR, dirty
    worktree and foreign parent are each refused.
11. **Bot assignments and project-qualified parent.** Orchestrator store: bot record (no owner
    project), `bot_projects` as permission, unit rows keyed by bot, project and unit; the parent link
    and `neighbourhood` accept a project-qualified parent. Test: store tests; a supervisor in
    another project than any bot home reports the right parent (the bot has none).
12. **Internal git server and bot state repo.** Orchestrator-hosted bare repos over smart HTTP,
    one per bot, per-daemon short-lived credentials, secret check on push, no force-push. Test:
    in-process orchestrator test: create, clone, push, refused secret, refused force-push.
13. **Bot state worktree.** Runtime creates the bot's state worktree from the state repo: layout,
    commit per change, debounced push, push-failure handling and `state-unsynced`, preamble that
    rereads state after restart or reset. Test: restart and reset keep the ledger; push failure
    keeps the bot running.
14. **Lease, epoch and move.** Per-bot lease and epoch, fenced push, takeover after expiry, the
    move flow with a context reset as resume point. Test: two fake daemons; stale-epoch push
    refused; bot resumes on the second daemon.
15. **Templates.** Template repo with tags; create a bot from a template with parameters; the
    autopilot worker template first (replaces the pasted orchestrator block), then bot and
    supervisor templates; opt-in update by merge. Test: create from a tag, update, conflict shown.
16. **Daemon registry facts.** Each daemon reports memory, live sessions, load and the repos it
    holds; the orchestrator stores them with health. Test: link test with two fake daemons.
17. **Daemon selection and start flow.** Pure core function (eligible, healthy, capacity and
    memory headroom, affinity, least loaded); reserve, create worktree, start session, confirm,
    with release and retry on the next candidate; creation of a bot, supervisor or worker goes
    through it; the global queue uses it. User-facing text and tool results carry no daemon name
    and phrase refusals as capacity or availability. Test: table tests; a failing start retries
    elsewhere; a test that scans tool results and messages for daemon ids.
18. **Restart on another daemon.** Daemon lost: new attempt from the pushed branch on another
    daemon, old worktree reported as orphan. Test: kind e2e that drops a daemon mid-unit.
19. **Role preambles and skill shrink.** Inject the preamble per role; cut the skills to the
    judgment parts (rules 1 to 26 above removed from them). Test: skill length and a manual
    run on the kind stack.
20. **Bot and supervisor registry and question inbox.** Epic M2 and M4 re-scoped to the role
    model, with approval records for merges. Test: store tests and web e2e.

Cross-project tools (epic M3), budgets and audit (epic M6) follow unchanged.

## Open questions

1. Answered by the user: the bot's place is a project-less state area, not a project worktree. Open: may
   a supervisor also be state-only (no checkout, saves 270 MB)? Recommended: no, it reads its
   epic's specs and git state; keep a worktree.
2. Who creates supervisors: the bot on the user's request, or the user directly in the web client?
   Recommended: the bot, from the user's issue list, as today.
3. May a supervisor merge a PR, given that the bot never does? Recommended: yes, only with a
   user approval record the daemon checks.
4. Worker depth: a worker may not create sessions at all. Is a "worker of workers" ever wanted
   (the plan allows depth 4)? Recommended: no; depth beyond bot, supervisor, worker is dropped.
5. Branch for a role worktree: a never-pushed `bot/<name>` and `sup/<epic>-<n>`, or detached at the
   default branch? Recommended: named local branches, so `list_worktrees` and the sidebar show them.
6. Share the tree and question store with #2046 (Kubernetes agents with roles), or keep it
   separate? Recommended: share the model; keep the daemons' code paths separate.
7. Should an event for an idle or absent bot queue until its next start, or start it?
   Recommended: queue, and start only for an `escalated` or `asked` event.
8. Orca: do we study its source for the wake and retry behavior (this analysis stayed at docs
   level)? Recommended: only if a milestone needs it; the docs were enough for the role split.
9. Placement preference: keep a bot's tree on one daemon when possible, or spread for capacity?
   Recommended: prefer one daemon per tree (shared repo clone, cheaper events), spread only when
   the cap or memory gate says no.
10. Which daemon runs the bot itself: the one that holds the project, or any? Recommended: any
    healthy daemon that holds the repo, chosen by the scheduler, since the bot edits nothing.
11. Restart on another daemon needs pushed work. Should a worker be required to push on every
    commit (the supervised flow already pushes at gates)? Recommended: yes, as a runtime reminder
    at each checkpoint, and unpushed work is reported as at risk.
12. A project on several daemons: may the scheduler clone it on any daemon (cost, credentials)?
    Daemons are invisible to the user, so the user cannot declare them. Recommended: an operator
    (not the user) sets the allowed daemons per project; default is any daemon with credentials.
13. Weight of a bot or supervisor session in the cap: full unit, a fraction, or parked when idle?
    Recommended: fraction (one third) now, parked once events and the store exist.
14. Should the runtime fail a bot or supervisor whose role worktree gains tracked changes, or
    only report it? Recommended: report and refuse its next delegation until it is clean.
15. Does a project's opt-out of bots cover supervisors the bot already started there?
    Recommended: yes for new units, existing ones finish.
16. May a supervisor or worker ever be reassigned to another project? Recommended: no; a unit
    belongs to the project of its worktree for life.
17. State area: do the orchestrator store and the daemon copy both accept writes, or only the
    orchestrator? Recommended: write through the orchestrator link, daemon copy read-mostly.
18. How many revisions of `memory.md` and `decisions.md` does the store keep, and does the user
    edit them in the web client? Recommended: 20, editable by the user, like Orca's editable memory.
19. Git server for bot state: a bare repo on the orchestrator host with a push hook, or a hosted
    service (Gitea, GitHub)? Recommended: bare repo with smart HTTP and a fencing hook; a hosted
    service only when backup and access control need it.
20. Lease TTL and renewal: how long may a daemon hold a bot's lease without renewing, and who
    renews it? Recommended: 60 s TTL, renewed by the daemon's heartbeat, never by the bot.
21. Template update policy: may an update reach existing bots on its own? Recommended: never;
    the user approves a merge shown as a diff, per bot.
22. Warn mode: may a runtime rule run as "warn" for a release before it blocks? Recommended:
    yes, one setting per rule, default block after one release.
23. Operator override: may an operator pin a unit to a daemon for debugging, outside the user's
    UI? Recommended: yes, an admin-only setting that is logged; never exposed to bots or users.
24. Reservation timeout: how long may a reserved slot wait for the worktree and session to
    confirm before it is released? Recommended: 120 s, then retry on the next candidate.
