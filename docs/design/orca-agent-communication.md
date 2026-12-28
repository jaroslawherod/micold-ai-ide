# Orca agent communication: what to copy for micold

> The script-based coordinator this page names (skills, scripts, `.orchestrator/` ledgers) was removed in #3021; Micold's own coordinator replaces it.

Input to the orchestrator roles plan (#2404, PR #2407) and epic #2286. Issue #2409.

## Impact on our design

Compared against `orchestrator-roles-orca-analysis.md` in PR #2407 (its milestones M1 to M21 and the
"Decided" lists). The Claude doc with the 15 decisions was not readable from this session, so the
decisions used are the ones recorded in that analysis (supervisor, role branches, templates,
who creates coordinators, merge approval, topology, depth, push at checkpoints, credentials,
coordinator weight, worker reassignment, state files, git server, lease TTL, warn mode). Evidence
sections are the numbered findings below.

### 1. Gaps: Orca does this, our design does not mention it

1. **Fencing of message consumers.** Orca bumps a `consumer_generation` when a Run or Dispatch is
   re-pointed, so the old reader's outstanding batch is fenced and cannot ack or take mail (finding 3).
   Our design has a lease epoch for the coordinator's *state push* (M15) but nothing for *mail
   readers*. After a restart, reset or move, a stale session could still read or answer.
2. **Replay until acknowledged.** Orca keeps one outstanding Delivery per mailbox and replays it
   until acked. M7 says "at least once" but names no ack, replay or batch.
3. **A notice when a question's taker dies.** Orca's reconciler tells the asker when the party
   holding its question stopped without answering. Our design has no rule for a question whose
   coordinator is reset or moved while a worker waits.
4. **No proof of exit means no duplicate.** Orca refuses to treat silence or a timeout as proof a
   worker is gone: `stop_unknown`, `lost`, `worker-abandon` fence the assignment without
   claiming it is dead (finding 7). M9 and M19 start a new attempt on another daemon after a lost
   daemon; the old process may still run and push. **This is the largest gap.** A fence on the old
   attempt (generation, revoked credentials, push refused for a stale attempt) is not in the design.
5. **Resume the same conversation instead of a new attempt.** After a crash Orca resumes the worker
   once in its own provider session and keeps the same Dispatch; a new terminal "would run it twice".
   Our design restarts from the pushed branch as a new attempt.
6. **A report is admitted only from the current attempt and process.** Orca refuses `worker_done`
   from a stopping or replaced process (`dispatch_inactive`, `worker_identity_changed`). Our design
   has the parent link but no attempt check on `done`.
7. **Outcome semantics.** `failed` means only "could not finish"; finished work with bad results is
   `succeeded` and the body lists the problems. We have DONE with free text.
8. **Permission prompts as events.** A worker stopped at a prompt becomes an escalation with an id,
   first answer wins, secrets masked. Our M11 covers merge approval only, and M7's event list has no
   worker permission prompt.
9. **Follow-up to a finished worker.** `send --to dispatch:<id>` reuses, reopens or starts a
   follow-up task; a worker that reports with unread mail is flagged (`follow_up_mail_at`). Our
   design: workers end. A coordinator answer that arrives after DONE has no route.
10. **Progress without a wake** (`task-update --note`, 500 characters) and a **`stalled` event**
    (stall, usage limit, provider death, model wait). Neither is in M7.
11. **Task dependencies and gates as data.** Orca stores `deps` and blocks a task on a decision
    gate (first answer wins, conflict is an error). Our epic units queue by `queued N` and `Touches:`
    overlap; no dependency edges.
12. **Per-dispatch capability, revoked on release.** Orca stores a capability hash per Dispatch and
    revokes it at release or abandon. Our design hands over credentials at worktree creation
    (decision "credentials") but no revoke on unit end is stated.
13. **Typed refusals with a next step**, and **priority** (Orca stores it but does not use it, so
    ours should do better). Not in the design.

### 2. Contradictions: Orca's evidence against one of our decisions

Honest result: **no decision is contradicted by Orca's source.** Where Orca gives no evidence the
decision is untested by Orca, not confirmed. Per decision:

| Decision | What Orca shows | Status |
|---|---|---|
| Event-driven wake of the coordinator | Orca wakes on worker report, ask and stop; no timers for liveness (findings 3, 4). | **Confirmed.** Risk: wake delivery to a live agent is Orca's most complex code (about 14 pointer files, hibernation obligations, 500 ms Enter delay); our "type a pointer" has the same fragility, and Orca never crosses a process boundary, so the cross-pod wake is unproven. |
| Questions up, answers down through the orchestrator | A worker's `ask` goes to its coordinator, the answer returns as mail with `reply_to`; one gate answer wins. | **Confirmed.** Not shown: how a coordinator's question reaches the user (unverified). |
| Coordinator state in its own git repo | Orca keeps task, dispatch and mail state in a database the agent cannot write; a bot home is a folder; the audit history sits outside the agent's reach. | **No evidence for or against git.** Risk: our ledger is agent-written while the runtime also holds unit state (queue, attempts); two sources of truth can drift. Orca avoids it by making the runtime the single authority. Keep the repo for the coordinator's notes and decisions, not for unit status the runtime already knows. |
| One daemon pod per instance | Orca is one process on one host; federation pairs desktops and forwards records to the owner. | **No evidence.** Orca solves none of cross-pod mail, fencing or placement. Our M7, M15, M18 are on their own; gap 1 and 4 matter most here. |
| No supervisor role | Orca has coordinator, worker and the runtime; nothing supervises coordinators. | **Confirmed.** |
| A worker never creates sessions | Orca allows nesting, default depth 4, raised from 1 by a one-time migration, with runtime-owned depth so a worker cannot raise it. Its bot policy refuses a worker handing off a job: "that is the call of the bot that started you". | **Not contradicted, but a signal:** Orca users wanted nesting. Our rule (ask the coordinator, which starts a sibling) is stricter and consistent with the bot policy. Revisit only if units routinely need helpers. |
| Runtime owns routing, retries, caps, permissions | Orca does: mail routing, owner checks, circuit breaker at 3, backoff ladder, depth, approval rights. | **Confirmed.** Caveat: Orca still relies on the agent to call `worker_done` and `ask`; the runtime only backstops with "exited without report". Ours must keep that backstop (M7 `stopped`) and not assume the agent reports. |

### 3. Verdict

**Verdict: minor changes.** Orca confirms the core of our design (durable mail, runtime-owned routing
and retries, edge-triggered wake, circuit breaker, no supervisor) and contradicts none of the
decisions, but it exposes gaps in M6, M7, M9, M15 and M19, the largest being fencing of an old
attempt and old mail readers after a restart or move. Orca cannot validate the git state repo, the
one-pod topology or the cross-pod wake, so those stay our own risk, not a proven choice.

Evidence: findings 3 (consumer generation, replay), 4 (wake, edge), 7 (unproven stop, restart
resume, circuit breaker), 8 (runtime-checked authority, depth); sources in the sections below.

## Could micold's goal be met with Orca today?

Goal: a Kubernetes deployment with coordinators and 24/7 agents that run tests, long-running,
unattended and restart-safe, with questions escalated to the user. Checked against a second shallow
clone at commit `5b1d152db951` (2026-12-12, version 1.4.214, `package.json:3`); earlier sections cite
`0a9c7d831b2c`. Docs paths are under `docs/site/content/docs/` (published at orca.dev/docs).
Nothing was installed or run, so "works today" means "documented and present in source", not "tested".

| Capability | Verdict | Evidence |
|---|---|---|
| Headless, server-side | **Works today** | `orca-ide serve` runs without a window; a server-only Linux x64/arm64 release (orcad, Node, CLI, about 60 MB) "needs no desktop packages (GTK, X11, Xvfb), so it suits your own headless Linux servers, VMs and containers" (`remote-servers.mdx:137,206`). Needs glibc 2.28 or newer (line 218). It has no browser panes, dictation or web client (line 220). |
| Container or pod use | **Partly** | Containers are named as a target (line 206) and `serve --supervise` is meant for "a container [that] already restarts the process" (line 234). No Dockerfile, Helm chart or Kubernetes manifest exists: a search for `kubernetes`, `k8s` and `helm` found none in docs or code (only unrelated hits). Needs a persistent user-data directory (`ORCA_USER_DATA`, line 349) and a reachable port with pairing. |
| Local git, local CLI agents | **Works today, needs setup** | Agents run as CLIs on the server host; "the remote already has your repo, tools, and credentials" (`ways-to-run.mdx`, SSH section). Git must be present (same page). Each agent CLI must be installed on the pod. |
| Credentials for agents | **Partly** | On a headless server, managed Claude and Codex accounts are registered "from the server shell" (`remote-servers.mdx:32`); account switching on a usage limit exists (`settings.mdx:102`). Nothing models short-lived, orchestrator-issued credentials. |
| Multi-host or multi-node | **Partly** | Hosts are paired by a human (Tailscale link, `orca pair`, lines 289-298); one client can drive several. A worker is placed with `--on <environment>` or runs on the Orca the command reaches: "Without --on a start never picks a server" (`src/cli/specs/orchestration-worker-specs.ts`, see the earlier study). |
| Scheduler, capacity-aware placement | **Not at all** | No scheduler, no registry of capacity, no health-based selection; placement is the caller's choice (above). The only cap is `maxConcurrent` and nested depth. This is micold's M17 and M18. |
| Unattended 24/7: process restart | **Works today** | `orca serve --supervise` restarts with growing delays; `service install` writes a systemd user unit or LaunchAgent (`remote-servers.mdx:224-234`); not on Windows (line 369). Needs `loginctl enable-linger` (line 232). |
| Unattended: agents survive a restart | **Partly** | Working chats resume after a restart "on new installs" (`agents/native-chat.mdx:50`); a terminal worker keeps its Dispatch and resumes once, with a 120 s wait (`terminal-worker-restart-resume.ts:1-25`, commit `0a9c7d831b2c`). Both depend on a setting and on the provider session being resumable; agents that are not resumable are left as they are (`agents/hibernation.mdx:56`). **[U]** behavior on a pod whose disk is lost. |
| State persistence | **Partly** | One SQLite file `orchestration.sqlite` plus the user-data folder, local to the host, with 56 migrations (`db/schema/migrate-v56.ts`). No replication, no external database, no failover; a lost volume loses all runs. |
| Memory growth, long-running leaks | **Unknown** | Idle chat agents can be stopped and hibernated (`settings.mdx:46`, `agents/hibernation.mdx`, off by default). No data on server memory over weeks, and no automatic restart on growth was found. **[U]** |
| Rate limits and retries | **Partly** | Usage tracking per provider (`agents/usage-tracking.mdx`), automatic account switch (`settings.mdx:102`) and "a usage-limited chat continues automatically after its limit resets" (`settings.mdx:46`); circuit breaker 3 and a backoff ladder (section 3 above). Not a global budget or a queue of units waiting for quota. |
| Tests: environment per task | **Works today** | One git worktree per task with `orca.yaml` setup scripts; per-workspace environments from a recipe (sandbox, VM, local Docker; providers Vercel Sandbox, Fly, Modal, SSH) (`ways-to-run.mdx`, section 4); the feature is under Settings, Experimental (`settings.mdx:224`). |
| Tests: parallel runs, isolation, limits | **Partly** | Parallel by worktrees; per-terminal memory cap on Linux via systemd cgroup v2 (`ORCA_TERMINAL_MEMORY_MAX`, `remote-servers.mdx:238-249`), off by default and skipped if the host cannot enforce it. No CPU, disk or network limits, no resource accounting per unit. Ports, databases and shared services are not isolated by Orca. |
| Coordinator owns workers for a long time | **Partly** | A coordinator is an agent session; a Run is a durable namespace (`orchestration.mdx:32`), workers report with ids, nesting depth 4. The orchestration feature is labeled "Experimental" and its panel "temporarily unavailable" (docs lines 12-16, commit `0a9c7d831b2c`; `default-experimental-settings.ts:22` `experimentalOrchestrationPanel: false`). Orca's own coordinator loop is retired (docs line 18). |
| Wake on events | **Works today** | Wake on report, ask and stop (section 4 above). In-process; **[U]** whether it runs the same on orcad without a desktop client. |
| Report and escalate to the user | **Partly** | Permission prompts are shown to the user (Allow or Deny), notifications on idle, "Needs you" items in a bot's chat and Slack, GitHub and Linear connectors (`bots/use-cases.mdx`, `bots/security.mdx`). The user must have an Orca client attached or a connector configured. No generic "question to a user's inbox" that works without those. **[U]** how a coordinator's question reaches a connector. |
| Licence, embedding, reuse | **Works today** | MIT, copyright Lovecast Inc. (`LICENSE:1-3`; `README.md:338-340`). Reuse and embedding are allowed. It is a TypeScript and Electron code base with a Node server; micold is Rust. Reuse means running orcad as a process, or copying patterns; linking is not possible. |

### Conclusion

**Conclusion: build in micold and reuse patterns only.** Orca can run headless in a container
today (orcad, MIT, supervised restart, per-terminal memory caps, restart-resume), and it could carry
single-host unattended work, but it has no scheduler, no cluster or pod model, one local SQLite
database per host, no replication, and an orchestration feature still marked experimental, so it
does not give micold's three hard parts (an in-cluster orchestrator that routes and places, a git
state repo per coordinator that can move, and a fenced restart on another node). As a base it would
also put a second runtime (Node, with its own schema that changes every release) beside our Rust
daemon, so the cost of adapting it is close to the cost of building the communication layer with the
patterns in this document. One cheap check could change this: run `orca-ide serve` in a container
with one agent CLI and drive a coordinator and a worker through `orca orchestration`, to see whether
the whole loop works without a desktop client (unverified; not done here). If it does, Orca is a
credible worker-host runtime inside a pod, still driven by our orchestrator.

## Scope and method

- Source: `stablyai/orca`, shallow clone at commit `0a9c7d831b2c` (2026-12-12). The earlier study in
  `orchestrator-roles-orca-analysis.md` used `a8482fa55f72`; paths below are the ones at `0a9c7d831b2c`.
- Paths are relative to the repo root. `db/` means `src/main/runtime/orchestration/db/`. `mailbox/`,
  `coordinator/`, `workers/`, `addressing/` are under `src/main/runtime/orchestration/`.
- Docs: `docs/site/content/docs/cli/orchestration.mdx` in the clone is the page published at
  <https://orca.dev/docs/cli/orchestration> (checked: the live page has the same text). Also
  <https://orca.dev/docs/bots/security>, <https://orca.dev/docs/agents/hibernation>, and
  `skills/orchestration/SKILL.md`.
- **What was read:** the schema files, the message insert, the delivery and acknowledge code, the
  coordinator loop and escalation triage, the retry and wake headers and constants, the question
  reconciler header, the worker report admission, the bot request policy, the restart resume header,
  the dispatch preamble, and the CLI mutation retry. **Not read in full:** the pointer delivery state
  machine (about 14 files), the structured (chat) mail path, federation, the terminal authority
  code. **Nothing was run and no test was read.** Items marked **[U]** are unverified.
- The orchestration code base is about 100,000 lines in `src/main/runtime/orchestration`, `src/cli/orchestration`
  and `src/shared/orchestration`. This is a study of the communication paths, not an audit.

## Summary

Orca's design in one paragraph: **all mail is a durable row in one SQLite database; agents talk to
the runtime through a CLI, never to each other; the runtime owns routing, ownership checks, retries
and wakes; a wake only tells the agent that mail exists, and the agent then reads it.** Idempotence
comes from request ids and from consumer generations that fence stale readers. Wakes are driven by
edges (mail stored, agent idle, host available), not timers. The runtime also owns the cap on depth,
the circuit breaker, and who may answer a permission prompt. These are the properties micold wants
(runtime-owned routing, event-driven wake, questions up and answers down).

Three things Orca does not give micold: a **cluster** (everything is one process on one host, with
optional federation between paired Orcas), a **coordinator that is a git repo** (a bot home is a
folder, and its memory history is a file outside the home), and **memory-aware admission** (only a
count, `maxConcurrent`).

## 1. Transport and addressing

| Finding | Source |
|---|---|
| The agent's only channel is the `orca orchestration` CLI (`send`, `check`, `ask`, `reply`, `task-update`, `worker-start`, `gate-create`...). The CLI calls the runtime over RPC; nothing goes agent to agent. | `docs/.../cli/orchestration.mdx:8-10,62-79`; `src/cli/orchestration/` |
| One SQLite database holds runs, tasks, dispatches, messages, deliveries, gates, questions, receipts. The runtime is the only writer and the router. | `db/schema/create-core-tables-sql.ts:5-132`, `db/schema/create-graph-tables-sql.ts:152-251` |
| **Identity.** The caller is resolved from the Orca session id or terminal handle injected into its environment, then bound to a Dispatch. The preamble gives the worker its task id, dispatch id and its coordinator's address. | `addressing/orchestration-caller-identity.ts:15-30`; `workers/launch/worker-dispatch-preamble.ts:46-58` |
| **Addresses:** `terminal handle`, `orca_session_id:<id>`, `run:<id>` (a Run's coordinator inbox), `dispatch:<id>` (a worker), group addresses `@all`, `@idle`, `@claude`, `@worktree:<id>`. A send with no `--to` from a worker goes to its coordinator. | `docs/.../orchestration.mdx:10,127,144-149`; `workers/launch/worker-dispatch-preamble.ts:50` |
| **Ids:** `msg_*`, `delivery_*`, `task_*`, dispatch ids from `generateId(prefix)`; messages also have a monotonic `sequence`. | `db/messages/message-insert.ts:51`; `db/schema/create-core-tables-sql.ts:42` |
| Who routes: the app's main process (runtime). A Run is "a durable namespace and home inbox. Never schedules or places workers." | `docs/.../orchestration.mdx:32` |
| Across machines: records are owned by the remote and forwarded; a Dispatch id routes later commands, so the caller does not repeat `--on`. | `docs/.../orchestration.mdx:132`; `federation/remote-owned/` **[U: headers only]** |

## 2. Message model

Table `messages` (`db/schema/create-core-tables-sql.ts:23-49`):

| Field | Values or meaning |
|---|---|
| `id`, `sequence` | unique id; autoincrement order |
| `run_id` | the namespace; senders in no Run go to a lazily created "unbound" Run (`db/messages/message-insert.ts:60-68`) |
| `from_handle`, `to_handle`, `sender_pane_key` | sender and mailbox the mail was rewritten to |
| `type` | `status`, `dispatch`, `worker_done`, `merge_ready`, `escalation`, `handoff`, `decision_gate`, `question`, `heartbeat` (CHECK constraint, lines 32-36) |
| `priority` | `normal`, `high`, `urgent` (lines 37-38). Only `normal` and `high` are set in the code searched (`workers/reports/worker-failure-escalation.ts:62`, `workers/turn-stops/worker-turn-stop-report.ts:303`). **The delivery queries order by `sequence` only** (`db/messages/role-mailbox-filtered-selection.ts:73`), so priority does not reorder mail. |
| `subject`, `body`, `payload` | subject and body are text; payload is JSON text |
| `thread_id`, `reply_to` | threading; `reply_to` "settles that ask, whatever thread or mailbox the reply lands in" (`message-insert.ts:36`) |
| `read`, `delivered_at` | handled flag; a `heartbeat` is stored already handled so it never wakes anyone (`message-insert.ts:76-77`) |
| `delivery_contract` | `legacy_direct`, `current_delivery`, `audit_only` |

- **Tasks** carry `spec`, `deps` (JSON array), `status` `pending|ready|dispatched|completed|failed|blocked`,
  `parent_id`, `result` (`db/schema/create-graph-tables-sql.ts:152-172`). A **Dispatch** is one attempt
  of a task, with `status` `pending|dispatched|completed|failed|circuit_broken`, `failure_count`,
  `retry_of_dispatch_id`, `depth`, `consumer_generation`, `capability_hash`, `launch_token_hash`
  (lines 178-232). The completion message `worker_done` must carry `outcome succeeded|failed`, task id and
  dispatch id (`docs/.../orchestration.mdx:68-81,160-166`).
- **Question** rows (`question_threads`): `pending|answered|closed`, `answer_message_id`,
  `answered_by_generation` (`db/schema/migrate-v2-v12.ts:121-134`). **Gate** rows: `pending|resolved|timeout`,
  `options` (`create-graph-tables-sql.ts:240-251`). A `question` can carry `--options`.
- **Size.** No limit on subject, body or payload was found in the orchestration code (searched for
  `MAX_*` and "too large"). Limits exist on derived text: approval detail 2,000 characters
  (`workers/approvals/worker-approval.ts:117`), last output 2,000 (`workers/turn-stops/worker-turn-stop-wording.ts:9`),
  transcript block 1,200, `task-update --note` 500 characters (docs line 150), delivery batch 50 messages
  (`db/messages/mailbox-routing-page.ts:3`). For a chat, a message "too large for one chat message" is
  replaced by a note to run `check` (docs line 62, 221).
- **Attachments:** images in bot item mail exist (`mailbox/structured-mail/structured-mail-batch.ts:65`,
  "images, a conversation note, or too large"). No file attachment type. **[U]** how images are stored.

## 3. Delivery semantics

| Property | Orca | Source |
|---|---|---|
| Ordering | FIFO per mailbox by `sequence`; one outstanding Delivery per mailbox at a time | `role-mailbox-filtered-selection.ts:73`; `role-mailbox-delivery.ts:142-161` |
| Batching | A **Delivery** is a batch of up to 50 message ids, stored in `deliveries.message_ids`; status `outstanding|acknowledged|fenced` | `role-mailbox-delivery.ts:177-190`; `create-core-tables-sql.ts:90-101` |
| Guarantee | **At least once.** An unacknowledged outstanding Delivery is **replayed** by the next `check` (`replayed: true`); `--ack <deliveryId>` marks it handled. Plain `check` takes and acknowledges in one commit. | `role-mailbox-delivery.ts:105-132,142-158`; docs line 144-145 |
| Duplicate ack | Idempotent: acking an acknowledged delivery returns `duplicate: true` | `role-mailbox-delivery.ts:233-236` |
| Fencing | `consumer_generation` on the Run and each Dispatch; a reader with an old generation gets `consumer_fenced`. A rebind bumps the generation, which fences the old consumer's outstanding Delivery. | `db/messages/mailbox-consumer.ts:15-45`; `create-graph-tables-sql.ts:196-199` |
| Idempotent mutations | A request id plus the caller fingerprint is a key in `mutation_receipts` with the payload hash and state `pending|completed`; the same id with other input fails `request_mismatch`; a retry replays the stored receipt or joins one in flight | `db/mutation-receipts/mutation-receipt-store.ts:60-75`; `create-core-tables-sql.ts:106-117`; `src/cli/orchestration/recovery/mutation-request.ts:10-25` |
| CLI retry | Only `runtime_unavailable` and `runtime_timeout` are retried, with a cap `MAX_RETRY_DELAY_MS = 15_000`; after a timeout that may have committed, only one replay is allowed | `mutation-request.ts:10-12,24-30` |
| Dedup of lifecycle reports | A `worker_done` must name its task and dispatch ids "so stale retries cannot complete the wrong dispatch"; a worker whose Dispatch is `stopping` or whose process is not current is refused (`dispatch_inactive`, `worker_identity_changed`) | `docs/.../orchestration.mdx:166`; `workers/reports/worker-report-admission.ts:24-45` |
| Acknowledgement semantics | "the receipt means the mail was stored, not read" | `docs/.../orchestration.mdx:221` |
| Retries and backoff | Structured (chat) mail start: delays 10 s, 30 s, 90 s, 270 s, 600 s, then stop; the budget is per mailbox and reset on acceptance | `mailbox/structured-mail/structured-mail-start-retry.ts:4-8,19-50` |
| Timeouts | `ask --wait` blocks; a waiting CLI call emits a keepalive line every 15 s | `docs/.../orchestration.mdx:158,175`; `src/cli/orchestration/messages/check-keepalive.ts` |
| Dead letters | None found. A refused mail "parks for recheck instead of dropping mail" (pointer delivery); a stuck question gets a **notice to its asker** when its taker stopped without answering. | `mailbox/terminal-pointer/mailbox-pointer-delivery.ts` header; `mailbox/questions/question-reconcile.ts:1-5` |
| Retention | Settled Run retention and receipt capacity exist (`db/maintenance/settled-run-retention.test.ts`, `db/mutation-receipts/mutation-receipt-capacity.ts`). **[U]** the periods. |

## 4. Wake and scheduling

How a sleeping or idle agent learns about mail:

1. **Insert is the event.** `insertMessage` stores the row; a trigger queues peer-Run mail home and
   `notifyPeerMailQueued` runs (`message-insert.ts:78-121`). A `heartbeat` never wakes.
2. **Terminal agents** get a **pointer** typed into the composer: "You have N new orchestration
   messages ... run `orca orchestration check`" (`mailbox/formatting/message-formatting.ts:227-240`,
   `mailbox/terminal-pointer/mailbox-pointer-stage.ts`). The body is never typed ("Orca never types
   your words into a terminal agent's input", docs line 221). The Enter is deferred until the agent
   is idle (`DEFAULT_POINTER_ENTER_DELAY_MS = 500`, `mailbox-pointer-stage.ts:21`; only `idle` or
   `working` agents take input, `mailbox/routing/mailbox-owner.ts`).
3. **Chat agents** receive the whole message as a structured message with a sender header; too large
   means a pointer (docs lines 62, 221).
4. **Sleeping (hibernated) agents** are woken when mail arrives: the obligation `manual`, `automatic`
   or `retained` and the attempt (pty, incarnation, launch token) are stored; a wake is confirmed
   only when the agent's own hook reports on the launched process (`mailbox/routing/mail-wake-obligation.ts:14-57`).
   "Only an untried automatic obligation starts a wake; a retained attempt or failure waits for an
   availability edge" (`mailbox/routing/slept-mailbox-wake.ts`). Hibernation resumes the same
   provider session (`claude --resume <id>`) (`docs/.../agents/hibernation.mdx:48`), off by default.
5. **Re-drive on restart:** `mailbox/notifications/restored-mail-redrive.ts` and
   `run-coordinator-bind-redrive.ts` re-deliver outstanding mail after startup. **[U]** details.
6. **Polling versus push:** push by edge. The reconciler "runs on every edge ... no timers"
   (`mailbox/questions/question-reconciler.ts` header). Timers exist only for bounded retry
   (`structured-mail-start-retry.ts`) and the keepalive. The legacy `Coordinator` loop polls every
   2,000 ms (`coordinator/coordinator.ts:36,55`) but the docs say the legacy `run` command "performs
   no effects" (`docs/.../orchestration.mdx:18-22`); the RPC that constructs it still exists
   (`src/main/runtime/rpc/methods/orchestration/gates/gates.ts:34`). **[U]** whether it is reachable.
7. **Events that wake a coordinator** (docs line 62: "Orca wakes the coordinator when a worker
   reports, asks, or stops"): `worker_done`, `ask` (question), `escalation` (a worker stopped, failed,
   errored, hit a permission prompt, stalled or waits on a model), a message to its `run:<id>` mailbox,
   a decision gate answer. Evidence: `workers/reports/worker-failure-escalation.ts`,
   `workers/turn-stops/*` (39 files: stall, usage limit, provider death, model wait), `workers/approvals/worker-approval-report.ts`.
8. **Burst handling:** batching into one Delivery (50), one wake per mailbox with the batch named by
   ids ("Named so a check that comes back empty is still traceable", `message-formatting.ts:233`).
9. **Cost of a wake:** a wake costs an agent turn (and a resume for a hibernated one). The design
   controls it by wake-only-for-unread, by `task-update --note` (no message, no wake, docs line 150),
   and by never waking on `heartbeat` or `status` handled in the loop. **[U]** no numbers were found.

## 5. Coordination primitives

- **Tasks with `deps`** form a DAG (`coordinator/dispatch/task-deps-flag.ts`, `coordinator/coordinator-dag-convergence.ts`).
  A task is `ready` when its deps completed (**[U]** exact rule not read).
- **Dispatch** is the unit of ownership and the lifecycle authority for `worker_done` (docs line 34).
- **Gates:** a coordinator-owned question that blocks a task; first resolution wins, a different one
  fails `answer_conflict`; creation is refused with `consumer_fenced`, `task_not_startable`
  or `lifecycle_not_found` (`coordinator/decision-gates/coordinator-decision-gates.ts`; docs lines 177-190).
- **Locks and leases:** no distributed lock; the **consumer generation** is the fence, and a Dispatch
  holds a worktree that cleanup checks (`src/main/workspaces/cleanup/workspace-cleanup-bot-orchestration-queries.ts`).
- **Shared state:** the database, plus `task-update --note` progress and the Task `result`. There is
  no blackboard other than these.
- **Handoff:** `worker-start` (supervised, a worker reports back) versus `worktree create --agent` or
  `agent launch` ("full ownership handoffs without supervision", docs line 10); `send --to dispatch:<id>`
  can reuse an open agent, reopen a resumable session or start a follow-up task (docs line 214).
- **How the coordinator hears completion or failure:** `worker_done` (and its exactly-once rule),
  or the runtime's own mail when a worker exits without reporting: "Orca fails the Dispatch (returning
  the Task to `ready`, or failing it if the circuit breaker trips) and mails the coordinator" (docs line 213).

## 6. Human in the loop

- **Permission prompts.** A worker stopped at a prompt makes an escalation that names the prompt and
  an `approvalId`. Only a person can allow by default; the coordinator may `deny` with a reason, and
  may `approve` only if the user turned on "Let coordinators approve worker permission prompts". The
  user still sees Allow and Deny and the first answer wins (docs lines 98-108; `workers/approvals/`,
  `shared/orchestration/approvals/worker-approval-payload.ts`). Secrets in the summary are masked
  (`worker-approval.ts:21-40`, `replaceWrappedDispatchCapabilities`).
- **Questions to the user.** A worker's `ask` goes to its coordinator, not to the user. A coordinator
  that is a **bot** surfaces items "Under Needs you" in its chat and in connectors (Slack, GitHub,
  Linear) (`docs/.../bots/use-cases.mdx`). `bot_requests` stores bot to bot mail with purposes
  `status|handoff|question`; `status` expects no answer (`src/main/bots/bot-request-policy.ts:9-16`;
  `db/bot-requests/bot-request-store.ts:11-21`). **[U]** the exact path from a coordinator's question
  to a user notification.
- **Notifications:** an agent's transition from working to idle fires a system notification, a sound
  and a worktree chip (`docs/.../notifications.mdx:10`).
- **Who may ask a bot:** the user by default; others by a "Who can ask" list, checked in Orca Cloud
  before the request reaches the computer (`docs/.../bots/security.mdx:52,69-78`).

## 7. Failure handling

| Failure | Orca's behavior | Source |
|---|---|---|
| Worker exits without reporting | Dispatch fails, Task returns to `ready`, coordinator mailed | docs line 213 |
| Repeated failure | `failDispatch` counts; `failure N/3`, then `circuit_broken` and the Task fails | `coordinator/escalation/coordinator-escalation-triage.ts:46-58` |
| Forged or stale escalation | Refused unless the sender owns the exact Dispatch (`isDispatchMessageSender`) | `coordinator-escalation-triage.ts:28-36` |
| Escalation while the supervised worker is still alive | Task stays `dispatched` until the worker stops or reports | `coordinator-escalation-triage.ts:38-44` |
| Reboot or daemon crash | Worker keeps its Dispatch; its agent resumes once in its own conversation; only a failed or dismissed resume reaches the coordinator as a lost-worker alert; wait 120 s | `workers/restart-resume/terminal-worker-restart-resume.ts:1-25` |
| Lost message | Durable row plus replayed Delivery; retried CLI call replays the receipt | sections 3 |
| Stuck agent | Stall and model-wait reports (`workers/turn-stops/chat-worker-stall.test.ts`, `worker-model-wait-report.ts`); **[U]** thresholds | |
| Unproven stop | "Silence, a timeout, or `unverifiable` liveness supplies no proof of exit"; `worker-stop` settles only on confirmed exit, else `stop_unknown`; `worker-abandon` fences without killing | docs lines 213-217; `workers/reports/worker-report-admission.ts:11-18` |
| Duplicate work | A second terminal for a resumable worker is avoided; a retry uses `--retry-of` and reuses the workspace | `terminal-worker-restart-resume.ts` comment; docs line 94 |
| Split brain | Not a cluster problem in Orca; fencing by consumer generation covers a re-pointed consumer. Federation: remote owns its records. **[U]** loss of a remote host for good | |
| Persistence | SQLite `orchestration.sqlite`, numbered migrations (`db/schema/migrate-v*.ts`, v56 at this commit), a removed-work record on deletes | `db/schema/` |

## 8. Security and isolation

- **Sender authority is checked in the runtime**, not in the prompt: the Dispatch owner check,
  `worker_identity_changed`, `dispatch_inactive`, `consumer_fenced`. Dispatch **capabilities** are
  stored as a hash and revoked on release or abandon (`dispatch_contexts.capability_hash`,
  `capability_revoked_at`; `workers/lifecycle/context-only-dispatch-release.ts:46`). **[U]** where the
  capability is verified per request (the envelope field is `orchestrationCapability`,
  `src/shared/remote-runtime/rpc/runtime-rpc-envelope.ts:89`).
- **Group sends** reach only live Dispatches of the sender's own Run; a sender in no Run is refused;
  `worker_done` cannot be sent to a group (docs lines 146-148).
- **Depth** is computed from live Dispatch rows, default 4, settable only by the desktop app, so a
  worker cannot raise it (`src/shared/orchestration/workers/nested-worker-depth.ts:9-17`).
- **Bot to bot:** refusals are typed and each says what to do instead (`bot-request-policy.ts:19-31,
  ~70-100`): `bot_self`, `bot_request_type`, `bot_request_worker` ("Giving the job away is the call of
  the bot that started you"). A worker cannot hand off a job to another bot.
- **Secrets:** the approval summary and transcripts are redacted
  (`workers/transcripts/worker-transcript-payload.ts`, `worker-approval.ts`); the audit memory history
  is stored outside the bot's home (`src/main/bots/bot-memory-history.ts`, see the earlier study).
- **Prompt injection:** mail from other agents is **not** marked untrusted in the code read. Orca
  documents that "mail, issues, messages, files and webhook calls a bot reads are other people's
  words" and marks some inputs as information (`docs/.../bots/security.mdx:89`). Orca's default chat
  permission is Full access (`bots/security.mdx:38`), and the docs say "None of these settings is a
  guarantee" (line 67). **[U]** whether agent to agent mail is framed as data.

## 9. Limits observed

- **Admitted by the docs:** the default permission mode is Full access; settings "are not a
  guarantee"; the orchestration feature is "Experimental"; the legacy `run` commands are retired
  (`orchestration.mdx:12-22`); an older paired server may not support nesting or `send` to a
  finished worker (`dispatch_inactive`, lines 130, 214); `check --peek` and `--all` show at most 100
  rows (line 145); `reset` is runtime-global (line 209).
- **Seen in the source:** the Coordinator class does not decompose ("not implemented"), is a count-based
  cap (`maxConcurrent` 4); priority is stored but does not order delivery; `heartbeat` and
  `merge_ready` are mail types the loop ignores; the database has 56 migrations and about 38 schema
  files, a sign of how much compatibility work an evolving mail schema carries; the wake and
  pointer paths have many special cases for terminals versus chats (14 pointer files, 13
  structured-mail files).
- **Fragile by design:** typing a pointer into a TUI depends on detecting idle and on an Enter delay
  (500 ms). It is a workaround for agents that cannot be called, and micold has an MCP channel.
- **Single host:** no memory-aware admission, no cluster, no leader election; federation is a pairing
  of desktops.

## Message flow

```mermaid
sequenceDiagram
    autonumber
    participant U as User
    participant C as Coordinator agent
    participant R as Runtime (db, router)
    participant W as Worker agent

    C->>R: worker-start(task) [request id]
    R->>R: Dispatch row, depth check, capability, consumer_generation
    R->>W: launch with preamble (task id, dispatch id)
    Note over C: ends its turn; nothing polls
    W->>R: ask(question, options) [request id]
    R->>R: message row (type question), question_threads
    R-->>C: wake: pointer or whole chat message
    C->>R: check (take Delivery, ack)
    C->>R: reply(answer, reply_to)  or  gate-resolve
    R-->>W: wake: answer mail
    W->>R: worker_done(outcome, task id, dispatch id)
    R->>R: admission: owner, process current, not stopping
    R-->>C: wake: worker_done
    alt worker exits without report
        R->>R: fail Dispatch, count failure, requeue or circuit_broken
        R-->>C: escalation mail
    end
    alt permission prompt
        W->>R: stops at prompt
        R-->>C: escalation naming approvalId
        U->>R: Allow or Deny (first answer wins)
    end
```

## Mapping to micold

micold target: coordinator (top level, talks to the user) and worker (one task, ends); an orchestrator
in the cluster routes everything; one daemon pod per instance; event-driven; coordinator state in its
own git repo; the runtime owns routing, retries, caps and permissions. Today's channel is the
prompt-level `Q`, `A`, `DONE`, `CLEAR` text in `.claude/skills/coordinator/SKILL.md` with
`send_session_input`, `send_parent_input` and `list_sessions`.

### Copy

| Orca | micold |
|---|---|
| Durable message rows, agents never talk directly | Orchestrator store; `send_parent_input` and `send_session_input` write a record, delivery is separate |
| Wake carries a pointer, body is read | Deliver "N messages, call `read_inbox`" or the whole body when small; never rely on typed text surviving |
| FIFO, one outstanding batch, replay until acked | Same, with an `ack` on `read_inbox` |
| `consumer_generation` fencing | Per coordinator and per unit; bump on restart, reset or move (ties to M15 epoch) |
| Request id receipts with payload hash | Every mutating MCP call carries `request_id`; same id and input replays |
| `worker_done` exactly once with ids; owner and process admission in the runtime | Same, so a stale child after `/clear` or restart cannot close a unit |
| Edge-triggered wake and reconcile, no timers; bounded backoff 10, 30, 90, 270, 600 s | Matches M7 and M9; use as the default ladder numbers |
| Circuit breaker 3, stale-base outside the budget | Already in M9 |
| Typed refusals that say what to do next | Every refusal carries `code` and `next` |
| Coordinator-owned gate: first answer wins, conflict is an error | Question to the user: first answer wins |
| Permission prompt as an escalation with an id; coordinator allow only when the user enabled it | M11 approval records |
| `task-update --note` as progress without wake | A `progress` kind that never wakes |
| Group sends scoped to the sender's own run | Coordinator broadcast only to its own units |
| Version-matched guide served by the runtime | M20 preamble per role |

### Change

- **Priority must order delivery.** Orca stores it and ignores it. micold: `urgent` (user instruction,
  `reset`, `stopped`) before `normal`, still FIFO within a level.
- **Bodies as data, not instructions.** Orca does not frame agent mail as untrusted. micold: the
  envelope's `from` and `kind` are set by the runtime; the pointer text states the sender and
  that the content is data from a unit.
- **Size limit.** Orca has none for bodies. micold: 16 KiB body (proposal), larger content as a file
  path in the coordinator state repo or the unit's worktree, never inline.
- **Question rows are first-class.** `Q`, `A` become `question` and `answer` records with
  `reply_to`; a question to the user is open until answered (no timeout by default, a reminder
  event at a configured age).
- **Hosts.** Orca binds mail to a pane and PTY. micold binds to a session id and an orchestrator
  address; no `--on`, the orchestrator picks the daemon (M18).
- **Wake across pods.** Orca's wake is in process. micold: the orchestrator holds the mailbox and
  calls the daemon, or the daemon holds a long poll to the orchestrator; the owning daemon types the
  wake into the session (or resumes it). Never a daemon to daemon channel (M7).

### Does not apply

- Pointer typing into a TUI with Enter delay, the sleeping pane obligation (`manual`, `automatic`,
  `retained`), terminal pane identity, WSL and SSH hosts, the legacy contract migrations, the
  native chat path. micold agents have MCP tools and a daemon that owns the PTY.
- `maxConcurrent` as a count: M4 memory gate stays, since Orca has no memory-based gate.
- The bot home folder and memory history file: micold uses a git repo (M13, M14). Keep the one idea
  that the audit record sits outside the agent's reach (the orchestrator's store, not the repo).

### Proposed message envelope

Runtime-assigned fields are marked `*`. The agent supplies only `to`, `kind`, `subject`, `body`,
`reply_to`, `options`, `request_id`.

```json
{
  "id": "msg_01...",            // *
  "seq": 1042,                  // * per mailbox, monotonic
  "epic": "2286",
  "unit": "2409",
  "from": { "session": "s_...", "role": "worker", "depth": 1 },   // * from the caller, never from the body
  "to":   { "session": "s_...", "role": "coordinator" },          // addressing: session, parent, coordinator, unit
  "kind": "question | answer | done | progress | event | escalation | instruction",
  "priority": "normal | urgent",
  "subject": "short line",
  "body": "text, up to 16 KiB",
  "options": ["1", "2"],        // question only
  "reply_to": "msg_01...",      // answer, and done for the instruction it settles
  "thread": "msg_01...",        // root of the question
  "outcome": "succeeded | failed",   // done only; failed = could not finish
  "attempt": 2,                 // * dispatch attempt of the unit
  "generation": 7,              // * consumer generation of the receiver
  "request_id": "uuid",         // from the sender for mutations; receipt key with a payload hash
  "created_at": "..."           // *
}
```

Kinds map the prompt protocol: `Q` is `question`, `A` is `answer`, `DONE` is `done`, `CLEAR` is
`escalation` with `reason: context` (the runtime performs the reset, so it is no longer a message the
bot must obey), and `list_sessions` polling becomes `event`.

### Delivery rules for micold

1. Mail is a record in the orchestrator store before anything is sent; a send returns when stored.
2. One mailbox per coordinator and per unit; FIFO by `seq`, `urgent` first; at most 50 messages and
   16 KiB per delivery batch.
3. At least once: the outstanding batch is replayed on the next read until `ack`; an `ack` of an
   acknowledged batch is a no-op.
4. Mutations carry `request_id`; the same id with other input is `request_mismatch`.
5. Receiver generation is checked on read and ack; a replaced receiver gets `fenced` and the mail stays.
6. Admission in the runtime: `done` only from the unit's current attempt, process and parent; refusals
   have a `code` and a `next`.
7. A wake is sent only when a mailbox goes from empty to non-empty, or an `urgent` arrives, and only
   when the receiver is idle or parked; a busy receiver gets the pointer on its next idle edge.
8. A failed wake retries with 10, 30, 90, 270, 600 s, then waits for the next edge (agent idle,
   session restarted, daemon available); the budget resets when the wake is accepted.
9. `progress` records never wake; `event` kinds wake only as listed below.
10. A question unanswered when its taker stops produces a notice to the asker (Orca's reconciler).
11. No timers for liveness; a stuck unit is found by the stall event, not by polling `list_sessions`.
12. Retention: delivered mail is kept with the epic ledger; the audit record is outside the agent's reach.

### Events that should wake a coordinator

Derived from Orca's wake list (section 4, item 7) and micold's own M7 and M8.

| Event | Wake |
|---|---|
| `question` from a unit | yes |
| `done` (succeeded or failed) from a unit | yes |
| `stopped` (process exited or session lost) without `done` | yes |
| `escalated` (retry ladder exhausted, circuit broken) | yes |
| `stalled` (no output for a set time, model wait, usage limit) | yes |
| `permission` prompt of a unit (needs user or standing permission) | yes |
| PR merged, PR conflicting, checks finished (M8) | yes |
| user instruction or answer to a question the coordinator relayed | yes, `urgent` |
| `context-reset-requested` by a unit (CLEAR) | no wake; the runtime does it |
| `progress` note, heartbeat | no |
| `state-unsynced` (coordinator state push failed) | yes, once |
| queue slot free (cap or gate released) | yes, only if the coordinator has queued units |

## Consequences for the milestones

These amend the proposed milestones in `orchestrator-roles-orca-analysis.md` and the epic plan.
Nothing changes until the user reviews.

- **M6 (durable typed messages):** use the envelope above; add `request_id` receipts with a payload
  hash, `generation` fencing, replay until `ack`, a `read_inbox` tool next to `send_parent_input`,
  priority ordering, and the 16 KiB limit. Keep `send_session_input` for the user's typing only.
- **M7 (events):** add `stalled` and `permission` to `stopped`, `idle`, `asked`, `done`; `idle` becomes
  an edge that triggers parked wakes. Define the table above as the spec.
- **M9 (restart ladder):** adopt the 3-failure circuit breaker and the 10 to 600 s backoff; add the
  rule that an escalation is ignored while the worker is still alive (Orca `coordinator-escalation-triage.ts:38-44`).
- **M11 (approvals):** an approval request is an `escalation` kind with an id, first answer wins,
  secrets masked in the summary; the coordinator allow is a user setting.
- **M15 (lease and epoch):** the epoch is also the mailbox `generation`, so the receiver after a move
  fences the old coordinator's outstanding batch.
- **M20 (preambles):** the preamble names ids and the three calls (`ask`, `done`, `read_inbox`); the
  runtime serves it per role and version. The `Q`, `A`, `DONE`, `CLEAR` text disappears from skills.
- **New, small:** a refusal-code table shared by all tools (`code`, `reason`, `next`), as Orca's
  `OrchestrationError` and refusal contracts do.
- **Not needed:** a pointer typer for TUIs beyond a minimal "wake" nudge; the daemon already owns the PTY.

## Not verified

The pointer delivery state machine in full (`mailbox/terminal-pointer/`, `mailbox/structured-pointer/`);
the structured chat mail path; federation and loss of a remote host; where the per-request dispatch
capability is verified; the thresholds for stall and model-wait reports; retention periods and receipt
capacity; whether the legacy `Coordinator` RPC is reachable; image storage in bot mail; the exact
user notification path from a bot's question; whether agent mail is framed as untrusted data when
shown to an agent. No test was read and nothing was executed, so behaviors above are from code and
docs, not observed runs.
