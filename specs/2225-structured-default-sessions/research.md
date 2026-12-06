# Research: 2225 structured default

## R1 Where the default lives
- Decision: one pure resolver in `micold-core::session`, called by daemon create paths and the orchestrator.
- Rationale: FR-001 "core create path"; today the default is hard-coded in 4 places (catalog.rs:950, state.rs:6247, protocol `SessionKind::default`, client API `bool`).
- Alternatives: change `SessionKind::default()` to Structured — rejected: it would also change restore of kind-less records (FR-004) and non-Claude CLIs (FR-005).

## R2 Daemon protocol compatibility
- Decision: `SessionCreate.kind: Option<SessionKind>` behind capability `structured-default/1`; orchestrator resolves and sends an explicit kind to older daemons.
- Rationale: postcard is positional; a new orchestrator must still work with old daemons, and new daemons must treat absent as "resolve".
- Alternatives: keep `SessionKind` and have callers always send it — rejected for MCP/runs paths inside the daemon, which have no orchestrator in front.

## R3 Permission mode
- Decision: reuse #2206 Auto with its fallback flag (catalog.rs Auto-fallback); never Bypass.
- Rationale: spec clarification Q1.

## R4 Wire shape for `structured`
- Decision: `Option<bool>`; non-boolean rejected by serde / JSON schema with a reason.
- Alternatives: tri-state string — rejected, D4.

## R5 Web
- Decision: remove checkbox and its two strings; FAB, shortcut and issue-worktree send no `structured`.
- Rationale: D3, FR-006.
