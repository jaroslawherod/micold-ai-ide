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
  federated start takes `--on <host>`. No automatic choice is documented.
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
| Bot (named agent, memory, triggers) | `orchestrator-bot` skill run by hand in the project root (`default`); ledger `.orchestrator/<bot>.md`; heartbeat via `/loop` | Daemon-owned bot record (role `bot`), registry (epic M2); the bot gets its own runtime-created worktree and one session; the user's only counterpart |
| Coordinator (starts workers, owns inbox) | `autopilot-supervisor` skill plus `scripts/autopilot/supervisor*.sh`, ledger `.autopilot/supervisor.md`, run in the project root | Role `supervisor`: one per epic, own worktree (child of the bot's) and one session; queue, cap and routing state in the daemon |
| Worker (one task, `worker_done` once) | `speckit-autopilot` session started with `/speckit-autopilot #<n> supervised`; reports `DONE <unit>:` by message | Role `worker`: runtime-set permissions; a typed `done` event, not a prompt convention |
| Run (inbox namespace) | none; worktree `parent` link (spec 1857) is the closest | A tree rooted at a bot; the parent chain is the namespace |
| Task and dispatch | issue plus ledger row (`queued N`, `running`, `done`) | Unit record in the daemon: issue, worktree, session, state; attempts counted |
| Message and inbox (`send`, `check`) | `send_session_input`, `send_parent_input`, `neighbourhood` (typed into the session's terminal) | Typed messages (question, answer, done, status) with ids, routed by the daemon; terminal typing only as delivery |
| Decision gate / `ask` | `Q <unit>:` text convention, `AskUserQuestion` in the bot session | Question records with a request id (epic M4); answer routes by id |
| Wakes, heartbeat, trigger events | `ScheduleWakeup` heartbeat and `supervisor-watch.sh` (polling stopgap) | Daemon events to the owning bot or supervisor (epic M7); heartbeat only as a 1 h+ fallback |
| Worktree per agent (`new-child`, nesting) | `create_worktree` with daemon-recorded `parent`; sessions may be many per worktree; bot and supervisor have none (they sit in `default`) | Every role has its own worktree and exactly one session, created and bound by the runtime; parent chain project, bot, supervisor, worker |
| Nested depth limit (4) | prompt text, "depth" block in the child prompt (epic M1 not built) | `orchestrator.max_depth`, refused by the daemon; depth and role reported by `neighbourhood` |
| Permission modes, who-can-ask | `CrossSessionAccess` setting, confirmations for delete/stop/interrupt; skill text for the rest | Per-role policy rows in `decide` (`crates/micold-core/src/mcp/policy.rs`) |
| Worktree cleanup (off by default) | skill "Cleanup of done units" (merged, `DONE received`, owned, clean) | Daemon cleanup action after the same four checks |
| Bot memory files | `.orchestrator/<bot>.md` ledger, never committed | Store tables for state; Markdown notes remain for judgment |
| Project (repo opened in the app) | A daemon's project (a repo path); MCP tools see only the caller's project; orchestrator `projects.rs` lists projects per daemon | A project is a **place of work**, not an owner: supervisors, workers and their worktrees live in a project; the bot sits above projects and holds an assignment (permission) for each |
| Host (local, SSH, Remote Orca Server, cloud VM) | Daemon (local, SSH, container, Kubernetes), registered with the orchestrator (`orchestrator_link`, `directory.rs`) | Same daemons; a daemon registry with capacity, health and repo presence |
| User picks "Run on" | User picks a daemon when creating a session in the web client; agents create on their own daemon | Orchestrator scheduler places the bot, supervisors and workers; no agent knows or names a daemon |
| Worktree bound to its host | Worktree lives on one daemon's disk; work orders (`work_orders.rs`) create a worktree on a named daemon | Affinity recorded: a worktree and its session belong to one daemon; a move is a new worktree from the branch |
| Host offline, agents keep running | Daemon offline keeps its rows marked unreachable (orchestrator list) | Health state drives restart or hold; restart on another daemon only from pushed state |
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
- A **bot or supervisor** is cheap to move (its state is the store, not the disk) once its ledger
  moves into the store (epic M5); until then it is bound like a worker.
- No live migration of a running session. Orca documents none either (unverified).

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
- **A ledger across projects.** Unit state lives in the orchestrator store keyed by bot, project
  and unit, not in a file per project. The bot's `.orchestrator/<bot>.md` table gains a project
  column today (an interim) and is replaced by the store (epic M5). The bot's worktree holds only
  an export and scratch.
- **Where the bot's own worktree lives.** Options: (a) a **home project** chosen at creation, one
  of its assigned projects, so the worktree has a repo to be a checkout of; (b) a **dedicated
  orchestrator repo** (an empty or docs-only repository the user creates for bots), owned by no
  product project. Recommended (b) when the user has one, else (a); open question 1. In both, the
  home is a hosting detail: the bot's authority comes from its assignments, not from its home.
- **Test (replaces the M3 test).** Two projects on different daemons; a bot with both assigned
  creates a supervisor in each; a question from a worker in each reaches the user tagged with its
  project; an answer returns to the asking session only; a third, unassigned project is refused.
  M3 moves after the placement milestones below, because it needs them.

## Role worktrees: bot, supervisor and worker

User correction: **each** of the bot, the supervisor and the worker gets its own worktree with one
session. The runtime creates and binds the worktree when it creates the role; no agent calls
`create_worktree` for itself or for its own role.

| | Bot worktree | Supervisor worktree | Worker worktree |
|---|---|---|---|
| Holds | bot ledger and state notes (today `.orchestrator/<bot>.md`), the unit table export, no product edits | supervisor ledger (today `.autopilot/supervisor.md`), route table, scratch, no product edits | the task's code, spec files, its autopilot ledger |
| Writes product code | never | never | yes, in its branch |
| Branch | `bot/<name>`, from the default branch; never has commits, never pushed (**proposal**) | `sup/<epic>-<n>` likewise | `<type>/<issue>_<slug>` as today |
| Parent link | none (the bot is the top of the tree); lives in its home project | the bot's worktree | the supervisor's worktree |
| Project | its home project or orchestrator repo (see *Cross-project work*) | the project of its epic, which may differ from the bot's home | the project of its task, same as its supervisor's |
| Created | with the bot record, on the daemon the scheduler chooses | when the bot starts a supervisor | when the supervisor starts a unit |
| Cleaned | when the bot is retired by the user, after its children are cleaned | when its epic is `done` and every worker is cleaned | after the four cleanup checks |

Notes:

- **Why a worktree at all for a role with no product edits.** It gives the session a scoped
  directory for ledgers and scratch, a `parent` link the daemon already understands (spec 1857),
  scope by parent, siblings and children, and one uniform rule: one session, one worktree.
  The alternative (a state-only session with no worktree) breaks that rule; open question 1.
- **Enforcement of "no product edits".** The daemon cannot sandbox a terminal's file writes today,
  so the policy rows cover the MCP tools (a bot cannot create a worker in itself, cannot open
  PRs). The file rule is enforced by a git check: the role's branch must stay equal to its base
  plus ignored files (ledgers are gitignored, as today), checked at each event; a dirty tracked file
  is reported (**proposal**; a real filesystem lock is out of scope).
- **State is not in the worktree long term.** Ledgers move to the store (epic M5); the worktree then
  holds scratch only, so losing it costs nothing and a bot or supervisor can be recreated on any
  daemon (see *Affinity, move and restart*).
- **Cleanup** uses the same four checks as a worker where they apply (owned, clean, handed off);
  "merged PR" does not apply, so a role worktree is cleaned on retire or epic done.
- The constitution III limit (a root session may not delete or rename worktrees) disappears for
  the bot: the runtime, not the session, creates and deletes.

### Cost of one worktree per role on a 6 GiB host

All figures are **estimates**, from this repo (9,052 tracked files, about 269 MB working tree
measured for one checkout; `.git` metadata for a worktree about 1 MB), not measurements of a
running tree.

- **Disk.** A fresh worktree is about 270 MB before any build. Bot plus supervisor plus 3 workers is
  5 checkouts, about 1.4 GB, plus the shared object store. Builds go to the shared target dir
  (`docs/development/shared-build.md`), which is the large cost and is unchanged by role
  worktrees. A bot or supervisor never builds, so its extra cost is the 270 MB checkout only.
  Sparse checkout of a role worktree (docs and scripts only) would cut it; not needed first.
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
| 22 | OB (Ledger) | Write the ledger before each effect | Store write-ahead in the unit record | bot, supervisor |
| 23 | OB (Heartbeat) | Report in one short block, notify only on dead, asking, finished | Daemon notifications from events (existing attention path) | bot |
| 24 | AS (Restart) | A restarted supervisor re-reads state, never rebuilds the queue | Store-backed state; no file ledger to reread | supervisor |
| 25 | OB (Inputs and limits) | Projects other than this one are unreachable (today); the prompt lists assigned projects | Orchestrator: bot assignments per project (permission) and placement; supervisors and workers get one project, no daemon | bot |
| 26 | OB, AS (Delegate) | Run from the project root (`default`), start each child on this daemon | Runtime creates each role's own worktree on the daemon the scheduler chose; the agent starts a unit, not a place | bot, supervisor |

Stays in the skills: how to split a goal into units, judging which questions the evidence answers,
the wording of reports and the escalation banner.

## Runtime responsibilities per role

Common to all roles: each session has a role and depth recorded at creation; the daemon injects a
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
- Runtime does: registry of bots and projects, user-facing question inbox, notifications, summary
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
| Bot above projects (user requirement) | **Change** | The plan says a bot has "assigned projects" and a project can be assigned to several bots: kept as assignment, but the bot is top-level and owned by no project; the bot's own worktree needs a home (open question 1) |
| Placement (user requirement) | **Added** | Not in the plan: daemon registry with capacity and health, scheduler, affinity, restart on another daemon |
| M4 question inbox | **Stays**, extend | Add typed messages for `done` and `status`, not only questions; request ids as planned |
| M5 recovery | **Change** | Moves ahead of the registry for the restart ladder and cleanup; uses M7 events |
| M6 policy | **Change**: split | Per-role action policy moves into M1; budgets and audit stay as M6 |
| M7 events | **Stays**, higher priority | It removes the heartbeat and the bot's polling; the daemon already has session lifecycle signals |
| Order (M1, M4, then M7) | **Change** | New order below: roles and binding first, then gate and queue, events, cleanup, question inbox |
| Open question 1 (bot in `default` or own worktree) | **Open**, tied to the one-worktree rule | See open questions |
| Open question 3 (overlap with #2046) | **Open** | The roles analysis reinforces sharing the tree and question model |
| Open question 5 (event to an idle bot) | **Stays open** | Proposed answer: queue and start the session |
| Not in the plan | **Added** | Start gate and queue in the daemon, cleanup, reset, supervisor role, role preambles, merge approval record |
| Bot as a project-root session (plan open question 1) | **Change** | Answered by the user: every role has its own worktree and one session, created by the runtime |
| Dropped | none | Nothing in the plan conflicts; the `lead` name is replaced by `supervisor` |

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
    another project than its bot's home reports the right parent.
12. **Daemon registry facts.** Each daemon reports memory, live sessions, load and the repos it
    holds; the orchestrator stores them with health. Test: link test with two fake daemons.
13. **Placement scheduler.** Pure core function (eligible, healthy, under cap, least loaded) and a
    write-ahead placement record; `create_session` and worktree creation by a bot, supervisor or
    worker go through it; the global queue uses it. Test: table tests; refusal reason.
14. **Restart on another daemon.** Daemon lost: new attempt from the pushed branch on another
    daemon, old worktree reported as orphan. Test: kind e2e that drops a daemon mid-unit.
15. **Role preambles and skill shrink.** Inject the preamble per role; cut the skills to the
    judgment parts (rules 1 to 26 above removed from them). Test: skill length and a manual
    run on the kind stack.
16. **Bot and supervisor registry and question inbox.** Epic M2 and M4 re-scoped to the role
    model, with approval records for merges. Test: store tests and web e2e.

Cross-project tools (epic M3), budgets and audit (epic M6) follow unchanged.

## Open questions

1. Answered by the user: the bot has its own worktree. Open: in which project (a home project of
   its assignments, or a dedicated orchestrator repo)? Recommended: a dedicated repo when the user
   has one, else a home project chosen at creation. Also: may the runtime skip the
   checkout for bot and supervisor (state-only sessions) to save 270 MB each? Recommended: no,
   keep one rule; revisit with a sparse checkout if disk matters.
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
12. A project on several daemons: does the user declare which daemons may hold it, or may the
    scheduler clone it anywhere (cost, credentials)? Recommended: user declares the allowed
    daemons per project.
13. Weight of a bot or supervisor session in the cap: full unit, a fraction, or parked when idle?
    Recommended: fraction (one third) now, parked once events and the store exist.
14. Should the runtime fail a bot or supervisor whose role worktree gains tracked changes, or
    only report it? Recommended: report and refuse its next delegation until it is clean.
15. Does a project's opt-out of bots cover supervisors the bot already started there?
    Recommended: yes for new units, existing ones finish.
16. May a supervisor or worker ever be reassigned to another project? Recommended: no; a unit
    belongs to the project of its worktree for life.
