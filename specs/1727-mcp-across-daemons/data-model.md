# Data model: MCP tools across daemons

Names are proposals; code names are fixed in the tasks stage. All new serde types are in
`micold-core` and follow the existing `req` correlation (`message_req`, routing.rs).

## E1. `PeerCall` (caller daemon to orchestrator)

`ClientMsg::PeerCall { req: u64, identity: ProjectIdentity, call: PeerOp }`. The caller daemon id is
taken from the link, never from the message.

`PeerOp`:

| Variant | Fields | Meaning |
|---|---|---|
| `List` | `kind: Sessions \| Worktrees` | rows of every daemon of the project |
| `Read` | `target: PeerTarget`, `op: ReadOp` | `get_session`, `read_session_output { lines }` |
| `Prepare` | `target`, `act: ActOp` | validate an act; change nothing |
| `Commit` | `target`, `act: ActOp`, `prepared: u64` | run a prepared act |
| `ListResumable` | - | resumable sessions of every daemon of the project |
| `Start` | `worktree: PeerTarget`, `session: StartSession` | `start_session` on the target's worktree (FR-011) |

`PeerTarget { daemon: WireDaemonId, local_ref: String }`. `ActOp`: `RenameWorktree { name }` (no `Prepare`), `SendInput { text }`,
`StopSession`, `InterruptSession`, `DeleteSession`, `DeleteWorktree { stop_sessions, delete_branch }`.
`text` has the redacting `Debug` of `NonEmptyText` and is never logged (FR-018 of 034).

## E2. `PeerAnswer` (orchestrator to caller daemon)

`DaemonMsg::PeerAnswer { req, result: Result<PeerReply, PeerError> }`.

`PeerReply`: `Rows { rows: ListRows, unreachable: Vec<MissingDaemon> }`, `Value(serde_json::Value)`
(one read row or output), `Prepared { id: u64, target_label: String, loss: Option<LossSummary>,
noop: bool }`, `Done(serde_json::Value)`.

`PeerError { category: ErrorCategory, message: String, daemon: Option<WireDaemonId> }`, using the
existing categories of `mcp/errors.rs` (no new one, so the contract catalogue is unchanged):
`not_found` (missing, other project, hidden, unknown daemon: one message), `service_error` for an
unreachable daemon (message starts `daemon <id> unreachable: <reason>`) and for a cut request
(`daemon <id>: outcome unknown`), plus the target's own `conflict`, `invalid_input` and
`refused_by_policy` passed through.

## E3. `PeerServe` (orchestrator to target daemon)

`ClientMsg::PeerServe { req, caller_daemon: WireDaemonId, identity: ProjectIdentity, call: PeerOp }`
on a conversation the orchestrator opened. Answers `DaemonMsg::PeerServed { req, result }` (same
`PeerReply`/`PeerError`) or `Hidden` (E5). `caller_daemon` is stamped by the orchestrator from the
caller's link identity, so a caller cannot choose it.

## E4. Confirmation naming the daemon

`ConfirmRequest.target_daemon: Option<String>` (`mcp/confirm.rs`) and
`DaemonMsg::ConfirmationRequested.target_daemon: Option<String>` (`#[serde(default)]`; `None` for a
target on the caller's own daemon, so every existing prompt and test is unchanged). `ConfirmTarget`
gains `Remote { daemon, session_or_worktree }` so the registry's "target went away" withdrawal does
not treat a remote target as a local one (it is withdrawn only by answer, deadline, caller gone or
hangup).

## E5. `Hidden`

Not a stored entity: the target's reply while `[mcp] hide_from_other_daemons` is on. The orchestrator
maps it to `not_found` for an act or read and to "not in the rows, no note" for a list.

## E6. Setting and announcement

- `daemon_config::Mcp { hide_from_other_daemons: bool }` (`[mcp]`, default `false`, `deny_unknown_fields`
  like the other tables); `ResolvedConfig` exposes it; validation: none beyond the type.
- `LinkAnnouncement.hidden_from_peers: bool` and `project_identities: Vec<ProjectIdentity>`
  (`#[serde(default)]`; absent means `false` / empty). `DaemonRecord` (`record.rs`) keeps the last
  values and the orchestrator refreshes `project_identities` from every `Welcome` catalogue it reads
  (`list.rs`); a core test names an offline daemon by its stored identities. `mcp-peer/1` is added to the daemon's
  `CAPABILITIES` (`orchestrator_link/mod.rs`) and to `ORCHESTRATOR_CAPABILITIES` (`work_order.rs`).

## E7. `PeerGateway` (caller daemon, in `DaemonState`)

`Option<Arc<dyn PeerGateway>>`: `async fn call(&self, identity, PeerOp) -> Result<PeerReply, PeerError>`.
`None` when the daemon has no orchestrator link or its orchestrator lacks `mcp-peer/1` (FR-009). The
link task sets and clears it with the link state. A trait object keeps the tool code testable with a
fake gateway in unit tests.

## State and validation rules

- A `Prepared.id` is valid for one `Commit` from the same caller daemon for 90 s (the 60 s prompt plus
  a margin); `Commit` revalidates scope and state and may still fail `conflict`.
- A `PeerOp` target with `daemon` equal to the caller's own daemon is served locally, never relayed.
- A target whose daemon is not among the project's daemons, or whose project identity differs, is
  `not_found` (FR-004).
