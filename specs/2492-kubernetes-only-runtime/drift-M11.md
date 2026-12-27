# Drift record, M11 (packaging, scripts, CI, release) and M12 (docs and upgrade note)

One PR holds both milestones, so this file (and its link `drift-M12.md`) covers both.

## M11

Kept although the tasks name it, because something uses it today:

- **`packaging/sandbox/`, the release jobs `image` and `image-manifest` (T050a, T051)**: they publish
  `ghcr.io/jaroslawherod/micold-daemon:<version>`, which `deploy/examples/daemon-statefulset.yaml` runs
  (pinned by `scripts/tests/chart-secrets.test.sh`) and the guide's own-image example starts from. Only its
  README and comments change. The release also publishes no other daemon image.
- **`scripts/checks/check-guide-own-image.sh` and `guide-own-image.test.sh` (T050b)**: the example stays, so its
  check stays. It now builds in CI's `kube-chart` job, because the sandbox job is gone.
- **Attribute `micold-daemon-runtime`**: the `daemon_runtime` output of `classify-change.sh` gated no job and is
  gone, but `scripts/ci/ci-plan.sh` still floors crate changes at the `core` kind shard by the attribute.

Changed beside the tasks:

- **`packaging/basic/`**: nothing but the guide's example used the image (an SSH server and session tools, no
  daemon). The example is rewritten to start `FROM` the published daemon image, so the image goes, with
  `basic-image.yml`, `fleet/basic_image.rs`, its real-runtime test, the feature `sandbox-real-runtime`, the profile
  `real-runtime`, the CI jobs `real-runtime-build` and `sandbox-runtime`, their action and script, the `sandbox`
  target of the e2e plan, and the two entrypoint suites. Tags already on GHCR are not touched.
- **`mise.sha256`** moved to `packaging/orchestrator/`.
- **`install-zigbuild` action, the musl lint lines of `.cargo/config.toml`**: only the cross-build used them.
- **`gitconfig.rs`**: the lfs test no longer reads the basic image's Containerfile.
- **`linux-daemons`** was already removed before M11.
- **`.claude/skills/speckit-autopilot/tasks/gate.md`** still names the sandbox job: left to the owner. `CLAUDE.md` is done in M12.

## M12

- **Changelog entry (T054)**: `CHANGELOG.md` is release-please's and is not edited by hand. A squash title starting
  `#2492:` is not a Conventional Commit, so release-please takes no entry from it. The entry
  (FR-015) is carried by the commit override block (`BEGIN_COMMIT_OVERRIDE`) in the PR body, which release-please reads
  instead of the squash message. The user-guide section is in
  `docs/user-guide/kubernetes-daemons.md`, "Upgrading from the removed runtimes", the page the refusal names.
- **Migrate after upgrading, not before (T054, FR-018)**: the task says before; since M6 the previous release writes
  the retired keys back on every save, so the note and `daemon-configuration.md` say after.
- **`daemons.mode: sidecar` (R8)**: M5b removed both modes, so the note sends an install to provisioned daemons, not to `pod`.
- **`docs/SUMMARY.md` and the site**: nothing to change; no page was added or renamed, and the site names no runtime.
- **Changed beside the tasks**, because they described what the desktop client did or named a removed task:
  `docs/user-guide/web-client.md` and `orchestrator-mode.md` (a pod's start script and allowlist are read only), `docs/README.md`,
  the comments in `.github/workflows/release.yml`, `packaging/sandbox/Containerfile` and
  `crates/micold-core/tests/protocol_auth.rs`.
- **`CLAUDE.md`**: the `mise run image`/`test-sandbox` lines are removed (T042a, T045a, T055), nothing else.
  `.specify/memory/tdd-profile.md` lost them in M11.

## Every changed path

| Path | Reason |
|---|---|
| .cargo/config.toml | musl lint lines only the cross-build used (T050b) |
| .gitattributes | removed attributes and patterns of deleted paths (T050a, T051); the own-image check is `micold-kube`, so its PR runs `kube-chart` |
| .github/actions/extract-real-runtime-archive/action.yml, .github/actions/install-zigbuild/action.yml | actions of the removed jobs and cross-build (T050b, T051) |
| .github/dependabot.yml | a comment named the sandbox image (T050a) |
| .github/workflows/basic-image.yml | deleted (T050a) |
| .github/workflows/ci.yml | jobs removed, own-image check moved to `kube-chart` (T042, T051) |
| .github/workflows/release.yml | comments naming removed tasks (T051, T055) |
| .specify/memory/tdd-profile.md, CLAUDE.md, CONTRIBUTING.md | removed tasks no longer named (T042a, T055) |
| Cargo.toml, crates/micold-core/Cargo.toml | feature and profile of the real-runtime test (T042) |
| crates/micold-core/src/access/scoped_credential/gitconfig.rs | its test read the deleted Containerfile (T050a) |
| crates/micold-core/src/fleet/basic_image.rs, crates/micold-core/src/fleet/mod.rs, crates/micold-core/tests/sandbox_real_basic_image.rs | the pin of the deleted image and its test (T042, T050a) |
| crates/micold-core/tests/protocol_auth.rs, packaging/sandbox/Containerfile, packaging/sandbox/README.md | comments naming removed tasks and images (T050b, T055) |
| mise.toml | tasks removed (T050b); `mise.sh`, printed as missing, is a misread of `mise.sha256` |
| packaging/basic/Containerfile, packaging/basic/README.md, packaging/basic/entrypoint.sh, packaging/basic/sshd_config, scripts/basic-image-hash.sh | deleted with the basic image (T050a, T050b) |
| packaging/orchestrator/Dockerfile, packaging/orchestrator/mise.sha256 | the pin moved (T051) |
| scripts/checks/check-guide-own-image.sh, scripts/tests/guide-own-image.test.sh | kept and changed, see above (T050b) |
| scripts/ci/ci-complete-verdict.sh, scripts/ci/ci-e2e-map.txt, scripts/ci/ci-peak-memory.sh, scripts/ci/ci-plan-miss.sh, scripts/ci/ci-plan-select.sh, scripts/ci/ci-plan.sh, scripts/ci/classify-change.sh | the removed jobs, targets and `daemon_runtime` output (T051) |
| scripts/ci/ci-real-runtime-tests.sh | deleted, ran only in a removed job (T051) |
| scripts/dev/remote-daemon-bundle.sh, scripts/dev/remote-daemon-tailscale-setup.sh, scripts/tests/remote-daemon-bundle.test.sh, scripts/tests/remote-daemon-tailscale-setup.test.sh | deleted (T050b) |
| scripts/tests/basic-entrypoint.test.sh, scripts/tests/basic-image-hash.test.sh, scripts/tests/entrypoint-config.test.sh | suites of deleted files (T050a, T050b) |
| scripts/tests/ci-complete-verdict.test.sh, scripts/tests/ci-plan-miss.test.sh, scripts/tests/ci-plan-select.test.sh, scripts/tests/ci-plan.test.sh, scripts/tests/classify-change.test.sh, scripts/tests/e2e-images.test.sh | the new job list (T049) |
| docs/development/ci-pipeline.md | the new job list (T051a) |
| README.md, docs/README.md, docs/daemon.md, docs/install.md, docs/user-guide/daemon-configuration.md, docs/user-guide/kubernetes-daemons.md | T053, T054 |
| docs/user-guide/orchestrator-mode.md, docs/user-guide/web-client.md | see M12 above (T053) |
| docs/user-guide/daemon-templates.md, docs/user-guide/kubernetes-install.md | what an upgrade has to change by hand, for the upgrade note (T054); recorded at the close |
