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
facts: health, load, repos). Eligible = healthy, current version, project reachable (any daemon may
clone a project, `plan.md` M18), start-gate headroom; then least loaded, ties by id for
determinism. The flow in `crates/micold-daemon/src/orchestrator/ops.rs`-style module `start_flow.rs`
(new): reserve (120 s: a `placement_reservations` row, data-model.md; a restart deletes every row, so it releases them), create worktree, start,
confirm, release and retry on the next candidate; no candidate is `no_capacity`. A coordinator's
own start without a dedicated pod uses it too: `StartCoordinatorSession.daemon` becomes optional and
absent means "choose" (needed because the local stack has no `crd` backend, so a created coordinator
today stays `not_started` until a user names a daemon, `StartCoordinatorSession`, FR-017 of 2460).
Rejected: affinity and capacity weights beyond load (M18's later work); client-side choice (names
daemons to the user).

### R6. Where the new records live

Two migrations: `0021_units_session_reservations.sql` (M2: `units.session_id`, `placement_reservations`) and `0022_coordinator_messages.sql` (M3) in `crates/micold-daemon/migrations/{sqlite,postgres}`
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
