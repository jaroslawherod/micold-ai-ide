# Research: mapped MCP upstreams in every session (#2630)

## R1. What already reaches an app-started session (finding that reshapes the spec)

- **Decision**: Reuse the **location task**. An app-started session already gets the project's
  upstream credentials through its location's task: `InProcess::create_session` calls
  `hold_location(.., Hold::Begin)` (`crates/micold-daemon/src/orchestrator/directory.rs`), which
  adds `with_upstreams` to the location order since #2175 M17; the daemon holds them in
  `UpstreamHoldings` keyed by `TaskId::for_location`, and `with_relay_servers`
  (`crates/micold-daemon/src/state.rs`) writes them into the binding through `task_at(cwd)`. Test:
  `crates/micold-daemon/tests/orchestrator/ws_session_token.rs`
  `a_session_holds_its_projects_upstream_credentials_with_its_location_task`. An agent's MCP
  `create_session` shares its caller's location task (`share_location_task`, BUG-2222).
- **The real gaps** behind the report:
  - **G1** `RequestBody::MapProjectUpstreams` (`orchestrator/ws.rs`) never calls
    `project_changed`: a mapping added, changed or removed never reaches a booked location task
    (`UpdateProject` does, #2614).
  - **G2** A location whose project mapped nothing (and no token, git author or tracker) at create
    gets no order (`hold_location` returns `None`), so it has no task; nothing later gives it one
    while the session runs.
  - **G3** The web client API has no restart request: `ClientMsg::SessionRestart` exists on the
    daemon wire only, and it is a no-op for a live session (`State::start_session` is idempotent).
    Even with G1 fixed, the AI CLI loads MCP servers only at start.
  - **G4** `SkipReason` (`crates/micold-core/src/mcp/binding.rs`) is only logged
    (`tool_server_launch_for`, `with_relay_servers`).
  - **G5** Starts that pass through no location order: an agent's MCP `create_session` from a
    work-order session (`share_held_task` shares location tasks only) or from a location without a
    task (G2); run groups (`runs.rs`, `ops::create_session_with_prompt`), review sends
    (`state.rs`) and worktree-definition starts (`ops.rs`). Resolved in R7.
- **Spec impact**: the spec's Background ("a session the user starts from the app has no work-order
  task") and its per-session token (FR-002) rest on a premise the code disproves. App-started
  sessions are location-task sessions, which the spec itself says keep sharing per-task tokens
  (FR-005, edge case "Two app-started sessions"). The plan amends FR-002, FR-012, the Background
  and the *Session upstream holding* entity to the location task (ledger D5).
- **Alternatives rejected**:
  - *Per-session holdings fetched by the daemon* (a new daemon → orchestrator request at start):
    a new protocol message, a start that depends on the orchestrator (against FR-013), and a second
    audit, lease and update path beside the location task's.
  - *Per-session `TaskId`s minted by the orchestrator beside the location task*: a session in a
    location with a task would hold two tokens per upstream (FR-005 forbids two entries) and every
    change would be told twice.

## R2. A mapping change reaches running locations

- **Decision**: `map` (`orchestrator/upstreams.rs`) returns whether the set changed (it already
  compares `before` with `sorted` for the audit); on a change, `ws.rs` calls
  `self.directory.project_changed(&project)`. `rehold_project` sends each booked location task its
  order again with `Hold::Change`; the daemon's `UpstreamHoldings::hold` keeps the token of an
  upstream still mapped, mints one for a new upstream and drops the unmapped one, so its token is
  refused on the next call (FR-006, FR-009). A replaced value and a removal already reach holders
  (`tell_upstream_holders`).
- **Alternatives rejected**: `UpstreamRevoke` per removed name only (adds nothing for a new
  mapping); re-reading the mapping on each relayed call on the daemon (needs a daemon →
  orchestrator call per tool call).

## R3. Restart with refresh

- **Decision**: a new client API request `restart_session { daemon, session }`, answered `ok`
  ([contracts/client-api.md](contracts/client-api.md)). `InProcess::restart_session`: find the
  session; `hold_location` for its location with `Hold::Change` when the task book lists the
  location's task, else `Hold::Begin` (G2: a task begins now if the project maps something);
  then on the same conversation `SessionStop` (if live) and `SessionRestart {
  allow_additional_session: true }`, then a `Ping`/`Pong` as `dismiss_oom` does. The daemon's
  session gate runs the stop before the start (`State::start_session` doc), and `SessionRestart`
  is a non-respawn start: `tool_server_binding(respawn = false)` binds afresh (FR-008), re-sources
  the environment include, and `LaunchMode::Resume` resumes the conversation. The crash respawn
  (`respawn = true`) is untouched.
- **UI**: a *Restart and refresh configuration* item in the session's `OverflowMenu`
  (`apps/client/src/features/session/SessionContent.tsx`), next to *End session*, no confirm
  dialog (non-destructive, the conversation is kept).
- **Alternatives rejected**: reusing `prompt`'s resume (only for a session not hosted; does not
  stop a live one); a second "restart without refresh" control (the spec has one restart, D2);
  making the daemon ask the orchestrator for a fresh order on `SessionRestart` (daemon → orchestrator
  request, R1).

## R4. The skip notice

- **Decision**: a live-only `binding_notice: Option<BindingNotice>` on the daemon's
  `SessionSummary` (`crates/micold-core/src/protocol/messages.rs`, beside `env_received`, which is
  the same kind of live field) and on the client API session (`client_api/messages.rs`, beside
  `env_received` and `start_failure`), mapped in `orchestrator/directory.rs` where those are.
  `BindingNotice` is a serde enum built from `SkipReason`
  ([data-model.md](data-model.md)). The daemon keeps it in memory per session
  (`State` map like `env_received`), set by `tool_server_launch_for` on every start (a fully bound
  start sets `None`, FR-010), `RelayUnavailable` included as a partial skip, and dropped with the
  session. Not persisted: it describes the current run and is replaced at the next start.
  Protocol version bump 113 → 114.
- **UI**: one line under the session header, as `session-env-received` is, through i18n keys per
  kind (`session.bindingNotice.<kind>`, en and pl), with names or the file as parameters.
- **Alternatives rejected**: a durable record field like `lost_to_oom` (the notice is about the
  current run; a durable copy would outlive its start); sending the `Display` text (not
  translatable, Principle V i18n).

## R5. Delete

- **Decision**: nothing new in the code path. `EndSession` archives the session;
  `revoke_tool_credentials` revokes the tool-server credential and removes `<data_dir>/mcp/<id>.json`
  (`McpServer::revoke`), and `end_vacant_locations` ends the location task when its last session
  goes, which drops its `UpstreamHoldings` (tokens refused). The skip notice map entry is removed
  with `env_received`'s. Tests pin FR-012 and SC-005.

## R6. Lease lapse (FR-014)

- **Decision**: already met by the location task: `UpstreamHoldings` answers "the lease of the
  upstream credential {name} ran out: the daemon lost its orchestrator" past `lease_until`, and
  `renew` restores it on the next orchestrator message. Covered by a test on a location task
  (SC-006); no change.

## R7. Sessions started without a location order (G5, ledger D6)

- **Decision**: no automatic binding at start for them in this feature. FR-001 covers app creates,
  work orders and agent sessions that share a location task; the rest get the project's upstreams
  by *Restart and refresh configuration*, whose `restart_session` begins the location task (R3)
  before restarting. The spec lists them in an edge case and *Out of scope*; a follow-up issue
  tracks the automatic path.
- **Alternatives rejected**:
  - *Share any task held at `from`, work-order tasks included*: BUG-2222 limits sharing to location
    tasks on purpose (a work order's token is that order's, and its end must not strand a child).
  - *The orchestrator orders the location when a catalog update shows a session at an untasked
    location*: the CLI has already loaded its MCP servers, so it still needs a restart, and the
    daemon would need a new "restart to load" notice; worth its own issue.
  - *The daemon asks the orchestrator at start*: a daemon → orchestrator call per start (R1, FR-013).
- **Superseded by #2679**: the orchestrator sends each daemon its projects' mapped upstreams ahead
  (a `WorkOrderKind::Upstreams` work order: on link connect, placement and mapping change), and at a start in
  a location with no task the daemon opens the holding under that location's task id. Rejected then:
  a standing per-project holding (its tokens would outlive the sessions, SC-005); ordering every
  location (a new worktree would race; vacant tasks end).

## R8. Audit actor of a location hand-over

- **Decision**: `orchestrator`, as `grants_for` records for every location order today; the spec
  assumption is amended to it.
- **Alternatives rejected**: the user who started the session: the location order is shared by all
  sessions of the location and is re-sent on a mapping change (R2), when no user is acting; naming
  the first user would misattribute later hand-overs.
