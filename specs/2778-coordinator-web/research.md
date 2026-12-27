# Research: Coordinator in the web client, end to end

Feature 2778. Facts checked in the tree at origin/main 3ad2e55 (head 3644a9e). Each decision lists
the alternatives rejected. Spec references: FR-*, US*, G1-G6, Assumptions.

## A. The spec's three unverified assumptions

### R1. Can the web client reach a session on any daemon by session id?

**Finding: no, not by id alone; but it already holds what it needs.** The client addresses every
session by daemon and session: `TranscriptView daemon project sessionId`
(`apps/client/src/features/session/SessionContent.tsx`, line 190), `orchestrator.readSession(ref)`
(`packages/protocol/src/api.ts`), and the orchestrator's route table keys a client conversation by
`(client, daemon, conn)` (`crates/micold-core/src/orchestrator/route.rs`, `ClientKey`). The daemon
comes from the snapshot: `Project.daemon_id` (`crates/micold-core/src/client_api/messages.rs`,
line 2977), reached through `Session.location_id` to `Location` to `Project`. The snapshot is the
orchestrator-wide view (`Snapshot {daemons, projects, locations, sessions}`), so a child placed on
any daemon is a session row in it, and the client resolves `(daemon, project)` from a session id
locally (as `SessionContent` does with `project?.daemonId`).

**Decision.** The new answers (`CoordinatorView`, `ChildRow`, `QuestionRow`) carry session ids and
never a daemon. The client joins them to the snapshot by session id and opens the existing session
view. Rendered text and the new answers stay daemon-free (spec clarification, 2026-12-20, "Plan
research"); the snapshot keeps its routing fields.

**Not yet verified, so it is the first failing test of M1:** whether the coordinator's own session
(started in its state area, `crates/micold-daemon/src/orchestrator/coordinator_runtime.rs`
`start_in_area`) appears as a `Session` row with a location and project in the snapshot. A state
area is not a registry project. M1 task 1 is a stack e2e that opens the coordinator chat; if the row
is missing, M1 publishes the area session in the snapshot under a reserved location (a snapshot
row, no new wire request), and the sidebar tree hides that location from the project tree.

Rejected: (a) a new `OpenSession {session}` route that hides the daemon from the client: the whole
transcript, terminal and permission path is keyed by daemon, so it would fork it; (b) a daemon
field on the new answers: breaks FR-013 and the scan test for no gain, the snapshot has it.

### R2. Can the stack e2e fake CLI script micold MCP tool calls?

**Finding: yes, with a small generic mode.** `apps/client/e2e/stack/fake-cli/claude` already makes
real MCP `tools/call` requests on the session's own tool server: `callTool(name, args, meta, done)`
reads the server URL and headers from `--mcp-config` / `--additional-mcp-config` (the daemon's
binding, `crates/micold-core/src/mcp/binding.rs`) and posts JSON-RPC. It uses it for
`permission_prompt` and `stop_session` (prompt triggers "permission", "stop yourself"). What is
missing is a generic trigger, because each tool is hard-coded to a prompt word.

**Decision.** Add one trigger: a prompt line `@tool <name> <json>` calls that tool with those
arguments and replies `Echo: tool <name> <result text>`, so a test drives the real tool server (the
real role policy, scope and refusal codes run) while only the model is fake. Constitution I: the
fake stands in for the model only; the tool server, orchestrator and store are the real ones, and a
`crates/micold-e2e` kind test calls the same tools directly for the runtime milestones. Lands in M2
(first need), reused by M3 to M5.

Limit: the fake CLI runs on the local stack's one daemon (`scripts/local-stack.sh` starts one),
so two-daemon placement is tested in `crates/micold-e2e` on kind, and a local second daemon via the
enrollment path (`MICOLD_LOCAL_LINK_PORT`, `enrollment.spec.ts`) is an optional extra, not a gate.

Rejected: a mock tool server in the fake CLI (hides the policy that the tests exist to catch); a
real model in e2e (non-deterministic, costs money, no CI secrets).

### R3. How much cross-daemon forwarding does the orchestrator already do?

**Finding: a relay exists, keyed by the caller's project and daemon-qualified.** Feature 1727's peer
calls: the daemon's `LinkGateway` sends `ClientMsg::PeerServe`-style requests
(`crates/micold-daemon/src/mcp/peer.rs`); the orchestrator relays them in
`crates/micold-daemon/src/orchestrator/peer.rs` to "the daemons of the caller's project, minus the
caller's own", in parallel, with the ops of `PeerOp` (`List`, `Read`, `Prepare`/`Commit` for acts,
`ListResumable`, `Start`) in `crates/micold-core/src/mcp/peer.rs`. It is not enough for a
coordinator because:

1. the target set is the caller's project identity: a project-less coordinator has none;
2. refs and rows are daemon-qualified (`<daemon>:<local ref>`, `qualify_rows` adds a `daemon` field,
   `PeerError.daemon`, `unreachable_message`): FR-013 forbids it;
3. nothing picks a daemon for a start (`PeerOp::Start` names one);
4. no authorization against a project selection (`project_not_assigned` is only a reserved row in
   `crates/micold-core/src/mcp/errors.rs`, line 135).

**Decision (M24 minimal).** Reuse the transport and the `PeerOp` vocabulary; add a coordinator
gateway on the orchestrator side. The coordinator's tools enter at the daemon's tool server, which forwards them
over the link (R4) to the orchestrator, which serves them: a `CoordinatorCall` resolves `project / worktree` to a unit record (the unit's
`daemon_id` is the placement), authorizes the project against the selection, and forwards the
unchanged `PeerOp` to that daemon's link, then strips every daemon name from the answer (a pure
`redact` step with a table test). Creation goes through the placement flow (R5). See
`contracts/mcp-tools.md`.

Rejected: widening `PeerOp` target resolution to "every daemon holding the project" (names daemons,
and a coordinator must reach only units of its own, not other sessions of the same project);
making the coordinator's own daemon's tool server do the forwarding (a pod per coordinator would then
need links to all daemons, and the orchestrator already has them).

## B. Design decisions

### R4. Tools: where does a coordinator's tool call run?

The daemon's tool server (`crates/micold-daemon/src/mcp/tools.rs`, 4044 lines) authorizes by
`Scope` over the caller's project and worktree tree. A coordinator's session has no project, so
every ref would fail scope. **Decision:** the daemon tool server recognises role `coordinator`
(role exists since spec 2414/2416) and, for the seven project-qualified tools, hands the call to
the orchestrator over the existing link (a new `CoordinatorCall {tool, args}` request on the link
conversation 0, as the peer request does) and returns its answer unchanged; `neighbourhood`
reports the coordinator as project-less. Everything else (a worker's tools, role policy rows)
stays. Rejected: a second MCP server per coordinator (a new endpoint, credentials and binding to
maintain); letting the coordinator's session act as `implicit` (cannot be restricted to a selection).

### R5. Placement and start flow (M18 cut)

A pure function `choose_daemon(facts, request) -> Vec<DaemonId>` (ordered candidates) in a new
`crates/micold-core/src/orchestrator/placement.rs`, beside `facts.rs` and `registry.rs` (M17
facts: health, load, repos). Eligible = healthy, current version, every repository of the project
reachable by that one daemon with the token resolved for it (R16, FR-012, FR-082), start-gate headroom; then least loaded, ties by id for
determinism. The flow in `crates/micold-daemon/src/orchestrator/ops.rs`-style module `start_flow.rs`
(new): reserve (120 s: a `placement_reservations` row, data-model.md; a restart deletes every row, so it releases them), create the workspace (one worktree per repository, all or nothing, R16), start,
confirm, release and retry on the next candidate; no candidate is `no_capacity`. A coordinator's
own start without a dedicated pod uses it too: `StartCoordinatorSession.daemon` becomes optional and
absent means "choose" (needed because the local stack has no `crd` backend, so a created coordinator
today stays `not_started` until a user names a daemon, `StartCoordinatorSession`, FR-017 of 2460).
Rejected: affinity and capacity weights beyond load (M18's later work); client-side choice (names
daemons to the user).

### R6. Where the new records live

Migrations (renumbered by the repositories amendment, data-model.md): `0022_units_workspace_reservations.sql` (M2: `units.session_id`, `units.workspace`, `placement_reservations`, `project_settings_warnings`) and `0023_coordinator_messages.sql` (M3) in `crates/micold-daemon/migrations/{sqlite,postgres}`
(0020 is the last), tables `messages` and `message_state` (data-model.md). Same `StoreHandle` and
store-trait pattern as `db/units.rs` (a core trait, `MemoryUnitStore`-style in-memory impl for unit
tests, an `Sql…Store`). Rejected: files on the volume (two stores to keep consistent, and
PostgreSQL install has no volume per orchestrator replica); extending `units` with message columns
(a unit has many messages).

### R7. Child state, and the unit-to-session link

`units` has `project, worktree, daemon_id, state, pr`, no session id. The child's session is found
by the unit's worktree: the live structured session in that worktree at the unit's daemon. A
worker restarted in the same worktree (new session id, `attempt` bump) stays one unit. **Decision:**
add nullable `session_id` to `units` in migration 0021 (M2), set by `record_unit`
(`crates/micold-daemon/src/orchestrator/directory.rs`, line 1084) when the session is accepted and
on restart, so `ChildRow.session` needs no join through locations. The six states are one pure
function `child_state(unit, session_state, latest_done, pending_question)` in new
`crates/micold-core/src/orchestrator/child_state.rs` (FR-025), table-tested over the precedence
order. Rejected: widening `UnitState` (FR-025 says no; stored state changes need a migration of
every reader).

### R8. Feed and push

The client feed is `Change {kind, ...}` with `applyChanges` in `packages/protocol`
(`crates/micold-core/src/client_api/messages.rs`, `ChangeKind`; `crates/micold-daemon/src/orchestrator/feed.rs`).
**Decision:** `ChangeKind` is not widened; three new `Entity` variants (`Coordinator`, `Child`,
`Question`) and matching `EntityRef` variants ride the built `Upsert` and `Remove`, into three new `Snapshot` collections (`coordinators`, `children`, `questions`), so the web client needs
no request for the list after the first snapshot, and no timer (FR-041, SC-002). The explicit list
requests (`ListCoordinators`, `ListChildren`, `ListQuestions`) remain for the first load and for
clients that do not hold a snapshot (FR-001, FR-020). Rejected: polling `GetCoordinatorRuntime`
(forbidden by FR-041); one request per coordinator page (a second source of truth beside the feed).

### R9. Web structure

The client is Expo Router, one `(app)` group (`apps/client/app/(app)/index.tsx`, `settings.tsx`):
sessions and settings are views inside the shell, not routes. **Decision:** a `coordinators`
feature directory beside `runs`, `overview`, `attention`; the page is a shell view opened by the
sidebar entry (same mechanism as `RunsView`), with the chat embedding `TranscriptView` /
`SessionContent` for the coordinator's session. Reused components (FR-044, Principle VIII):
`AppDialog`, `ConfirmDialog`, `StatusPill`, `StateIndicator`, `RelativeTime`, `SelectField`,
`ChoiceGroup`, `ReadOnlyNotice`, `NoticeBanner`, `OverflowMenu`, `SectionIndex` (tabs on a phone),
`RunRow` pattern for a child row, `SettingsCard`. New shared primitives: none planned. A child row
and a question row are feature-local compositions of those; if a second feature needs them they are
promoted (Principle VIII note in plan.md).

### R10. Needs-you and notification

`needsYou(session)` and `toNotify` (`apps/client/src/features/attention/attention.ts`) work on
sessions. **Decision:** a parallel pure `needsYouQuestions(questions)` and `questionsToNotify(before,
questions, hidden)` in the same module, fed by the snapshot's `questions` collection; the Overview
triage's needs-you group and the status bar take the union. A question is notified once by its
request id (a set, as `flagged` does for sessions). Rejected: modelling a question as a fake session
(breaks the session-keyed read-and-seen flow).

### R11. Dependencies

None added. Rust: serde, sqlx, schemars, tokio already used. Client: no package. If an
implementation unit needs one, it must check the latest stable release on crates.io or npm first
(constitution, Technology constraints) and record it in the milestone's ledger entry.

### R12. i18n and theme

Keys in `apps/client/src/i18n/en.json` and `pl.json` (dotted, existing `coordinator.state.*` is
kept): `coordinators.*` (page, form, header, empty states), `coordinator.cause.*` (daemon-free,
new, mapped from the runtime cause codes, see data-model.md), `child.state.*`, `child.*`,
`inbox.*`, `question.*`, `coordinators.error.*` (one per typed refusal). Polish plurals follow the
existing `_one/_few/_many/_other` usage in the files. Colours only from `apps/client/src/theme`
tokens; no literal colours (existing lint).

### R13. Milestone count

The spec unit proposed nine steps (W1 to W5 plus M12b, M18, M24, M6). Merged into five by what
can be one reviewable PR with one e2e gate: UI on existing wire (W1, W2, the existing requests of
M12a and #2460) with the list request and the pure placement function; the project-less tools
(M12b, M24, M18 flow); durable messages (M6); the children and inbox UI (W3, W4); the shell and
the journey (W5). Rejected: splitting M18 from M24 (placement without cross-project tools has no
caller and no e2e); merging M6 into the UI milestone (a PR touching store, tools, wire and three
views; review and CI cost grow faster than the saved overhead).

**Amendment (repositories US12, harness, `start_task`): still six.** The registry migration and the
repositories settings page join M1 (a migration plus a web page, reviewed with the other web work); the
workspace, tokens per repository and the harness layer join M2 (they are part of starting a worker and
cannot ship apart from it, FR-093). Rejected: a seventh milestone for repositories (over the cap);
repositories in M5 (the queue would be the first to start a multi-repository workspace, so M2's direct
starts would ship without it).

**Amendment (queue US10, PR monitors US11): six milestones.** The two new features each need a
store, a runtime loop, tools, wire and a view, so each is its own milestone (M5 queue, M6 PR
monitors). To stay at six the shell part of W5 (badge, status bar, Overview group, notification,
several coordinators; it reads only M3's questions) moves into M4, and the journey stays with the
last milestone (M6). The polish matrix is extended by each milestone for its own pages, which also
makes FR-043 true from M1 (an earlier finding: the axe and screenshot claim sat in the last
milestone). Rejected: one "queue and PR" milestone (two stores, two loops and two views in one PR;
the PR monitor needs nothing from the queue); seven milestones (the cap is six; the shell was the
only piece that moved without loss).

### R14. The task queue: where it lives and what starts a task (FR-060..069)

**Superseded in part by R18 (D13, 14:41).** The *State*, *At most once* (claim and boot step),
*Final state and blocked*, *Capacity* and *User actions* parts stand. The scheduler described under
*What starts a task* is withdrawn: no runtime loop starts a task; the coordinator calls `start_task`
and is told of free capacity by `capacity_free` (R18). `next_startable` is replaced by `start_check`
and `capacity_free_for`.

**State.** Table `queue_tasks` (migration 0023, data-model.md) in the orchestrator store beside
`units`, same store-trait pattern as R6; one row per task, `position` per coordinator, `after_task`
the single optional edge, `unit_id` set when started. Rejected: keeping the queue in the
coordinator's state area as a file (two writers, no first-claim guarantee, the user's reorder would
need the agent to cooperate), or in memory (lost on restart, FR-060).

**What starts a task, with no polling (FR-062).** One scheduler task in the orchestrator awaits a
coalescing wake channel (a `tokio::sync::Notify`: many wakes while it works become one more sweep).
The wakes are the events that can make a task startable: enqueue, reorder, cancel, `set_task_after`;
a unit ending (the unit-state transition in `directory.rs`); a daemon status change (the feed's
`DaemonStatus`, which covers capacity and a daemon coming back); a coordinator runtime turning
`running`; a selection change; a reservation released (`start_flow.rs`); and the orchestrator
start (one sweep, after the boot reset below). A reservation that is still in flight blocks capacity
until it expires, so the scheduler sleeps until the earliest `placement_reservations.expires_at`
(one `sleep_until`, armed only while a row exists): a deadline, not a poll. A sweep loads the
coordinator's tasks, asks the pure `next_startable(tasks, selection, coordinator_runtime)` for the ordered
candidates (an empty list unless the coordinator is `running`, FR-068: a `failed` or stopped coordinator keeps its queue and starts nothing, and the wake of it turning `running` starts the sweep), and for each tries to place it through `start_flow.rs` (the same function a direct
`create_worktree` plus `create_session` uses, so there is one start path); a `no_capacity` leaves
the task `queued` and the sweep continues with the next candidate (FR-062). Rejected: a timer that
retries every few seconds (the spec forbids the caller polling; a server timer would also fire
with nothing to do); the coordinator asking again (it is what the queue replaces).

**At most once.** The claim is a conditional update `UPDATE queue_tasks SET state='running' WHERE
id=$1 AND state='queued'` before the worktree is created; one affected row wins, so two sweeps or
two events cannot both start it. A failed start before the unit exists reverts the claim
(`running` back to `queued` where `unit_id IS NULL`); a crash between claim and link leaves
`running` with no unit, which the boot step (run before the first sweep, like the reservation
delete in R5) resolves by looking up the unit by the task's worktree key (the worktree name is
derived from the task id, so the key is the same on a retry) and linking it, else resetting the
task to `queued`. Two replicas of the orchestrator are not supported by the built stores either.

**Final state and blocked.** `task_final_state(unit_end, latest_done_outcome)` is pure (FR-063,
including removal). A dependent's `blocked` is stored with a `cause` (`dependency`,
`project_unselected`, `project_removed`) so FR-062's return to `queued` and FR-064's
`set_task_after` clear exactly their own causes; the coordinator's notice is an `event` message of
type `task_blocked` (M3 introduces the kind, R15 the PR types).

**Capacity.** `max running = the start gate` of the daemons (M4 of the backlog); the queue adds no
limit (FR-069). For the Playwright gate the local stack's single daemon is given a gate of 1 or 2
through its existing setting; the first M5 task confirms which setting and records it (kind uses
two daemons with a gate of 1 each).

**User actions.** `ReorderQueueTask` and `CancelQueueTask` are client requests in class `Write`
(viewer `forbidden`, the owner or operator allowed, D3), never an MCP tool and never in the daemon
link (the FR-039 enumeration test is extended). A reorder rewrites the dense positions of that
queue in one transaction (at most 200 rows) and emits an `Upsert` for each changed row; the client
sorts by `position` (the feed never moves a row, data-model.md, *Feed shape*).

### R15. PR monitors: what GitHub access exists, webhook or poller (FR-070..079)

**What exists (checked in the code).** The orchestrator already reads GitHub itself, with the
project's token (feature 2126, `crates/micold-daemon/src/orchestrator/github_api.rs`): `HttpGh`
sends `gh api`-shaped REST and GraphQL requests to `MICOLD_GITHUB_API_URL` (feature 1542; the kind
and local stacks point it at the fake GitHub, `crates/micold-e2e/src/fake_github.rs`, which serves
issues, pulls, check runs and `POST /graphql`), `TokenService` (`orchestrator/tokens.rs`) chooses the token (mapping, else the
owner's token, else none) and `HttpGh::explain` (`github_api.rs`) maps a refusal to `token_refused`, `no_access`, `rate_limited`;
feature 040 (`specs/040-worktree-pr-ci-status`) built the pull request reading (the daemon's `github_reads.rs`, which `pr_watch.rs` reuses through `github_api::answer` or extends) and the pure
reductions `CheckStatus` (`none`, `pending`, `passing`, `failing`) and `ReviewState` in
`crates/micold-core/src/pull_request.rs`, and the batched, aliased GraphQL request of its R2.
That reading is by branch and returns counts, not names, and it runs for the web client on demand.

**Decision: one shared poller, not a webhook.** A new orchestrator task (`pr_watch.rs`) reads each
distinct open monitored PR once per cycle, in batched GraphQL requests (aliases `pr0..pr49`, one
request per at most 50 PRs per project token), with the token the project already has. Per PR it
asks `state`, `merged`, `headRefOid`, `url`, `reviewDecision` and the head commit's check contexts
(name and conclusion), and the `rateLimit` block. The pure reductions of 040 give `ci` and
`review`; the failing check names come from the contexts. The cycle interval is 20 seconds (so a
merge shows within the 30 of SC-012), overridable by environment for tests, and the task runs only
while at least one monitor is open (it is started by the first registration and by the restore at
boot, and ends when the last monitor ends). GitHub reads therefore depend on the number of distinct
PRs (and tokens), never on agents, sessions or coordinators (FR-072); an unchanged PR costs one
GraphQL point per request of up to 50 PRs.

Why not a webhook: it needs a public URL for the orchestrator that GitHub can reach, a per-repository
registration and secret (a new write permission for the token, where #2126 gives read), signature
checks and a replay of deliveries missed while down; kind and the local stack have no inbound path
from the fake, so the e2e would test a stand-in; and the reconcile read of FR-077 needs the polling
read path anyway. A webhook stays a later optimisation of the same record (it would only wake the
poller early). Why not REST with conditional requests (`If-None-Match`): a check run finishing does
not change the pull request's ETag, so one PR costs three or more requests per cycle (pull, check
runs of the head, reviews), and the batched GraphQL read costs one request for fifty PRs and reuses
the readers of 040. Reads still depend on PR count only, which is the outcome FR-072 requires.

**Failure and limits (FR-078).** A read that cannot be made maps to the reason classes of the
existing refusals: `no_token`, `no_access`, `token_refused`, `rate_limited`, `unavailable`. The
monitor's `ci` becomes `unknown` with that class, no failure event is sent, and the coordinator gets
one `event` of type `pr_unreadable` per change of class (a transition rule like the others, covered
by `pr_transitions`). On `rate_limited` the poller waits for the reset time from the answer
(`rateLimit.resetAt`) before the next read of that token's PRs. No secret and no token name is stored
in the record or an event.

**Events and ready to close.** `pr_transitions(previous_record, read) -> Vec<PrEvent>` is pure: the
edge is a change of `(ci == failing, head)` for `ci_failed`, of `review == changes_requested` for
`review_changes`, of `state` for `pr_merged` and `pr_closed`, of the reason class for
`pr_unreadable`. Events are `event` messages (kind added in M3; `event_type` column), stored with the
monitor's new record in one transaction, with the message key `<type>:<project>/<repository>#<number>:v<version>:<recipient>`
(`version` is the record's counter after the transition, data-model.md), so each transition has its own
key, a repeated reason or review state on one head is not mistaken for a replay, and a crash and replay
recomputes the same `version` and finds its row (the first-answer rule of FR-033 applies the same unique key). Delivery is the FR-034 path: one pointer per stored message, edge triggered, the
worker reads `read_inbox`. A merged PR sets no unit state: `ready_to_close = unit != done and pr
record state == merged`, derived in `child_state`'s caller and carried on `ChildRow` (FR-076).

**Linking.** A unit is linked to a monitor by `report_pr {number}` (a worker tool, the unit comes
from the caller's session, never from an argument), by the `pr` of a `done` report, and (when a task
unit's worktree branch has a PR the poller finds) not at all: no inference. `watch_pr {project,
number}` by a coordinator registers a monitor with no linked unit. A PR already monitored for
another coordinator is refused `pr_watched_elsewhere` by `watch_pr` and by `report_pr`; FR-070 names
the code. A `report_done {pr}` for such a PR is still stored (a `done` never fails for a PR), links
nothing and says `pr_link: not_linked`. Chosen over giving each coordinator a copy (a monitor keyed by
project and number has one registrant, one coordinator copy and one end rule, FR-070, FR-073, FR-075;
a copy per linked coordinator would need an end rule per coordinator). The case is rare (two
coordinators assigned the same project and the same PR) and the refusal tells the worker at once. A store
test registers one PR from two coordinators through `watch_pr`, `report_pr` and `report_done`. `list_prs`/`get_pr` read the record, never GitHub.

**Fake GitHub.** `fake_github.rs` gains one `POST /__pr` control (set a PR's state, ci, review,
head, merged) and answers the by-number aliased GraphQL document from that scripted state; its
`/__requests` log (built) counts reads for SC-011. The same binary runs only in the kind stack
(`scripts/local-stack-kind.sh:339-345` deploys it as Service `fake-github:8080`); `scripts/local-stack.sh`
(process mode, which `mise run client-e2e-stack` uses) starts no fake GitHub. **Decision:** the process-mode
stack is not extended (a second process, a build of the binary and the orchestrator's
`MICOLD_GITHUB_API_URL` wiring in a script every Playwright run shares, for a path the kind suite covers
with real pods). So the kind suite `coordinator` mod `prs` alone gates US11's events, reads and restart
(SC-011, SC-012); the Playwright journey and quickstart B.8's scripted PR state need no GitHub: in process
mode a worker's `report_pr` (scripted tool) yields a monitor whose `ci` is `unknown` with reason
`no_token`, which is enough to gate the chip, the read-only view and `ready_to_close` is covered by core
tables, kind and the jest of the row. Rejected: a second fake (two sources of truth).

## C. Amendment: repositories, harness, start_task (spec 13:22 to 14:49)

### R16. Projects of several repositories (FR-080..087)

**Today's model (verified).** `project_registry` (migration 0004) has one nullable `repository_url` and
`default_branch` per project; `project_placements` is keyed `(tenant, identity, daemon_id, path)`;
`crates/micold-daemon/src/orchestrator/db/projects.rs` reads and updates the URL on the project row
(`ProjectRow.repository_url`, `RowChange`) and prunes rows with no URL, branch and placement
(`prune_empty_unplaced`). Tokens map per project (`project_tokens`, 0002; #2126 FR-006). So a project is
one repository or none, and two projects may already hold one URL (an `override:` identity).

**Decision.** New table `project_repositories` (migration 0021, data-model.md); placements gain a
`repository` column. The migration copies the URL and branch into one repository per project, harness
true; a project with no URL gets one repository with no URL, labelled by its identity, so FR-080's
"never zero" holds and its placements keep working. Recorded deviation: that repository is reachable
only through an existing placement (nothing to clone) and resolves no token (no owner to match). Shared URLs are copied per project; uniqueness
across projects is enforced only on `AddProjectRepository` (`repository_in_use`). The old columns stay
(never edit a shipped table destructively) and are not read after 0021; `RowChange` of a URL edits the
harness repository's row for compatibility with the built project settings form. Second run: every
insert is guarded by `NOT EXISTS`, so it changes nothing (store test runs it twice, both dialects).

**Labels.** `repository_label(url, taken)` is the last path segment without `.git`, lower-cased; a clash
gets `-2`, `-3`. A label never changes once stored (a removal does not renumber).

**Tokens (FR-082).** `TokenService` (`orchestrator/tokens.rs`) resolves per repository: the project's
explicit mapping for all; else the owner rule on each repository's owner; ambiguity resolves none. The
worker gets the map label to token for its stored set; `HttpGh::explain` maps a refusal to
`token_refused`/`no_access`/`rate_limited` as built. A repository with no token is unreachable for
placement and named in the `no_capacity` cause (FR-087). Rejected: a per-repository mapping (Out of
scope).

### R17. The harness repository instead of a settings merge (FR-090..097, D15)

**Why.** The CLI reads `.claude/settings.json`, hooks and `.mcp.json` only from its working directory's
project, and `CLAUDE.md` and skills from subdirectories on demand (spec Assumptions, source
code.claude.com/docs/en/large-codebases). A session at the workspace root would therefore see no
repository's settings; merging them (D11) made conflicts the runtime had to refuse. D15: one repository,
the harness, supplies the session's own settings; others contribute only what is safe without a merge.

**Precedence.** managed (the per-session `--settings` file the daemon already writes in
`crates/micold-daemon/src/hooks.rs`, plus role and project policy) > harness > others. The CLI ranks
command-line settings above project settings, and deny rules from any source hold over allow rules, so
appending the other repositories' anchored denies to the `--settings` file makes them unloosenable by
the harness (FR-093) without any merge of the harness file.

**Provision.** At workspace creation the daemon copies (not links: FR-097 wants a later edit not to
reach a running worker) the harness worktree's `.claude/settings.json`, `.claude/skills/`, `.mcp.json`
and `CLAUDE.md` into the workspace root, which is not a git repository and holds only the worktree
directories and these runtime-owned files; nothing is written into a worktree, committed, or read back.
Hook commands in the copy are wrapped `cd <harness worktree> && CLAUDE_PROJECT_DIR=<harness worktree> <cmd>`, so relative paths and `$CLAUDE_PROJECT_DIR` resolve against the harness worktree; the hook's input still carries the workspace root as `cwd`, so they run there (FR-092).
Rejected: symlinks (a later edit would leak into a running worker); starting the session in the harness
worktree (the other repositories would be outside its project, and their nested `CLAUDE.md` would not
load); a generated merged file (D11).

**Skill clash.** The root copy of the harness's skill is the session's own; the CLI is expected to list
it over a nested skill of the same name. M2's first task checks it on the pinned CLI
(`CLAUDE_CODE_VERSION`); fallback: a layer 1 deny of the nested skill's path; else escalate.

**Ignored items** (non-harness hooks, `.mcp.json`, allow, ask, env, deny with no path, unparseable
files) are warnings (FR-095), recorded per distinct warning at workspace creation; adding a repository
clones nothing, so nothing is known before the first workspace.

### R18. `start_task` and `capacity_free` instead of a scheduler (FR-062, D13)

jaro (14:41): the coordinator assigns tasks. The runtime refuses or performs one `start_task`; it never
picks a task. To avoid the coordinator polling, the runtime sends one `capacity_free` event when capacity
may have freed (unit end, start gate or daemon change, reservation released, coordinator turned
`running`) to each `running` coordinator with a startable queued task, naming those tasks in queue order.
It is a durable `event` message (M3 kind) keyed by a per-tenant capacity counter, and not added while
one for that coordinator is unacknowledged, so a burst of frees gives one message. Two coordinators may
both be told; the first `start_task` takes the slot. Rejected: R14's scheduler (it decided for the
coordinator); a coordinator-side poll of `list_queue` (FR-062); a per-slot reservation for a told
coordinator (a slot held for an agent that may not act).

### R19. Deviation from the backlog plan's decisions 1 and 3

Backlog plan decision 1 binds a worker to one task in one worktree and decision 3 the session to that
worktree (and M1b one session per worktree). D12 and the 13:22 choice make a worker one task in one
workspace of one project's repositories. The one-repository case is identical to the built one (the
workspace is the worktree), so no built behaviour changes; the multi-repository case is new code in
`start_flow.rs` and `workspace_root.rs`. Recorded in plan.md *Deviations* and Complexity Tracking.
