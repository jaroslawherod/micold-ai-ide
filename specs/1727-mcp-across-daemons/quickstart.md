# Quickstart: MCP tools across daemons

Manual check once implemented. Needs a host daemon, a container daemon of the same project (same
`origin` remote) and an orchestrator (`docs/daemon.md`, orchestrator mode).

## A. Lists and reads (US1, US4)

1. Start the orchestrator; start both daemons with `[orchestrator_link] enabled = true` and distinct
   `[daemon] id` (`host`, `box`). Open the project on both; start a session on each.
2. In the host session ask the agent to call `list_sessions`. Expect sessions of both, each with
   `daemon` and a `box:`-prefixed ref for the container's. Call `read_session_output` with that ref:
   output returns.
3. Stop the container daemon, list again: the answer names `box` as `offline`.
4. Open a different project on `box`; its sessions never appear and its refs answer `not_found`.

## B. Acting with confirmation (US2)

1. Set the app's cross-session option to "Confirm each send". From the host session call
   `send_session_input` with a `box:` ref: the app shows a prompt naming `box`; agree: the text
   arrives; decline: nothing arrives, the agent gets the usual refusal.
2. Set the option to "Off": the call is refused with today's error. (Visual pass: the prompt text on
   the desktop app and the web client.)
3. `start_session` with a `box:` worktree ref starts it on `box`; the answer carries `box:<id>`.

## C. Opt-out (US3)

1. In `box`'s configuration add `[mcp]` / `hide_from_other_daemons = true`; the daemon relinks.
2. From the host session, `list_sessions` omits `box`; `send_session_input` to a `box:` ref is
   `not_found`; stop `box`: still no mention of it. An agent on `box` still sees its own sessions.

## D. No orchestrator (FR-009)

Stop the orchestrator: the tools answer as before for the host daemon, unqualified refs, no error.
