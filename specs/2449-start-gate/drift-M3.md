# Plan drift, M3

`plan-drift.sh` compares this PR's diff with the tasks' paths. These paths are outside the plan, all
because of owner decision D7 (the default start gate mode is `warn` until M5 of #2286):

- `crates/micold-core/src/start_gate.rs`, `crates/micold-core/src/daemon_config/tests.rs`,
  `crates/micold-daemon/tests/mcp/mcp_start_gate.rs`, `crates/micold-daemon/tests/mcp/mcp_start_capacity.rs`,
  `crates/micold-daemon/tests/support/mcp.rs`: the default flips from `block` to `warn` and the tests that
  stated or relied on the default follow (one new test each in `mcp_start_gate.rs` and
  `mcp_start_capacity.rs` for the unset default).
- `deploy/helm/micold/README.md`, `deploy/helm/micold/values.yaml`, `deploy/helm/micold/ci/e2e.yaml`,
  `deploy/helm/micold/ci/local-fakes.yaml`, `scripts/e2e-kind-upgrade.sh`, `scripts/local-stack-kind.sh`:
  comments and the README row that state the default. The CI pins of `startGateMode: warn` are kept.
- `docs/user-guide/kubernetes-daemons.md` and `scripts/image-binaries.list`: the reworded `uptime` text
  of T015 (the preflight sample output repeats the hint; the list is the file T015 names with the
  comment).
- `contracts/queue_pop.md` and `scripts/lib/memory.sh` (MISSING): read, not changed. The contract needed
  no edit, and `scripts/lib/memory.sh` stays for `build-lock.sh`.
- `.claude/skills/coordinator/SKILL.md` (Queue item 3): the old "default 2 live units, 3 only while memory is
  under 3 GiB" rule was the shell cap's memory test; the daemon now judges memory in `start_capacity`, so
  the skill uses the ledger's `cap` (default 3) and the tool's verdict.
