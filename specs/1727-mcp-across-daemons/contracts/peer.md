# Contract: peer calls (MCP tools across daemons)

Feature 1727 (issue #1727, epic #1722). Covers orchestrator FR-008 and FR-009. Extends
`specs/orchestrator/contracts/client-routing.md` (links, conversations). Protocol version 110
(`micold-core/src/protocol/version.rs`; `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97: every message
below is new or an optional field, and a daemon without capability `mcp-peer/1` is simply not asked).
Source of truth in code: `crates/micold-core/src/mcp/peer.rs` and `protocol/messages.rs`.

## 1. Frames

| Direction | Message | Carried on |
|---|---|---|
| caller daemon to orchestrator | `ClientMsg::PeerCall { req, identity, call }` | the caller's link, Control frame |
| orchestrator to caller daemon | `DaemonMsg::PeerAnswer { req, result }` | same |
| orchestrator to target daemon | `ClientMsg::PeerServe { req, caller_daemon, identity, call }` | a conversation the orchestrator opens on the target's link (`Hello`, then this) |
| target daemon to orchestrator | `DaemonMsg::PeerServed { req, result }` or `PeerHidden { req }` | same conversation |

One request, one answer; the orchestrator ends the target conversation after the answer or its
deadline. `req` is unique per link. `caller_daemon` is set by the orchestrator from the verified link
identity; the target treats it as advisory (audit only), since a client of the target could send
`PeerServe` itself, and such a client already has the daemon's full client power. A `PeerCall` on a link whose daemon did not announce `mcp-peer/1` is ignored.

```json peer-example call
{"PeerCall":{"req":4,"identity":"remote:github.com/o/r","call":{"List":{"kind":"sessions"}}}}
```

## 2. Operations (`call`)

`List`, `Read`, `Prepare`, `Commit`, `Start`: fields in data-model E1. An `identity` the caller's
daemon does not hold for the project of the calling session is never sent; the daemon derives it from
its catalogue.

## 3. Orchestrator behaviour

1. Candidate daemons = registered daemons whose stored `project_identities` (announced, and
   refreshed from each catalogue the orchestrator reads) hold `identity`, minus the caller's own
   daemon (served locally). This is what lets an offline daemon be named (FR-003).
2. A candidate with `hidden_from_peers` (announced) is dropped, online or offline, and never named.
3. An offline or needs-update candidate is named in `unreachable` without being asked
   (`offline`, `needs-update`; a daemon without the capability is `needs-update`).
4. The others are asked in parallel, each under `LIST_DEADLINE` (2 s) for `List` and `Read`, 5 s
   for `Prepare` and 15 s for `Commit` and `Start`. On expiry `Prepare` answers `service_error`
   (`daemon <id> unreachable: timeout`); `Commit` and `Start` answer `service_error` `daemon <id>:
   outcome unknown`. `link.rs::inbound` returns `Inbound::Peer`, and `steady` spawns a task that
   answers through a clone of the link's outbound sender, so a fan-out never blocks reads, acks,
   pings or routed frames of that link (unlike `Renew`, which is short). A `PeerHidden` answer is dropped as in 2.
5. `List` rows are merged with `merge_lists`; `Read`, `Prepare`, `Commit`, `Start` go to the one
   daemon in `PeerTarget`. A target daemon not among the candidates, hidden, or in another project is
   `not_found` with the message of a missing session.

## 4. Target behaviour

The target daemon, for every `PeerServe`: (1) answers `PeerHidden` while its `[mcp]
hide_from_other_daemons` is on, before reading the call; (2) checks that its own catalogue has a
project with `identity`, else `not_found`; (3) runs the same tool function a local call runs with a
remote `Caller` (research R5); (4) audits a mutating call with the tool's audit line
(`target: "micold::mcp"`), adding the caller daemon, never the input text.

## 5. Caller behaviour per tool

| Tool | Cross-daemon behaviour |
|---|---|
| `list_sessions`, `list_worktrees` | local rows plus `List` rows; `daemon` on every row; `unreachable` array of `{daemon, reason}` in the answer (present, possibly empty, when a gateway exists) |
| `get_session`, `read_session_output` | qualified ref: `Read`; reading and typing rights per the caller daemon's setting (`Off` refuses before any call) |
| `send_session_input` | policy; `Prepare`; confirm if the setting is "Confirm each send"; `Commit` |
| `stop_session`, `interrupt_session`, `delete_session`, `delete_worktree` | `Prepare`; confirm when the local action confirms (same rule table); `Commit` |
| `start_session` | qualified worktree ref: `Start`; answer carries the qualified session ref |
| `list_resumable_sessions` | `PeerOp::ListResumable`, merged and qualified like `list_sessions` |
| `rename_worktree` | qualified ref: caller policy (deny only, no confirm); `Commit` of act `RenameWorktree` |
| `create_worktree`, `list_branches`, `whoami`, `neighbourhood`, `send_parent_input`, `report_review_comment`, `permission_prompt` | local only (out of scope or about the caller's own session) |

A ref without a valid daemon prefix is local. A prefix equal to the caller's own daemon id is local.
Row shape: `{"daemon": "<id>", "ref": "<id>:<local ref>", ...today's fields}` when a gateway exists;
exactly today's fields otherwise (research R4).

## 6. Confirmation

The prompt is opened on the caller's daemon with `target_daemon` set (data-model E4); labels come
from `Prepared`. Timeout (60 s), refusal and abandoned outcomes are the existing ones
(`confirm.rs`); nothing is sent to the target before the user agrees, and `Commit` follows only an
agreement.

## 7. Errors

`not_found` (identical text for missing, other project, hidden, unknown daemon), `service_error`
(`daemon <id> unreachable: <reason>`, `daemon <id>: outcome unknown`), the target's own
`conflict`/`invalid_input`/`refused_by_policy`, and `needs_confirmation`/`refused_by_policy` from the
caller's policy exactly as today.
