---

description: "Task list for MCP tools across daemons (#1727)"
---

# Tasks: MCP tools across daemons

**Input**: `specs/1727-mcp-across-daemons/` (plan.md, spec.md, research.md R1-R9, data-model.md E1-E7, contracts/peer.md)

**Tests**: Test-first (Constitution I): every code task is preceded by a failing test task; run the new test and see it fail for the right reason before the code task.

**Documentation**: each story's user-guide task is in the milestone that ships its behaviour (Constitution VII; `scripts/check-user-guide-updated.sh`).

**Platform**: Linux daemons and orchestrator; Rust only, no UI (Constitution V, VI).

## Format: `[ID] [P?] [Story] Description`

Paths: core `crates/micold-core/src/`, daemon `crates/micold-daemon/src/`, integration tests `crates/micold-daemon/tests/mcp_peer/` (new binary `mcp_peer`, wired in `crates/micold-daemon/Cargo.toml` like `orchestrator_route`; `every_test_file_is_wired` checks it).

## Phase 1: Setup

- [ ] T001 Refactor `crates/micold-daemon/src/mcp/tools.rs` (research R5): add a `Requester` enum (`Local(Caller)` / `Remote { daemon }`) and thread it through the read paths (`list_sessions`, `get_session`, `read_session_output` scope resolution, `resolve_caller`, `scope_of`) so a remote requester has no session and the target's project of the caller's identity as scope. The act halves are split in T038 (M4). Behaviour unchanged: `cargo test -p micold-daemon --test mcp --test mcp_cross_session` green before and after (record the counts).
- [ ] T002 [P] Create the integration binary `crates/micold-daemon/tests/mcp_peer/main.rs` (+ `[[test]] name = "mcp_peer"` in `crates/micold-daemon/Cargo.toml`) with a support module that starts a real orchestrator and two linked daemons serving one project identity, reusing `tests/support/linked_daemon.rs` and `tests/orchestrator_route/main.rs`; one smoke test that both daemons link. Declare every module up front (`relay`, `serve`, `gateway`, `reads`, `hidden`, `worktrees`, `input`, `lifecycle`) so later [P] test tasks edit only their own file.

## Phase 2: Foundational (blocks every story)

- [ ] T003 [P] Core tests, red, in `crates/micold-core/src/mcp/peer.rs` (`#[cfg(test)]`): table tests for `qualify_ref`/`split_ref` (valid prefix, no prefix, own-daemon prefix, `:` in no ref), `in_scope` (identity equality), `qualify_rows` (gateway present vs absent, research R4), reason texts (`offline`, `needs-update`, `timeout`).
- [ ] T004 Core `crates/micold-core/src/mcp/peer.rs` (+ `mcp/mod.rs`): `PeerOp` (all variants of data-model E1: List, Read, Prepare, Commit, ListResumable, Start), `PeerTarget`, `ActOp`, `PeerReply`, `PeerError`, ref text form, scope rule, row shaping; `text` fields redact in `Debug`. Makes T003 green.
- [ ] T005 [P] Core tests, red: serde round trip of `ClientMsg::PeerCall`/`PeerServe`, `DaemonMsg::PeerAnswer`/`PeerServed`/`PeerHidden`; `ConfirmationRequested` without `target_daemon` deserialises to `None`; `PROTOCOL_VERSION` is 110 and `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97; `mcp-peer/1` in `ORCHESTRATOR_CAPABILITIES` (`crates/micold-core/src/protocol/messages.rs`, `protocol/version.rs`, `work_order.rs` tests).
- [ ] T006 Wire: add the messages and the optional `target_daemon` to `crates/micold-core/src/protocol/messages.rs`, bump `protocol/version.rs`, add `mcp-peer/1` to `ORCHESTRATOR_CAPABILITIES` (`work_order.rs`) and the daemon `CAPABILITIES` (`crates/micold-daemon/src/orchestrator_link/mod.rs`); regenerate any generated client types the repo tracks. Makes T005 green.
- [ ] T007 [P] Core tests, red: `LinkAnnouncement.project_identities` (default empty), `DaemonRecord` keeps them across offline and restart, `registry` refreshes them from a `Welcome` catalogue; an offline daemon is found by its stored identities (`crates/micold-core/src/orchestrator/{announce,record,registry}.rs`).
- [ ] T008 Implement `project_identities` in `orchestrator/announce.rs`, `record.rs`, `registry.rs`; refresh from each catalogue read in `crates/micold-daemon/src/orchestrator/list.rs`; the daemon announces its identities from its catalogue (`orchestrator_link/mod.rs`). Makes T007 green.
- [ ] T009 [P] Integration tests, red, `tests/mcp_peer/relay.rs`: the orchestrator resolves candidate daemons by identity minus the caller's own; an offline and a needs-update (no capability) daemon are named in `unreachable`; a daemon of another project is not asked; a hidden daemon that is also offline, needs-update or timing out is never named (hidden wins over every unreachable reason); a deadline expiry names `timeout`; the caller's daemon id comes from the link, not the message.
- [ ] T010 Orchestrator relay `crates/micold-daemon/src/orchestrator/peer.rs` (+ `link.rs::inbound` returns `Inbound::Peer`, `steady` spawns a task that answers through a clone of the outbound sender; wiring in `hub.rs`): resolve, fan out in parallel under the deadlines of contract §3.4, merge with `merge_lists`, answer `PeerAnswer`. A `PeerCall` on a link without `mcp-peer/1` is ignored. Makes T009 green for `List` and `Read`.
- [ ] T011 [P] Tests, red: target serving for reads (`crates/micold-daemon/src/mcp/peer_serve.rs` unit tests + `tests/mcp_peer/serve.rs`): identity not in the target's catalogue is `not_found`; a read runs the same tool function with `Requester::Remote`, scope = the target's project of that identity.
- [ ] T012 Target side `crates/micold-daemon/src/mcp/peer_serve.rs`: handle `PeerServe` on an orchestrator conversation (hook into the daemon's client-message dispatch), project re-check, `List` and `Read` through the T001 halves with a remote requester; answer `PeerServed`. Makes T011 green.
- [ ] T013 [P] Tests, red, `tests/mcp_peer/gateway.rs`: the gateway is installed only when the verdict lists `mcp-peer/1`; an older orchestrator (capability absent) paired with a newer daemon keeps the link up and local tools work (R8); no orchestrator: tools answer exactly as today, unqualified rows (FR-009).
- [ ] T014 Caller side `crates/micold-daemon/src/mcp/peer.rs`: `PeerGateway` trait (E7), `Option<Arc<dyn PeerGateway>>` in `DaemonState` (`state.rs`), request/answer correlation in `orchestrator_link/mod.rs`, installed and cleared with the link state. Makes T013 green.

## Phase 3: User Story 1 + User Story 4 — list and read across daemons, scope stays the project (P1) 🎯 MVP

**Independent Test**: from a host session, `list_sessions` returns the sessions of host and container daemon, each naming its daemon; `read_session_output` on a `box:` ref returns output; another project's sessions are `not_found`.

- [ ] T015 [P] [US1] [US4] Tests, red, `tests/mcp_peer/reads.rs` plus fake-gateway unit tests in `crates/micold-daemon/src/mcp/tools.rs`: US1 s1 (merged rows, `daemon` and qualified `ref`, passed back unchanged), s2 (offline daemon named in `unreachable`, array present when a gateway exists), s3 (`get_session`, `read_session_output` on a qualified ref); unqualified ref resolves locally; own-daemon prefix is local; US4 s1-2 (a session of another project on another daemon is `not_found`; lists hold only the caller's project; a ref naming an unknown daemon is `not_found`); `Off` refuses before any call (FR-010).
- [ ] T016 [US1] [US4] `tools.rs`: `list_sessions`, `get_session`, `read_session_output` route qualified refs and merge `List` rows through the gateway, qualify rows (R4), add `unreachable`; reads follow the caller daemon's `CrossSessionAccess` through the unchanged `policy::decide`. Makes T015 green.
- [ ] T017 [US1] Run the unchanged suites (`mcp`, `mcp_cross_session`, `mcp_read_latency`) and record that they pass without edits (SC-006).
- [ ] T018 [US1] User guide `docs/user-guide/agent-tools.md`: sessions of every daemon of the project, qualified refs, the `unreachable` note, no orchestrator behaviour.

## Phase 4: User Story 3 — a daemon hides its sessions from other daemons' agents (P2)

**Independent Test**: with `[mcp] hide_from_other_daemons = true` on the container daemon, `list_sessions` from the host omits it and `send_session_input`/`read_session_output` to a `box:` ref return the `not_found` of a missing session.

- [ ] T019 [P] [US3] Core tests, red: `daemon_config::Mcp` parses `[mcp] hide_from_other_daemons`, default `false`, `deny_unknown_fields`; `ResolvedConfig` exposes it; `LinkAnnouncement.hidden_from_peers` defaults `false`; `DaemonRecord` keeps it offline (`crates/micold-core/src/daemon_config/tests.rs`, `orchestrator/{announce,record,registry}.rs`).
- [ ] T020 [US3] Implement the `[mcp]` table in `daemon_config/mod.rs` and `validate.rs`, and `hidden_from_peers` in `announce.rs`, `record.rs`, `registry.rs`. Makes T019 green.
- [ ] T021 [P] [US3] Integration tests, red, `tests/mcp_peer/hidden.rs`: s1 session rows omitted (worktree rows are proven in T024); s2 read by ref answers text identical to a missing session (act by ref: T029, T034); a hidden daemon that is also offline, needs-update or timing out is never named; s3 the hidden daemon's own agents still see their sessions (FR-008); s4 a hidden daemon that is offline is not named; a config change ends the link and redials so the announcement is current; hidden is `not_found` whatever the caller's cross-session setting (FR-010).
- [ ] T022 [US3] Enforce: `peer_serve.rs` answers `PeerHidden` before reading the call; `orchestrator/peer.rs` drops announced-hidden daemons online and offline, never names them, maps `PeerHidden` to the `not_found` of a missing target; `orchestrator_link/mod.rs` announces the flag and redials on a changed `[mcp]` value. Makes T021 green.
- [ ] T023 [US3] User guide `docs/user-guide/daemon-configuration.md` (the `[mcp]` table) and a hidden-daemon paragraph in `docs/user-guide/agent-tools.md`.

## Phase 5: User Story 1 (scenario 4) — worktrees and resumable sessions across daemons (P1)

- [ ] T024 [P] [US1] Tests, red, `tests/mcp_peer/worktrees.rs`: `list_worktrees` and `list_resumable_sessions` return rows of every daemon of the project naming `daemon`, qualified refs, `unreachable` notes; a hidden daemon contributes no worktree rows and is not named (US3 s1, worktrees; FR-007); `create_worktree` stays local (FR-011).
- [ ] T025 [US1] `PeerOp::List { kind: Worktrees }` and `ListResumable` in `orchestrator/peer.rs` and `peer_serve.rs`; `tools.rs` `list_worktrees`, `list_resumable_sessions` merge and qualify. Makes T024 green.
- [ ] T026 [US1] User guide `docs/user-guide/agent-tools.md`: worktree and resumable lists across daemons.

## Phase 6: User Story 2 (scenarios 1-4) — input to a session of another daemon, with the user's confirmation (P1)

**Independent Test**: `send_session_input` to a `box:` session shows the confirmation in the app naming `box`, and the input arrives only after the user agrees.

- [ ] T027 [P] [US2] Tests, red: `policy::is_self_targeted` never matches a qualified ref by `dir_name` (table, `crates/micold-core/src/mcp/policy.rs`); `ConfirmRequest.target_daemon` and `ConfirmTarget::Remote` (a remote target is not withdrawn as "target went away"; withdrawn by answer, deadline, caller gone, hangup) in `crates/micold-daemon/src/mcp/confirm.rs`; `ConfirmationRequested.target_daemon` is set only for a remote target, and the prompt text the daemon sends contains the target daemon's name (FR-005; the clients render the existing text, so no client task).
- [ ] T028 [US2] Implement T027: `policy.rs`, `confirm.rs`, the daemon's `ConfirmationRequested` construction, putting the daemon name into the prompt text. Makes T027 green.
- [ ] T029 [P] [US2] Integration tests, red, `tests/mcp_peer/input.rs`: s1 prompt names `box`, input arrives only after agreement; s2 decline and timeout send nothing and give today's refusal; s3 caller `Confirm` + target `Auto` and the reverse, the caller's setting decides; s4 `Off` is refused with today's error; a conflicting, no-op or hidden request never prompts (Prepare before the prompt); the 60 s bound counts from the request; `Commit` after the 90 s prepared lifetime or a second `Commit` fails; `Commit` revalidates (`conflict`); a link cut after `Commit` answers "outcome unknown"; a target of another project and a ref naming an unknown daemon are `not_found` and never prompt (US4 s1, acts); a hidden target is `not_found` and never prompts, identical text to a missing session (US3 s2, acts); the target going offline between listing and acting fails at `Prepare` with `daemon <id> unreachable: offline`; no window holding the project refuses with `needs_confirmation`; a mutating peer call is audited with the caller daemon and never the input text.
- [ ] T030 [US2] `peer_serve.rs`: `Prepare` and `Commit` for `SendInput` with the T001 halves and no policy or confirmation on the target; prepared-id store (one `Commit`, same caller daemon, 90 s); audit line (`target: "micold::mcp"`) adding the caller daemon, never the text.
- [ ] T031 [US2] `orchestrator/peer.rs`: relay `Prepare` (5 s) and `Commit` (15 s) to the one target daemon; expiry answers `service_error` per contract §3.4 (`unreachable: timeout` / `outcome unknown`).
- [ ] T032 [US2] Caller two-phase driver in `mcp/peer.rs`: policy, `Prepare`, confirmation (`ask_user` with `target_daemon`, bound counted from the request), `Commit`; `tools.rs::send_session_input` uses it for qualified refs. Makes T029 green.
- [ ] T038 [US2] Do first in Phase 6: split `session_lifecycle`, `interrupt_session`, `delete_worktree`, `send_session_input`/`deliver_input` and `rename_worktree` in `crates/micold-daemon/src/mcp/tools.rs` into a validate half (resolve target, scope, state conflict, no-op, labels, loss summary) and an effect half using the `Requester` of T001; local path runs validate, policy, confirm, effect as before; `mcp` and `mcp_cross_session` suites green before and after, unchanged.
- [ ] T033 [US2] User guide `docs/user-guide/agent-tools.md`: confirmation across daemons names the target daemon; the caller's daemon's setting decides.

## Phase 7: User Story 2 (scenarios 5-6) — start, stop, interrupt, delete across daemons (P1)

- [ ] T034 [P] [US2] Tests, red, `tests/mcp_peer/lifecycle.rs`: s5 `start_session` on a `box:` worktree ref starts it on `box` and returns `box:<id>` (FR-011); s6 `stop_session`, `interrupt_session`, `delete_session`, `delete_worktree` confirm exactly when the local action confirms (same rule table), with the loss summary of the target; `rename_worktree` on a qualified ref is policy deny-only and never prompts; a target of another project and a hidden target are `not_found`, never prompt, text identical to a missing session (US4 s1, US3 s2, acts).
- [ ] T035 [US2] `peer_serve.rs` and `orchestrator/peer.rs`: `Start` (15 s, outcome unknown on expiry), and `Prepare`/`Commit` for `StopSession`, `InterruptSession`, `DeleteSession`, `DeleteWorktree`, `RenameWorktree` (Commit only).
- [ ] T036 [US2] `tools.rs`: `start_session`, `stop_session`, `interrupt_session`, `delete_session`, `delete_worktree`, `rename_worktree` route qualified refs through the T032 driver; `create_worktree`, `list_branches`, `whoami`, `neighbourhood`, `send_parent_input`, `report_review_comment`, `permission_prompt` stay local. Makes T034 green.
- [ ] T037 [US2] User guide `docs/user-guide/agent-tools.md`: starting and managing sessions on another daemon; what stays local.

## Dependencies & Execution Order

T001 first. T002 and the [P] test tasks may run together; each implementation task follows its test task. Foundational (T003-T014) blocks all stories. Phase 4 and 5 depend on Phase 3; Phase 6 depends on T001 and Phase 3 (T038 first); Phase 7 on Phase 6.

## Implementation Strategy

MVP = Phases 1-3 (list and read across daemons). Quickstart run, the final check of every FR against `contracts/peer.md` §5 and the task ticks are left to the close unit (no code, so no Polish milestone).

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Sessions of every daemon of the project, listed and read 🎯 MVP

- **Tasks**: T001–T018
- **Deliverable**: with an orchestrator, `list_sessions` from a host session returns the sessions of every daemon of the project (rows naming `daemon`, qualified refs, offline daemons named), `get_session` and `read_session_output` work on qualified refs, other projects are `not_found`, and without an orchestrator the tools answer as before. The per-daemon opt-out arrives with M2; until then every daemon of the project is visible (the default).
- **Satisfies**: US1 acceptance scenarios 1–3; US4 acceptance scenarios 1–2; FR-001 (reads, session lists), FR-002, FR-003, FR-004, FR-009, FR-010 (reads); SC-001, SC-002, SC-005, SC-006
- **Verify**: `mise run gate`; `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_peer`; quickstart §A and §D
- **Depends on**: —
- **Tier**: full

### M2 — A daemon hides its sessions from other daemons' agents

- **Tasks**: T019–T023
- **Deliverable**: `[mcp] hide_from_other_daemons = true` makes the daemon's sessions and worktrees unlisted, unreadable and `not_found` for agents of other daemons, online or offline, while its own agents are unaffected.
- **Satisfies**: US3 acceptance scenarios 1 (sessions), 2 (reads), 3, 4; FR-007 (sessions, reads), FR-008; SC-003 (lists, reads)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_peer hidden`; quickstart §C
- **Depends on**: M1
- **Tier**: full

### M3 — Worktrees and resumable sessions of every daemon

- **Tasks**: T024–T026
- **Deliverable**: `list_worktrees` and `list_resumable_sessions` return the rows of every daemon of the project, naming their daemon, with unreachable notes.
- **Satisfies**: US1 acceptance scenario 4; US3 acceptance scenario 1 (worktrees); FR-001 (worktree and resumable lists), FR-002, FR-003, FR-007 (worktrees), FR-011 (`create_worktree` stays local)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_peer worktrees`
- **Depends on**: M1, M2
- **Tier**: full

### M4 — Input to a session of another daemon, confirmed in the app

- **Tasks**: T027–T033, T038
- **Deliverable**: `send_session_input` to a `box:` session asks the user in the app, naming the target daemon, and delivers the input only after the user agrees; the caller's daemon's cross-session setting decides.
- **Satisfies**: US2 acceptance scenarios 1–4; US3 s2 and US4 s1 (input acts); FR-004 (acts), FR-005, FR-006, FR-007 (acts), FR-010; SC-003 (acts), SC-004 (input)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_peer input`; quickstart §B steps 1–2
- **Depends on**: M1, M2
- **Tier**: full

### M5 — Start, stop, interrupt and delete across daemons

- **Tasks**: T034–T037
- **Deliverable**: `start_session` on another daemon's worktree ref starts it there and returns a qualified ref; stop, interrupt, delete session and delete worktree act on another daemon's targets, confirming exactly when the local action would; `rename_worktree` works on a qualified ref.
- **Satisfies**: US2 acceptance scenarios 5–6; US3 s2 and US4 s1 (lifecycle acts); FR-001 (acts), FR-004 (acts), FR-005, FR-006, FR-007 (acts), FR-011; SC-003, SC-004 (completes it)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_peer lifecycle`; quickstart §B step 3
- **Depends on**: M4
- **Tier**: full
