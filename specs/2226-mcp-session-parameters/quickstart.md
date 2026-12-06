# Quickstart: #2226

1. `scripts/gate.sh` (cloud: no mise). Targeted: `scripts/build-lock.sh cargo test -p micold-core mcp::tools`
   and `cargo test -p micold-daemon --test mcp_session_parameters`.
2. The e2e creates sessions over the MCP endpoint, one per parameter, and reads the stand-in's
   `argv-record`; passing it is the acceptance check for SC-001..SC-004.
3. Docs: read `docs/user-guide/agent-tools.md` for the four arguments.
