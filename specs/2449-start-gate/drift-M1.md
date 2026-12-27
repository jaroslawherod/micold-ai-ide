# Plan drift, M1

`plan-drift.sh` compares this PR's diff with the tasks' paths. T001-T004's files (`agent-tools.md`
text, `daemon_config/mod.rs`, `mcp/errors.rs`, `mcp/tools.rs`, `memory.rs`, `state.rs`) are #2704's
code, already on `main` (squash b17948da6) before this PR; reviews A and B read them there
(`git diff b17948da6^..HEAD`), and this PR does not touch them, so they show as MISSING.
`mcp_role_rules.rs` and `mcp_stored_role.rs` are named in T006 (tests that set their own
configuration use `Fixture::unconfigured()`).

## Red-CI fix 1: paths outside the plan

With the default now `block` (T006), PR 2713's CI failed twice: orchestrator-linked test daemons lost
their project list when `serve_tool_server` set a host config, and the kind e2e suites run sessions
side by side on one daemon past the cap. The fix adds a test-only chart value and pins the e2e
daemons to `warn`; the production default stays `block`.

- `deploy/helm/micold/README.md`, `values.yaml`, `values.schema.json`: the value `daemons.startGateMode` (empty by default).
- `deploy/helm/micold/files/seed-catalog.sh`, `templates/daemon-statefulset.yaml`, `templates/deployment.yaml`: seed it into `daemon.toml` as `[session.start_gate] mode`.
- `deploy/helm/micold/ci/e2e.yaml`: pins `warn` for the e2e suites only.
- `scripts/tests/chart-daemon-pods.test.sh`: the env entry is absent by default and present when set.

Full paths, with the reason above (the orchestrator fixtures now use `serve_tool_server_as_is`, so no host config is set on a daemon the orchestrator links):

- crates/micold-daemon/tests/orchestrator/ws_session_token.rs
- crates/micold-daemon/tests/orchestrator/ws_structured.rs
- crates/micold-daemon/tests/orchestrator/ws_upstreams.rs
- deploy/helm/micold/templates/daemon-statefulset.yaml
- deploy/helm/micold/templates/deployment.yaml
- deploy/helm/micold/values.schema.json
- deploy/helm/micold/values.yaml

## Late additions (found by the close)

`deploy/helm/micold/ci/local-fakes.yaml`, `scripts/e2e-kind-upgrade.sh`, `scripts/local-stack-kind.sh` and
`scripts/tests/chart-local.test.sh`: the kind e2e and local stack runs create sessions through the new
gate, so they pin `startGateMode: warn` (CI fixes of this milestone's PR).
