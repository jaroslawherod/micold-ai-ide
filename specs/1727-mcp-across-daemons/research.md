# Research: MCP tools across daemons

Each decision: what, why, rejected alternatives. Paths were checked in the tree on 2026-12-08.

## R1. How a daemon's tool call reaches another daemon

**Decision**: control frames on the caller daemon's existing orchestrator link. The daemon sends
`ClientMsg::PeerCall { req, .. }`; the orchestrator answers `DaemonMsg::PeerAnswer { req, .. }` on
the same link. To reach a target the orchestrator opens a conversation on the target's link exactly
as `orchestrator/list.rs` does (a conn of its own, `Hello`, then the message) and sends
`ClientMsg::PeerServe`.

**Why**: the link is already authenticated (mTLS or local socket) and carries the daemon's identity,
so the orchestrator never trusts a caller-supplied daemon id. `link.rs::inbound` already receives
daemon control frames; a known `ClientMsg` variant it does not act on is `Handled`. An unknown
variant is `Invalid` and ends the link, so the daemon sends `PeerCall` only after the orchestrator's
`LinkVerdict::Accepted { capabilities }` lists `mcp-peer/1` (R8).
No new transport (spec Assumptions).

**Rejected**:
- The tool server as a client of the orchestrator endpoint (as the app is, #1726): needs the
  orchestrator's client authentication and a reachable orchestrator address inside a container or
  pod; the link already exists and is the daemon's own credential.
- Daemon to daemon connections: breaks the orchestrator-as-router decision (`specs/orchestrator/spec.md`
  clarification 2026-11-05) and NAT/pod reachability.
- Extending `OrchList` for lists only: covers reads but not acts, and would need a second mechanism.

## R2. Where the decision, the confirmation and the effect run

**Decision**: policy (`policy::decide`, caller daemon's `CrossSessionAccess`) and confirmation run on
the **caller's daemon**; the effect runs on the **target's daemon**. A confirmable act is two-phase:
`Prepare` (target validates scope, hidden, state conflicts and no-ops, and returns the labels and
loss summary; changes nothing), confirmation, `Commit` (target revalidates, then acts).

**Why**: FR-010 and US2 scenario 3 say the caller's daemon's setting governs. The user is looking at
the caller's agent, and the windows connected to the caller's daemon are the ones that show its
prompts today (`confirm.rs` registry lives in `DaemonState`; the app reaches every daemon through the
orchestrator, #1726). `Prepare` before the prompt preserves the contract order in the `tools.rs`
header: a refused, conflicting or no-op request never prompts. The 60 s bound counts from the
request.

**Rejected**:
- Confirmation on the target daemon: its windows are not necessarily the ones the user watches, and
  the target's setting would govern, contradicting FR-010.
- Single-phase act with the target prompting: the same, and a prompt could outlive the caller.
- Confirming first, then validating: a refused request would show a prompt (violates the existing
  order of checks).

## R3. The text form of a daemon-qualified ref

**Decision**: `<daemon>:<local ref>` for sessions and worktrees (`build-box:5f3c...`,
`build-box:feat-x`). A daemon id is `[a-z0-9][a-z0-9._-]*` (routed-envelope contract §1) so it never
contains `:`; the ref splits at the first `:` when the prefix is a valid daemon id. A ref with no
valid prefix is a local ref (an older agent, FR edge case). Worktree `dir_name`s derive from branch
names, which git forbids from containing `:`.

**Why**: one string the agent passes back unchanged (FR-002); the tools' JSON schemas keep `ref`
strings. A session UUID has no `:`.

**Rejected**: a separate `daemon` argument on every tool (changes every schema, breaks "pass back
unchanged"); `daemon/ref` (a `/` can appear in a path-like worktree ref); a JSON object ref.

## R4. When rows are qualified

**Decision**: when the daemon has a live orchestrator link (a `PeerGateway` is installed), every row
the tools return carries `daemon` and a qualified `ref`, even if the project has one daemon. With no
gateway, rows are exactly today's.

**Why**: SC-006 and FR-009 require today's answers for an agent with no other daemon; the existing
suites run without an orchestrator, so they stay unchanged. With a link, a stable shape matters more
than special-casing the daemon count. Unqualified refs always resolve locally.

**Rejected**: qualifying only when more than one daemon answered (the shape of an answer would
change when a daemon goes offline, which is exactly when an agent re-reads it).

## R5. Reusing the tool code on the target

**Decision**: refactor, then share. Today each `tools.rs` act resolves a `Caller` from a local
`SessionId` (`resolve_caller`, `scope_of`), applies `state.cross_session_access()` and calls
`ask_user` inline (`session_lifecycle`, `send_session_input`). The first task splits each into a
**validate** half (resolve target, scope, state conflict, no-op, labels, loss summary) and an
**effect** half; the local path runs validate, policy, confirm, effect as before (existing tests
unchanged); `peer_serve` runs validate for `Prepare` and effect for `Commit`, with **no policy and
no confirmation on the target** (the caller's daemon decided; so the target's own cross-session
setting never applies to a remote caller, FR-010). A `Requester` enum (`Local(Caller)` /
`Remote { daemon }`) replaces the bare `SessionId` in the shared halves; a remote requester has no
session, `is_caller` is false, a qualified ref is never self-targeted (`policy::is_self_targeted`
matches by `dir_name`; table test added), and the scope is the target's project with the caller's
`identity`, unrestricted inside it (decision below).

**Why**: one implementation of every tool, so FR-006 ("same checks") holds by construction.

**Rejected**: re-implementing reads in the peer module (duplication, drift); applying the caller's
neighbourhood across daemons (the neighbourhood is a per-daemon worktree-parent view, #1945, and has
no meaning for a worktree that does not exist there).

**Decision on the neighbourhood (#1945)**: cross-daemon rows are not narrowed. FR-004 defines the
scope as the project; the neighbourhood is a per-daemon worktree-parent view relative to the
caller's own worktree, which does not exist on the target. Rejected: narrowing by the caller's
neighbourhood names (a worktree of that name on another daemon is a different worktree), and
rejecting all remote sessions outside the caller's worktree family (defeats "resume every
session").

## R6. Project match and the opt-out

**Decision**: the caller's daemon sends the `identity` of its project (`ProjectSnapshot.identity`,
#1723). The orchestrator picks the daemons whose catalogue has a project with that identity, and the
target re-checks it against its own catalogue. The opt-out is a per-daemon boolean:
`[mcp] hide_from_other_daemons`. The target answers `Hidden` to any peer call while it is on; the
orchestrator turns `Hidden` into the same `not_found` as a missing target and omits the daemon from
list notes. The orchestrator also holds the last announced value (`hidden_from_peers`, persisted in
the registry) so a hidden daemon that is offline is never named (spec Assumptions; US3 scenario 4).
A daemon without capability `mcp-peer/1` (not updated) is named as "needs update".

**Why**: authority sits on the target (it knows its own current setting), with the orchestrator's
copy only to keep an offline daemon unnamed. The identity is derived by the daemon, never the
orchestrator (1723 contract §4).

**Rejected**: project by path (differs per daemon); the orchestrator alone enforcing the opt-out
(stale after a config change); a registry-only opt-out (a daemon cannot opt out without the link).

**Config change**: a changed `[mcp]` value ends the link and redials so the announcement is current
(the daemon already redials on link loss; `orchestrator_link/mod.rs`). Between the change and the
redial the target's own `Hidden` answer is already authoritative.

## R7. Failure reporting

**Decision**: `PeerAnswer` lists carry `unreachable: Vec<MissingDaemon>` (the existing type:
`offline`, `needs-update`, `timeout`, `error: ..`). An act on a non-hidden unreachable daemon fails
`service_error` naming the daemon as unreachable; a link cut after `Commit` was sent answers
`service_error` "outcome unknown" naming the daemon. A hidden daemon is `not_found` online or offline. Concurrent callers are serialised by the
owning daemon's existing per-session handling (spec edge case); no new lock.

**Why**: SC-002 (never silently missing) and the spec edge cases; reuses `MissingDaemon`,
`MissingReason` and `merge_lists`.

## R8. Orchestrator knows no peer capability

**Decision**: the orchestrator's capabilities travel in `LinkVerdict::Accepted { capabilities:
ORCHESTRATOR_CAPABILITIES }` (`work_order.rs`); `mcp-peer/1` is added there. `orchestrator_link` installs
the `PeerGateway` only when the verdict lists it, so an older orchestrator is never sent a `PeerCall`
(an unknown `ClientMsg` variant would end its link, R1). Without it the tools run local-only (FR-009).
A test pairs an older orchestrator (capability absent) with a newer daemon and asserts the link
stays up and local tools work.

**Why**: an older orchestrator must neither hang nor drop the link.

## R9. Alternatives for the setting's home

**Decision**: `[mcp]` table in the daemon configuration (FR-008 "settable per daemon in its
configuration"), not in the app settings (`settings.rs`), because the user's settings file is
per-user and the opt-out is per daemon, set where a container daemon is provisioned.

**Rejected**: `[orchestrator_link]` (the setting also governs a daemon that is reached by agents
through a link another daemon holds; it is about tools, not the link).
