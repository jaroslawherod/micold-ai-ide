# Drift record, M12 (docs and upgrade note)

- **Changelog entry (T054)**: `CHANGELOG.md` is release-please's and is not edited by hand. A squash title starting
  `#2492:` is not a Conventional Commit, so release-please takes no entry from it: the entry half of FR-015 is open and
  goes to the owner (a commit override in the PR body, or a line in the release notes). The user-guide section is in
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
