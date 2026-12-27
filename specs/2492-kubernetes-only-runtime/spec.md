# Feature Specification: Kubernetes is the only runtime

**Feature Branch**: `chore/2492_kubernetes-is-the-only-runtime-remove-the`

**Created**: 2026-12-13

**Status**: Closed 2026-12-27 — shipped in PRs #2505, #2506, #2507, #2511, #2512, #2590, #2595, #2613, #2853, #3013, #3023, #3040. SC-002, SC-004 and SC-005 are not met as written: see `ci-baseline.md`

**Input**: Issue #2492 "Kubernetes is the only runtime: remove the container sandbox, SSH daemons, sidecar and local modes". Owner decision (2026-12-13): Kubernetes is the only runtime. Daemons run as Kubernetes pods; the local setup is the kind stack. No container sandbox (Docker or Podman), no SSH daemon transport, no sidecar mode, no loopback local mode, no desktop app (#2491, closed).

## What this feature is, and is not

It removes every way to start a daemon or a session outside a Kubernetes pod, and the tests, docs, images and CI jobs that exist only for those ways. It adds no capability. Three outcomes are measured: the keep list stays working, every removal traces to the keep list, and CI gets cheaper.

Out of scope (listed so nothing is dropped silently):

- The desktop app: already retired (#2491, #1959).
- Orchestrator features, the web client's behaviour other than the removed runtime surfaces, and the daemon's session, terminal and git behaviour (all kept).
- The provisioning epic (#1957) and the remote-daemons epic (#2142) beyond marking their non-Kubernetes parts as dropped.

## The keep list (verified against the code, before anything is deleted)

A Kubernetes daemon pod is the Helm `daemon-statefulset.yaml` pod: `/micold-daemon --config <dir>/daemon.toml` with `kind = kubernetes`, started from `Dockerfile.orchestrator --target daemon`, enrolled with `micold-daemon enroll`, dialling the orchestrator link over mTLS. Everything that pod runs stays. Verified by `grep` of the production crates (`crates/micold-core/src`, `crates/micold-daemon/src`) on `origin/main` at `0e5ea9ee9`.

### K1. Whole modules and files that stay unchanged

| Keep | Why a pod needs it |
|---|---|
| `micold-daemon` `main.rs` modes `orchestrator`, `enroll`, `config`, `git-credential`, `gh-token`, `ai-key`, `status-line`, `e2e-link`, and the daemon itself | The statefulset runs the daemon and `enroll`; sessions call `git-credential`, `gh-token`, `status-line`; `config` checks `daemon.toml`. |
| `orchestrator_link/` (dial, tls, renew, resend, virtual_conn), `carrier/`, `enroll.rs`, `orchestrator/`, `orchestrator` in core | The pod's only way to a client: it dials the link Service. |
| Process and session handling: `spawn.rs`, `supervisor.rs`, `supervision.rs`, `terminal.rs`, `terminal_history/`, `session*.rs`, `input_driver.rs`, `idle.rs`, `history.rs`, `structured*`, `hooks.rs`, `mcp/`, `mcp_relay.rs`, `permission.rs`, `task_tokens.rs`, `platform/unix.rs` | The in-pod process: every session is a child of the daemon. |
| Git handling: `repo_clone.rs`, `project_clone.rs`, `git_credential.rs`, `git_identity.rs`, `gh_shim.rs`, core `git.rs`, `github*.rs`, `worktree*`, `worktree_guard/`, `scoped_credential/`, `upstream_credentials.rs`, `credential_config*` | The daemon clones projects by running `git` (the `--target daemon` image carries `git`, `gh`) and guards worktrees. |
| `daemon_config/` (the `daemon.toml` model), `config_load.rs`, `config_watch.rs`, `startup_script.rs`, `startup_edit.rs`, `settings.rs`, `stateless.rs`, `session_records.rs` | The pod's configuration, start script and its state under `/var/lib/micold-daemon` (chart `$dir`; `HOME` is `/var/lib/micold-daemon/home`). |
| Core `protocol/`, `client_api/`, `routing`, `orchestrator/*`, `link/` (except the path map, K2) | The wire the pod speaks. |
| `provision::CancelToken` | Used by `repo_clone.rs` (cancel). Kept, moved out of `provision/` (K2). |
| Helm chart, `Dockerfile.orchestrator`, `Dockerfile.web`, `deploy/`, `scripts/e2e-kind.sh`, `scripts/local-stack-kind*.sh`, `scripts/chart-check.sh`, `scripts/install-kube-tools.sh`, `scripts/image-smoke.sh`, `scripts/image-binaries.list` | The only runtime and its CI. |
| Jobs `kube-chart`, `kube-e2e`, `local-stack-kind`, `client*`, `lint`, `test*`, `docs` | Cover the kept runtime. |

### K2. Kept code that lives inside a module this feature removes (must move first)

These are used by kept production code, found by `grep` for `crate::sandbox`, `crate::ssh`, `crate::provision` and the `micold_core::` paths. Each moves to a neutral module (name chosen in the plan) in the first milestone, before the module it sits in is deleted.

| Item (today's path) | Used by |
|---|---|
| `sandbox::{Bytes, MilliCpus, DEFAULT_MEMORY, DEFAULT_MILLI_CPUS}` | `daemon_resources.rs`, `kube/manifest.rs` |
| `sandbox::{SecretsBase (variant PodSignIn), relink_ai_cli_sign_ins, ai_cli_sign_in_links, CredentialLayout}` | `state.rs` `ai_cli_secrets_base`: runs for `Kind::Kubernetes` |
| `kube::credentials::{sign_in_dir, POD_ENV}` | `sandbox/mod.rs:862` (the relink above), `micold-daemon` `git_credential.rs:42` (production) |
| `kube::settings::KubeSettings` | `daemons.rs` `DaemonRuntime::Kubernetes` (kept variant) |
| `sandbox::{MountSet, pathmap::reverse}` | `path_insert/`, `link/resolve.rs`: the plan greps their callers and either keeps them or lists them removed |
| `sandbox::AiCliSelection`, `sandbox::image::ImageRef`, `sandbox::basic_image` constants | `kube/start.rs`, `kube/settings.rs` (Q1: `kube/` is removed; these move) |
| `ssh::argv::CONTAINER_DATA_DIR` | `micold-daemon` `supervisor.rs` |
| `ssh::status::{LinkStatusReport, STATUS_FILE, STATUS_VERSION}` | `runtime_status.rs`, `orchestrator_link/mod.rs`: the link's status file, kept and moved (A5); `RemoteStatus` and the exit codes serve only `remote status` and are removed |
| `ssh::reconnect::{Backoff, MAX_DELAY}` | `orchestrator/dial.rs` |
| `ssh::RemoteLocation::parse` | `project.rs`, `workspace.rs` (remote `host:path` project paths: removed with SSH) |
| `provision::CancelToken` | `repo_clone.rs` |
| `settings.rs` `PlacementKind`, `SandboxProfile`, `CONTAINER_NAME` | settings migration only; reduced to reading old files (FR-008) |

### K2b. Container-only, found by checking the chart (removal set, with the reason)

Checked against `deploy/helm/micold/templates/daemon-statefulset.yaml` and `Dockerfile.orchestrator`: the pod's data dir is `/var/lib/micold-daemon`, not `sandbox::STATE_CONTAINER_DIR` (`/var/lib/micold-ai-ide`), so `server.rs` `set_in_sandbox` is false in a pod; no file in the chart or the image writes `offered.json`, so `offered_clis()` is `None`. Therefore `STATE_CONTAINER_DIR`, `sandbox::toolchain_path`, `sandbox::agent_guide`, `provision::ai_cli` (`Offered`, `read_offered`) and the daemon's setup turn and `align_container_home` run only in the container sandbox and are removed. The plan MUST prove it with a test that starts the daemon with the chart's env and asserts none of them is reached, before deleting (FR-014). The test also covers a pod config with a non-empty `image` setting and a `daemon.home` (`align_container_home`, `state.rs` image reference); what the `image` setting becomes is decided in the plan with Q2. `STATE_CONTAINER_DIR` goes only if the plan also removes `MountSet` and its `path_insert` and `link/resolve.rs` uses (K2); otherwise it moves with `MountSet`.

### K3. Client-driven pod start: removed (Q1)

`crates/micold-core/src/kube/` (8k lines) is the feature 686 client that created a pod with an sshd (`SSH_PORT 2222`), port-forwarded to it and provisioned the daemon over SSH (`kube/start.rs` imports `ssh::provision`, `provision::run`). Its only callers are its own tests and `tests/daemons_kube.rs`: the client that called it (`micold-client`) was removed by #2048. The daemon crate uses `kube::credentials::POD_ENV` in production (`git_credential.rs:42`) and the `kube::manifest` startup mounts in tests; `sandbox/mod.rs` uses `kube::credentials::sign_in_dir`, and `daemons.rs` holds `KubeSettings`. Those stay (K2). The pods that exist today are the Helm statefulset pods, which use none of `kube/start.rs`.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The keep list is proven first (Priority: P1)

A maintainer can read, before any deletion lands, the exact list of what a Kubernetes daemon pod needs, and each later removal names the part of the list it is safe against.

**Why this priority**: the issue says the list comes first; a wrong deletion is paid for in the pod, not in the unit tests.

**Independent Test**: run the kind end-to-end suite and the pod-daemon chart checks on the commit that only relocates K2 items (no deletion); they pass unchanged.

**Acceptance Scenarios**:

1. **Given** the K2 items moved to neutral modules, **When** `mise run gate` and the kind e2e jobs run, **Then** both are green and no test was removed.
2. **Given** a removal in a later milestone, **When** its PR is reviewed, **Then** its description lists the removed paths and states that none appears in K1 or K2, and a check (`grep` of the kept crates for the removed module names) finds no reference.

---

### User Story 2 - Nothing starts a daemon or session outside a pod (Priority: P1)

A user or operator cannot start a daemon on the host, in a container, over SSH or as a sidecar, and no session starts anywhere but in a Kubernetes daemon pod.

**Why this priority**: it is the issue's first acceptance criterion.

**Independent Test**: a test lists the daemon `Kind`s `daemon.toml` accepts and the runtime variants the code can start; both are `{kubernetes}`. The kind e2e suite starts sessions through a pod.

**Acceptance Scenarios**:

1. **Given** a `daemon.toml` with `kind = "host"`, `"ssh"` or `"container"`, **When** the daemon starts, **Then** it refuses to start with a message that Kubernetes is the only runtime and names the kind, and it binds no socket or port.
2. **Given** the Helm value `daemons.mode: sidecar`, **When** the chart is rendered, **Then** it fails with a message naming the removed mode (or the value no longer exists in the schema).
3. **Given** the daemon binary started outside a pod with no `kind`, **When** it starts, **Then** it refuses with the same message and starts no session.
4. **Given** the kind stack, **When** the e2e suites create a session, **Then** it runs in a daemon pod and reaches the web client through the orchestrator.

---

### User Story 3 - CI is cheaper and still gates the pod (Priority: P2)

A contributor's pull request no longer runs the jobs, builds and images that exist for removed runtimes.

**Why this priority**: the second goal of the issue; it follows from US2 and carries no user-visible change.

**Independent Test**: compare the job list and durations of CI on `main` before and after (the table in *CI savings*); `ci_gate_covers_every_job` and `ci-complete` still list every job.

**Acceptance Scenarios**:

1. **Given** the removals merged, **When** a Rust change opens a pull request, **Then** the jobs `sandbox-runtime`, `ssh-remote` and `linux-daemons` do not exist and `ci-complete` passes without them.
2. **Given** a change under `packaging/`, **When** CI classifies it, **Then** no basic-image workflow runs (the workflow and `packaging/` are gone).
3. **Given** a release, **When** it publishes, **Then** it builds the orchestrator, web and daemon (chart) images only, not the sandbox image.

---

### User Story 4 - Docs describe one runtime (Priority: P2)

A reader of the user guide, the README and the developer docs finds Kubernetes described as the only runtime, with no instruction that cannot work.

**Why this priority**: third acceptance criterion; the docs gate fails on dead links.

**Independent Test**: `grep -ril` for `sandbox`, `podman`, `docker run`, `ssh`, `sidecar` and `local mode` over `docs/`, `README.md`, `CONTRIBUTING.md`, `site/` finds only intended uses (the kind stack's container-runtime prerequisite, `kubectl`, history), listed in the plan.

**Acceptance Scenarios**:

1. **Given** the docs, **When** the docs job runs, **Then** every internal link resolves and `docs/SUMMARY.md` lists no removed page.
2. **Given** `docs/user-guide/kubernetes-daemons.md`, **When** read, **Then** it describes the pod daemons of the chart (enrolment, storage, resources) and no SSH pod.
3. **Given** an operator upgrading, **When** they read the upgrade note, **Then** it says which settings and daemons stop working and what replaces them.

---

### User Story 5 - An existing install fails clearly, not silently (Priority: P3)

Someone with saved daemon entries for a removed runtime finds them kept but inert, with a message; retired settings keys are migrated away, and a config still holding one fails clearly.

**Why this priority**: data is never destroyed; the message prevents a support question.

**Independent Test**: load a saved daemon registry holding `host`, `container` and `ssh` entries; start with a settings file holding a retired key and see the unsupported-config error.

**Acceptance Scenarios**:

1. **Given** saved daemon entries of removed kinds, **When** the settings load, **Then** they load as unsupported entries kept verbatim on save, shown as "runtime no longer supported", never started.
2. **Given** a config file with the retired keys (`sandbox`, `container_name`, image namespace), **When** the migration runs, **Then** the keys are removed from the file; **and given** a config that still has one after support is dropped, **When** it starts, **Then** it fails as an unsupported config naming the key and the migration.

### Edge Cases

- **Empty input**: a `daemon.toml` with no `kind`, an empty daemon registry, an empty projects list: the first refuses (US2.3); the others load.
- **Failure**: a removal that leaves a kept module referencing a deleted one fails `mise run check`; a removed test that covered a kept behaviour is found by the keep-list check (US1.2). A pod whose AI CLI sign-in relink or git-credential handling regresses is caught by the kind e2e (the K2 items); the container-only items of K2b are proven unreachable by the FR-014 test.
- **Concurrency (Principle II)**: several sessions per pod and several pods per orchestrator keep working; the kind e2e shard with two daemons runs unchanged. Two milestones in flight touch the same file only through K2 moves, which land first.
- **Browser differences (Principle VI)**: the web client loses its sandbox status and runtime views; the three-browser e2e (`client-e2e`) still passes in Chromium, Firefox and WebKit, and the generated client types match the schema.
- **Windows and macOS**: the daemon is Linux only (Principle VI); `platform/windows.rs` and any non-Linux code path of a removed runtime go with it (checked in the plan, not assumed).
- **Constitution**: Principle IV ("local mode MUST work fully offline on one machine") and Principle VI's wording describe a mode this feature removes. The constitution is amended in #2502 before the first removal milestone (FR-016); the kind stack on one machine is the local setup.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The repository MUST contain, in this spec, the keep list (K1, K2) before any removal PR; each removal PR MUST state that none of its paths is in K1 or K2.
- **FR-002**: Every K2 item MUST be moved to a module that is not removed, with its tests, in a change that deletes nothing.
- **FR-003**: The daemon MUST start only with `kind = kubernetes`; any other or missing kind MUST make it exit non-zero with a message naming the kind and saying Kubernetes is the only runtime, before it binds a socket or a port.
- **FR-004**: The daemon MUST NOT offer the subcommands that exist only for SSH (`remote bridge`, `status`, `stop`, `prune`, `prepare-link`, `hold-link`); running one MUST exit non-zero with a usage message.
- **FR-005**: No code path MUST start a container runtime (`docker`, `podman`), an `ssh` or `sshd` process, or a daemon on the host. A test MUST enumerate the daemon runtime variants and assert exactly one.
- **FR-006**: The Helm chart MUST have no sidecar mode and no `daemons.mode` value other than the pod runtime: the sidecar `range`, the `run` emptyDir sharing, the `daemon-<i>` directories on the orchestrator's PVC and the socket-only seed path are removed (this feature takes over #2459); the chart's lint, schema and conformance checks MUST pass.
- **FR-007**: The client API and web client MUST NOT expose sandbox status, container or SSH daemon creation, image choice or remote-host entry; the generated types and JSON Schema MUST match (`Client API types drift` job green).
- **FR-008**: Saved daemon registries holding removed runtimes MUST load, be kept verbatim when saved, and never be started (US5). Retired settings keys are governed by FR-018, not this requirement.
- **FR-009**: No test MAY be deleted unless it covers only a removed runtime. The removed-test list (files and counts) MUST be in the PR and checked against the K1 and K2 lists. Tests that cover kept behaviour through a removed runtime (for example a session test that runs in a container) MUST be rewritten to run without it, not deleted.
- **FR-010**: CI MUST drop `sandbox-runtime`, `ssh-remote` and `linux-daemons`, the `basic-image` workflow, the release `image` and `image-manifest` jobs, and the `daemon_runtime` classification, and MUST keep `kube-chart`, `kube-e2e`, `local-stack-kind` and the gate for the rest; `ci-complete` and `ci_gate_covers_every_job` MUST agree with the new job list.
- **FR-011**: `packaging/sandbox/`, `packaging/basic/`, the `mise` tasks `image`, `test-sandbox`, `test-ssh`, and the cross-build task for remote daemons, and the scripts that serve only them (`basic-image-hash.sh`, `check-guide-own-image.sh`, `remote-daemon-bundle.sh`, `remote-daemon-tailscale-setup.sh`, their `scripts/tests/` cases) MUST be removed, unless the plan shows a kept consumer (`Dockerfile.orchestrator` reads `packaging/basic/mise.sha256`: that pin moves, it is not lost).
- **FR-012**: The Cargo features `sandbox-real-runtime`, `ssh-real-runtime` and `kube-fake` MUST be removed with their tests, and `Cargo.lock` MUST lose any dependency only they used.
- **FR-013**: `docs/user-guide/sandboxed-daemon.md`, `remote-daemons.md` and `remote-daemon-tailscale.md` MUST be deleted; `kubernetes-daemons.md`, `daemon-configuration.md`, `docs/daemon.md`, `README.md`, `docs/install.md`, `docs/SUMMARY.md` and the site MUST describe Kubernetes as the only runtime; the docs job MUST pass.
- **FR-014**: The kept daemon image and chart MUST behave the same: the K1 e2e suites (`kube-e2e` shards, `local-stack-kind`) MUST pass at every milestone, not only the last.
- **FR-015**: The change MUST ship an upgrade note (changelog entry and user-guide section) naming each removed runtime, what an existing install sees (US5) and the replacement (the kind stack or a chart install).
- **FR-016**: This feature MUST NOT edit the constitution. Principle IV (and VI's wording) is amended in the separate issue #2502. The first removal milestone MUST NOT start until #2502's amendment is merged; before it only spec, clarify, plan, tasks and pure additions (no deletion or behaviour removal) are allowed. The plan and tasks record this as a dependency of the first removal milestone.
- **FR-018**: A migration MUST remove the retired settings keys (`sandbox`, `container_name`, image namespace) from existing config files. After the migration is released, support for the keys MUST be dropped: a config that still has one MUST make start-up fail as an unsupported config, with a message naming the key and the migration. The migration lands as a pure addition before the removal milestones; dropping the support lands with them.
- **FR-019**: Nothing MUST assume the daemon shares the orchestrator pod (this feature takes over #2457): the test daemon (`templates/deployment.yaml` `test-daemon`, `micold-daemon e2e-link`, `e2e_link.rs`), the seed init container `files/seed-catalog.sh`, the kind e2e values and `hostData` run in pod mode with no volume shared between the orchestrator and a daemon pod (asserted by rendering: no volume name appears in both pod specs); `status_relay.rs` posting to `127.0.0.1` within the daemon's own pod is verified. #2459 and #2457 are closed by the PRs that land this work, not before.
- **FR-017**: The code that supported only the removed runtimes' *input forms* (`host:path` project paths, `RemoteLocation`, SSH config hosts) MUST be removed, and a project path containing `:` that is a valid local path MUST still work.

### Key Entities

- **Daemon runtime**: today `Host | Container | Ssh | Kubernetes | Unsupported` (`daemons.rs`, `daemon_config::Kind`). After: `Kubernetes`, plus `Unsupported` for kept-verbatim old entries.
- **Keep list**: K1 (stays in place) and K2 (stays, moves).
- **Removal set**: `sandbox/` minus K2, `ssh/` minus K2, `provision/` minus K2, their tests, `packaging/`, the listed scripts, docs, CI jobs and client surfaces; `kube/` minus K2 (Q1).

## Removal set and trace to the keep list

Sizes are `wc -l` on `origin/main` (0e5ea9ee9); the whole Rust code is 414,755 lines in `crates/`.

| Removed | Size | Traced against the keep list |
|---|---|---|
| `crates/micold-core/src/sandbox/` (docker/podman dialects, argv, exec, lifecycle, runtime, image, placement, parse, cli, hostile_host, pathmap) | 9.7k lines minus K2 | K2 rows 1-5 move out first; nothing in K1 imports the rest (grep above) |
| `crates/micold-core/src/ssh/` (target, provision, reconnect-stdio, config_hosts, argv, classify, mismatch, remote_path, system, status) | 4.2k minus K2 | K2 rows 6-9 move out first |
| `crates/micold-core/src/provision/` (container and SSH provisioning: attempt, relay, keys, login, failure, `run`) | 4.3k minus K2 | `ai_cli` `Offered` and `CancelToken` move; pod provisioning of #1957 is the chart, not this module |
| `connect.rs` `Placement`/`Ssh` variants, `endpoint.rs` `Ssh` target, `daemons.rs` runtime kinds, `settings.rs` sandbox profile | parts | settings migration read path stays (FR-008) |
| Daemon: `remote.rs` (529), the SSH half of `runtime_status.rs`, container branches of `server.rs` (`serve_tcp`, `MICOLD_LISTEN_ADDR`), `supervisor.rs`/`state.rs` container branches | parts | `serve_interprocess` and the socket claim are used by the pod too (the daemon still serves its local endpoint to the link); stays |
| Tests: core `sandbox_*` and `toolchain_path` (5.7k lines), daemon `sandbox_real_*` (8.1k), `ssh_real*`, `daemons_ssh*`, `container_over_ssh_without_data_dir`, `remote_*_link` (3.2k) | ~17k lines | each covers only a removed runtime; rewritten, not deleted, where it also covers a kept behaviour (FR-009) |
| `packaging/` (sandbox and basic images, sshd config, entrypoint), `.github/workflows/basic-image.yml`, listed scripts and mise tasks | ~0.7k + scripts | `mise.sha256` pin moves (FR-011) |
| Web client: sandbox status views, container and SSH daemon forms, remote-host entry | to list in the plan | client API messages removed with generated types (FR-007) |

## CI savings

| Removal | What CI no longer does |
|---|---|
| Job `sandbox-runtime` | a Docker build of `micold-basic:dev`, the user-guide own-image build, a registry `manifest inspect`, then two real-runtime `cargo test` builds including a **release** build of the daemon's test targets (the job's own comment: ~930 s compiling for ~16 s of tests) |
| Job `ssh-remote` | an `apt-get install openssh-server` and a debug build and run of the `ssh_real_*` daemon tests |
| Job `linux-daemons` | installs zigbuild, adds two musl targets and cross-builds two static daemons (x86_64 and aarch64) on every Rust pull request, uploads artifacts nothing downloads |
| Workflow `basic-image.yml` | a two-architecture image build on each `packaging/basic` pull request and push |
| Release `image` (amd64 + arm64) and `image-manifest` | two native image builds (one on an arm runner) with a release daemon build each, and a manifest compose, per release |
| `daemon_runtime` classifier output and attribute | one classifier branch and its tests (`classify-change.test.sh`, `ci-plan.sh`) |
| ~17k lines of tests and ~14k lines of removed core sources | shorter compile, fewer shards (the plan's `shards` count falls with the affected set), smaller `mutants` diff, and smaller `diff-coverage` on future PRs |
| Docs and scripts tests | `guide-own-image`, `basic-image-hash`, `basic-entrypoint`, `remote-daemon-bundle` shell suites leave the `shell` job |

The numbers (job minutes, runner minutes per run, shard count) are measured on three `main` runs before the first removal and three after the last, and written into the close-out (SC-004).

## Success Criteria *(mandatory)*

- **SC-001**: After the last milestone, `grep -rE "docker|podman|sshd?\b|sidecar" crates/ --include=*.rs` outside `// history` comments and tests of the kind stack finds no code that starts such a process; the runtime-variant test of FR-005 passes.
- **SC-002**: `mise run gate` and every kind e2e shard (`kube-e2e`, `local-stack-kind`, `kube-chart`) are green on each milestone's merge commit.
- **SC-003**: Zero tests deleted that cover a kept behaviour: the removed-test list has a reason per file, and the number of tests in the kept crates covering K1 does not fall (counted by `cargo test -- --list` before and after, differences explained).
- **SC-004**: CI jobs on a pull request that changes Rust: at least 3 fewer jobs (`sandbox-runtime`, `ssh-remote`, `linux-daemons`), and the longest-pole job time and the total runner minutes per run each fall, measured on three runs before and after, reported in the close-out.
- **SC-005**: Rust source lines in `crates/` fall by at least 25,000 (core sandbox, ssh and provision remainder, daemon container and SSH branches, and ~17k of tests), counted by `git ls-files 'crates/*.rs' | xargs cat | wc -l`.
- **SC-006**: A reader finds no page, link or command in `docs/`, `README.md` or the site that starts a daemon outside Kubernetes; the docs job passes.
- **SC-007**: A saved registry with removed runtimes loads without error and round-trips unchanged (test).

## Assumptions

- **A1**: Kubernetes e2e coverage on kind (`kube-e2e`, `local-stack-kind`) is the acceptance bar; no cluster beyond kind is needed.
- **A2**: This feature takes over #2459 (remove sidecar mode) and #2457 (shared-pod assumptions) (owner decision, Q4): they are in scope as requirements FR-006 and FR-019, with their own milestones, and they are closed when those milestones merge. Their issue text (safe order: both modes, then pod default, then delete) is followed only as far as the owner's decision allows: Kubernetes is the only runtime, so the plan records where the old staged release order is shortened and why.
- **A3**: Only the keep list (K1, K2) is guaranteed by this spec; a module not on it and not in the removal set is decided in the plan with a `grep` of its callers.
- **A4**: `micold-core` stays render-free and Linux-only code paths are not added.
- **A6**: #2502 (constitution amendment, Principle IV) merges before the first removal milestone (FR-016).
- **A5**: The daemon's local endpoint (unix socket and singleton lock) stays: the pod daemon and the link use it (`serve_interprocess`, `runtime_status`).

## Clarifications

### Session 2026-12-13

- Q1: Is `crates/micold-core/src/kube/` removed or kept? -> A: Removed if unused, after moving out what K2 needs. Checked on the branch: outside `kube/` only `daemons.rs` (`KubeSettings`), `sandbox/mod.rs` (`sign_in_dir`), `micold-daemon` `git_credential.rs` (`POD_ENV`), the tests `daemons_migration.rs`, `daemons_kube.rs` and the daemon's `sandbox_real_support` (`kube::manifest` mounts, `REPOS_ROOT`) reference it; no orchestrator code and no other crate reaches it (the orchestrator's pod provisioning of #1957 is a different path). `kube/start.rs`, `clone`, `fake*`, `kubeconfig`, `lifecycle`, `classify`, `access`, `names` go; `kube-fake` goes (FR-012). The plan re-runs this grep before the deletion. _(decided by owner)_
- Q2: Retired settings keys (`sandbox`, `container_name`, image namespace)? -> A: A one-time migration removes them from existing config files; after it, support is dropped: a config that still has one MUST fail at start-up as an unsupported config, with a message naming the key and the migration (FR-018). This replaces the "kept verbatim" reading for settings keys; saved daemon registry entries of removed kinds keep FR-008. _(decided by owner)_
- Q3: Amend the constitution here? -> A: No. A separate issue, #2502, amends Principle IV; this feature does not edit the constitution. The first removal milestone waits for #2502's amendment to merge; before it only spec, clarify, plan, tasks and pure additions (K2 moves, new tests, the migration) are allowed (FR-016, A6). _(decided by owner)_
- Q4: Does this feature depend on #2459 / #2457 or take them over? -> A: Take them over ("yes take over"). The sidecar-mode removal (#2459) and the shared-pod assumption cleanup (#2457) are in scope here (FR-006, FR-019, A2); the plan gives them milestones and closes the issues when they merge. _(decided by owner)_
