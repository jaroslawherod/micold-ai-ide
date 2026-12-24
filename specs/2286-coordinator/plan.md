# Coordinators: plan

Epic: #2286. Skill (M0): `.claude/skills/coordinator/SKILL.md`. Design sources:
`docs/design/orchestrator-roles-orca-analysis.md` and `docs/design/orchestrator-roles-decisions.md`
(the user's decisions, verbatim; PR #2407), `docs/design/orca-agent-communication.md` (PR #2410).
This revision (issue #2286, flow feature, plan only) replaces the milestone list with the role model.
It adds no `spec.md`: the epic has none (its spec text is the issue body), so the decisions that
contradict the old plan are recorded below and the plan is amended in place.

## Decisions (they override the earlier text of this plan)

1. **Two roles.** A **coordinator** (what users call a bot) is top level, belongs to no project, is
   the only role that talks to the user, and is created only by the user from a template. A
   **worker** does one task in one worktree, ends, follows the autopilot skill that the runtime
   pushes at every checkpoint, and never creates sessions: it asks its coordinator for another.
   There is no supervisor role. The **epic** is a runtime object (queue, cap, gate, restarts,
   cleanup, ledger rows, approvals). The old `lead` role and the old M1 label `bot, lead, worker`
   are replaced by `coordinator, worker`.
2. **The runtime owns as much as possible**: role and depth, routing of questions up and answers
   down, cap and memory gate (the coordinator counts one third of a worker), queue, restarts,
   context reset, cleanup, permissions per role, and the merge rule (per-PR user approval, or a
   standing auto-merge permission per coordinator and project; the daemon checks and audits both).
   Prompts keep only judgment (splitting work, ordering PRs, whether a question needs the user).
3. **A session is bound to exactly one worktree.** The coordinator's is a **state area**: a worktree
   of its own repository, unrelated to any project, versioned and pushed to an internal git server
   in the cluster (Kubernetes assumed), one repo per coordinator. Lease 60 s renewed by the daemon
   heartbeat, epoch fencing on push. The user edits only the latest `memory.md` and `decisions.md`.
4. **Templates** are a reference to an external read-only repository, copied once into the state
   repo at creation. No update policy. Template parameters include the **allowed projects**
   (default none; the user's selection at creation fills it).
   **Project selection (decided later):** when the user creates a coordinator, the user selects the
   projects it may use, from those the user can access; it may create workers only there. The
   runtime enforces it at worker creation and refuses with the typed code `project_not_assigned`.
   Only the user changes the selection, never the coordinator.
5. **Daemons are internal and invisible.** The orchestrator selects the daemon when a role instance
   is created and starts it there, and owns and hands over credentials. Reservation timeout 120 s.
   Start simple, design distributed: the target is one daemon pod per coordinator and per worker,
   talking only through the orchestrator, event driven. Events wake the coordinator promptly.
6. **Source of truth.** The state repo wins for what the coordinator decides and remembers
   (`memory.md`, `decisions.md`, notes). The orchestrator database wins for where units run and
   what state they are in (placement, queue, attempts, approvals). `ledger.md` in the repo is a
   readable mirror the runtime writes; the coordinator never edits unit status in it.
7. **Shared data model with #2046** (who started whom, role, questions and answers); the code that
   runs agents stays separate. A project's opt-out applies to new units only. Operator override of
   placement is out of scope.
8. **Build in micold, reuse Orca patterns only** (`orca-agent-communication.md`: no decision is
   contradicted; Orca has no scheduler, pod model or replication). The largest gap Orca exposes is
   fencing an old attempt and old mail readers after a restart or move: it has its own milestone
   (M22). One untested spike is a risk-reduction task (S1), not a dependency.
9. **The five former open questions: DECIDED by the user, 2026-12-12** (verbatim).
   - **Q1 (gap 9), DECIDED (a):** a late answer reaches the coordinator as a notice and a
     follow-up is a new unit on the same branch.
   - **Q2 (gap 11), DECIDED (a):** deps edges and one decision gate type now in M5, edges optional.
   - **Q3 (gap 8), DECIDED:** only the user answers a worker's permission prompt unless
     coordinator allow is enabled for that coordinator and project, never for secrets, cost or
     security prompts.
   - **Q4 (gap 5), DECIDED:** yes, the one resume counts as attempt 1 of the ladder; a stale-base
     refusal still does not count.
   - **Q5 (gap 10), DECIDED:** no output for 10 minutes or a provider usage-limit or model-wait
     signal, as a setting.

## Goal

Coordinators ("bots") running as micold sessions, assigned projects, delegating each task to a
worker in its own worktree, and the only path for questions: up to the user, answers back down to
the asking worker. The runtime, not a prompt, enforces roles, limits, routing, restarts and merges,
and keeps a coordinator's memory durable so it can resume on any daemon.

## Model

- **Coordinator**: depth 0, no project, own state area and session. Many can exist; a project may
  be assigned to several coordinators and a coordinator to several projects (assignment is a
  permission the user grants at creation and may change later, not ownership; a worker can be
  created only in an assigned project).
- **Epic**: runtime record of a goal and its issues; owns the queue and the epic-level events.
- **Unit**: one task of an epic: project, worktree, attempt number, state, PR. **Worker**: depth 1,
  the session of the unit's current attempt.
- **Attempt**: one run of a unit on one daemon. A restart after a lost daemon is a new attempt.
- **Message**: durable record (id, kind `question|answer|done|progress|event|escalation|instruction`,
  from, to, `reply_to`, `request_id`, `attempt`, `generation`), delivered by pointer.
- **Generation**: the fencing number of a mailbox reader (per coordinator and per unit). A
  coordinator's lease epoch is also its mailbox generation.

## What the daemon gives today

| Need | Today (grounded) | Gap |
|---|---|---|
| Parent link and scope | `crates/micold-core/src/worktree_parent.rs` (`ParentLink`, `neighbourhood`), daemon `mcp/tools.rs` (`neighbourhood`, `send_parent_input`); specs 1857, 1945 | no depth, no role, project-scoped |
| Depth limit | designed and merged as spec 2286-m1-depth (`depth.rs`, `session.max_depth`); code not built | M1a |
| Role in policy | `mcp/policy.rs`: `Caller {session, project, location, provider}`, pure `decide`, no role | M3 |
| One session per worktree | `SessionLocation` in `session.rs`; nothing stops several sessions in one worktree | M2 |
| Cap, gate, queue, recovery, ownership, cleanup | `scripts/autopilot/supervisor.sh` (cap `(limit-reserve)/per_unit`, 1536/1536 MiB), `runs-of-parent.sh`, two skills (208 and 121 lines) | M4 to M6, M9, M10 |
| Memory figures | daemon `memory.rs` (cgroup sampling), core `daemon_resources.rs` | input to M4 |
| Restart of a dead child | daemon `supervisor.rs` (exit detection), `supervision.rs` (pure restart policy) | ladder per unit (M9) |
| Session change signal | daemon `orchestrator/watch.rs` receives `SessionChanged`, `CatalogChanged`; `idle.rs`, `hooks.rs`, `activity.rs`, `attention.rs` | events to a coordinator (M7) |
| Messages | `send_session_input`, `send_parent_input`, typed text `Q`/`A`/`DONE`/`CLEAR`; no ids | M6 |
| Orchestrator | store (`orchestrator/db/*`, core `orchestrator/store.rs`), registry and directory, `link.rs`, `orchestrator_link/{renew,dial,resend}.rs` heartbeat, `work_orders.rs`, `git_credential.rs` (#2126), audit (`orchestrator/db/audit.rs`), roles for users (#1734) | no coordinator, epic, unit, message, lease tables; no git server |
| User sees questions | `AskUserQuestion` in the bot session; MCP confirmations (`mcp/confirm.rs`) never reach the web client (#2284) | M21 |

## Milestones

M0 (skill, merged #2287) stays; each runtime milestone deletes rules from it (M21 removes the
rest). Numbers M1 to M21 are those of the analysis; M22 to M25 are added here. Each milestone is
one autopilot unit (about 5 files and 200 lines at `effort:medium`, more at `high`), runs through
`/speckit-autopilot`, keeps `mise run gate` green, and names the modules it touches. "Core" is
`crates/micold-core/src`, "daemon" is `crates/micold-daemon/src`, "orch" is
`crates/micold-daemon/src/orchestrator`. New files are marked NEW; all other paths exist.

**Old epic milestone to new:** M1 depth and roles → M1a, M1b, M3; M2 registry → M12a + M21;
M3 cross-project → M24; M4 inbox → M6 + M21; M5 recovery → M9, M10, M20; M6 policy → M3 + M25;
M7 events → M7, M8.

### First wave (recommended order: M1a, M1b, M2, M3, M23, M4, M5, M6, M7)

- **M1a depth limit.** Already specified and tasked in `specs/2286-coordinator-m1-depth`
  (`core/depth.rs` NEW, `worktree_parent.rs`, `mcp/errors.rs`, `daemon_config`, daemon `state.rs`,
  `catalog.rs`, `ops.rs`, `mcp/tools.rs`). No change except that its derived `bot|lead|worker`
  label is superseded by M1b. *Test:* as in that plan. *Depends:* none.
- **M1b stored role.** Store `role` (`coordinator|worker`) and `depth` at session and worktree
  creation; agents cannot set them; `neighbourhood` reports both; replaces `Role::of` in
  `depth.rs`. Touches: core `depth.rs`, `worktree.rs` (`ParentLink`), `mcp/tools.rs`; daemon
  `mcp/tools.rs`, `catalog.rs`, `ops.rs`. *Test:* daemon test for refusal and report; a role an
  agent passes is ignored. *Depends:* M1a.
- **M2 session-to-worktree binding.** One session per worktree at `create_session` and
  `start_session`; resume reuses the binding; the check runs on every tool call. Touches: core
  `session.rs` (`SessionLocation`), `mcp/policy.rs`; daemon `ops.rs` (`start_session`),
  `state.rs`, `mcp/tools.rs`. *Test:* second session in a worktree refused; resume and `/clear` keep
  the binding. *Depends:* M1b.
- **M3 role policy rows.** `role` on `Caller`; `decide` rows: a worker cannot `create_session`,
  `create_worktree`, `delete_*`, `stop_*`, `interrupt_*`; a coordinator cannot write repo files or
  push; `parent` passed by an agent is refused; each row has a setting that warns for one release,
  then blocks. Touches: core `mcp/policy.rs`, `mcp/errors.rs`, `daemon_config`; daemon
  `mcp/tools.rs`, `mcp/confirm.rs`. *Test:* table tests in `micold-core`, including a row in warn
  mode; daemon in-process refusal. *Depends:* M1b. Uses the refusal table from M23 when it lands;
  until then each row carries `code` and `reason` in the existing `OpError`.
- **M23 refusal-code table (built right after M3).** One shared table of refusal codes
  (`code`, `reason`, `next`) for all tools: `depth_limit`, `no_capacity`, `fenced`,
  `project_not_assigned`, `request_mismatch`, `dispatch_inactive`, `worker_identity_changed`, `template_unavailable`, and so on; every refusal says
  what to do next. Touches: core `mcp/errors.rs` (`ErrorCategory`), `mcp/jsonrpc.rs`, daemon
  `mcp/tools.rs`; docs `agent-tools.md`. *Test:* a test that every `ErrorCategory` has a row and
  every tool refusal carries `code` and `next`. *Depends:* M3.
- **M4 start gate and cap.** Port `supervisor.sh cap` and `gate` (memory, load, count; coordinator
  weighs one third) into a pure core function called by `create_session`. Touches: core
  `daemon_resources.rs` or NEW `start_gate.rs`; daemon `memory.rs`, `ops.rs`, `mcp/tools.rs`.
  *Test:* table test (6 GiB gives 3 workers plus the coordinator) with a refusal reason. Delete the
  script's `cap` and `gate`. *Depends:* M3.
- **M5 epic record and unit queue.** Epics and units in the orchestrator store; queue in `queued N`
  order; lowest starts on a free slot; `Touches:` overlap hold; user-only reorder; unit carries
  `attempt`; optional `deps` edges between units and a decision gate (first answer wins, a
  conflicting second answer is an error; Q2 decided: edges and one gate type now, edges optional). Touches: core `orchestrator/store.rs`, NEW `orchestrator/epic.rs`; orch `db/mod.rs`,
  NEW `db/epics.rs`, `ops.rs`. *Test:* in-process orchestrator test (queue order, overlap hold,
  coordinator cannot reorder, a unit with an open dependency is held, a gate's second answer is
  refused). *Depends:* M4 (the coordinator record comes with M12a; until then a
  single implicit coordinator row).
- **M7 events to the coordinator.** `stopped`, `idle` (as an edge), `asked`, `done`, `stalled`,
  `permission`, `escalated`, `state-unsynced`, queue-slot-free, delivered by the orchestrator with
  ids, at least once, edge triggered, no liveness timers or polling (the only timer is the failed-wake backoff). Wake table per the analysis and
  `orca-agent-communication.md` (question, done, stopped, escalated, stalled, permission, PR events
  and an urgent user answer wake; `progress` and heartbeat never do). Bursts are batched into one
  delivery; a wake waits for a free slot and the event stays in the store. Source: existing
  `SessionChanged` and the daemon's `idle.rs`, `hooks.rs`, `activity.rs`; new delivery through
  `orchestrator_link`. Touches: core `protocol/messages.rs` (bump `PROTOCOL_VERSION` by hand),
  `orchestrator/route.rs`; daemon `idle.rs`, `supervisor.rs`, `orchestrator_link/*`, orch `hub.rs`,
  `watch.rs`. *Test:* kill a child, assert one `stopped`; park the coordinator, finish a worker,
  assert one batched wake; fill the cap, assert the wake queues and the event is kept; a silent
  worker raises one `stalled`; a worker stopped at a prompt raises one `permission`. `stalled`
  fires after no output for 10 minutes or on a provider usage-limit or model-wait signal; the
  threshold is a setting (Q5, decided). Removes the
  skill's heartbeat. *Depends:* M5, M6 (events are messages of kind `event`).

### Messages, restarts, approvals

- **M6 durable typed messages and routing.** Orchestrator-stored records using the envelope in
  `orca-agent-communication.md` (runtime-set `from`, `seq`, `attempt`, `generation`; agent-set `to`,
  `kind`, `subject`, `body`, `reply_to`, `options`, `request_id`). Router: question up, answer down
  by request id (survives resume and `/clear`), `done` once. Mutations carry `request_id` with a
  payload hash (same id, other input: `request_mismatch`; same input: replay). Delivery by pointer
  ("N messages, call `read_inbox`"); NEW MCP tool `read_inbox` with `ack`; one outstanding batch
  (at most 50 messages and 16 KiB) replayed until acked; `urgent` before `normal`, FIFO within a
  level; body at most 16 KiB (larger content is a file path in the state repo or worktree);
  `progress` never wakes; a question whose taker stops notifies the asker; first answer wins
  (conflict is an error); `done` carries `outcome` (`succeeded`, or `failed` = could not finish;
  finished work with bad results is `succeeded` and the body lists the problems); a late answer to
  a worker that already sent `done` is routed to the coordinator as a notice, and a follow-up is a new unit on the same branch (Q1,
  decided). `send_parent_input` writes a record; `send_session_input` stays the
  user's typing only. Touches: core `orchestrator/record.rs`, NEW `orchestrator/mailbox.rs`,
  `mcp/tools.rs`, `protocol/messages.rs`; daemon `mcp/tools.rs` (`send_parent_input`),
  `input_driver.rs`, orch `db/*` NEW `db/mail.rs`. *Test:* routing, resume, replayed request,
  replay until ack, priority order, oversize refusal; a question whose taker stops gives the asker
  one notice; `done` carries `outcome` and a succeeded unit with problems is delivered with them; an
  answer after `done` reaches the coordinator as a notice; `progress` does not wake. *Depends:* M3, M5, M23. The data model is the
  one shared with #2046 (see Risks).
- **M8 PR events.** Merged, conflicting, checks finished, from the orchestrator side (GitHub reads
  already in `orch/github_api.rs`), as `event` messages. *Test:* kind e2e with a merged PR.
  *Depends:* M7.
- **M9 restart ladder and reset.** Restart with 3-failure circuit breaker and 10, 30, 90, 270, 600 s
  backoff; stale-base refusal is not an attempt; after the breaker the unit fails and `escalated`
  fires; an escalation is ignored while the worker is alive; the first recovery is **one resume of the same conversation** in the same worktree on the same
  daemon, keeping the same attempt (a new terminal would run the unit twice); a new attempt starts
  only after a daemon loss (M19), and the one resume counts as attempt 1 of the breaker's ladder (Q4, decided; a stale-base refusal
  still does not count); `reset`
  action with the four preconditions, preamble re-injection; a question whose taker was reset
  notifies the asker. Touches: daemon `supervisor.rs`, `supervision.rs`, `ops.rs`;
  orch unit table. *Test:* daemon test with a killed child, a reset, and an escalation ignored while
  alive; reset the coordinator while a worker waits on its answer: the worker gets one notice. *Depends:* M5, M7.
- **M10 cleanup after done.** The four checks (PR merged, `DONE` received, owned, clean), then
  `delete_worktree`; the unit's per-attempt capability and credentials are revoked at release.
  *Test:* unmerged PR, dirty worktree and foreign parent each refused; a `failed` unit is not
  cleaned as merged; after release the unit's capability is rejected.
  *Depends:* M5, M6. Retires `runs-of-parent.sh` and `safe-to-remove.sh` duplicates.
- **M11 approvals and runtime merge.** An approval request is an `escalation` message with an id,
  first answer wins, secrets masked; a worker's permission prompt is answered only by the user
  unless coordinator allow is enabled for that coordinator and project, never for secrets, cost or
  security prompts (Q3, decided); per-PR user approval stored in the orchestrator, plus a
  standing auto-merge permission per coordinator and project that only the user grants (never part
  of a template); the runtime merges only with one of them and audits both. Touches: orch
  `authz.rs`, `ops.rs`, `db/audit.rs`, `github_api.rs`; core `orchestrator/audit.rs`. *Test:*
  refused without either, done with a PR approval, done with the standing permission, refused after
  revocation, second answer refused. *Depends:* M6.
- **M22 attempt and reader fencing (the largest gap).** The unit's `attempt` and every mailbox's
  `generation` are checked on read, ack, `done` and push: `done` is accepted only from the current
  attempt, process and parent (`dispatch_inactive`, `worker_identity_changed`); an old attempt's
  credentials are revoked at release or abandon; a push from a stale attempt is refused; the old
  mail reader gets `fenced` and the mail stays; a silent or timed-out worker is fenced, never
  assumed dead (no proof of exit means no duplicate). Touches: orch unit table and credential
  hand-over, `git_credential.rs`, `work_orders.rs`, core `orchestrator/mailbox.rs`, `mcp/policy.rs`;
  daemon `mcp/tools.rs`. *Test:* a stale child after restart cannot close a unit or read mail; a
  new attempt on a second fake daemon while the first still runs: the first's push and `done` are
  refused. *Depends:* M6, M9. Epoch of M15 joins as generation when M15 lands.

### Coordinator state, templates, placement

- **M12a coordinator creation and project selection.** The user creates a coordinator and
  selects, as part of creation, the projects it may use: only projects the user can access, and the
  only ones where it may create workers. Creation API (orchestrator, user path only; a coordinator
  or worker call is refused): `create_coordinator {name, template, projects[]}`;
  `set_coordinator_projects {coordinator, projects[]}` is also user-only, so the selection changes
  later by the user and never by the coordinator. Store: coordinator record (no owner project),
  `coordinator_projects` as the permission, unit rows keyed by epic, project and unit; M5's
  implicit coordinator row is backfilled. Touches: core `orchestrator/store.rs`,
  `orchestrator/auth.rs`; orch `db/projects.rs`, NEW `db/coordinators.rs`, `ops.rs`, `user_ops.rs`.
  *Test:* store tests; a project the user cannot access cannot be selected; the selection changed by
  the user is stored and audited; a coordinator's or worker's attempt to create a coordinator or
  change a selection is refused. *Depends:* M5, M23.
- **M12b selection enforcement and project-less parent.** The orchestrator checks the permission at
  worker creation and refuses with `project_not_assigned` (`next`: ask the user to add the project)
  when the project is not selected or not accessible to the creating user; an opt-out applies to new
  units only, existing units finish after a deselection; the parent link and `neighbourhood` accept
  a project-less parent. Touches: core `worktree_parent.rs`; orch `authz.rs`, `ops.rs`; daemon
  `mcp/tools.rs`. *Test:* **a worker in a project that was not selected is refused with
  `project_not_assigned`; a worker in a selected project reports the right parent; a deselection
  affects new units only.** *Depends:* M12a.
- **M13 internal git server and coordinator state repo.** A git server in the cluster beside the
  orchestrator, plus a local disk backend for local mode; one repo per coordinator (a shared repo would let one daemon's credential read
  every coordinator); short-lived per-daemon credentials from the orchestrator; secret check on
  push; no force-push; epoch check on push (a trait first; the server product, Gitea or an
  orchestrator-hosted smart HTTP endpoint, is chosen in this unit's research with the rejected
  alternative recorded). Touches: NEW `orch/state_repo.rs`, `orch/git_http.rs`, `git_credential.rs`,
  `deploy/helm`, `deploy/kind`, `docs/user-guide/orchestrator-storage.md`. *Test:* in-process
  orchestrator test: create, clone, push, refused secret, refused force-push; helm render.
  *Depends:* M12a.
- **M14 coordinator state worktree.** Runtime creates the state area from the state repo: layout
  (`ledger.md` runtime mirror, `tasks.md`, `activity.log`, `memory.md`, `decisions.md`, `notes/`,
  `coordinator.toml`, `template/`); a write outside the layout is reported and the next delegation
  refused; commit per change, debounced push, push failure keeps the coordinator running as
  `state-unsynced`; the user edits only the latest `memory.md` and `decisions.md`; preamble
  rereads state after restart or reset. Unit status is owned by the runtime, not by the repo.
  Touches: daemon `ops.rs`, `git_identity.rs`, `state.rs`, NEW `state_area.rs`; core
  `worktree.rs`. *Test:* restart and reset keep notes and decisions; push failure keeps the
  coordinator running; layout violation refuses the next delegation. *Depends:* M13, M2.
- **M15 lease, epoch and move.** Per-coordinator lease and epoch (60 s, renewed by the daemon
  heartbeat in `orchestrator_link/renew.rs`, never by the coordinator); fenced push; takeover after
  expiry; move flow with a context reset as the resume point; epoch is also the mailbox generation.
  *Test:* two fake daemons; stale-epoch push refused; coordinator resumes on the second one; old
  batch fenced. *Depends:* M14, M22.
- **M16 template reader and one-time copy.** `{url, ref}` set by an operator; resolve to a commit;
  read-only shallow fetch; validate as data (schema, size caps, no executables, no path escapes);
  copy once into the new state repo (`template/`, trailer `template: <url>@<commit>`); worker files
  once into an ignored directory of the worktree; the template parameter `allowed_projects` is
  filled from the user's selection at creation (a template cannot widen it); unreachable reference
  refuses only a new creation. No update flow. Autopilot worker preamble first. *Test:* local fixture repository: copy,
  provenance, a write to the reference fails, later fixture change does not alter an existing
  coordinator, unreachable reference refuses only new creation, path escape rejected. Touches: NEW
  `orch/template.rs`, `work_orders.rs`, core `work_order.rs`. *Depends:* M13.
- **M17 daemon registry facts.** Daemons report memory, live sessions, load and repos held; the
  orchestrator stores them with health. Touches: core `daemons.rs`, `orchestrator/registry.rs`,
  `liveness.rs`; orch `directory.rs`, `db/registry.rs`; daemon `orchestrator_link/*`. *Test:* link
  test with two fake daemons. *Depends:* M4.
- **M18 daemon selection and start flow.** Pure core function (eligible, healthy, capacity and
  headroom, affinity, least loaded; any daemon may clone a project); reserve, create worktree,
  start session, confirm, release and retry on the next candidate; 120 s reservation; coordinators
  and workers start through it; no daemon name in any tool result, message or error. Single-daemon
  start first. *Test:* table tests; a failing start retries elsewhere; a scan of tool results and
  messages for daemon ids. Touches: NEW core `placement.rs`, orch `ops.rs`, `work_orders.rs`.
  *Depends:* M17, M5, M13, M16.
- **M19 restart on another daemon.** Daemon lost: a new attempt from the pushed branch on another
  daemon, the old worktree reported as orphan; the worker pushes at every checkpoint (runtime
  reminder). *Test:* kind e2e that drops a daemon mid-unit. *Depends:* M18, M22.
- **M20 role preambles and skill shrink.** Runtime-served preamble per role and version, naming
  ids and the calls `ask`, `done`, `read_inbox`; skills cut to judgment; `coordinator` renamed
  to the coordinator name, `autopilot-supervisor` and `Q/A/DONE/CLEAR` text deleted. *Test:*
  skill line counts, a manual run on the kind stack. Touches: `.claude/skills/*`, daemon
  `session_extras`, `ops.rs`, `scripts/autopilot/supervisor.sh` (deleted). *Depends:* M6, M9, M10.
- **M21 coordinator registry and question inbox.** Web pages to create a coordinator from a
  template with its project selection (the creation form of the M12a API; only accessible projects
  are offered), change the selection later (user only), see its tree and epics; every pending question with request id;
  answering routes by request id; attention notification; fixes #2284. *Test:* store tests, web
  e2e. *Depends:* M6, M12a, M16.

### Later

- **M24 cross-project tools** (old M3): project-qualified refs `project / worktree`, authorized
  against the user's selection of M12a (a call naming an unselected project is refused with
  `project_not_assigned`), never a daemon; routing of questions and answers carries the project but
  the coordinator's inbox spans all selected projects; two-daemon test. *Depends:* M12b, M18.
- **M25 budgets and audit** (old M6 remainder): per-coordinator limits (live workers, spend),
  append-only audit of delegation and answers. *Depends:* M11, M21.

## Gaps found after the Orca pin (commit 5b1d152), not yet planned

Checked 2026-12-17 against this plan. None blocks M1-M3; each needs a decision before it gets a milestone.

| Gap | In the plan today | Candidate home |
| --- | --- | --- |
| Allow-for-session on worker approvals (approve once, apply for the rest of the session) | No: M11 approvals are one-shot | M11 extension |
| Worker usage limits reported to the coordinator | Partly: `stalled` includes "usage limit" as a cause (gap row 10) but there is no dedicated event with reset time | M7 event kind |
| Mid-turn message delivery to a busy worker | No: M6 delivers at turn boundaries | M6 follow-up |
| Workers on other hosts | Partly: M18/M19 select daemons in the cluster; remote daemons (2126 sub-epic D) are not named | M18 input |
| Chat-app bots (Slack, Telegram) as a coordinator front end | No | New milestone after M21 |

## Dependency graph

| Milestone | Depends on | Unlocks |
|---|---|---|
| M0 skill | none (merged) | |
| M1a depth | none | M1b |
| M1b stored role | M1a | M2, M3 |
| M2 binding | M1b | M14 |
| M3 role rows | M1b | M23, M4, M6 |
| M23 refusal codes | M3 | M6, M12a |
| M4 gate | M3 | M5, M17 |
| M5 epic, queue | M4 | M6, M7, M9, M10, M12a, M18 |
| M6 messages | M3, M5, M23 | M7, M10, M11, M22 |
| M7 events | M5, M6 | M8, M9 |
| M8 PR events | M7 | |
| M9 restart ladder | M5, M7 | M22, M20 |
| M10 cleanup | M5, M6 | M20 |
| M11 approvals, merge | M6 | M25 |
| M22 fencing | M6, M9 | M15, M19 |
| M12a coordinator creation, selection | M5, M23 | M12b, M13, M21 |
| M12b enforcement, project-less parent | M12a | M24 |
| M13 git server | M12a | M14, M16, M18 |
| M14 state worktree | M13, M2 | M15 |
| M15 lease, move | M14, M22 | |
| M16 templates | M13 | M18, M21 |
| M17 registry facts | M4 | M18 |
| M18 selection, start | M17, M5, M13, M16 | M19, M24 |
| M19 restart elsewhere | M18, M22 | |
| M20 preambles, skill shrink | M6, M9, M10 | |
| M21 registry, inbox | M6, M12a, M16 | M25 |
| M24 cross-project | M12b, M18 | |
| M25 budgets, audit | M11, M21 | |

Order: M1a, M1b, M2, M3, M23, M4, M5, M6, M7, then M9, M10, M22, M11, M8; state and placement
(M12a to M19) only after the roles and events exist; M20 and M21 last in their line. Do not start
the git server, lease or scheduler before M7 and M22. In the single-daemon first shortcut, M12a to
M16 give a coordinator durable state before M17 to M19 give distribution.

## Wake design (spec details for M7)

Events wake a parked or stopped-by-runtime coordinator promptly; a coordinator the user stopped is
not woken and its events wait. A wake takes the events of a short window (a few seconds) as one
batch; events during a running turn queue behind it. A wake needs a free slot (one third of a
worker); when none is free it queues and the events stay stored. Frequent wakes cost a context
reload, so a coordinator parks only after an idle period; the state repo makes reload cheap. A
failed wake retries 10, 30, 90, 270, 600 s, then waits for the next edge. Wake delivery to a live
agent is the most fragile part (Orca needs about 14 files for it); micold's daemon owns the PTY and
MCP, so the wake is a short typed nudge and the body is read with `read_inbox`.

## Gap traceability (Orca source analysis, `orca-agent-communication.md`, *Impact on our design*)

All 13 gaps are covered. Milestone numbers M1 to M21 match the analysis's *Proposed milestones* 1
to 21 (PR #2407, checked at its head e77e74310), with three differences: the analysis's 1 (role and
depth fields) is split here into M1a (depth, already specified) and M1b (stored role); its 12
(coordinator assignments and project-less parent) is split into M12a (creation and project
selection) and M12b (enforcement, `project_not_assigned`); and its 21 (coordinator registry,
creation and question inbox) loses creation to M12a, so M21 here is the registry and question inbox
pages. M22 to M25 are added by this plan and the analysis should adopt them. If that PR later
renumbers, this table is the mapping to follow.

| # | Gap | Design rule | Milestone | Test | Layer |
|---|---|---|---|---|---|
| 1 | Fencing of message consumers | A mailbox `generation` is bumped on restart, reset or move; read and ack check it; a replaced reader gets `fenced` and the mail stays; the coordinator's lease epoch is its generation | M22 (M6 carries the field, M15 sets it from the epoch) | an old reader after restart cannot read or ack; after a move the old coordinator's outstanding batch is fenced | in-process daemon; link with fake daemons (move) |
| 2 | Replay until acknowledged | One outstanding batch (50 messages, 16 KiB) replayed on the next read until `ack`; ack of an acked batch is a no-op | M6 | replay after a missed ack; double ack is a no-op | in-process daemon |
| 3 | Notice when a question's taker dies | A question whose taker stops, is reset or is moved without an answer produces a notice to the asker | M6 (rule), M9 and M15 (the triggers) | reset the coordinator while a worker waits: the worker gets one notice | in-process orchestrator |
| 4 | Fence the old attempt (largest gap) | A silent or timed-out worker is fenced, never assumed dead; new attempt bumps `attempt`; old credentials revoked; a push or `done` from a stale attempt refused | **M22** (own milestone), used by M19 | a new attempt on a second fake daemon while the first still runs: the first's push and `done` are refused | link with fake daemons |
| 5 | Resume the same conversation, or a new attempt | One resume of the same conversation in the same worktree keeps the attempt; a new attempt only after a daemon loss | M9 (resume), M19 (new attempt); the resume counts as attempt 1, a stale-base refusal does not (Q4, decided) | kill a child: it resumes once with the same attempt id; a lost daemon gives attempt + 1 | in-process daemon (resume); kind e2e (lost daemon) |
| 6 | Report only from the current attempt and process | `done` admitted only from the unit's current attempt, process and parent; refusal `dispatch_inactive` or `worker_identity_changed` with `next` | M22, codes in M23 | `done` from a stale child after `/clear` or restart is refused | in-process daemon |
| 7 | Outcome semantics | `done.outcome` is `succeeded` or `failed` (could not finish); problems in a succeeded unit go in the body | M6, read by M10 | `failed` unit is not cleaned as merged; a succeeded unit with problems is delivered with them | in-process orchestrator |
| 8 | Permission prompts as events | A worker stopped at a prompt becomes a `permission` event and an `escalation` with an id; first answer wins; secrets masked; only the user answers unless coordinator allow is enabled for that coordinator and project, never for secrets, cost or security prompts (Q3, decided) | M7 (event), M11 (record and answer) | prompt raises one event; second answer refused; secret masked | in-process daemon |
| 9 | Follow-up to a finished worker | Workers end; a late answer after `done` goes to the coordinator as a notice; a follow-up is a new unit on the same branch (Q1, decided) | M6 (notice), M5 (follow-up unit) | answer after `done` reaches the coordinator, not a dead session | in-process orchestrator |
| 10 | Progress without a wake, `stalled` event | `progress` records (500 characters) never wake; `stalled` (no output for 10 minutes, model wait, usage limit; a setting) wakes | M6, M7 (threshold decided, Q5) | progress does not wake; a silent worker raises one `stalled` | in-process daemon |
| 11 | Task dependencies and gates as data | Optional `deps` edges on units; a decision gate with first answer wins; a conflicting answer is an error (Q2, decided: edges optional) | M5, M11 | blocked unit not started; gate second answer refused | in-process orchestrator |
| 12 | Per-attempt capability, revoked on release | Each attempt gets its own capability and credential; revoked at release, abandon and cleanup | M22 (revoke), M10 (release) | after release or abandon the capability and a push with it are rejected | in-process orchestrator |
| 13 | Typed refusals with a next step, and priority | Every refusal has `code`, `reason`, `next` from one table; `urgent` before `normal`, FIFO within a level | M23 (table), M6 (priority) | every `ErrorCategory` has a row; an urgent message overtakes a queue of normal ones | core unit (table); in-process orchestrator (priority) |

## Test strategy

| Layer | Covers |
|---|---|
| Core unit and table tests (`micold-core`) | role and depth rules, policy rows and warn mode, start gate arithmetic, placement selection, envelope and refusal table, template validation, lease and epoch rules |
| In-process daemon tests (`crates/micold-daemon/tests`, wired in `every_test_file_is_wired.rs`) | binding, refusals, `neighbourhood`, restart ladder, events, `read_inbox` replay, fencing |
| In-process orchestrator tests | store tables, queue, approvals, state repo push rules, credentials |
| Local-mode orchestrator tests (default SQLite, no `[database]` table, no Kubernetes, local git backend) | the Test line of each of M5 to M14, M16, M18 (single-daemon start), M20, M21 and M22 is also run on this store |
| Link tests with fake daemons | registry facts, two-daemon fencing, move |
| Kind e2e (`crates/micold-e2e`, `deploy/kind`) | merged PR event, lost daemon, git server, web inbox |
| Manual | skill shrink run on the kind stack; web visual pass for M21 |

Every milestone writes its failing test first (constitution I).

## Rollout and migration

- Each rule that moves into the runtime ships with a per-rule setting that warns for one release,
  then blocks (M3 sets the mechanism). The matching skill text stays until the rule blocks, then is
  deleted in the same PR that flips the default.
- Phase 1 (M1 to M4): roles, binding, gate; skills unchanged except the depth sentences. Phase 2
  (M5 to M11, M22): epic, messages, events, restarts, cleanup, merge; the `coordinator` and
  `autopilot-supervisor` skills lose the matching sections; a bot started from the old skill keeps
  working with the file ledger until M14. Phase 3 (M12a to M19): state repo, templates, placement;
  existing single-project bots are re-created from a template by the user, who selects the bot's
  one project (today's skill reaches only its own project, so the selection is that project; M12a
  gives the same effect from day one); no automatic import;
  `.orchestrator/<bot>.md` stays readable as history). Phase 4 (M20, M21): preambles, rename,
  delete `autopilot-supervisor`, web inbox.
- Local mode (constitution IV): M1 to M4 and M23 work in a daemon alone. M5 to M14, M16, M18 (single-daemon start), M20, M21 and M22 run
  against the orchestrator's default SQLite store (`docs/user-guide/orchestrator-storage.md`), so
  they need no remote service; each Test line also runs on that store (Test strategy, local-mode row). Kubernetes is required
  only for placement across pods (M17 to M19) and the move (M15). M13 gives the git server a local
  backend (a bare repo on disk behind the same trait) so M14 works on one machine; only a server in
  the cluster is optional, so no Principle IV exception remains for it.
- Wire changes bump `PROTOCOL_VERSION` (110 today, `core/protocol/version.rs`) by hand; an older
  daemon that does not announce the capability gets the prompt-level behavior.

## Memory and disk cost (estimates, measure before relying)

- Worker worktree about 270 MB before a build (this repo, 9,052 files); `.git` metadata for a
  worktree about 1 MB; builds share `target-shared/`. Coordinator state area: a few hundred KB and
  no checkout; the supervisor's 270 MB tree disappears.
- Idle agent session 300 to 500 MB resident (unverified, measure in M4). Cap formula
  `(6144 - 1536) / 1536 = 3`; the coordinator weighs one third, leaving room for 2 to 3 workers.
  Parking an idle coordinator after M7 gives its share back.
- Git server: one small repo per coordinator, a history squash of commits older than 30 days
  (done by the orchestrator under the lease); mail and events in the orchestrator database, kept
  with the epic.

## Constitution Check

| Principle / gate | How the plan meets it |
|---|---|
| I. Test-first | Each milestone names its failing tests (above); fencing and restart tests use two fake daemons, not stubs of the rule. |
| II. Multi-session | Binding (M2), generation and attempt fencing (M22) and the single-writer lease (M15) are the multi-session guarantees; concurrent creates answer as serial ones. |
| III. Worktrees | The runtime, not a session, creates and deletes worktrees; the coordinator's area is a worktree of its own state repo; the `default` exception disappears for coordinators (an amendment to III, named in M2 and M14). |
| IV. Local-first | M1 to M4 need no orchestrator; M5 to M14, M16, M18 (single-daemon), M20, M21 and M22 run on the local SQLite orchestrator and a local git backend; only cross-pod placement and move need Kubernetes: a justified violation, see below. |
| V. Rust core, typed | Roles, generations, attempts and envelope kinds are enums and newtypes in core; wire changes bump the protocol version. |
| VI. Linux, browsers | Daemons are Linux pods; M21 reaches the user through the web client only. |
| VII. Docs | Each milestone updates `agent-tools.md`, `daemon-configuration.md`, orchestrator docs and the skills in its own PR. |
| VIII. UI components | Only M21 touches UI; it reuses the existing components. |
| Task-size gate | Every milestone is one autopilot unit; M6, M13, M12a and M22 run at `effort:high` and may split into two; M12 is already split. |
| Isolation and lifecycle gate | Covered by in-process daemon and orchestrator tests plus the kind e2e, not unit tests alone. |

## Complexity Tracking

| Violation | Why needed | Simpler option rejected |
|---|---|---|
| Cross-pod placement and move (M15, M17 to M19) need Kubernetes and the in-cluster git server (IV) | The user requires one pod per instance and state that survives a move to any daemon | Daemon-disk state only: lost with the daemon; local mode keeps one daemon and a local git backend |
| Fencing across attempts, generations and epochs (M22, M15) | Two processes may run one unit or coordinator after a restart or move | Treat a timeout as death: duplicates pushes and answers |
| Per-rule warn mode | Moving enforcement from prompts to the runtime must not break running bots | Block at once: breaks running bots |

## Risks

| Risk | Mitigation |
|---|---|
| Two sources of truth drift (agent-written ledger versus runtime state) | Decision 6: repo for decisions and memory, database for units; the repo ledger is a runtime-written mirror |
| Wake delivery to a live agent is fragile and unproven across pods | M7 is edge triggered and replayed until acked; the pointer is minimal; manual test on the kind stack |
| A stale attempt or reader acts after a restart or move | M22 before M15 and M19; no timeout is treated as proof of exit |
| Git server choice, backup and restore are open | M13 research records the choice; storage backup per `orchestrator-storage.md` |
| Idle session memory is an estimate | Measure in M4; the cap is a setting |
| Sharing the data model with #2046 couples schedules | Share only the tables (role, parent, message); keep runtime code separate; agree the model in M5 and M6 |
| The Orca spike could change the build-or-reuse call | **S1 (risk reduction, not a dependency):** run `orca-ide serve` in a container with one agent CLI and drive a coordinator and worker through `orca orchestration` without a desktop client, one day, results in `docs/design`; the plan proceeds either way |
| Workers that do not push at checkpoints lose work on a lost daemon | Runtime reminder at each checkpoint; unpushed work reported as at risk (M19) |
| Agents ask instead of acting on a worker's need for helpers | A worker asks its coordinator, which starts a sibling; revisit only if units routinely need helpers |

## Open questions

None. The user decided Q1 to Q5 on 2026-12-12; see Decisions, item 9.

## Bugfix BUG-2899: answer delivery

M6's wake is a pointer typed into the session. A failed typing is parked in the token outbox
(`deliver_or_park`) and retried by the tick's `deliver_parked`; `answer_question` returns
`delivery` = `typed | queued | outstanding`. Tasks: T001 regression test, T002 fix
(`crates/micold-daemon/src/orchestrator/coordinator_calls.rs`). See [bugs/BUG-2899.md](bugs/BUG-2899.md).
