# Drift in M7 (kind e2e of B)

Files beyond the task lines (T058 to T061):

- `crates/micold-e2e/src/fake_github.rs`, `crates/micold-e2e/src/bin/micold-fake-github.rs`: `--seed`, `--seed-private`
  (a marker file in the bare repository makes git need a `fake-good*` token), `git_token`.
- `crates/micold-daemon/src/e2e_link.rs`: `register --protocol-version --capabilities`;
  `crates/micold-e2e/src/cluster.rs`: `Cluster::hold_announcing`.
- `deploy/e2e/fake-github.yaml` (private repositories `acme/lib`, `globex/app`, `initech/core`),
  `deploy/helm/micold/ci/tokens.yaml` (`daemons.count: 2`; the chart gives each sidecar its own `/tmp`, as they would share one endpoint socket), `tests/tokens/support.rs` (shared helpers,
  `Api::git_tokens`, `check`, `scan_processes`), `tests/tokens/flow.rs` (picks `local-0` by id).
- `docs/development/kube-e2e.md`, `quickstart.md` (§B mapped to the tests).

## What kind cannot cover, and where it is covered instead

- **A new daemon with an older orchestrator** (T060, the reverse pair): no older orchestrator image
  exists and no production knob makes this one act older (none was added). Covered in process by the
  `ws_*` daemon tests and `version_mismatch.rs`; kind covers the older daemon with the new orchestrator.
- **Sessions of a restarted daemon**: a daemon's own sessions end with its process, so the migration
  test keeps its in-flight session on the daemon that is not restarted.
- **Projects the orchestrator did not know**: both daemons add the repository through the API, so the
  registry already has the row when migration imports; the test proves one row and two placements and
  that a retry duplicates nothing, not the first import of an unknown project (covered by the
  `ws_migration` tests).
- **Nothing here ran locally**: no kind or kubectl in the authoring environment; the suite compiles
  and is clippy-clean, CI's kind job is its first run.

Full paths of the test files, for plan-drift: `crates/micold-e2e/tests/tokens/b_flow.rs`,
`crates/micold-e2e/tests/tokens/migration.rs`, `crates/micold-e2e/tests/tokens/pairs.rs`,
`crates/micold-e2e/tests/tokens/support.rs`, `crates/micold-e2e/tests/tokens/main.rs`.
`crates/micold-e2e/tests/tokens/flow.rs`
- `deploy/helm/micold/templates/deployment.yaml`: a `/tmp` emptyDir per daemon sidecar (two sidecars sharing one exited with "another daemon already owns the endpoint"); found by the first kind run.

## Daemon git base knob (kind only)

Paths: `crates/micold-daemon/src/project_clone.rs` (`forge_base`, `forge_base_from`),
`crates/micold-core/src/scoped_credential/git_env.rs` (the `insteadOf` rewrite); tests in the same
files; documented in `docs/development/kube-e2e.md`.

`MICOLD_GITHUB_GIT_URL` (daemon env, read by `project_clone::forge_base`) points the daemon's clones and a task's git at a forge other than `https://github.com`, mirroring the orchestrator's `MICOLD_GITHUB_API_URL`. Unset (production) nothing changes. The task env (`git_env_for_task`) keys the helper to that base and adds `url.<base>/.insteadOf = https://github.com/`, because it sets `GIT_CONFIG_COUNT` itself and so replaced the chart's `GIT_CONFIG_*` rewrite. `ci/tokens.yaml` sets it instead of the `GIT_CONFIG_*` entries. Documented for kind e2e use only.

## Kind findings (round 3)

Re-adding a forgotten project leaves its clone alone (`ensure_clone_with` returns an existing `.git`), so b_flow asserts no new git request there, not a fetch. The daemon's data dir in the chart is `<daemonDir>/daemon` (seed-catalog.sh), so the migration test reads `daemon-<i>/daemon/github`. `pairs` keeps the too-old held daemon alive (a dropped `HeldDaemon` kills its exec before it dials).

## Review round 1 (M7)

- Relink change (T059, found by the first kind run, c517cd251): `crates/micold-daemon/src/orchestrator/directory.rs`
  (`migrate_linked` keys each daemon by its confirmed link, so a relink inside one poll is migrated
  again) and `crates/micold-core/src/orchestrator/registry.rs` (`confirmed_link`). Red/green:
  `crates/micold-daemon/tests/orchestrator/ws_migration.rs`
  `a_daemon_that_relinks_between_two_polls_is_migrated_again` (cycle-log).
- Older daemon on kind (T060, review A F2): `crates/micold-daemon/src/orchestrator_link/mod.rs`
  (`MICOLD_LINK_CAPABILITIES`, kind only, replaces the announced capabilities), chart
  `daemons.envByIndex` (`deploy/helm/micold/templates/deployment.yaml`, `deploy/helm/micold/values.yaml`,
  `deploy/helm/micold/values.schema.json`), `ci/tokens.yaml` (`count: 3`, `local-2`), `deploy/e2e/fake-github.yaml`
  (public `olden/repo`), `crates/micold-e2e/src/ws.rs` (`Ws::tell`), `crates/micold-e2e/Cargo.toml`
  (`base64`), `Cargo.lock`.
- The reverse pair stays in process (see above).
