# Drift in M17 (e2e on kind: the relay and the allowlist through a real session)

What M17 built differs from tasks.md T120 to T122 and from drift-M16.md; later readers start here.

- **A product gap closed first (red test `a_session_holds_its_projects_upstream_credentials_with_its_location_task`).**
  drift-M16 said the orchestrator starts no session from an order, so the relay was only reachable in
  daemon-level tests. A session made with `create_session` does go through a location order
  (`hold_location`), and that order carried no upstreams, so no session ever got relay entries. It now
  carries them (`with_upstreams`, the same call the worktree order makes), and a location with upstreams
  but no GitHub token is held too. A daemon without `mcp-relay/1` and a project with credentials mapped
  is refused `upstream_unsupported` at `create_session`, as at a worktree order.
- **Shape of the e2e (the cheapest honest one).** Real Claude Code cannot sign in to Anthropic in CI, so
  no model call is made. The test (`crates/micold-e2e/tests/tokens/relay.rs`, in the `tokens` suite,
  after `flow`) starts a real `claude_code` session through `create_session`, then reads from the
  daemon's container what the real CLI was given: its `--mcp-config` binding file (found in `/proc`)
  and its environment. It makes the calls an MCP client would make with the relay address and token in
  that file (`initialize`, then `tools/list` with the returned `Mcp-Session-Id`), through a
  `kubectl port-forward` to the pod's loopback (the daemon is a sidecar), and reads the fake upstream's
  log for the header that arrived. What it does not prove: that Claude Code itself sends those calls
  (that needs a signed-in model); the daemon-level `mcp_relay` tests and `tool_server_binding` tests cover
  the file's content.
- **Fake upstream is not a new pod or image.** It is `micold_e2e::fake_upstream`, served by the fake
  GitHub's listener under `/mcp/<name>` (so `Dockerfile.orchestrator`, `deploy/e2e/fake-github.yaml` and
  `scripts/e2e-kind.sh` are unchanged). The fake GitHub's request log gained `credential` (the
  `X-Api-Key` value) and `status` columns, only for `/mcp/` requests; its pod log prints presence only.
  Upstream URLs are `http://fake-github.<namespace>.svc:8080/mcp/<name>` (`.svc` is allowed by
  `UpstreamUrl`).
- **Probe variable.** `SECRET_PROBE=probe-value` is in `daemons.env` of `ci/tokens.yaml`.
- **SC-019 "S1's token for S2's upstream" (round 1, B F2).** Two live tasks need two worktrees, which
  the suite does not make (sessions of one location share one task and one token per upstream). So: one
  upstream's token presented for another upstream of the same task (`403`), an invented token (`403`),
  and, after the first session ended and a second one began (a new task with its own tokens), the
  first session's token presented at the second's upstream (`403`; its own token `200`). Nothing is
  forwarded in any of them; a refused call never has a row on the fake upstream. T121/SC-019 is read
  that way: the first session's token is stale when the second's exists, not concurrent.
- **Counting rows (round 1, A F4, B F6).** The real Claude Code also connects to every server in its
  binding file at start-up, so the fake upstream's log has rows the test did not make. Every call of
  the test carries a JSON-RPC id of 1000 or more (`rpc`), the log carries each call's `rpc_id`, and
  the test counts only those. One `tools/call` was added: three rows for `metrics` (initialize,
  tools/list, tools/call).
- **Refusals are read after they settle (round 1, A F3, B F5).** A removed credential and an ended
  session are refused once the daemon heard of it, so the test polls for the first refusal, then makes
  one more call and checks the status (`502` naming `upstream credential other`; `403` for the ended
  token) and that nothing was forwarded since.
- **Order of the secret scan (round 1, B F1).** The scan of every process's command line and
  environment runs while the first session is alive, after the credential was replaced and another
  removed; the logs are scanned after it ended.
- **Basics (round 1, B F3).** The session's and the setup script's environments are checked for
  `PATH`, `HOME`, `TERM` (set by the daemon for each session) and `LANG`; `ci/tokens.yaml` gives the
  daemon `LANG=C.UTF-8` so that one is the daemon's own to pass on.
- **Product fixes (round 1, A F1, F2, F5).** A location order with upstreams but no token is held
  without pointing the sessions' git at the task's socket (their own git credentials keep applying,
  red test `a_tokenless_location_order_leaves_the_sessions_git_alone`). The capability check
  (`upstream_unsupported`) runs before the project's token is handed over, and the hand-over is noted
  once the daemon has the order (red test `a_refused_session_hands_over_no_token_first`). A daemon
  without `mcp-relay/1` still refuses a project with credentials mapped at `create_session`: that is
  the design (plan, FR-043: "the client shows `upstream_unsupported`"), not silently starting without
  them; declined as F2.
- **Setup script.** The project's setup command is `env | sort`, run by `run_setup` while a session holds
  the location's task, so it gets the task's allowlist; `open_setup` returns its lines.
- **Not in the e2e (still manual or covered below the e2e):** quickstart §E steps 6 (daemon restart, the
  one-time upgrade notice; `ws_env_notice`, `mcp_relay`) and 7 (an event-stream `GET` past 60 s; the fake
  upstream has no stream, `mcp_relay` covers it) and 8 (visual pass, client e2e).
- **Depends on the daemon image shipping Claude Code (#2190, PR #2191).** At the time of this unit that
  change is on `origin/claude/project-thread-okt5v8`, not in `origin/main`; until it merges, `relay`
  fails at its first assertion, naming #2190 (`list_providers` lacks `claude_code`).
- **Deferred from drift-M16, still deferred** (each needs a daemon-to-orchestrator or client-API change,
  not cheap here): the `upstream.used` audit row, `HeldTokens.kind`, and a session notice for
  `RelayUnavailable`.

## Worktree order ordering (close of #2175)

Review A round 2 left one MINOR: a worktree order built the project's token before `require_relay` could
refuse a daemon without `mcp-relay/1`. Fixed in the close: `require_relay` runs first in `work_order`
(`directory.rs`), as for a location order (A-F5). Test `ws_upstreams::a_refused_worktree_order_hands_over_no_token_first`
seen red (a `token.handed` row was audited) then green. It is a daemon-level test through the orchestrator's
WebSocket, not a kind e2e: the kind stack's daemons all announce `mcp-relay/1`, so the refusal path is not reachable there.
