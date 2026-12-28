# Orchestrator roles: Orca analysis and adaptation

> The script-based coordinator this page names (skills, scripts, `.orchestrator/` ledgers) was removed in #3021; Micold's own coordinator replaces it.

Issue #2404, epic #2286. Analysis only: no spec, plan or code yet. Revision 2 (see *Changelog*):
it applies the user's four decisions of 2026-12-12 (comment on #2404) and adds a study of Orca's
source. Facts about Orca come from its public docs and, where marked **source**, from its code;
anything neither showed is marked **unverified**.

Review comments on this document now go on the pull request. Every decision, with the user's
words verbatim, is logged in [orchestrator-roles-decisions.md](orchestrator-roles-decisions.md).

**Naming.** micold has two roles: **coordinator** and **worker**. The coordinator is what earlier
drafts and the issue body call the "bot" (top level, the only role that talks to the user, and
the only role created by the user, from a template). The
`coordinator` skill keeps its name as the *current implementation name* of the coordinator
skill; it is renamed when the skill is rewritten (M20). Orca has its own "coordinator"
and its own "Orca bots"; in this document **Orca coordinator** and **Orca bot** always name
Orca's, and an unqualified "coordinator" is micold's. **"Bot" stays the name the user sees**,
as in Orca; "coordinator" is the role in the runtime and in this document.

## Answer next

**No open questions are left.** The questions from the Orca source study and the questions of the
plan (PR #2411) were answered by the user (decisions 27 to 35, relayed by the parent) and are one
list in *Open questions*. The stall threshold is 10 minutes, not the 15 proposed earlier.

The spec and plan for #2404 follow once the user approves this analysis; the epic plan
(`specs/2286-coordinator/plan.md`) is updated in a separate unit.

## Which Orca

Several projects share the name. This document means **Orca by Stably**
([github.com/stablyai/orca](https://github.com/stablyai/orca), MIT, docs at
[orca.dev/docs](https://orca.dev/docs/cli/overview)): a desktop app that runs coding agents, each in
its own git worktree, with "Orca Bots" and a CLI orchestration layer. `orca-cli/orca` (a Go MCP
server with SQLite run state) is a different tool and is not analyzed. The first revision was
docs-only. This revision also read part of Orca's source (commit `a8482fa55f72`, 2026-12-12, shallow
clone in a scratch directory outside this repo; nothing was built or run). The source was read by
header comments and targeted excerpts, **not file by file**: see *Orca source study* for what was
and was not verified. Orca's orchestration feature is marked experimental in its docs.

## How Orca works (from its docs)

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
  worktree" rule is **not stated** in the docs, and the source read found none in the worker
  launch code (unverified either way).

### Orchestration (Orca coordinator and workers)

Source: [orchestration CLI](https://orca.dev/docs/cli/orchestration).

- **Run**: a durable namespace and home inbox. It does not schedule or place workers.
- **Task**: a spec with dependencies and a status of `pending`, `ready`, `dispatched`, `completed`,
  `failed` or `blocked`.
- **Dispatch**: one attempt of a task on a terminal; it holds the lifecycle authority for
  `worker_done`. States: settled, ended, destroyed. A `lost` stop reason is ambiguous, so the docs
  say to inspect the worker before retrying.
- **Message**: inbox mail of type `status`, `dispatch`, `worker_done`, `escalation`, `question` or
  `heartbeat`. Agents read mail with `check`; Orca "never types your words into a terminal agent's
  input" (the source shows it types a *pointer*; see the study).
- **Decision gate**: an Orca-coordinator-owned question that blocks a task until resolved. The
  first answer wins; a conflicting one fails with `answer_conflict`.
- **Roles**: only *coordinator* and *worker*. The Orca coordinator owns the Run inbox, starts
  workers, acts on wakes, resolves gates and, if the user enables it, approves permission prompts.
  A worker runs in a dispatched terminal, must send `worker_done` exactly once with an outcome, and
  uses `ask` instead of local prompts.
- **Worktree binding**: `worker-start --worktree current | new-child | new-top-level`. A worker may
  reuse the coordinator's worktree, so binding is a choice, not a rule.
- **Limits**: nested worker depth defaults to 4; `task-update --note` is capped at 500 characters.
- **Runtime owns**: task and dispatch state, mail delivery and wakes, gate resolution, permission
  handling, persistence of ended-worker records. **Prompt owns**: a preamble delivered to each
  worker that explains how to report to the coordinator.

### Orca bots

Source: [bots](https://orca.dev/docs/bots), [bots security](https://orca.dev/docs/bots/security).

- An Orca bot is a named agent with a purpose, memory and automations, kept in a folder on one
  computer and run on the user's own Claude Code or Codex. Memory is plain Markdown (`MEMORY.md`;
  `SOUL.md` says who the bot is: source, `src/main/bots/bot-home.ts`).
- Triggers: chat, Slack, Linear, GitHub, schedules (hourly to RRULE), webhooks, and a read-only
  "Look around" pass. Requests from Slack, GitHub and Linear wait up to a day for the computer.
- Each job or external conversation can get its own chat. For code changes the bot hands work to a
  worker: a Claude Code or Codex session in a new worktree. Workers appear under the bot, and their
  PRs return to it.
- **State** (docs): a bot "lives in a folder on one computer"; `MEMORY.md` is its memory, tidied
  nightly with review and Undo restore; chats stay in Orca; turning bots off keeps folders, memory
  and chats; local chats survive an Orca restart on macOS and Linux. Backup, version history,
  ownership and moving a bot's folder to another computer are **not documented**. The source adds
  where the memory *history* lives (see the study).
- **Templates**: a bot starts from "one of 24 templates, or describe the job in plain words"
  ([bots overview](https://orca.dev/bots)); template schedules start turned off. The source shows
  what a template is (see the study).
- The bot talks to the user through chat and a "Needs you" list on the bot's Home.
- Permission modes: Ask for approval, Accept edits, Approve for me, Full access. Default is Full
  access.
- **Enforced by Orca**: who may ask (checked in Orca Cloud), read-only "Look around", no tools in
  the nightly memory pass, no automatic bot creation. **Only told to the model**: approve or merge
  PRs only when asked, draft mail instead of sending, treat outside content as data. The docs
  state plainly that a model "can't be forced" to follow these.

### Projects and hosts

Source: [ways to run](https://orca.dev/docs/ways-to-run), [worktrees](https://orca.dev/docs/model/worktrees).

- **Project.** A repo the user opens; worktrees hang under it. Cloud-VM recipes (`orca.yaml`) live
  in the repo. A separate multi-repo project page exists and was not read (unverified).
- **Hosts.** Four places a worktree can run: the local machine; an SSH target; a Remote Orca
  Server (it "owns projects, worktrees, terminals and agent processes"; clients are UI only); a
  per-worktree cloud VM that "dies with the worktree". Modes can be mixed in one install.
- **Who places.** The **user** picks the host ("Run on"; CLI `--on <host>`). Source confirms:
  without `--on` a worker start "never picks a server" (see the study). Hosts are **exposed**.
- **Affinity.** A worktree is bound to the host it was created on; session state lives there.
- **Failure.** SSH and server agents keep running when the laptop disconnects and the client
  reattaches. A host unreachable for good, and any move or restart on another host, are **not
  documented** (unverified).
- **Scheduler.** None documented: no queue, load balancing or capacity model for hosts. Orca does
  not sell managed hosting; all compute is the user's.

Consequence: Orca gives us the vocabulary (project, host, worktree-bound-to-host) but no placement
design to copy. The scheduler below is micold's own.

### Message and event flow

- Triggers and notifications: PR opened, check failed, webhook, schedule, "agent needs you".
  Failing checks and PR review comments can be sent back to an agent.
- The docs mention wakes and "15-second `check` heartbeats". The source shows what these are (see
  the study): the 15 s figure is a keepalive of a blocking `check`, not a coordinator poll.
- Documented limits: nested depth 4. The source adds a concurrency cap and a retry limit.

### What Orca leaves to prompts

The worker preamble (how to report), the bot's purpose and memory, and the merge/approval etiquette
above. Task state, mail, gates, wakes, retries and depth are runtime.

## Orca source study

Repository `stablyai/orca` at `a8482fa55f72`. Paths are relative to the repo root. "Read" means the
header comments and the cited lines were read; **no file was read in full, nothing was run, and no
test was read**, so each row is evidence for the pattern named, not a proof of every edge case.

### Cross-agent communication

| Path | What it shows |
|---|---|
| `src/main/runtime/orchestration/db/` (`orchestration-db-file.ts`, `dispatch-row-writer.ts`, `messages/`, `decision-gates/`, `coordinator-runs/`) | All orchestration state is one SQLite database (`orchestration.sqlite`, per `workspaces/cleanup/workspace-cleanup-bot-orchestration-queries.ts`): runs, tasks, dispatches, messages, gates. Mail is **durable rows**, not terminal text. |
| `src/main/runtime/orchestration/mailbox/terminal-pointer/mailbox-pointer-delivery.ts`, `mailbox-pointer-state.ts` | The runtime types a short **pointer** into the agent's composer, never the message body. Comments: mail "remains available to explicit check or the terminal's next input edge"; a refusal "parks for recheck instead of dropping mail"; the Enter is deferred until the agent is idle. Delivery is a flight with staged message ids that survives retries. |
| `.../mailbox/routing/mailbox-owner.ts` | An agent that is `idle` or `working` takes typed input; other states hold mail. Mail is keyed by the terminal's PTY, not the window pane. |
| `.../mailbox/senders/` and `.../mailbox/questions/question-reconciler.ts` | Questions (`ask`) and answers are routed by owner records. The reconciler header: it "runs on every edge that can change" a question's state, "**no timers**: each edge decides with fresh facts". |
| `.../coordinator/coordinator.ts` (`processMessages`) | The coordinator loop reads unread mail and switches on type: `worker_done` to lifecycle reconciliation, `escalation` to the retry logic, `decision_gate` opens a gate, `status` is logged, and `dispatch`, `heartbeat`, `handoff`, `merge_ready`, `question` are no-ops there. So `heartbeat` is a mail type, not a liveness mechanism. |
| `.../coordinator/decision-gates/coordinator-decision-gates.ts` | A gate needs `taskId`, `dispatchId`, `question`; created with a requester `{handle, paneKey, dispatchId}`; gate creation is refused with `consumer_fenced`, `task_not_startable` or `lifecycle_not_found`. A fencing concept exists in the mailbox. |
| `.../coordinator/escalation/coordinator-escalation-triage.ts` | An escalation is accepted only if the sender **owns the exact Dispatch** (`isDispatchMessageSender`); a forged or stale sender is rejected. Sender authority is checked in the runtime. |
| `src/cli/orchestration/messages/check-keepalive.ts` | `DEFAULT_KEEPALIVE_INTERVAL_MS = 15_000`, emits `_heartbeat: true`: the "15-second heartbeat" of the docs is a keepalive of a waiting `check` call. |
| `src/cli/orchestration/recovery/mutation-request.ts`, `.../db/mutation-receipts/` | Mutating CLI calls carry a request id and the runtime keeps **receipts**, so a retried call is replayed, not repeated (`MAX_RETRY_DELAY_MS = 15_000`). The receipt store was read by file name and header only. |

### Wake and retry behaviour

| Path | What it shows |
|---|---|
| `.../mailbox/routing/mail-wake-obligation.ts`, `mail-wake-attempts.ts` | A sleeping agent's pane is woken for mail. The obligation (`manual`, `automatic`, `retained`) and the attempt (pty, incarnation, launch token) are **database rows**, loaded at startup; a claim that never got a process is settled. A wake counts as confirmed only when the agent's own hook reports on the launched process (`confirmsMailWake`). |
| `.../mailbox/routing/slept-mailbox-wake.ts` | "Only an untried automatic obligation starts a wake; a retained attempt or failure **waits for an availability edge**." No retry timer: a failed wake is retried when the host or pane becomes available. |
| `.../mailbox/structured-mail/structured-mail-start-retry.ts` | "Bounded exponential backoff for transient start/transport rejections (0 steady-idle wakeups once settled or capped)": a retry budget per mailbox, reset on acceptance. |
| `.../coordinator/coordinator.ts` | The Orca coordinator is a loop with `pollIntervalMs = 2000`, `maxConcurrent = 4` (a **count**, not memory), phases decompose, dispatch, monitor, merge. A tick: process mail, process escalations, re-block tasks with open gates, dispatch ready tasks, check convergence. The run fails if any task failed or the run was stopped. Task decomposition is *not implemented* (tasks must be created first). |
| `.../coordinator/escalation/coordinator-escalation-triage.ts` | **Circuit breaker**: `failDispatch` counts failures per task; below the threshold (3, per the log line `failure N/3`) the task is requeued, at the threshold it is `circuit_broken` and the task fails. |
| `.../coordinator/dispatch/coordinator-task-dispatch.ts` | A **stale-base check** refuses a dispatch before it consumes circuit-breaker budget. A failed terminal census "cannot authorize creating another worker". A worker whose turn start was never observed is not requeued ("must not revoke worker_done authority", issue 16095). |
| `.../workers/lifecycle/worker-done-resend.ts` | A `worker_done` can be resent with the open Dispatch's ids; the resend must name its own ids. |
| `.../workers/restart-resume/terminal-worker-restart-resume.ts` | A worker whose terminal a reboot or daemon crash took **keeps its Dispatch**; its agent resumes once in its own conversation (under "Resume work on restart") and only a failed or dismissed resume reaches the coordinator as a lost-worker alert. Comment: a second terminal would run it twice. |

### Depth, limits and permissions

| Path | What it shows |
|---|---|
| `src/shared/orchestration/workers/nested-worker-depth.ts`, `.../db/dispatch-depth.ts` | Depth is computed from the creator's live Dispatch rows (root coordinator is 0); default max 4; the setting is "only the desktop app may write it (`PAIRED_DESKTOP_ONLY_HOST_SETTING_KEYS`), so workers cannot raise their cap". The refusal text names the next step so a refused worker does not loop. This is the same shape as micold's runtime-owned depth. |
| `src/shared/orchestration/orchestration-dispatch-refusal-contract.ts`, `.../addressing/orchestration-admission.ts` | Refusals are typed contracts with codes (admission, caller identity). Not read beyond headers. |

### Hosts and placement

| Path | What it shows |
|---|---|
| `src/cli/specs/orchestration-worker-specs.ts` | `worker-start ... [--on <saved-environment>]`; "Without --on a start never picks a server: it runs on the Orca this command reaches"; `--on` "selects only the worker server; the Run ... remain on the current Orca server". Confirms exposed, user-chosen hosts and no automatic placement. |
| `.../federation/cross-machine-child-parent.ts`, `.../federation/remote-owned/` | With `--on`, the server's new worktree nests under the coordinator's workspace on the local machine: the parent link spans machines via a verified ref. Records are owned by the remote and forwarded (`remote-forward-caller.ts`). Only headers read. |
| `src/main/workspaces/cleanup/workspace-cleanup-bot-orchestration-queries.ts` | Worktree cleanup consults `orchestration.sqlite` for dispatches that **hold** a worktree before it is removed. Cleanup respects live work in the runtime, not a prompt. |

### Bots, state and templates

| Path | What it shows |
|---|---|
| `src/main/bots/bot-home.ts` | An Orca bot's home is a folder: `SOUL.md` (who), `MEMORY.md` (one line per fact), `memory/` (details), plus files that point its agent at them. No git use found in this file (searched this file only). |
| `src/main/bots/bot-memory-history.ts` | Memory history is **one file per bot in Orca's data folder, outside the bot's home**, "so the bot's own tools can't rewrite the record of what it changed"; secret-like text is redacted (`redactSecretLike`); history is bounded (`BOT_MEMORY_HISTORY_DAYS`). A pattern to copy: the audit trail sits outside the agent's reach. |
| `src/shared/bots/bot-templates.ts`, `src/shared/bots/bot-template-catalog/*.ts`, `src/main/bots/bot-template-skills/*.ts`, `src/main/bots/bot-template-skill-text.ts` | A template is **data compiled into the app**: name, skills (text), schedules, first-chat steps, connectors, event suggestions. It is not fetched from a repository. |
| `src/main/bots/bot-template-create.ts` | Creating from a template builds a package once (skill files, schedules turned off, a setup note) and applies it with `applyBotPackage`; a template the host lacks (a newer client's catalog) makes the bot from its seed alone. No update path for existing bots was found (not searched exhaustively). Orca *copies in*, which is what decision 3 rules out for micold. |
| `skills/orchestration/SKILL.md` | The shipped skill is a **stub**: it tells the agent to run `ORCA skills get orchestration`, which prints the guide **version-matched to the running binary**; conditional references load on demand. The runtime serves the instructions that match its own behaviour. |

### Not verified

Whether any host or session cap is memory-based (only `maxConcurrent` counts were found); whether
a "one session per worktree" rule exists elsewhere; how an Orca bot moves between computers; what
the mutation receipts store exactly; how federation behaves when a remote host is lost for good; the
full CLI help of `check`/wakes for coordinators beyond the files above. The Orca coordinator class
is started from `src/main/runtime/rpc/methods/orchestration/gates/gates.ts`; how often users run it
versus driving `worker-start` by hand was not determined.

### What the source changes

- **Verdicts changed:** runtime cap and retry limit exist in Orca (a count of 4 and a 3-failure
  circuit breaker), so "Orca documents no cap or retry" was too strong; micold's design still adds
  a **memory-derived** gate, a start queue by touched files and cleanup after merge (not found in
  Orca). Delivery: Orca does type into terminals, but only a pointer, with the body durable; that
  is a better shape than micold's `send_session_input` text. Templates: Orca's are compiled-in and
  applied once, not a referenced repository.
- **Patterns to adopt:** durable mail plus pointer delivery; edge-triggered wake and reconcile
  (no timers); bounded backoff and a circuit breaker with the stale-base check outside the budget;
  request-id receipts for idempotent mutations; an audit trail outside the agent's reach; a
  version-matched guide served by the runtime instead of pasted prompt text.

## Mapping table

| Orca concept | micold today | Target |
|---|---|---|
| Orca bot (named agent, memory, triggers) | `coordinator` skill run by hand in the project root (`default`); ledger `.orchestrator/<bot>.md`; heartbeat via `/loop` | Role `coordinator`: a daemon-owned record (registry, epic M2); runtime-created state area bound to its one session (not a project checkout); the user's only counterpart |
| Orca coordinator (starts workers, owns inbox) | `autopilot-supervisor` skill plus `scripts/autopilot/supervisor*.sh`, ledger `.autopilot/supervisor.md` | Not a role. Its duties are an **epic runtime object** (queue, cap, memory gate, restarts, cleanup, ledger) plus the coordinator's judgment; the skill is retired when the runtime has them |
| Worker (one task, `worker_done` once) | `speckit-autopilot` session started with `/speckit-autopilot #<n> supervised`; reports `DONE <unit>:` by message | Role `worker`: runtime-set permissions; a typed `done` event, not a prompt convention |
| Run (inbox namespace) | none; worktree `parent` link (spec 1857) is the closest | An **epic** record owned by a coordinator; the parent chain coordinator, worker is the namespace |
| Task and dispatch | issue plus ledger row (`queued N`, `running`, `done`) | Unit record under an epic: issue, worktree, session, state; attempts counted (circuit breaker, source) |
| Message and inbox (`send`, `check`) | `send_session_input`, `send_parent_input`, `neighbourhood` (typed into the session's terminal) | Durable typed messages (question, answer, done, status) with ids, routed by the daemon; terminal gets a **pointer**, delivered when idle (source) |
| Decision gate / `ask` | `Q <unit>:` text convention, `AskUserQuestion` in the bot session | Question records with a request id (epic M4); first answer wins, conflict refused |
| Wakes, heartbeat, trigger events | `ScheduleWakeup` heartbeat and `supervisor-watch.sh` (polling stopgap) | Edge-triggered daemon events to the owning coordinator (epic M7; Orca reconciles on edges with no timers, source); heartbeat only as a 1 h+ fallback |
| Start retry and circuit breaker (source) | "restart once, then escalate" in skill text | Bounded backoff, 3 failed attempts then the unit fails and escalates; stale-base refusal is not an attempt |
| Idempotent mutation receipts (source) | none | Request ids on create, start, delete and merge; a retry replays |
| Worktree per agent (`new-child`, nesting) | `create_worktree` with daemon-recorded `parent`; sessions may be many per worktree; the bot sits in `default` | Every role has its own place and exactly one session, created and bound by the runtime: coordinator state area, worker worktree; parent chain coordinator, worker |
| Nested depth limit (4) | prompt text, "depth" block in the child prompt (epic M1 not built) | Role decides: a worker is a leaf (depth 1), refused by the daemon; setting not writable by agents (source) |
| Permission modes, who-can-ask | `CrossSessionAccess` setting, confirmations for delete/stop/interrupt; skill text for the rest | Per-role policy rows in `decide` (`crates/micold-core/src/platform/mcp/policy.rs`) |
| Worktree cleanup (off by default; checks db holds, source) | skill "Cleanup of done units" (merged, `DONE received`, owned, clean) | Daemon cleanup after the same four checks, read from the unit store |
| Orca bot memory files (`MEMORY.md`, history outside the bot's home, source) | `.orchestrator/<bot>.md` ledger, never committed | Coordinator state repo; history on the git server, outside the coordinator's write reach; Markdown notes remain for judgment |
| Project (repo opened in the app) | A daemon's project (a repo path); MCP tools see only the caller's project; orchestrator `projects.rs` lists projects per daemon | A project is a **place of work**, not an owner: workers and their worktrees live in a project; the coordinator sits above projects and holds an assignment (permission) for each |
| Host (local, SSH, Remote Orca Server, cloud VM) | Daemon (local, SSH, container, Kubernetes), registered with the orchestrator (`orchestrator_link`, `directory.rs`) | Same daemons; a daemon registry with capacity, health and repo presence |
| User picks "Run on" / `--on` (source) | User picks a daemon when creating a session in the web client; agents create on their own daemon | Orchestrator selects the daemon when a coordinator or worker is created, then starts it there; daemons are internal and transparent |
| Worktree bound to its host | Worktree lives on one daemon's disk; work orders (`work_orders.rs`) create a worktree on a named daemon | Affinity recorded: a worktree and its session belong to one daemon; a move is a new worktree from the branch |
| Host offline, agents keep running; restart-resume of a cut worker (source) | Daemon offline keeps its rows marked unreachable (orchestrator list) | Health state drives restart or hold; a unit keeps its record across a restart and resumes once; another daemon only from pushed state |
| Orca bot folder (on one computer) | `.orchestrator/<bot>.md` ledger on the daemon that runs the bot, never committed | Coordinator state repo in git, pushed to an internal git server; a lease and epoch make one daemon the writer; resume anywhere by cloning |
| Bot templates (compiled-in catalog, applied once, source) | none; the skill text is the template | A **reference to an external template repository**, read-only for micold: the runtime resolves it, pins the commit, reads it and **copies its files once** into the new coordinator's state repo at creation; later template changes never reach existing coordinators (no merge, no update flow) |
| Version-matched guide served by the binary (source) | Skill text pasted into prompts and child prompts | The runtime serves the role preamble and the template files it read; skills shrink to judgment |
| Audit trail (chat history, run logs) | `.mcp` audit log; orchestrator audit table (spec 1734) | Delegation and answer entries (epic M6) |

## What micold has today

- **Parent link and scope** (spec 1857, 1945): a worktree records its creator as `parent`. A
  non-`default` session sees only its parent, siblings and children. `neighbourhood` and
  `send_parent_input` exist; `default` sees everything. No nesting limit applies.
- **Policy** (`crates/micold-core/src/platform/mcp/policy.rs`): `decide` is pure and has rows for the
  cross-session option and for confirmations (`delete_worktree`, `stop_session`,
  `interrupt_session`, `delete_session`). It has **no per-role rows**: it knows the caller's
  project, location and provider, not a role.
- **A session has one `SessionLocation`** (`Default` or a worktree), but nothing stops several
  sessions in one worktree, and the bot in `default` is not bound to a worktree at all.
- **Everything else is prompt and shell**: the cap (`supervisor.sh cap`, memory-derived), the gate,
  the queue, the question route table, recovery classification, ownership checks
  (`runs-of-parent.sh`), context reset, cleanup and the heartbeat. Two skills (`coordinator`
  and `autopilot-supervisor`) overlap on these; the revised design removes the second layer.
- **Orchestrator** (`crates/micold-orchestrator/src/`) already has a store, authz with
  roles for users (owner, operator, viewer; spec 1734) and a feed; it has no coordinator, epic,
  unit or question tables.

## What to adapt, and how

1. **Keep Orca's split: durable state in the runtime, behavior guidance in a short preamble.**
   Orca's own security page shows the failure mode of the alternative: prompt-only rules are not
   enforced. micold's lessons say the same (OOM restarts, a bot editing files).
2. **Two roles, like Orca: coordinator and worker.** The mechanical duties of the former
   supervisor (queue, cap, gate, restarts, cleanup, ledger) belong to the **epic**, a runtime
   object. Judgment stays with the coordinator. This matches Orca, where the runtime owns state
   and the coordinator loop is mostly mechanical (source). **"Bot" stays the name users see**, as
   in Orca; "coordinator" is its role in the runtime.
3. **Bind a session to exactly one worktree.** Orca allows `--worktree current`; micold forbids it.
   The binding is stored at session creation and checked on every tool call.
4. **Durable typed messages, pointer delivery.** Keep terminal input as the delivery path, but
   store the message as a daemon record (id, kind, from, to) and type only a pointer when the
   agent is idle (source), so a resumed or cleared session still gets its answer.
5. **Adopt `worker_done` exactly once** as a daemon-side `done` that closes the unit, starts the
   cleanup checks and frees the slot.
6. **Adopt gates with a single winner** (first answer kept, conflicts refused).
7. **Adopt from the source**: edge-triggered events with no timers, bounded backoff plus a
   circuit breaker, request-id receipts, an audit trail outside the agent's reach.
8. **Do not adopt**: Orca's Full-access default, its cloud trigger relay, bot-per-computer
   residence, `--worktree current`, user-picked hosts, and compiled-in templates (micold reads an
   external repository and copies from it once, decision 3). Triggers from Slack or GitHub are out of scope for #2286.
9. **Keep in prompts** only what needs judgment: splitting an epic into units, ordering PRs,
   deciding whether a question needs the user (never answer scope, cost, credentials, security),
   whether a review is enough, what to report.

## Projects, daemons and placement

Hierarchy (user requirement, latest): the **coordinator is the top-level entity** and is not owned
by a project. It creates **workers in different projects**; each gets its own worktree, in the
project it works on, and exactly one session. The projects a coordinator may act in are its
**assignment** (a permission), not its parent. Tree: coordinator, then worker, then worktree and
session; a worker has a project, the coordinator has none.

**Placement is a runtime decision.** The orchestrator assigns the coordinator and every worker to
a daemon. The agent never chooses, names or learns its daemon: tools take no daemon argument, and
`whoami` and `neighbourhood` do not report one beyond what scope needs.

**Target topology (user decision).** Build the simplest version first, but design for
distribution. The end target is **one daemon pod per coordinator and per worker instance**, all
communicating in an event-driven way **through the orchestrator**: no direct pod-to-pod channel.
Consequences for the milestones: every message and event is an orchestrator record (M6
and M7); no role may assume a shared disk or a shared daemon; the "same daemon" preferences below
are early shortcuts, not rules.

### What the daemon registry needs

- Per daemon: id, online state and last heartbeat, memory limit and use (the cgroup figures
  `supervisor.sh cap` reads today), count of live sessions, load, and a capacity cap derived from
  them (rules 2 and 3 below).
- Per project and daemon: whether the daemon holds the repo (a clone), at which path, and the
  branches it has. A project may live on several daemons; a daemon may hold several projects.
- A project may be cloned on **any** daemon. The orchestrator owns the credentials and hands them
  to a daemon when it creates a worktree there; there is no operator allow-list of daemons per
  project. A project may opt out of coordinators (epic M3; decision 24).
- The orchestrator already keeps a registry and drops or marks offline daemons (spec 2061,
  `orchestrator/directory.rs`) and sends work orders that create a worktree or clone by URL on a
  named daemon (`work_orders.rs`, spec 2126). Capacity, health scoring and repo presence are not
  there.

### What the scheduler needs

- **Inputs:** unit (project, role, issue), registry facts above, current placements, the queue.
- **Rule order:** daemons that hold or may clone the repo; healthy; under cap and above the memory
  threshold; then least loaded. A tie breaks on the coordinator's own daemon to keep a tree
  together (an early shortcut for the single-daemon start, not a rule, since the target is one pod
  per instance; see *Target topology*).
- **Output:** a placement written before the effect (write-ahead), a refusal with a reason, or a
  queue position. The queue (rule 4) is per epic and global: a unit waits for a slot anywhere
  eligible.
- **Whole-tree rule:** the coordinator needs its workers' events and scope. The parent link spans
  daemons, so the message router (rule 10) and the scope check in `neighbourhood` must work across
  daemons through the orchestrator. Today scope is per daemon and per project. Orca's federation
  does the same for `--on` (source: `cross-machine-child-parent.ts`).

### Affinity, move and restart

- A worktree and its session belong to **one daemon** for life: the checkout, branch state and
  terminal live on that disk. Orca is the same (a worktree is bound to its creation host).
- **Restart on the same daemon** is the default: resume the session in the same worktree. Orca
  keeps the Dispatch across a restart and resumes once (source); the unit record does the same.
- **Daemon lost for good:** the unit's work is on that disk. The scheduler may create a new
  worktree on another daemon from the **pushed** branch and start a worker there with the unit's
  ledger; unpushed work is lost, so a worker pushes at every checkpoint (decided). This is a new unit attempt, not a
  moved session. The old worktree is orphaned and reported, never adopted (rule 8).
- A **coordinator** moves by its state repo (clone on the new daemon, context reset as the resume
  point, lease and epoch fencing; see *Coordinator state area*).
- No live migration of a running session. Orca documents none either (unverified).

### Selecting a daemon and starting there (transparent to the user)

Daemons are an internal concept. The user deals with projects, coordinators, workers and their
results; no daemon name appears in the web client, MCP tool arguments or results, coordinator
messages, notifications or errors.

- **When:** at creation of every role instance (coordinator, worker), the orchestrator selects the
  daemon, then starts the instance there. The choice is made once; afterwards affinity rules.
- **Selection policy**, in order: (1) **eligible**: the project's repo is cloned there, or any
  daemon may clone it (the orchestrator hands over the credential); (2) **healthy**: recent heartbeat, not draining; (3) **capacity**:
  live sessions under the cap and memory headroom above the threshold (cgroup figures, rule 3);
  (4) **affinity**: if the unit's parent tree or an existing worktree for the unit already lives
  on a daemon, prefer it; (5) **load**: least loaded wins; ties go to the daemon that already holds
  the repo (cheaper than a clone). Rules 1 to 3 filter, 4 and 5 rank.
- **Start flow:** (a) **reserve**: write the placement and a slot on the chosen daemon (write-ahead);
  (b) **create the worktree** there (clone first if the repo is absent); (c) **start the session**
  bound to that worktree; (d) **confirm**: the daemon reports the session running and the
  placement turns `active`. A step that fails releases the reservation and retries on the next
  candidate; after the candidates run out the unit queues. A reservation waits at most **120 s**
  (decided) for the worktree and session to confirm, then is released and the
  next candidate is tried. Orca's start has a 60 s readiness timeout and a client grace on top
  (`orchestration-timing-budgets.ts`, source).
- **What the user sees instead:** the unit's state (`queued`, `starting`, `running`), never a
  place. Errors say capacity or availability: "no capacity right now, queued at position 3",
  "this project is unavailable, retrying". Support and audit keep the daemon id in logs only.
- **Failure and rebalancing:** a daemon that misses heartbeats is marked unhealthy and takes no
  new units. Its units are restarted as new attempts on another daemon from the **pushed**
  branch (coordinator: from its state repo); the old worktree is reported as an orphan and is
  never adopted. A running unit is never moved live; rebalancing happens only through new
  placements.
- **Orca**: exposes hosts; the user picks (source: `--on`). Transparency is a deliberate
  departure, not something to copy.

### Cross-project work (epic #2286 M3)

Today every MCP tool resolves its target inside the caller's own project (`Caller.project`,
FR-010 of spec 034), and the worktree `parent` link and scope (spec 1857) are inside one project.
Both must open up for a coordinator, and only for a coordinator.

- **Assignment as permission (decided).** When the user creates a coordinator, the user selects
  the projects accessible to it, that is, the projects on which it may create workers, from the
  projects the user can access. The orchestrator stores the selection as `coordinator_projects`
  (coordinator, project, allowed actions). A coordinator's tool call names a project; the
  orchestrator checks the selection before the call reaches a daemon, so the coordinator can create
  workers only in the selected projects. **Only the user can change the selection later, never the
  coordinator**: no coordinator tool writes it, a role policy row refuses any attempt, and a change
  by the user is audited. A project may opt out. An unselected project is refused with a reason.
  Workers get no assignment: they act only in the project they were created in (fixed at
  creation).
- **Refs.** Tool refs become `project / worktree` and **never name a daemon**; the orchestrator
  resolves the daemon from the placement record. Plain `worktree` refs keep meaning "my project".
- **Parent link across projects.** A worker in project B has the coordinator's state area (no
  project) as parent. The recorded parent must be a project-less ref, and `neighbourhood` for the
  worker must show a parent outside its project. This is the main change to spec 1857, which
  assumes one project (**to confirm in the spec step**).
- **Questions and answers.** A worker's question goes to its coordinator, then to the user. The
  message record carries `coordinator / project / unit` and a request id; the daemon routes by
  id, so the answer reaches the asking session whatever project, daemon or session id it has now.
  The user sees one inbox per coordinator, entries tagged with their project.
- **A ledger across projects.** The coordinator's `ledger.md` in its state repo spans projects
  and epics (epic, project, unit); the orchestrator store keeps the epic and unit rows for
  scheduling (see *Coordinator state area*). The interim `.orchestrator/<bot>.md` table gains a
  project column until epic M5 replaces it.
- **The coordinator's own place is not a project.** Its session is bound to a **coordinator state
  area**, not to a checkout of any repo.
- **Test (replaces the M3 test).** Two projects on different daemons; a coordinator with both
  assigned creates a worker in each; a question from each reaches the user tagged with its
  project; an answer returns to the asking session only; a third, unassigned project is refused.
  M3 moves after the placement milestones below, because it needs them.

## Coordinator state area (its own repository)

Decision 2: the coordinator uses **its own repository, unrelated to any project**, and **no
branches for roles**. The state area is a runtime-created worktree of the coordinator's **state
repo**, bound to its single session. It holds no product code. The state repo is versioned in git
and pushed to an internal git server, so the coordinator can resume on any daemon by pulling its
state (user requirement). There is a single line of history (`main`); no `bot/<name>` or
`sup/<epic>` branch exists, and no question of branch naming remains. Workers keep ordinary
project worktrees and their usual issue branches.

- **Layout** (proposal), in the state repo:
  - `ledger.md`: epics and units across projects (epic, project, unit, state, worktree ref,
    session, PR). Per-epic sections so one epic can be read alone.
  - `tasks.md`: the goals and issues the user handed over, with queue order.
  - `activity.log`: append-only events handled (id, kind, unit, time), so a restarted coordinator
    skips what it did (at-least-once delivery, epic M7).
  - `memory.md`: durable facts and the user's standing decisions (Orca's `MEMORY.md` analogue).
  - `decisions.md` and `notes/`: answered questions and scratch.
  - `coordinator.toml`: role, the projects the user selected (a mirror of the orchestrator's
    `coordinator_projects`, which is the authority), caps, and the provenance of the copy (template
    URL and the commit it was copied from, see *Templates*). Written by the runtime; informational
    only, nothing re-reads it.
  - `template/`: the files copied once from the template reference at creation (preamble, skills,
    defaults); from then on they are the coordinator's own and live in its history.
  Today's `.orchestrator/<bot>.md` ledger is the single-project ancestor of `ledger.md`. Epic
  state that scheduling needs (queue, cap, gate, restarts) lives in the orchestrator store, not
  in files; `ledger.md` is the readable mirror the coordinator reasons over.
- **Internal git server (decided): an internal server in the cluster; Kubernetes is assumed.**
  None exists today: the repo has only a git credential helper that serves GitHub tokens from the
  orchestrator to a daemon's task (`git_credential.rs`, spec 2126) and GitHub API reads; no code
  hosts git repositories (checked: no `git http-backend`, Gitea or similar in the crates, charts
  or docs). The server is deployed with the orchestrator in the Kubernetes chart and is not
  reachable from outside; which software it is (a small smart-HTTP service, or a bundled Forgejo
  or Gitea) is an implementation choice of M13, taken for simplicity. A daemon
  authenticates with the enrollment identity the orchestrator link already verifies (spec 2061).
  The lease-epoch check on push stays (see *Two daemons running one coordinator*).
- **One repo per coordinator, or one repo with a branch per coordinator: whichever is simpler for
  the chosen server (decided).** This document assumes one repo per coordinator: history and size
  stay separate, access is per repo (a daemon gets a credential for the coordinators placed on
  it, nothing more) and deleting a coordinator deletes its repo. A shared repo works if the
  server enforces access per branch. "No branches for roles" (decision 2) concerns role
  worktrees, not this storage choice.
- **Owner.** The orchestrator owns the server, the repo list and the credentials; it hands a
  daemon a short-lived credential for the coordinator's repo when it places the coordinator there
  (the shape of spec 2126). The daemon only clones, commits and pushes; the coordinator's session
  never holds the credential, and the history on the server is outside its write reach (the
  pattern of Orca's memory history, source).
- **What is committed and when.** Commit on every state change the coordinator makes through the
  runtime (a unit started, a state changed, a question asked or answered, a decision), as a small
  commit with a structured message (`unit #N: running`). Not per tick: a tick without a change
  commits nothing. Memory and notes are committed when the coordinator writes them. **Push** after
  each commit with a short debounce (a few seconds), and always before a stop, a move, a context
  reset and a restart of the daemon.
- **Layout check.** The state area has the known layout above. If the coordinator writes outside it
  (a new top-level file, a changed `coordinator.toml` field it does not own), the runtime reports
  it to the user and refuses the coordinator's next delegation until the area is fixed. This check
  is part of M14 and does not block M3.
- **Push failure.** A failed push never blocks the coordinator: the commit stays local, the runtime
  retries with bounded backoff (the Orca pattern), marks the coordinator `state-unsynced` and
  notifies the user after a limit. A move is refused while unsynced unless the user accepts losing
  the unpushed commits.
- **Two daemons running one coordinator: single writer, lease and fence.** The orchestrator holds a
  **lease** per coordinator (owner daemon, epoch number, expiry), renewed on every daemon
  heartbeat. Every push carries the epoch (commit trailer, checked by a pre-receive hook or the
  orchestrator proxy); a push with a stale epoch is refused. A takeover increments the epoch, so
  the old daemon, if it comes back, is **fenced**: its pushes fail, it stops the session and
  discards its local commits after saving them to a side branch for review. Force-push is
  forbidden. (Orca's mailbox has a `consumer_fenced` code; the idea exists there, source.)
- **Secrets never committed.** No token, key, credential file, `.env` or connection URL in the
  state repo. Credentials reach a daemon in memory and through the credential helper only (spec
  2126, D4); `coordinator.toml` holds project ids, not secrets. A server-side check (and a
  pre-commit check in the runtime) rejects secret-looking lines and files such as `*.pem`, `.env`
  and `*token*`; Orca redacts secret-like text in memory history the same way, best effort
  (source). Memory and notes are free text, so the preamble also tells the coordinator never to
  write a secret.
- **Size and history growth.** Text only, a few hundred KB working size (estimate). Commit per
  change makes many small commits: `activity.log` is rotated into dated files, and a periodic
  **squash of history older than 30 days** into one commit per week keeps clones small (needs the
  lease; done by the orchestrator only). A shallow clone (depth 1) is used on a move.
- **Restart and context reset.** The session starts in the same worktree; the preamble tells it to
  read `ledger.md`, `tasks.md` and the activity log tail first. `/clear` drops the conversation,
  not the files, which is why state is committed before each effect.
- **Move flow (stop on A, resume on B).**
  1. The scheduler decides to move (daemon lost, draining, capacity) or the user asks.
  2. A: stop the session, commit and push (refused if unsynced); release the lease. If A is lost,
     B waits for the lease to expire and then takes over with a higher epoch.
  3. Orchestrator: choose daemon B, give it a credential for the repo, increment the epoch.
  4. B: shallow clone or pull into a new state worktree; check the epoch matches.
  5. B: start the session with a **context reset as the resume point**: a fresh session plus the
     role preamble plus "resume from your state files".
  6. Orchestrator: mark the old area stale on A; A deletes it when it is next reachable.
  Workers' worktrees do not move with the coordinator: they stay on their daemons, and the ledger
  refers to them by id.
- **Backup and versions.** The user edits only the **latest** `memory.md` and `decisions.md` in
  the web client (an edit is committed by the runtime). The git history is for the coordinator's
  own use (`git revert`, rereading earlier state) and is **hidden from the user at first**. The
  orchestrator's storage backup covers the repos (`docs/user-guide/orchestrator-storage.md`).
  Orca offers Undo and keeps its history outside the bot's home (source); a user-visible history
  view can be added later.
- **Relation to one session per worktree.** The rule is "one session, one runtime-made worktree".
  For the coordinator the worktree belongs to its state repo, not to a project. Tools that take a
  worktree ref accept the coordinator's own state-worktree ref for scope calls (`neighbourhood`,
  the parent of its workers); the area has no PR and no product branch.
- **Cost.** A few hundred KB, no product checkout: the 270 MB figure below does not apply to it.

## Templates (a read-only reference, copied once at creation)

Decision 3 (as amended by the user): a template is a **reference to an external repository** that
micold reads in **read-only mode**. When a coordinator is created, the runtime **copies the
template's files once into the coordinator's state repo**. After that the copy is the
coordinator's own. There is **no template update policy**: a later change to the template never
reaches an existing coordinator, and there is no merge, "update available" or update flow. What a
template defines (the coordinator preamble and skills, the autopilot worker rules, default caps
and permissions, with no standing auto-merge permission: only the user grants that) is therefore read from the external repository only at creation.

What the runtime must do to resolve, read and copy the reference:

1. **Configure.** The reference is `{url, ref}` set by an operator (not by an agent or the user's
   prompt), plus an optional path inside the repository.
2. **Resolve.** Turn `ref` (a tag or branch) into a **commit id** at creation, so the copy names
   an exact commit.
3. **Fetch read-only.** Shallow fetch of that commit into an orchestrator-side scratch area, using
   a **read-only credential** (deploy key or token with read scope only). micold never pushes to
   the reference; the credential cannot.
4. **Read and validate.** Read the named files as **data**: parse the structured file, check a
   schema and size caps, reject executables and path escapes (`..`, symlinks out of the tree).
   Template text is not run and must not hold secrets (the secret check of the state repo applies
   to the copy too).
5. **Copy once.** Write the files into the new state repo under `template/` (history stripped),
   fill `coordinator.toml` with the parameters (name, the projects the user selected, caps), and make the first
   commit with a trailer `template: <url>@<commit>` as provenance. Nothing is written back to the
   reference. The coordinator preamble is injected at every start, resume and reset from the copy
   in the state repo, not from the external repository.
6. **Failure.** Reference unreachable or commit missing: **only creating a new coordinator is
   affected**; the creation is refused with a reason in availability terms ("template
   unavailable"). Existing coordinators never read the reference again, so they keep running and
   moving (restart, reset, move to another daemon) while it is down.
7. **Audit.** Log the URL and commit used for each creation.

**Workers.** The **autopilot worker** is the first thing to copy through a reference: it replaces
the orchestrator block pasted into every child prompt today. A worker's worktree is a product
checkout, so its template files are copied once at worker creation into an **ignored directory**
of the worktree (never committed to the product branch; **proposal**), from the same reference.
The worker preamble the runtime injects comes from that copy. A worker is short-lived, so a
template change reaches only workers created afterwards, which is the same no-update rule.

Defaults taken without asking (see *Open questions*): the operator's `ref` is resolved once at
creation and the commit is recorded as provenance; the template URL is configured by whoever
installs micold, never by an agent; a refused creation is shown as "template unavailable".

Orca, for comparison (source): templates are a catalog compiled into the app and applied once at
creation, with no update path found. micold's model is the same shape (copy once, no update) with
a different source: an external repository read read-only instead of a catalog inside the binary.

## Role worktrees: coordinator and worker

User correction: **each** role gets its own working area with one session. The runtime creates and
binds it when it creates the role; no agent calls `create_worktree` for itself or for its own
role. The worker area is a git worktree of the project it works on. The **coordinator's area is a
worktree of its own state repo**, not of any project.

| | Coordinator state area | Worker worktree |
|---|---|---|
| Holds | ledger, task list, activity log, memory, notes, decisions; no code, no product repo | the task's code, spec files, its autopilot ledger |
| Writes product code | never | yes, in its branch |
| Branch | none beyond `main` of its own state repo; no role branch | `<type>/<issue>_<slug>` as today |
| Parent link | none (top of the tree); a project-less **state-worktree ref** | the coordinator's state area |
| Project | none (its own state repo) | the project of its task |
| Created | with the coordinator record, on the daemon the scheduler chose (cloned from the state repo) | when the coordinator (through the runtime) starts a unit |
| Cleaned | when the coordinator is retired by the user, after its workers are cleaned; the state repo is archived on the git server | after the four cleanup checks |

Notes:

- **One rule for both:** a session is bound to exactly one place the runtime made for it. The
  coordinator's place is a state area; the worker's is a project worktree. Both give a `parent`
  link the daemon understands and scope by parent, siblings and children.
- **"No product edits" is structural for the coordinator**: its area has no repo, so there is
  nothing to edit. MCP policy rows stop it from opening PRs or creating a worker in itself.
- **Epic state is in the store** (the epic is a runtime object), so a worker's or coordinator's
  worktree holds no scheduling truth; losing a coordinator's local copy costs nothing beyond the
  unpushed commits.
- **Cleanup** of a worker worktree uses the four checks (merged PR, `DONE` received, owned,
  clean), done by the runtime.
- The constitution III limit (a root session may not delete or rename worktrees) disappears for
  the coordinator: the runtime, not the session, creates and deletes.

### Cost of one worktree per role on a 6 GiB host

All figures are **estimates**, from this repo (9,052 tracked files, about 269 MB working tree
measured for one checkout; `.git` metadata for a worktree about 1 MB), not measurements of a
running tree.

- **Disk.** A fresh worker worktree is about 270 MB before any build; 3 workers are about
  0.8 GB plus the shared object store. Builds go to the shared target dir
  (`docs/development/shared-build.md`), which is the large cost and is unchanged by roles. The
  coordinator has no checkout, so removing the supervisor also removes its 270 MB tree.
- **Memory.** A worktree costs no memory by itself. Each session's agent process does: estimate
  300 to 500 MB resident for an idle CLI session (**unverified**, measure on the daemon). The cap
  formula today is `(limit - reserve) / per_unit = (6144 - 1536) / 1536 = 3` live units
  (`supervisor.sh cap`). The coordinator is one more live session: it leaves room for 2 to 3
  workers on 6 GiB, where the earlier three-role design left 2.
- **Consequence (decided).** A coordinator counts as **one third of a worker** in the cap now, and
  is **parked when idle** (no process, state in the repo, resumed on an event) once events exist.
  Parking needs events (M7) and the state repo; the weight is the interim.

## Prompt rules that move into the runtime

Skill files: `OB` = `.claude/skills/coordinator/SKILL.md`, `AS` =
`.claude/skills/autopilot-supervisor/SKILL.md`. Rules that fell to a supervisor now go to the
**epic runtime object** (E) or to the **coordinator** (C) as noted. Runtime owner is the proposed
component.

| # | Skill file | Rule | Runtime owner | Applies to |
|---|---|---|---|---|
| 1 | OB (Inputs and limits) | Depth limit default 3, maximum 4, enforced by the child prompt | Daemon: the role decides depth (coordinator 0, worker 1, a worker is a leaf); not writable by agents | coordinator, worker |
| 2 | OB (Delegate), AS (Start an issue) | Cap on live children, derived from the memory limit (3 on 6 GiB) | Daemon start gate (memory and count), per epic and global | coordinator |
| 3 | OB (Delegate), AS (Start an issue) | Resource gate before every start (cap, memory, load) | Daemon start gate; refuses `create_session` with a reason | coordinator |
| 4 | OB (Queue) | Waiting units queue in start order; start the lowest on a free slot | Epic queue (store) | E |
| 5 | OB (Queue), AS (Touches) | Hold an issue whose touched files overlap a running one | Epic queue, using declared `Touches:` | E |
| 6 | OB (Queue) | Only the user reorders or adds rows | Daemon: queue mutations accepted only from the user path | coordinator |
| 7 | OB, AS (Ownership) | Act only on runs whose worktree `parent` is you; check before send, interrupt, stop, delete | Daemon policy rows (partly there: scope in spec 1857); `runs-of-parent.sh` retired | all |
| 8 | OB, AS (Ownership) | Never adopt orphans; report them | Daemon lists orphans as an event to the coordinator | coordinator |
| 9 | OB (Delegate) | Never pass `parent` to `create_worktree` | Daemon ignores or refuses `parent` from agents | all |
| 10 | OB (Questions) | Questions go up hop by hop, answers go down to the asking session only | Daemon message router with request ids (worker, coordinator, user) | all |
| 11 | AS (Route questions) | Never answer scope, cost, credentials, security questions | Daemon tags the category; policy sends those to the user; the coordinator answers the rest from evidence | coordinator (C) |
| 12 | AS (Relay) | A worker reaches only parent and siblings | Daemon scope (exists) plus role rows | worker |
| 13 | OB (Delegate) | A child at depth = limit may not create sessions | Daemon: a worker may not create sessions (role row); it asks its coordinator, which may start a sibling | worker |
| 14 | OB (Wake and recover), AS (Recover) | Restart a dead child once, then escalate | Epic restart ladder: bounded backoff, 3 attempts, then the unit fails and the `escalated` event fires (the Orca circuit breaker, source) | E |
| 15 | OB (Heartbeat), AS (Watcher) | Poll for dead, idle or stuck children | Daemon events: stopped, idle, asked, done, PR changed (epic M7), edge-triggered; they wake a parked coordinator promptly, batched | coordinator |
| 16 | OB (Context reset) | Reset only an owned session, state recorded, no open question or push, fewer than 3 resets in 24 h | Daemon `reset` action with these preconditions; resends the role preamble | coordinator |
| 17 | OB (Context reset) | After `/clear`, resend the orchestrator block | Daemon injects the preamble at every (re)start and after reset | all |
| 18 | OB (Cleanup) | Delete a worktree only when PR merged, `DONE` received, owned, clean | Epic cleanup: same four checks, then `delete_worktree` | E |
| 19 | OB (Every task starts as a unit) | The coordinator never does a task in its own session; every task is a worktree plus a worker | Role policy: a coordinator has no repo-file edits | coordinator |
| 20 | OB | The coordinator never merges a PR the user has not approved | Runtime merge action, allowed only with the user's approval for that PR, or with a **standing auto-merge permission** the user granted for that coordinator and project; the daemon checks and audits both; the coordinator requests it | coordinator |
| 21 | OB (Inputs) | Cross-project reach is refused (today) | Daemon policy plus coordinator registry (epic M2, M3) | coordinator |
| 22 | OB (Ledger) | Write the ledger before each effect | Runtime commits the state repo before the effect and pushes; epic rows are write-ahead in the store | coordinator, E |
| 23 | OB (Heartbeat) | Report in one short block, notify only on dead, asking, finished | Daemon notifications from events (existing attention path) | coordinator |
| 24 | AS (Restart) | A restarted supervisor re-reads state, never rebuilds the queue | Store-backed epic state; a restarted coordinator re-reads its state repo, no file queue to rebuild | E, coordinator |
| 25 | OB (Inputs and limits) | Projects other than this one are unreachable (today); the prompt lists assigned projects | Orchestrator: the user's project selection at coordinator creation (permission, changed only by the user) and placement; workers get one project, no daemon | coordinator |
| 26 | OB, AS (Delegate) | Run from the project root (`default`), start each child on this daemon | Runtime creates each role's own area on the daemon the scheduler chose; the agent starts a unit, not a place | coordinator |

Stays in the skills (judgment, owned by the coordinator): how to split a goal or epic into units,
ordering PRs, judging which questions the evidence answers, when a review is enough, the wording
of reports and the escalation banner.

## Runtime responsibilities per role and for the epic

Common to all roles: the orchestrator selects the daemon when the instance is created and starts it
there; no role, tool result or message names a daemon; each session has a role recorded at
creation; the daemon injects a short role preamble (read from the coordinator's state-repo copy of the template, or the worker's copy) at every
start, resume and reset; every tool call is checked against role policy; every message and
delegation is audited.

### The epic as a runtime object

Decision 1: there is no supervisor agent. An **epic** is a record the runtime owns: the goal and
its issues, its units (a queue in start order), the cap and memory gate, the `Touches:` overlap
hold, the restart ladder, cleanup of finished worktrees, the ledger rows, approval records and the
events it emits to its coordinator. These were the mechanical bulk of the supervisor's work.
They are code and store rows, not an agent's context.

- **Who creates an epic:** the coordinator, from the user's issue list (design default, see *Open questions*).
- **What the coordinator decides on an epic:** how to split it, the order of PRs, whether a
  question needs the user, whether a review is enough, and what to tell the user.
- **Dependencies and gates:** units carry dependency edges (`blocked` until their dependencies are
  done, then `ready`) and may wait on a gate, one decision gate (the only gate type) whose first answer wins; edges are optional
  (decision 28; M5).
- **When an epic ends:** all units done and cleaned; the runtime emits `epic done` and the
  coordinator reports.
- **Why this answers "is a supervisor needed":** a supervisor agent pays off only when one
  agent's context cannot hold the work. With the mechanics in the runtime, the coordinator's
  context holds judgment calls only, and per-epic sections of `ledger.md` keep one epic readable
  alone. If one coordinator still grows too big, the scaling answer is a **second coordinator**
  with its own state repo, not a nested layer (design default, see *Open questions*). A second agent layer would add
  context cost, latency and one more place a question can stick, and would repeat today's overlap
  of the `coordinator` and `autopilot-supervisor` skills.

### Coordinator (depth 0)

- Runs in **its own state area**, created and bound by the runtime when the coordinator is created
  (see *Coordinator state area*). Not a project-root session.
- Is the **only** role that talks to the user: the daemon sends user notifications and questions
  only for the coordinator; workers have no `AskUserQuestion` path to the user.
- Creates epics and asks the runtime for workers; cannot edit repo files, run git writes or open
  PRs, and cannot merge on its own authority: it requests a merge and the runtime performs it with
  the user's approval for that PR or a standing auto-merge permission (per coordinator and
  project) the user granted; both are checked and audited by the daemon.
- Is created **only by the user**, from a template (decided); no coordinator or worker creates
  one. At creation the user **selects the projects** it may use (from the projects the user can
  access); only the user can change that selection later, never the coordinator (decided).
- Receives a notice when a question it held is orphaned, `late_answer` for an answer that arrived
  after a worker's `done`, and a fenced reader's mail again after a move (generation).
- Receives events: worker stopped, idle, asked, done, stalled, permission, PR changed, orphan found, escalation, epic
  done. They wake it promptly if it is parked (see *Event-driven wake*).
- Runtime does for it: the state repo (commit per change, push, lease and epoch, move), the
  template copy made at creation, registry of coordinators and projects, the user-facing question inbox,
  notifications, a summary of units per epic, approval records.
- Belongs to **no project**. It holds assignments (permissions) for the projects the user selected
  for it, and may create workers in any of them and in no other; the runtime enforces this and
  only the user can change the selection. It is placed on a daemon by the orchestrator; it never
  names or sees a daemon, and is restarted or moved by the scheduler.
- Its tool calls carry a project; the orchestrator authorizes each against the assignment. Its
  ledger spans projects and epics; its inbox shows every project's questions.

### Event-driven wake (design details for the spec)

The user wants the coordinator to react to events more frequently, so a parked or stopped
coordinator is woken promptly by events, not only for escalations. These are details for the
spec, not open questions:

- **Which events wake it.** Starting list, to be tuned: worker done, failed, stopped, stalled,
  permission prompt, idle for
  longer than a threshold, asked, escalated, PR merged, PR conflicting, checks finished, epic done,
  orphan found, `state-unsynced` (once), a free slot when it has queued units, and an urgent user
  instruction. Events about a unit the coordinator does not own never wake it, and `progress`
  notes and heartbeats never do.
- **Burst batching.** A wake takes the events that arrived within a short window (a few seconds)
  as one delivery, in order and with ids; events arriving during a running turn are queued behind
  it and delivered as one batch at its end. A burst therefore costs one wake, not one per event.
- **Memory cost of waking a parked coordinator.** A woken coordinator is a live session again
  (estimate 300 to 500 MB, **unverified**, one third of a worker in the cap). A wake needs a free
  slot; when none is free the wake queues behind the cap and the events stay in the store, so
  nothing is lost. Frequent wakes also cost a context reload; the state repo makes it cheap to
  read, and parking only happens after an idle period so a busy epic does not thrash.
- **Delivery.** Events are durable records delivered at least once with ids (milestone 7); a
  restarted or reset coordinator skips ids in `activity.log`.
- **Idle and stopped.** A parked coordinator is resumed by the daemon; a stopped one (by the user)
  is not woken, and its events wait for the user to start it.

### Worker (depth 1)

- Bound to exactly one worktree for exactly one task; follows `speckit-autopilot` (the unit rules
  stay prompt-level, they are judgment and file-based; the preamble comes from the one-time template
  copy).
- Daemon enforces: no `create_session`, `create_worktree`, `delete_*`, `stop_*` or `interrupt_*`;
  reach is parent and siblings only; one `done` event closes the unit; its questions go to its
  parent only.
- **Reports as the current attempt only:** `done`, `progress` and questions carry the attempt;
  from a replaced attempt they are refused (`attempt_changed`). `done` carries an outcome
  (`succeeded` or `failed`; failed means could not finish). A permission prompt becomes an
  escalation with an id, first answer wins, secrets masked. It may send `progress` notes that wake
  nobody. Its capability and credentials are revoked when the unit ends (*Attempt fencing*).
- **Never creates a session** (decided): depth stops at coordinator and worker. A worker that needs
  another session asks its coordinator, which may start a sibling worker.
- **Pushes at every checkpoint** (decided), so a lost daemon costs at most the work since the last
  checkpoint. micold assumes the autopilot skill, in a **modified version** installed in the
  worker or provided by the runtime at start (with the preamble).
- **Never reassigned** to another project: a unit belongs to the project of its worktree for life
  (decided).
- Ends when `done` is accepted; the epic's cleanup then runs.
- Runs on the daemon the scheduler chose and stays there; if that daemon is lost, the unit is
  retried as a new attempt on another daemon from the pushed branch. The worker does not know.
- Asks the runtime for nothing about placement: the coordinator learns only that a unit is placed,
  queued or refused (with a reason such as `no_capacity`).

## Message model

Source: the study of Orca's agent communication in `docs/design/orca-agent-communication.md`
(PR #2410, issue #2409), summarized here as design. The runtime assigns the fields marked `*`; the
agent supplies only `to`, `kind`, `subject`, `body`, `reply_to`, `options`, `request_id`.

| Field | Meaning |
|---|---|
| `id`*, `seq`* | message id; monotonic number per mailbox |
| `from`*, `to` | sender set by the runtime from the caller (session, role, depth), never from the body; receiver addressed by session, parent, coordinator or unit |
| `kind` | `question`, `answer`, `done`, `progress`, `event`, `escalation`, `instruction`, `late_answer` |
| `priority` | `urgent` (user instruction, `reset`, `stopped`) before `normal`; FIFO within a level |
| `subject`, `body` | short line; text up to the size limit (decision 35), larger content as a file path |
| `reply_to`, `thread`, `options` | the message answered or settled; root of a question; choices of a question |
| `outcome` | `done` only: `succeeded` or `failed` (failed means could not finish; finished work with bad results is `succeeded` and the body lists the problems) |
| `attempt`*, `generation`* | attempt of the unit that sent it; consumer generation of the receiver |
| `request_id` | from the sender for every mutation; with a payload hash it is the receipt key |

Delivery rules:

1. Mail is a record in the orchestrator store before anything is sent; a send returns when stored.
2. One mailbox per coordinator and per unit; FIFO by `seq`, `urgent` first; one outstanding batch
   per mailbox (limits: decision 35, settings tuned after M6).
3. **At least once, replay until acknowledged:** the outstanding batch is replayed on the next
   read until `ack`; an `ack` of an acknowledged batch is a no-op.
4. A mutation with the same `request_id` and the same input is replayed; with other input it is
   refused (`request_mismatch`).
5. **Consumer generation:** the receiver's generation is checked on read and ack; a replaced
   receiver gets `fenced` and the mail stays for the new one. The generation is bumped on
   restart, reset and move (for a coordinator it equals the lease epoch, M15).
6. **Admission in the runtime:** `done` and other reports are accepted only from the unit's
   current attempt, process and parent (see *Attempt fencing*); a refusal has a `code`, a
   `reason` and a `next` step (for example `attempt_changed`: "your unit was restarted, stop and
   do nothing").
7. A wake is sent when a mailbox goes from empty to non-empty or an `urgent` arrives, and only when
   the receiver is idle or parked; a busy receiver gets the pointer at its next idle edge. A failed
   wake retries with 10, 30, 90, 270, 600 s, then waits for the next edge; the budget resets when a
   wake is accepted.
8. `progress` records (a short note, at most 500 characters) never wake. `event` kinds wake only as
   listed in *Event-driven wake*; `stalled` and `permission` are among them.
9. **Question notice:** if the party holding a question stops, is reset or moved without
   answering, the runtime sends the asker one notice (`question_orphaned`) and keeps the question
   open for the next holder.
10. **Late answer:** an answer addressed to a unit that has already sent `done` is delivered to its
    coordinator as a `late_answer` with the original thread; the finished worker is not reopened
    (decision 27).
11. No timers for liveness: a stuck unit is found by the `stalled` event (no output for the stall
    threshold, a model wait, a usage limit or a provider death; decision 31), not by polling.
12. The audit record sits in the orchestrator store, outside the agent's reach.

A **permission prompt** of a worker (it stopped at a tool permission) is an `escalation` with an id:
the first answer wins, a conflicting one is refused (`answer_conflict`), and secrets in the prompt
text are masked in the summary the coordinator and the user see. Who may answer is decision 29: only the user, unless coordinator allow is enabled for that
coordinator and project, and never for secrets, cost or security prompts.

## Attempt fencing: no proof of exit means no duplicate

The largest gap found in Orca's source (it never treats silence or a timeout as proof that a worker
is gone: `stop_unknown`, `lost` and `worker-abandon` fence the assignment without claiming it is
dead). The design so far started a new attempt on another daemon after a lost daemon (M9
and M19) while the old process might still run and push. Rules:

1. **A unit has attempts.** Attempt N has a number, a generation and a **capability**: a per-attempt
   token the runtime checks on every tool call, report and git credential issue. Only the current
   attempt's capability is valid.
2. **Exit is proven or unknown.** The runtime marks an attempt `exited` only when the owning
   daemon reports the process gone. A daemon that misses heartbeats, a session that vanishes or a
   timeout gives `unknown`, never `dead`.
3. **Fence before a new attempt.** Before attempt N+1 starts: the orchestrator revokes attempt N's
   capability and its git credentials (the credential helper issues nothing for it), bumps the
   unit's generation, and registers N+1 as current. A **push from attempt N is refused** by the
   in-cluster git server (the stale-attempt check next to the lease-epoch check, M13);
   `done`, `progress` and mail reads from N are refused with `attempt_changed` or `fenced`.
4. **No wait for proof.** Because the fence works without proving exit, the new attempt need not
   wait for the old daemon. If the old daemon returns, it receives the revoke, stops the old
   session and reports the worktree as an orphan; the orphan is never adopted (rule 8).
5. **Resume or new attempt.** After a crash where the daemon is alive and reports the exit, the
   runtime resumes the worker once in its own conversation and keeps attempt N (a new terminal
   would run the work twice); the one resume counts as attempt 1 of the 3-failure ladder
   (decision 30), and a stale-base refusal does not count. When exit is `unknown`, only a new, fenced attempt is
   allowed (decision 32); silence is never proof of exit.
6. **One result.** At most one attempt may close the unit; the first accepted `done` from the
   current attempt wins.
7. **Release.** When a unit ends (done, failed, cleaned) its capability and credentials are
   revoked, so a worker left running after `done` can neither push nor read mail.

Enforcing rule 3 on pushes (decision 33): a per-attempt git credential, revoked when the attempt
is fenced, plus a server-side attempt-id check in the git server.

## Orca gaps and where the design covers them

The 13 gaps listed under "Impact on our design" in `docs/design/orca-agent-communication.md`
(PR #2410), each with the design rule, the milestone that carries it, the test that proves it and
and the user's decision where one was needed (all decided; see *Open questions*).

| # | Orca gap | Design rule | Milestone | Test | Decision needed |
|---|---|---|---|---|---|
| 1 | Mail consumers are fenced by a generation | Message model rule 5: generation checked on read and ack, bumped on restart, reset and move; for a coordinator it is the lease epoch | M22 (M6 carries the field, M15 sets it from the epoch) | A replaced reader gets `fenced` on read and ack, the mail stays; after a coordinator move the old one is fenced | none |
| 2 | Replay until acknowledged | Message model rules 2 and 3: one outstanding batch, replayed until `ack`, `read_inbox` tool | M6 | An unacked batch is replayed; an ack of an acked batch is a no-op | Decided (decision 35): 16 KiB per message, 50 messages per batch, settings tuned after M6 |
| 3 | Notice when a question's taker dies | Message model rule 9: one `question_orphaned` notice to the asker, the question stays open | M6 (rule), M9 and M15 (the triggers) | Kill a coordinator with a question open: the worker gets one notice | none |
| 4 | No proof of exit means no duplicate (largest gap) | *Attempt fencing*: attempt capability, fence before a new attempt, stale-attempt push refused, `unknown` is not `dead` | M22 (own milestone), used by M19; push check in M13 | Two fake daemons: drop one mid-unit, start attempt 2, bring the first back: its push, `done` and mail reads are refused and the unit has one result | Decided (decision 33): per-attempt credential revoked when fenced, plus a server-side attempt-id check; decision 32 |
| 5 | Resume the same conversation instead of a new attempt | *Attempt fencing* rule 5: resume once when exit is proven, new fenced attempt when unknown | M9 (resume), M19 and M22 (new attempt) | A crashed worker on a live daemon resumes once and keeps its attempt; with unknown exit a new attempt is made | Decided (decision 32): resume once when exit is proven, otherwise a new fenced attempt; decision 30: the one resume counts as attempt 1 of the 3-failure ladder, a stale-base refusal does not count |
| 6 | A report is admitted only from the current attempt and process | Message model rule 6 and *Attempt fencing* rule 3: `done` carries the attempt; refusal `attempt_changed` | M22, codes in M23 | `done` from attempt N after N+1 started is refused with `attempt_changed`; a worker after `/clear` cannot close a unit | none |
| 7 | Outcome semantics (`failed` means could not finish) | Message envelope `outcome`; a `failed` outcome counts as an attempt toward the 3-attempt breaker, a `succeeded` outcome with listed problems goes to the coordinator for judgment | M6, read by M10 | `failed` counts toward the breaker; `succeeded` with problems does not and reaches the coordinator | Decided (decision 34) |
| 8 | Permission prompts as events with id, first answer wins, secrets masked | *Message model* (permission prompt) and the `permission` event in *Event-driven wake*; same approval record as merge | M7 (event), M11 (record and answer) | Two answers to one prompt, the second refused; a token in a prompt is masked | Decided (decision 29): only the user answers; coordinator allow only if enabled for that coordinator and project, never for secrets, cost or security prompts |
| 9 | Follow-up to a finished worker | Message model rule 10: an answer after `done` reaches the coordinator as `late_answer`; the worker is not reopened | M6 (late answer), M5 (follow-up unit) | An answer to a finished unit arrives at the coordinator as `late_answer` with its thread | Decided (decision 27): a late answer reaches the coordinator as a notice; a follow-up is a new unit on the same branch; workers end |
| 10 | Progress without a wake; the `stalled` event | `progress` kind never wakes (500 characters); `stalled` and `permission` join the wake list | M6, M7 | A silent unit past the threshold gives one `stalled`; a progress note gives no wake | Decided (decision 31): no output for 10 minutes, or a provider usage-limit or model-wait signal; a setting |
| 11 | Task dependencies and gates as data | Epic units have dependency edges (`blocked`, then `ready`) and an optional gate on a question to the user; first answer wins | M5, M11 | A unit starts only after its dependency is done; a gate is released by the first answer and a second is refused | Decided (decision 28): dependency edges as data now, one decision gate type, edges optional |
| 12 | Per-dispatch capability, revoked on release | *Attempt fencing* rules 1, 3 and 7: capability per attempt, revoked at release and at fence | M22 (revoke), M10 (release) | A released unit's capability and credentials are rejected | none |
| 13 | Typed refusals with a next step, and priority | Every refusal has `code`, `reason`, `next` (one table for all tools); `urgent` is delivered before `normal` | M23 (table), M6 (priority) | Every refusal in the table has a non-empty `next`; an `urgent` message overtakes a queued `normal` one | Decided (decision 35): `urgent` and `normal` only, a setting |

Also from that study, adopted without a decision: the 10, 30, 90, 270, 600 s backoff (M9),
the rule that an escalation about a still-living worker is ignored (M9), bodies framed as
data from a unit, a coordinator broadcast reaching only its own units, and keeping the audit record
outside the agent's reach (message model rule 12).

## Gaps against epic #2286

Epic plan: `specs/2286-coordinator/plan.md`.

| Plan part | Verdict | Why |
|---|---|---|
| Bot model (bot, unit, depth, question, answer) | **Change** | The bot is the coordinator; add the epic as a runtime object between coordinator and unit; add the one-worktree rule; role is a daemon field, not a depth label |
| M0 skill | **Stays**, then shrinks | It is the prompt-level start; each runtime milestone deletes rules from it |
| M1 depth and roles in the daemon | **Change**: grow into the role and policy base | Depth is not enough; add role (`coordinator`, `worker`; the plan's `lead` is renamed), session-to-worktree binding, per-role policy rows. Everything else depends on it |
| M2 bot registry | **Stays**, renamed | Coordinator registry; add epic and unit records |
| M3 cross-project tools | **Change** and later | Refs are `project / worktree`, never a daemon; assignment is the permission; the parent link and `neighbourhood` accept a project-less parent; needs the placement milestones first; add a two-daemon test |
| Bot above projects (user requirement) | **Change** | Kept as assignment; the coordinator is top-level and owned by no project; its place is a project-less state area |
| Placement (user requirement) | **Added** | Not in the plan: daemon registry with capacity and health, scheduler, affinity, restart on another daemon |
| M4 question inbox | **Stays**, extend | Add durable typed messages for `done` and `status`, pointer delivery; request ids as planned |
| Coordinator state in git (user requirement) | **Added** | Not in the plan: internal git server, one state repo per coordinator, lease and fencing, move flow, secret checks, history squash |
| Templates (user requirement) | **Added**, narrowed by decision 3 | A reference to an external repository, read-only for micold: resolve, pin, read, validate, **copy once** at creation. No update policy |
| M5 recovery | **Change** | Moves ahead of the registry for the restart ladder and cleanup; the coordinator's file ledger moves into its state repo; epic state in the store; uses M7 events |
| M6 policy | **Change**: split | Per-role action policy moves into M1; budgets and audit stay as M6 |
| M7 events | **Stays**, higher priority | It removes the heartbeat and the polling; edge-triggered like Orca's reconciler (source) |
| Order (M1, M4, then M7) | **Change** | New order below: roles and binding first, then gate and queue, events, cleanup, question inbox |
| Open question 1 (bot in `default` or own worktree) | **Answered** | Every role has its own area; the coordinator's is a state area |
| Open question 3 (overlap with #2046) | **Answered** | One shared data model; the code that runs agents stays separate |
| Open question 5 (event to an idle bot) | **Answered** | Events wake the coordinator promptly (the user wants a more event-driven approach), batched; see *Event-driven wake* |
| Not in the plan | **Added** | Epic object, start gate and queue in the daemon, cleanup, reset, role preambles, merge approval record, retry circuit breaker |
| Dropped | none | Nothing in the plan conflicts; the `lead` name is replaced by `coordinator` |

## Comparison: the design against Orca

The eight design points of the issue, each against Orca as far as its docs and source show. Point 2
is revised by decision 1 (two roles), point 3 by the source study, point 8 by decision 3.
Verdicts: **better**, **worse**, **same**, **unclear**. "Unverified" marks an Orca claim neither
docs nor source settled. A verdict of "better" for the design is a claim about intent: none of it
is built, and Orca ships.

### 1. A session is bound to exactly one worktree

- **Orca**: a worktree owns its files, branch and terminals; nothing forbids a second terminal or
  chat in it, and a worker may reuse the coordinator's worktree (`--worktree current`). The source
  read found no stricter rule (unverified).
- **Design**: one session per worktree, enforced by the daemon at `create_session` and
  `start_session`; resume reuses the binding.
- **Verdict: better for safety, worse for flexibility.** One writer per tree removes a class of
  collisions and gives every event one owner. Evidence: the orchestrator skills today need
  ownership checks (`runs-of-parent.sh`) because the binding is loose. Orca's restart code adds
  the same lesson from the other side: "a second terminal would run it twice"
  (`terminal-worker-restart-resume.ts`). The cost: an interactive user who wants a second terminal
  in a worktree is refused.
- **Risks**: users open a second session by habit and hit refusals; sessions that crash leave a
  worktree "occupied" until the daemon clears the binding.
- **Improvement**: refuse only a second *agent* session; allow plain shell terminals. Clear the
  binding on session end, with a stale-binding check at daemon start (milestone 2).

### 2. Two roles: coordinator and worker

- **Orca**: two roles, Orca coordinator and worker. The Orca coordinator is both planner and inbox
  owner and its loop is mostly mechanical (source: poll, process mail, dispatch, converge); task
  decomposition is not implemented in code (tasks are created first). Depth is nesting up to 4.
- **Design**: coordinator (top level, talks to the user, judgment) and worker (one task, ends,
  follows autopilot); the epic is a runtime object that owns the mechanical duties; role is a
  daemon field with policy rows.
- **Verdict: same as Orca in shape, better in where the mechanics live.** Removing the supervisor
  removes a layer that tripled the question path (worker, supervisor, bot, user) and a second
  long-lived session per epic. Orca keeps the state in a database and the agent light, as the
  design does.
- **Risks**: one coordinator's context fills when many epics run; a coordinator that is busy
  with a long judgment is slower to answer the user; prompt wakes raise the cost of a parked
  coordinator (a context reload and a slot in the cap), which batching and a parking delay limit.
- **Improvement**: runtime-built per-epic summaries, per-epic ledger sections, and a second
  coordinator with its own state repo as the scaling step (design default, see *Open questions*).

### 3. The runtime provides as much as possible; the agent knows little about itself

- **Orca**: the runtime owns task and dispatch state, mail, wakes, gates and permission handling;
  the prompt owns a worker preamble. The source shows more: a concurrency cap (`maxConcurrent`
  4), a circuit breaker (3 failures), a stale-base refusal, depth computed from rows and a setting
  agents cannot write, receipts for idempotent mutations, durable wake custody, and a skill that
  is a stub whose guide is served by the binary. Bots rely on told-only rules for merging and
  mail, and the docs admit a model "can't be forced".
- **Design**: 26 rules move from skills to the daemon or the epic (see *Prompt rules*); a role
  preamble is injected by the runtime; the agent starts a unit, not a place.
- **Verdict: same in direction, better in scope.** Orca already does state, mail, gates, cap,
  retry and depth in the runtime. The design adds the memory-derived gate, the touched-files hold,
  cleanup after merge, merge approval and placement, none of which the source read shows
  (unverified: absence in files read is not proof).
- **Risks**: runtime rules are code, so a wrong rule blocks every coordinator until a release;
  skills can be edited in minutes. An agent that "knows little" is harder to debug from its
  transcript.
- **Improvement**: make each rule a policy row with a reason string returned to the agent, and
  give each rule one setting that switches it to "warn" for one release, after which it blocks (decided). Serve the preamble from the
  runtime (the version-matched-guide pattern). Keep the judgment rules in skills, as listed.

### 4. The coordinator is top level, owned by no project, and spans projects

- **Orca**: an Orca bot is a folder on one computer; its work lands in the app's projects. The
  docs show no per-project assignment or permission for a bot (unverified); a multi-repo project
  page was not read.
- **Design**: coordinator record owned by no project; `coordinator_projects` is the permission;
  workers live in one project for life.
- **Verdict: better.** An explicit assignment is a permission the daemon can check, which Orca's
  Markdown-and-prompt bot cannot offer. It also fits several projects and several daemons.
- **Risks**: cross-project reach widens the blast radius of one wrong coordinator; a project can
  lose its coordinators (opt-out, decision 24); credentials differ per project.
- **Improvement**: assignment carries a mode per project (read, delegate), no project until the
  user selects it at creation (only the user changes it later, decided); every cross-project call is audited (epic M6).

### 5. Each role has its own place: a state area for the coordinator, a worktree for the worker

- **Orca**: workers get a worktree (`new-child`, `new-top-level`) or share one; the Orca bot's
  folder is plain files, not a worktree. No per-role rule.
- **Design**: coordinator state area (its own repo), worker project worktree; no role branches.
- **Verdict: better (revised).** With the supervisor gone, the roles that edit nothing cost a few
  hundred KB, not a 270 MB checkout, so the disk and memory objection of the earlier draft no
  longer holds. One rule (a place, a session, a parent) still covers both roles.
- **Risks**: the state area is one more thing to create, clean and back up; the coordinator's
  session still costs memory against a cap of 3.
- **Improvement**: weight the coordinator below a worker in the cap, park it when idle once events
  exist (decided: one third of a worker now, parked when idle once events exist).

### 6. The orchestrator selects the daemon when a role instance is created, transparently

- **Orca**: hosts are exposed. The user picks the host ("Run on"; `--on <saved-environment>`);
  source: without `--on` a start "never picks a server". No scheduler, queue, load balancing or
  capacity model for hosts is documented or was found (unverified). A worktree stays on its host;
  a host gone for good is not documented (unverified).
- **Design**: at creation of a coordinator or worker the orchestrator selects a daemon (eligible
  repo, health, capacity and memory headroom, affinity, load), reserves, creates the worktree
  there, starts the session and confirms. Daemons are internal: the user never picks, sees or
  manages one; errors speak of capacity and availability.
- **Verdict: better for the user, if built; Orca does more today.** Hiding daemons removes a
  decision users cannot make well and lets the coordinator start workers alone. Orca's exposure
  is honest and simple, and it already runs SSH, server and cloud-VM hosts; ours is a design.
- **Risks**: the orchestrator is a single point of failure for starts; a stale capacity report
  places a unit on a full daemon (the daemon's own gate refuses, the scheduler retries);
  transparency makes problems harder to diagnose; restart elsewhere needs pushed work; clones
  cost disk and time on the first placement.
- **Improvement**: show the unit's *reason* in capacity terms ("waiting for memory", "cloning the
  project"); keep the daemon id in logs and an operator view; report unpushed work as at risk at
  every checkpoint (decided); an operator pin to a daemon for debugging is out of scope for now.

### 7. The coordinator's state is a git repo, pushed to an internal server, so it can resume elsewhere

- **Orca**: `MEMORY.md` in a folder on one computer, nightly tidy with Undo; the memory *history*
  is a file in Orca's data folder, outside the bot's home, so the bot cannot rewrite it (source).
  No git in `bot-home.ts` (that file only). Moving a bot to another computer is not documented.
- **Design**: one repo per coordinator (or a branch per coordinator, whichever is simpler) on an internal server in the cluster; commit before each
  effect, debounced push; a lease and an epoch make one daemon the writer; move flow resets the
  context and clones elsewhere; secret check on push; history squashed when it grows.
- **Verdict: better for continuity, worse for latency and simplicity.** Versioned state that
  survives a lost daemon is something Orca does not document. Git gives history, diffs and merge
  for free, and a trail kept outside the coordinator's reach as Orca does for memory history; the
  user sees and edits only the latest `memory.md` and `decisions.md` at first. Orca's plain folder is simpler and has no network dependency.
- **Risks**:
  - Push latency: a push per effect adds a round trip to every delegation. Debounce and
    write-ahead locally, push in the background; a push failure must not stop the coordinator
    (`state-unsynced`).
  - Conflicts: two daemons writing the same repo after a lease race. The lease and epoch are the
    fence; without them, git merges text files and quietly mixes two ledgers.
  - Single-writer lease: a daemon that is alive but partitioned holds the lease past its TTL; too
    short a TTL causes needless moves, too long delays recovery (decided: 60 s, renewed by the
    daemon heartbeat, never by the coordinator).
  - The git server is another service to run, back up and secure; credentials per daemon.
  - Secrets: a ledger line can contain a token; the push check is a scan, not a proof.
  - Growth: a commit per effect makes the log large; squash policy needed.
- **Improvement**: an internal in-cluster git server (decided), a fenced push (the epoch checked
  on push), commit per effect but push on a timer and at every handoff, and the lease renewal is
  a daemon heartbeat with a 60 s TTL (decided), never a coordinator action.

### 8. Templates are a read-only reference, copied once at creation

- **Orca**: a catalog of templates compiled into the app; creating a bot applies a package once
  (skills, schedules off, setup note); no update path found; a host without the template creates
  the bot from the seed alone (source).
- **Design (decision 3, amended)**: a reference `{url, ref}` to an external repository that micold
  reads read-only: resolve to a commit, fetch with a read-only credential, validate as data, copy
  the files once into the new state repo. No update policy: later template changes never reach
  existing coordinators.
- **Verdict: same in idea and in lifecycle (copy once, no update), better in source of truth,
  worse in reach.** Orca copies once from a catalog shipped in the binary; the design copies once
  from a repository the operator controls, so a template can change without a release. Orca ships
  24 templates and a plain-words path; the design has none yet.
- **Risks**: the reference is unreachable (only new coordinators are blocked); a malicious or
  broken repository changes what every *new* coordinator starts with (configured URL only, commit logged,
  read as data, size caps); coordinators drift from the template over time, by design, and a
  template fix never reaches them; the copy can hold a secret or a bad rule that stays in the
  coordinator's history (secret check on the copy).
- **Improvement**: log the commit of every creation so an operator can tell which coordinators
  started from a bad template; treat template files as data (instructions, skills, defaults),
  never code; copy the autopilot worker first, since it removes the pasted orchestrator block
  today. A fix for an existing coordinator is a manual edit or a new coordinator, not a flow.

## Where Orca does it better

- It runs now, including remote hosts, SSH, cloud VMs and bot triggers (Slack, Linear, GitHub,
  schedules); the design is a document.
- Its bot memory is user-editable Markdown with Undo and an audit file the bot cannot rewrite;
  ours is the same idea behind more machinery.
- Its answer gate has a conflict rule (`answer_conflict`) that the design should copy.
- Its mail is durable and typed as a pointer, retries are bounded, a failing task trips a circuit
  breaker, and wakes are edge-triggered with custody rows (source): the design should copy all
  four (ranked list).
- Its hosts work today and the user can always see where an agent runs; ours hides daemons, so a
  stuck start needs a visible capacity reason before the user can trust it.

## Ranked improvements

1. **Roles, binding and policy first (M1a to M3)**: nothing else works without the role
   field and the per-role rows; cheapest, highest effect, and they delete skill text at once.
2. **Epic, start gate and events (M4, M5, M7)**: the epic object, gate and queue remove the
   supervisor's mechanics, and edge-triggered events remove the heartbeat and polling that cost
   the most today.
3. **Durable typed messages, pointer delivery, request-id receipts and a conflict rule on
   answers (M6)**: copy Orca's pattern (source); it closes duplicate answers and lost mail.
4. **Restart ladder, attempt fencing, reset and cleanup (M9, M22, M10)**: bounded backoff with a 3-attempt circuit breaker
   keeps long runs alive; cleanup keeps disk under the 6 GiB limit.
5. **Approval records, permission prompts and runtime merge (M11)**: the coordinator never merges on its own authority;
   this is what lets the supervisor go.
6. **State repo in git, without the lease first (M13, M14)**: durable coordinator memory with local
   write-ahead and `state-unsynced`; the lease and move (M15) only when a second daemon is real.
7. **Registry and scheduler (M17, M18)** with capacity-phrased errors and no user-facing daemon, then
   restart on another daemon (M19).
8. **Template reader and one-time copy (M16)**: autopilot worker first, commit logged at creation.

## Gaps found

- A partitioned daemon that still holds a lease is handled by the 60 s TTL and the epoch check on
  push (decided); the right TTL for slow networks is untested.
- Backup and restore of the in-cluster git server are not designed (M13).
- No rollout switch is built yet: each rule gets a warn-for-one-release setting (decided; M3).
- Source of truth is decided: the state repo for what the coordinator decides and remembers, the
  orchestrator database for where units run and their status.
- Whether one coordinator scales to many epics is untested (design default: epic summaries, then a
  second coordinator).
- Orca's host or session cap by memory, any one-session-per-worktree rule and bot moves are
  unverified even after reading the source (see *Not verified*).

## What to build first

M1a to M3 (depth, role fields, session-to-worktree binding, role policy rows) and M23 (refusal
codes), then M4,
M5 and M7 (start gate, epic queue, session events). They are small, need no new service, and make
every later milestone testable. Build attempt fencing (M22) before restart on another daemon (M19):
 it is the largest gap against Orca. Do not start the git server, lease or scheduler (M13, M15, M18)
before roles and events exist: they are the largest risk and depend on the role model. Build the
state repo (M13, M14) before the lease and the scheduler, since a coordinator with durable state is
useful on one daemon.

## Proposed milestones

Each is sized for one autopilot unit (about 5 files and 200 lines at `effort:medium`, more at
`high`), has a test named, and keeps `mise run gate` green. They amend the plan above; the spec
and plan for #2404 will refine them. **The plan is the authority for milestone numbers:** `specs/2286-coordinator/plan.md`
(PR #2411) numbers M0 to M25 and this list uses its numbers and order of build (first wave: M1a,
M1b, M2, M3, M23, M4 to M7). Differences from the first revision of this document: M1 is split into
M1a and M1b; M12 into M12a (creation and project selection) and M12b (enforcement,
`project_not_assigned`); creation moved from M21 to M12a; M22 (attempt and reader fencing), M23
(refusal-code table), M24 (cross-project tools) and M25 (budgets and audit) are added. If the plan
renumbers, follow the plan.

- **M1a depth limit.** Already specified and tasked in `specs/2286-coordinator-m1-depth`;
  its derived `bot|lead|worker` label is superseded by M1b. Test: as in that plan.
- **M1b stored role.** Store `role` (`coordinator`, `worker`) and `depth` on session and worktree
  creation; agents cannot set them; `neighbourhood` reports both. Test: daemon test for refusal and
  report; a role an agent passes is ignored.
- **M2 session-to-worktree binding.** One session per worktree enforced at `create_session` and
  `start_session`; resume reuses the same binding. Test: second session in a worktree refused.
- **M3 role policy rows.** Add `role` to `Caller`; rows in `decide`: worker
  cannot create sessions or worktrees, coordinator cannot write repo files or push; each row has
  a setting that warns for one release and then blocks. The coordinator layout check is M14, not
  part of this one; the shared refusal-code table is M23. Test: table tests in `micold-core`,
  including a row in warn mode.
- **M23 refusal-code table (built right after M3).** One shared table of refusal codes
  (`code`, `reason`, `next`) for all tools (`depth_limit`, `no_capacity`, `fenced`,
  `project_not_assigned`, `request_mismatch`, `attempt_changed`, and so on); every refusal says what
  to do next. Test: every refusal in the table has a non-empty `next`; every tool refusal carries
  `code` and `next`.
- **M4 start gate and cap in the daemon.** Port `supervisor.sh cap` and `gate` (memory, load, count)
  into a pure core function called by `create_session`. Test: table test plus refusal reason.
  Then delete the script's duplicate in the skill.
- **M5 epic record, unit queue and dependencies.** Store epics and units; queue in `queued N`
  order; start the lowest on a free slot; `Touches:` overlap hold; **dependency edges between
  units** (a unit is `blocked` until its dependencies are done, then `ready`) and a **gate** (a
  unit may wait on one question to the user); user-only reorder. Test: in-process daemon test,
  including a unit that starts only after its dependency is done and a gate released by the first
  answer.
- **M6 durable typed messages and routing.** The message envelope and delivery rules (*Message
  model*): records with ids, `seq`, kinds, `priority`, `outcome` and size limit; one outstanding
  batch per mailbox **replayed until acknowledged** (`read_inbox`, `ack`); **consumer
  generation** fencing; `request_id` receipts so a retried mutation is replayed; router for
  question up, answer down, `done`; pointer delivery; a **notice to the asker** when the party
  holding its question stops; a **route for an answer that arrives after `done`**; typed
  `progress` records that never wake; `send_parent_input` writes a record. Test: routing and
  resume; an unacked batch is replayed and an ack of an acked batch is a no-op; a replaced reader
  gets `fenced` and the mail stays; a replayed request does not repeat; killing a coordinator
  with a question open produces one notice to the worker; an answer after `done` reaches the
  coordinator as a `late_answer`.
- **M7 session events to the coordinator.** Stopped, idle, asked, done, **stalled** and
  **permission** delivered to the owning coordinator with ids, at least once, edge-triggered (no
  timers); a parked coordinator is woken promptly, with bursts batched into one delivery and a
  wake that waits for a free slot when the cap is full (*Event-driven wake*); `progress` notes
  never wake. Events and messages pass only through the orchestrator, never a direct channel
  between daemons (target topology). Test: kill a child, assert one `stopped`; park the
  coordinator, finish a worker, assert a wake with one batched delivery; fill the cap and assert
  the wake queues and the event is kept; a silent unit past the stall threshold produces one
  `stalled`; a progress note produces no wake. Removes the heartbeat from the skills.
- **M8 PR events.** Merged, conflicting and checks-finished events from the orchestrator side. Test:
  kind e2e with a merged PR.
- **M9 restart ladder, outcomes and reset.** Restart with bounded backoff (10, 30, 90, 270, 600 s),
  3 attempts, then the unit fails and `escalated` fires; stale-base refusal is not an attempt;
  an escalation about a worker that is still alive is ignored; **outcome semantics** (`failed`
  means could not finish, finished work with bad results is `succeeded` and its body lists the
  problems); **resume the same conversation once** when the daemon proves the process exited,
  otherwise a new attempt (*Attempt fencing*); `reset` with the four preconditions and preamble
  re-injection. Test: daemon test with a killed child and a reset; a crashed worker on a live
  daemon resumes once in the same conversation and keeps its attempt; a `failed` outcome counts
  toward the breaker and a `succeeded` one with problems does not.
- **M10 cleanup after done.** The four checks, then `delete_worktree`; the unit's capability is
  revoked at release. Test: unmerged PR, dirty worktree and foreign parent are each refused; a
  released unit's capability is rejected.
- **M11 approval records, permission prompts and runtime merge.** The user's approval is stored per
  PR, and the user may grant a standing auto-merge permission per coordinator and project; the
  runtime performs the merge for a coordinator's request only with one of them, and audits it.
  A worker stopped at a **permission prompt** becomes an `escalation` with an id: first answer
  wins, a conflicting answer is refused (`answer_conflict`), secrets are masked in the summary.
  Test: merge refused without either, done with a PR approval, done with a standing permission,
  refused after the permission is revoked; two answers to one prompt, the second refused; a
  token in a prompt is masked in the event.
- **M22 attempt fencing and capability revocation.** The design in *Attempt fencing*: an attempt
  number and generation per unit; a per-attempt capability and credentials revoked at release or
  when a new attempt starts; a push from a stale attempt refused; `done` accepted only from the
  current attempt and process; a lost daemon is `unknown`, never `dead`; the old worktree
  reported as an orphan. Test: with two fake daemons, drop one mid-unit, start attempt 2, bring
  the first back: its push is refused, its `done` is refused with `attempt_changed`, its mail
  reads return `fenced`, and the unit has exactly one result.
- **M12a coordinator creation and project selection.** The user creates a coordinator and
  selects, as part of creation, the projects it may use (only projects the user can access; the only
  ones where it may create workers). `create_coordinator` and `set_coordinator_projects` are user
  only: the selection changes later by the user, never by the coordinator. Store: coordinator record
  (no owner project), `coordinator_projects` as the permission, unit rows keyed by epic, project
  and unit. Test: store tests; a project the user cannot access cannot be selected; a coordinator's
  or worker's attempt to create a coordinator or change a selection is refused.
- **M12b selection enforcement and project-less parent.** The orchestrator checks the permission
  at worker creation and refuses with `project_not_assigned` (`next`: ask the user to add the
  project); an opt-out applies to new units only; the parent link and `neighbourhood` accept a
  project-less parent. Test: a worker in a project that was not selected is refused with
  `project_not_assigned`; a worker in a selected project reports the right parent; a deselection
  affects new units only.
- **M13 internal git server and coordinator state repo.** An internal git server deployed in the
  cluster with the orchestrator (Kubernetes assumed); one repo per coordinator or a branch per
  coordinator, whichever is simpler; per-daemon short-lived credentials from the orchestrator;
  secret check on push; no force-push; the lease-epoch check on push, and the stale-attempt
  check on unit branches (M22). Test: in-process orchestrator test: create, clone, push,
  refused secret, refused force-push, refused stale-attempt push.
- **M14 coordinator state worktree.** Runtime creates the state worktree from the state repo:
  layout, layout check (a write outside it is reported and the next delegation refused until
  fixed), commit per change, debounced push, push-failure handling and `state-unsynced`, user
  edits to only the latest `memory.md` and `decisions.md`, preamble that rereads state after
  restart or reset. Test: restart and reset keep the ledger; push failure keeps the coordinator
  running.
- **M15 lease, epoch and move.** Per-coordinator lease and epoch (TTL 60 s, renewed by the daemon
  heartbeat, never by the coordinator), fenced push, takeover after expiry; the epoch is also the
  coordinator's mailbox generation, so after a move the old coordinator's outstanding batch is
  fenced; the move flow with a context reset as resume point. Test: two fake daemons;
  stale-epoch push refused; the old coordinator's read and ack return `fenced`; coordinator
  resumes on the second daemon.
- **M16 template reader and one-time copy.** Configure `{url, ref}`; resolve to a commit; read-only
  shallow fetch; validate as data; at coordinator creation copy the files once into the new
  state repo (`template/`, provenance trailer `template: <url>@<commit>`); at worker creation
  copy the worker files once into an ignored directory of the worktree; refuse creation with a
  reason when the reference is unreachable. No update flow. The autopilot worker preamble first
  (replaces the pasted orchestrator block). Test: from a local fixture repository, creation
  copies the files and records the commit; a write to the reference fails; a later change to the
  fixture does not alter an existing coordinator; an unreachable reference refuses only a new
  creation while an existing coordinator restarts; a path escape is rejected.
- **M17 daemon registry facts.** Each daemon reports memory, live sessions, load and the repos it
  holds; the orchestrator stores them with health. Test: link test with two fake daemons.
- **M18 daemon selection and start flow.** Pure core function (eligible, healthy, capacity and
  memory headroom, affinity, least loaded); reserve, create worktree, start session, confirm,
  with release and retry on the next candidate; creation of a coordinator or worker goes
  through it; a reservation expires after 120 s; the single-daemon start is the first shortcut,
  the one-pod-per-instance topology the target; the global queue uses it. User-facing text and
  tool results carry no daemon name and phrase refusals as capacity or availability. Test: table
  tests; a failing start retries elsewhere; a test that scans tool results and messages for
  daemon ids.
- **M19 restart on another daemon.** Daemon lost: a new attempt from the pushed branch on another
  daemon **after the old attempt is fenced** (M22), old worktree reported as orphan.
  Test: kind e2e that drops a daemon mid-unit and checks that the unit has one result.
- **M20 role preambles and skill shrink.** Serve the preamble per role from the runtime; it names
  the ids and the three calls (`ask`, `done`, `read_inbox`) and the `Q`, `A`, `DONE`, `CLEAR`
  text disappears from the skills; cut the skills to the judgment parts (rules 1 to 26 above
  removed from them); rename the `coordinator` skill to the coordinator name and delete
  `autopilot-supervisor`. Test: skill length and a manual run on the kind stack.
- **M21 coordinator registry and question inbox.** Web pages to see coordinators, their
  trees and epics and every pending question with its request id; answers route by request id;
  creation is the form of the M12a API (a multi-select of the projects the user can access) and the
  user alone changes the selection afterwards. Test: store tests and web e2e: create with two
  projects selected, the coordinator creates a worker in each and is refused in a third, the user
  changes the selection, the coordinator cannot.
- **M24 cross-project tools** (old epic M3): project-qualified refs `project / worktree`,
  authorized against the user's selection of M12a (a call naming an unselected project is refused
  with `project_not_assigned`), never a daemon. Test: two-daemon test.
- **M25 budgets and audit** (old epic M6 remainder): per-coordinator limits (live workers,
  spend), append-only audit of delegation and answers.

## Open questions

None. One list: the questions of this analysis (raised from the Orca source study, numbered
Q1 to Q8 in earlier text) and the plan's questions (PR #2411, `plan.md`, Q1 to Q5) were all
answered by the user, relayed by the parent on 2026-12-12. Decisions are logged as entries in
`orchestrator-roles-decisions.md`.

| Decision | Answer | Analysis question | Plan question |
|---|---|---|---|
| 27 | A late answer to a finished worker reaches the coordinator as a notice; a follow-up is a new unit on the same branch; workers end | 5 (follow-up after `done`) | Q1 |
| 28 | Task dependencies as data now: `deps` edges and one decision gate type; edges optional | none | Q2 |
| 29 | Only the user answers a worker's permission prompt, unless coordinator allow is enabled for that coordinator and project; never for secrets, cost or security prompts | 4 (permission prompt) | Q3 |
| 30 | The one resume counts as attempt 1 of the 3-failure ladder; a stale-base refusal does not count | none | Q4 |
| 31 | Stall: no output for 10 minutes, or a provider usage-limit or model-wait signal; a setting (not 15 minutes per epic) | 6 (stall threshold) | Q5 |
| 32 | Resume once when exit is proven, otherwise a new fenced attempt; silence is never proof of exit | 1 (resume or new attempt) | none |
| 33 | A stale push is refused by a per-attempt credential, revoked when the attempt is fenced, plus a server-side attempt-id check | 2 (stale push) | none |
| 34 | `failed` means could not finish and counts toward the 3-failure breaker; finished work with bad results is `succeeded` with the problems in the body | 3 (outcome of `done`) | none |
| 35 | Mail limits 16 KiB per message and 50 messages per batch; priorities `urgent` and `normal` only; all as settings tuned after M6 | 7 (mail limits), 8 (priorities) | none |

The four questions before these were answered by the user:

1. **Overlap with #2046** (agents with roles on Kubernetes): one shared data model for the agent
   tree, roles and questions; the code that runs agents on a daemon or on Kubernetes stays
   separate.
2. **Events while the coordinator is not running:** the user wants a more event-driven approach,
   with the coordinator reacting to events more frequently. Events wake it promptly; ordinary
   events (done, idle, PR changed) are **not** held until its next start. Which events wake it,
   how bursts are batched and the memory cost of waking a parked coordinator are design details
   for the spec (see *Event-driven wake*).
3. **Project opt-out:** a project's opt-out of coordinators covers new units; workers already
   started there finish.
4. **State area, source of truth:** the git state repo for what the coordinator decides and
   remembers; the orchestrator database for where units run and their status. Only the daemon
   holding the coordinator's lease writes the state repo.

### Decided on the plan (relayed from the parent, 2026-12-12)

The user's answers on the plan in PR #2411, relayed by the parent (decisions 27 to 31 in
`orchestrator-roles-decisions.md`):

- **Late answer and follow-up (27):** a late answer to a finished worker reaches the coordinator as
  a notice; a follow-up is a new unit on the same branch; workers end.
- **Dependencies (28):** task dependencies are data now: `deps` edges and one decision gate type;
  edges are optional.
- **Permission prompts (29):** only the user answers a worker's prompt, unless coordinator allow
  is enabled for that coordinator and project; never for secrets, cost or security prompts.
- **Resume counting (30):** the one resume counts as attempt 1 of the 3-failure ladder; a
  stale-base refusal does not count.
- **Stall (31):** no output for 10 minutes, or a provider usage-limit or model-wait signal; a
  setting.

### Decided earlier (removed from the open list)

(The four answers above came last; the following were decided before them.)

- **Supervisor role, role branches, template update policy, Orca source study** (decisions 1 to 4).
- **Who creates coordinators:** only the user, from a template.
- **Merging a PR:** by default only with the user's approval for that PR; the user may grant a
  standing auto-merge permission per coordinator and project; the daemon checks and audits both.
- **Placement and topology:** simplest first, architecture distributed; end target one daemon pod
  per coordinator and per worker, communicating event-driven through the orchestrator. Which
  daemon runs the coordinator: any healthy daemon chosen by the scheduler. Reservation timeout:
  120 s.
- **Worker depth:** workers never create sessions; depth stops at coordinator and worker; a worker
  that needs another session asks its coordinator, which may start a sibling worker.
- **Push at every checkpoint:** a worker pushes at every checkpoint; micold assumes the autopilot
  skill, in a modified version installed in the worker or provided by the runtime at start.
- **Project on several daemons and credentials:** a project may be cloned on any daemon; the
  orchestrator owns the credentials and hands them over when it creates a worktree; no operator
  allow-list.
- **Coordinator weight in the cap:** one third of a worker now, parked when idle once events
  exist.
- **Coordinator writes outside the layout:** the runtime reports it and refuses the next
  delegation until fixed; it does not block M3.
- **Worker reassignment:** never, a worker stays in its project.
- **Project selection:** when the user creates a coordinator, the user selects the projects on
  which it may create workers; the runtime enforces it; only the user can change it later, never
  the coordinator (from the user's decision on #2404 at 14:32 UTC, relayed by the parent).
- **memory.md and decisions.md:** the user edits only the latest versions; git history is for the
  coordinator's own use, hidden from the user at first.
- **Git server for coordinator state:** an internal server in the cluster (Kubernetes assumed);
  one repo per coordinator or a branch, whichever is simpler; the lease-epoch check on push stays.
- **Lease TTL and renewal:** 60 s, renewed by the daemon heartbeat, never by the coordinator.
- **Warn mode:** one setting per rule; a rule warns for one release, then blocks.
- **Operator override** (pinning a unit to a daemon): out of scope for now.

### Design defaults taken without asking

These were open questions of an earlier revision that the user's comments did not answer; this
document takes the recommended answer and the user may overrule any of them.

- **Who creates an epic:** the coordinator, from the user's issue list.
- **Scaling beyond one coordinator:** runtime-built epic summaries first; several independent
  coordinators, each with its own state repo, are allowed; never a nested layer.
- **Retry of a dead worker:** bounded backoff, 3 attempts, then the unit fails and escalates; a
  stale-base refusal is not an attempt (the Orca pattern, source).
- **Message delivery to a terminal agent:** the body stays in the store; a short pointer is typed
  when the agent is idle (source).
- **Template reference:** the operator's `ref` is resolved once at creation and its commit
  recorded as provenance; the URL is configured by whoever installs micold, never by an agent;
  the template is read as data with size caps; an unreachable reference refuses only a new
  creation ("template unavailable").
- **Unverified Orca facts** (memory-based cap, one-session rule, bot move): not checked; none
  changes a milestone.

## Changelog

Revision 2, applying the user's decisions of 2026-12-12 on #2404 (decisions 1 to 4). The decisions
and the user's words are logged in `orchestrator-roles-decisions.md`. Structure kept; text revised throughout.

- **Decision 1 (no supervisor, bot renamed coordinator).** Removed the supervisor role and every
  section built on it: the three-role table column, the supervisor runtime duties, the
  supervisor worktree, the sparse-checkout idea, supervisor templates, the supervisor rows of the
  cost estimate. Renamed bot to coordinator throughout (the `coordinator` skill name stays as
  the implementation name, mentioned once at the top). Added *The epic as a runtime object*
  (queue, cap, memory gate, restarts, cleanup, ledger, approvals). Reworked the mapping table, the
  role worktree table, the 26 prompt rules (supervisor duties moved to the epic or the
  coordinator), the runtime duties per role, the gaps against #2286, comparison points 2 and 5,
  the ranked improvements, the milestones (new epic and approval milestones; the supervisor part
  of the registry milestone removed) and the open questions. Why: the supervisor's mechanical
  work is runtime work, and the rest is judgment the coordinator can hold; this removes a layer
  and its extra session.
- **Decision 2 (no branches for roles; coordinator has its own repository).** Dropped the role
  branch names (`bot/<name>`, `sup/<epic>-<n>`) and the old open question on branch naming for
  role worktrees. The state area is a worktree of the coordinator's own state repo (single
  `main`), unrelated to any project; workers keep project worktrees and issue branches. Why:
  roles that edit no product code need no branch, and a separate repo removes branch bookkeeping.
- **Decision 3 (templates are a read-only external reference, copied once).** Rewrote
  *Templates*: a template is a reference to an external repository that micold reads read-only;
  its files are **copied once** into the coordinator's state repo at creation. Removed the
  template update policy, the merge flow, "update available", the create-from-tag history strip
  and the old open question on updates. Kept what the runtime must do: configure, resolve to a
  commit, fetch read-only, validate as data, copy once, handle an unreachable reference (only new
  creations are blocked), audit. The worker files are copied once into an ignored directory of the
  worker worktree (the overlay wording, unchanged in spirit). Replaced the template milestone with
  a reader and copy milestone and added questions on the template reference (later turned into defaults). Amended after the user's
  correction: the first revision of this revision dropped copy-in; it is back. Why: one external
  source of truth at creation, and no drift-management feature to build.
- **Later review comments (14:00 to 14:06, applied here).** Decided and applied: 120 s
  reservation timeout (start flow); only the user creates coordinators, from a template
  (coordinator responsibilities); merge by the user's approval per PR or under a standing
  auto-merge permission per coordinator and project, checked and audited by the daemon (rule 20,
  coordinator section, template permissions, milestone 11); *Target topology* (simplest first,
  distributed design, one daemon pod per coordinator and worker, event-driven through the
  orchestrator; the same-daemon tie-break is an early shortcut); the coordinator runs on any
  healthy daemon; "bot" stays the user-facing name (*What to adapt*, item 2). The decided
  questions left the open list. The questions on sharing the model with #2046 and on events for
  an idle or absent coordinator stay open, reworded plainly (questions 3 and 4). An earlier
  template wording (pinned tag, opt-in update merges) is not carried over: the user's later
  decision (copy once, no update policy) stands.
- **Review comments of 14:08 to 14:18 (applied here).** Decided and applied: workers
  never create sessions and ask their coordinator for a sibling (rule 13, worker section); a
  worker pushes at every checkpoint and uses a modified autopilot skill installed in it or provided
  by the runtime (worker section); a project may be cloned on any daemon with credentials handed
  over by the orchestrator, operator allow-list dropped (registry, selection policy); coordinator
  weight one third now, parked when idle later (cost section); a write outside the state layout is
  reported and refuses the next delegation, not blocking milestone 3 (state area, milestones 3 and
  14); workers are never reassigned; the user edits only the latest `memory.md` and
  `decisions.md`, git history hidden at first (backup and versions); in-cluster internal git
  server, repo or branch per coordinator, lease-epoch check kept (state area, comparison 7,
  milestone 13); lease TTL 60 s renewed by the daemon heartbeat (comparison 7, milestone 15); warn
  mode, one setting per rule (comparison 3, milestone 3); operator override out of scope
  (comparison 6). Removed stale prose ("the git server is not chosen", "plain bare repo on the
  orchestrator host", the git server options list). Added *Answer next*, the *Decided* list and
  the *Design defaults* list; four questions stay open, worded as in *Answer next*.
- **Last four questions answered (applied here).** Shared model with #2046; events wake the
  coordinator promptly, not hold-until-next-start (new *Event-driven wake* section, rule 15, the
  coordinator event bullet, comparison 2 risks, milestone 7 and its test, plan-table row);
  project opt-out for new units only; source of truth split between the state repo and the
  orchestrator database. *Open questions* is now empty and *Answer next* says so.
- **Decision 4 (study Orca's source).** Added *Orca source study* (cross-agent communication, wake
  and retry, depth and limits, hosts, bots and templates, with paths, what each shows, and what
  was not verified). Changed verdicts where the source differs from the docs: Orca does have a
  concurrency cap, a 3-failure circuit breaker, stale-base refusal and receipts (comparison 3);
  its 15 s heartbeat is a `check` keepalive; its templates are compiled in, applied once
  (comparison 8); its memory history lives outside the agent's reach (comparison 7); mail is
  durable with pointer delivery. Added mapping rows, adopted patterns (milestones 6, 7, 9) and
  questions on retry and pointer delivery (later turned into defaults). Closed the old "study Orca's source?" question.
- **Open questions reduced to 4 (24 became 25, 21, then 4).** First dropped as answered or moot:
  supervisor state-only area; who creates supervisors; worker depth beyond two levels; role branch
  naming (decision 2); study of Orca's source (decision 4); tracked changes in a role worktree;
  template update policy (decision 3). Then removed as decided by the later comments (see the
  next entry). Four remain: overlap with #2046, events while the coordinator is not running,
  project opt-out for workers already started, and which store wins when the state repo and the
  orchestrator database disagree. Five earlier questions the user never answered (epic creator,
  scaling, retry policy, pointer delivery, template reference details) and the unverified Orca
  facts became "design defaults taken without asking".
- **Milestones renumbered (20 became 21).** New: 5 (epic and unit queue, from the old queue
  milestone), 11 (approval records and runtime merge, split from the old registry milestone), 16
  (template reader and one-time copy, replaces the template milestone). Re-scoped: 1, 6, 7, 9, 12, 13 to
  15, 20, 21 (coordinator and worker only; pointer delivery, receipts, edge-triggered events,
  circuit breaker).
- **Project selection at coordinator creation (relayed decision, 14:32 UTC).** The user selects
  the projects accessible to a new coordinator, that is, where it may create workers; the runtime
  enforces it; only the user can change the selection later, never the coordinator. Applied to
  cross-project work (assignment as permission), the coordinator responsibilities, the template
  parameters (allowed projects), rule 25, comparison 4, milestones 12 and 21 and the *Decided*
  list; logged as decision 26 in `orchestrator-roles-decisions.md`.
- **Decisions log and source of truth.** The review copy of this document (a Claude doc) is
  dropped; the repository is the only source of truth. Added `orchestrator-roles-decisions.md`
  (every user comment verbatim with its outcome, plus the earlier instructions from #2404) and a
  header note that review comments go on the pull request.
- **Orca source gaps (revision 3).** At the user's request (relayed: include in the design the
  gaps found by the Orca source analysis) the 13 gaps in `docs/design/orca-agent-communication.md`
  (PR #2410) are covered: new sections *Message model*, *Attempt fencing* and *Orca gaps and where
  the design covers them* (table: gap, design rule, milestone, test, decision needed); runtime
  duties for the epic, coordinator and worker amended (dependencies and gates, attempt-bound
  reports, outcome, permission prompts, orphan notice, late answer, `stalled`); eight new open
  questions with Recommended answers (none decided).
- **Milestone numbers follow the plan.** The plan in PR #2411 (`specs/2286-coordinator/plan.md`)
  is the authority. Proposed milestones now use its M0 to M25 and its build order: M1 split into
  M1a and M1b; M12 split into M12a (coordinator creation and project selection) and M12b
  (enforcement, `project_not_assigned`); creation moved from M21 to M12a; added M22 (attempt and
  reader fencing), M23 (refusal-code table, right after M3), M24 (cross-project tools) and M25
  (budgets and audit). Every milestone reference in this document and in
  `orchestrator-roles-decisions.md` uses these numbers; entries of earlier revisions below use the
  numbers of the first revision (M1 to M21), which are unchanged except as listed.
- **Five decisions on the plan (relayed).** Added decisions 27 to 31 to the decisions log and
  applied them: late answer and follow-up (message model rule 10, gap 9), dependencies and one gate
  type (epic duties, gap 11), permission prompts answered by the user only unless coordinator allow
  is enabled (gap 8, open question 4 closed), resume counting (attempt fencing rule 5, gap 5), stall
  threshold 10 minutes (message model rule 11, gap 10, open question 6 closed; the earlier
  Recommended 15 minutes is replaced).
- **All questions answered (final).** The user's answers to the eight analysis questions and the
  five plan questions (decisions 27 to 35, relayed by the parent) leave no open questions. New
  decisions 32 to 35: resume once when exit is proven, otherwise a new fenced attempt (silence
  never proof); stale push refused by a per-attempt credential plus a server-side attempt-id
  check; `failed` counts toward the breaker; mail limits and priorities as settings. *Open
  questions* is one list that maps the analysis' numbering to the plan's Q1 to Q5; the stall
  threshold is 10 minutes (the 15-minute proposal is gone); *Answer next* says no questions remain.
- **Not done here:** any spec, plan or code.
