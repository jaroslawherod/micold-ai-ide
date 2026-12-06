# Daemon `ClientMsg::SessionCreate`
Unchanged: `kind: SessionKind` (postcard, positional). The orchestrator resolves the kind with `resolve_new_kind` and sends it, to old and new daemons alike. No new capability. Daemon-internal paths (MCP, runs, work orders) resolve in the daemon.
