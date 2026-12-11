# Orchestrator bots: plan

Epic: #2286. Skill (M0): `.claude/skills/orchestrator-bot/SKILL.md`.

## Goal

Top-level bots, like Orca Bot, running as micold sessions. A bot has one or more assigned projects,
delegates work to child sessions that may create children up to a depth limit, and is the only
path for questions: up to the user, answers back down to the asking session.

## Model

- **Bot**: a session at the top of a tree (depth 0). Many bots can exist; a project can be assigned
  to several bots and a bot to several projects.
- **Unit**: one delegated piece of work (an issue or a one-line goal) with a project, a depth, a
  worktree and a session.
- **Depth**: parent-chain length below the bot. Limit is a setting (default 3, hard maximum 4).
- **Question**: text, options, recommended option, asking session, unit path (`bot/unit/subunit`),
  request id. A question travels child to parent, hop by hop, to the bot, then to the user.
- **Answer**: carries the request id, travels down the same path to the asking session only.

## What the daemon gives today

| Need | Today | Gap |
|---|---|---|
| Parent link, scope (parent, siblings, direct children) | #1857, `neighbourhood`, `send_parent_input` | no depth cap (spec 1857 line 168: "no nesting limit") |
| Ownership checks, recovery, question routing | supervisor skill and `supervisor.sh` | file ledger, one project, no registry |
| Cross-project reach | none: MCP tools see only the caller's project | project-qualified refs (M3, builds on #1727, #2126) |
| User sees questions | `AskUserQuestion` in the bot's own session | no web inbox; MCP confirmations never shown (#2284) |
| Answer routing | `send_session_input` by session id | no request id; breaks when a session id changes (resume, `/clear`) |
| Bot learns a child stopped, went idle, asked, finished or its PR changed | none: a bot wakes only on user input or a child's own message; a silently dead child goes unnoticed | event channel to the bot (M7); until then the skill's periodic heartbeat |
| Assignment of projects to bots | none | registry in the orchestrator (M2) |
| Policy | roles planned (#1734) | per-bot limits, audit (M6) |

## Milestones

- **M0 skill.** Prompt-level bot in one project: ledger, delegation with a depth header, question
  relay, ownership rules. Limits are stated in the skill (cross-project unreachable, depth by prompt).
  *Done when:* a bot started with `/orchestrator-bot` delegates two issues, relays one child question
  to the user and the answer to that child. Manual check on the kind stack.
- **M1 depth and roles in the daemon.** Setting `orchestrator.max_depth`; creation of a worktree or
  session whose parent chain would exceed it is refused with a clear reason; `neighbourhood` reports
  `depth` and `role` (bot, lead, worker). *Test:* in-process daemon test for the refusal and for
  `neighbourhood`.
- **M2 bot registry.** Orchestrator store tables `bots` and `bot_projects`; API and web client
  pages to create a bot, assign projects, see its tree. A bot session is bound to its record.
  *Test:* store tests; web e2e on the kind stack.
- **M3 cross-project tools.** MCP calls for a bot may name another assigned project; refs are
  project-qualified; the orchestrator authorizes against `bot_projects`. Each project can opt out.
  *Test:* two projects on the kind stack; a bot creates a worktree in each; an unassigned project is
  refused.
- **M4 question inbox.** Orchestrator records every question with a request id and shows it in the
  web client (and in the attention list, with a notification); answering routes to the asking
  session by request id, so a resumed session still gets it. Includes #2284. *Test:* web e2e.
- **M5 recovery.** Daemon and orchestrator restarts keep bots, units and pending questions; a dead
  child is restarted once, then escalated. Moves the file ledger into the store. *Test:* kind e2e
  that restarts a daemon mid-run.
- **M6 policy.** Roles for bot and child actions, append-only audit entries for delegation and
  answers, per-bot limits (live children, depth, spend).
- **M7 bot events (event driven, replaces polling).** The daemon pushes an event to the owning bot
  session when a child session stops or dies, goes idle, asks a question, reports done, or when a
  child's PR changes state (merged, conflicting, checks finished). An event wakes the bot with a
  short structured message (unit, session, kind, one line of detail); the bot acts on it instead of
  rereading everything. Events are delivered at least once and carry an id, so a restarted bot
  skips what it handled. Session events reuse the daemon's existing session lifecycle signal and add
  only the delivery to the bot. When it ships, the skill's heartbeat is removed (kept only as a long fallback, 1h+).
  *Test:* daemon test that kills a child and asserts the bot gets one `stopped` event; kind e2e
  with a merged PR.

Order: M0 now; M1 and M4 next (smallest, unblock safe use); then M7 (it removes the polling the M0
skill needs to notice dead children; M5 builds on it), then M2, M3, M5, M6. M1 needs no
orchestrator; M2 to M6 need the orchestrator (#1722) and its web client. M7 needs the daemon only
for session events and the orchestrator for PR events.

## Open questions

1. Does a bot run in a project's `default` worktree or in its own worktree? Root-only is simplest
   (the supervisor does this) but forbids delete and rename of worktrees (Constitution III).
2. Who may answer a question the bot is allowed to resolve itself? The skill uses the supervisor's
   rule: never category "scope, cost, credentials, security".
3. Overlap with #2046 (agents with roles on Kubernetes): same tree-and-questions shape, different
   runtime. Decide whether M2 and M4 are shared with #2046 M3 and M4 or kept separate.
4. Where do budgets live (per bot, per project, per user)? Needed for M6.
5. M7: how does an event reach a bot session that is itself idle or has no process (queue until
   the next start, or start it)? Who watches PR state (orchestrator webhook or a poll on the
   orchestrator side, not in the bot)?
