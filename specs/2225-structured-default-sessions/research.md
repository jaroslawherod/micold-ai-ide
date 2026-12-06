# Research: 2225 structured default

## R1 Where the default lives
- Decision: one pure resolver in `micold-core::session`, called by daemon create paths and the orchestrator.
- Rationale: FR-001 "core create path"; today the default is hard-coded in 4 places (catalog.rs:950, state.rs:6247, protocol `SessionKind::default`, client API `bool`).
- Alternatives: change `SessionKind::default()` to Structured — rejected: it would also change restore of kind-less records (FR-004) and non-Claude CLIs (FR-005).

## R2 Daemon protocol compatibility
- Decision: keep `SessionCreate.kind: SessionKind`; the orchestrator resolves and sends it. Daemon-internal paths resolve in the daemon.
- Rationale: postcard is positional; `Option<SessionKind>` breaks old-daemon/new-orchestrator and new-daemon/old-orchestrator alike. The orchestrator already resolves the kind (directory.rs ~1206-1230).
- Alternatives: `Option<SessionKind>` behind capability `structured-default/1` — rejected (plan review round 1): needless wire change and skew risk.

## R3 Permission mode
- Decision: reuse #2206 Auto with its fallback flag (catalog.rs Auto-fallback); never Bypass.
- Rationale: spec clarification Q1.
- Alternatives: Bypass for default sessions — rejected (D7, unasked escalation); Default mode — rejected: #2206 already made Auto the structured Claude default.

## R4 Wire shape for `structured`
- Decision: `Option<bool>`; non-boolean rejected by serde / JSON schema with a reason.
- Alternatives: tri-state string — rejected, D4.

## R5 Web
- Decision: remove checkbox and its two strings; FAB, shortcut and issue-worktree send no `structured`.
- Rationale: D3, FR-006.
- Alternatives: keep the checkbox pre-checked — rejected (D3: one default, no per-dialog toggle); a three-way kind picker — rejected: terminal Claude stays reachable via API `structured:false`.

## R6 Supersedes #2206 FR-005 for daemon-internal sessions
- Decision: for default-structured Claude sessions the daemon starts itself (MCP, work-order session definitions), the daemon picks Auto after its local availability check, else Default with the fallback flag.
- Rationale: no orchestrator is in that path to name a mode; FR-008 requires Auto. The orchestrator path keeps its capability-gated choice (directory.rs:1222-1226).
- Alternatives: keep Default for daemon-started sessions — rejected: contradicts FR-008.
