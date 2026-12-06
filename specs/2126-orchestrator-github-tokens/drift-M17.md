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
- **SC-019 "S1's token for S2's upstream".** Sessions of one location share one task and so one token per
  upstream, so the cross-case is one upstream's token presented for another upstream of the same task
  (`403`, upstream log empty), an invented token (`403`), and the first session's token after it ended
  (`403`, nothing forwarded).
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
