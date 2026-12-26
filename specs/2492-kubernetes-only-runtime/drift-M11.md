# Drift record, M11 (packaging, scripts, CI, release)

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
- **`CLAUDE.md`** still names `mise run image` and `mise run test-sandbox` (both removed), and `.claude/skills/speckit-autopilot/tasks/gate.md`
  still names the sandbox job: left to the owner.
