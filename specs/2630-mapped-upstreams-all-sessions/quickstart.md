# Quickstart: validate #2630

Prerequisites: the kind stack (`docs/install.md`), signed in as an Owner, one project P with a
daemon that announces `mcp-relay/1`, an MCP server reachable over https with a bearer token.

## A. Automated

```bash
mise run test-core
scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_session_token
scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_upstreams
```

Expected: the tests listed in [plan.md](plan.md) *Test strategy* pass.

## B. Manual, in the web client (each of Chromium, Firefox, Safari)

1. Start a session in P from the app with nothing mapped; send one message.
2. *Settings, Tokens*: add upstream `docs`, map it to P.
3. In the session menu choose *Restart and refresh configuration*. Expected: the session comes back
   with the earlier message in its history; `<daemon data dir>/mcp/<session-id>.json` lists
   `micold-docs` with the relay URL and a token, and no secret; the tools appear as
   `mcp__micold-docs__*`.
4. Unmap `docs`, restart and refresh again. Expected: `micold-docs` gone; the old token gets `403`.
5. Stop the relay (or start a daemon whose relay cannot bind) and restart and refresh. Expected:
   the session view shows the relay-unavailable notice naming `docs` (names only).
   The notice sits under the session header, as the environment line does, without overlapping or
   clipping it, and the *Restart and refresh configuration* menu item is fully visible.
6. End the session. Expected: the binding file is gone and the token is refused.

Contract details: [contracts/client-api.md](contracts/client-api.md); notice kinds:
[data-model.md](data-model.md).
