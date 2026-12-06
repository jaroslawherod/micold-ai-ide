# Research: #2226

- **D-R1 Reuse the web path, no new wire message.** Decision: `create_session_in_mode` for kind and
  mode, `keep_model`/`keep_effort` for picks. Rejected: a new daemon message (spec forbids; more
  surface); sending the web `CreateSession` request (it is the orchestrator's protocol, not the
  MCP layer's).
- **D-R2 Picks stored before the start.** Decision: store, then `start_announced`, so the first
  argv has `--model`/`--effort` (FR-009). Rejected: set after start through control requests (a
  race with the first turn; first launch would not carry them).
- **D-R3 Failed pick store rolls the record back.** Decision: delete the just-created record and
  report; alternative of validating first is already done by the parser, so the store can fail only
  on an I/O error. Rejected: leaving a half-configured session.
- **D-R4 Parsing in core.** Decision: `micold-core::mcp::tools` (render-free, `mise run test-core`
  speed). Rejected: parsing in the daemon (no unit-test speed, splits the argument rules).
- **D-R5 Kind seam for #2225.** #2225 not on main. Decision: branch only on `forces_structured()`;
  the other branch keeps today's call. Rejected: making all MCP sessions structured here (that is
  #2225's, FR-012).
- **D-R6 `confirm_bypass` alone** forces nothing and is not audited as a parameter (spec round 2);
  a Bypass creation is marked in the audit line.
- **D-R7 Auto default.** A structured session without `permission_mode` gets Auto (D3), through the
  same default the web path uses for structured Claude sessions.
