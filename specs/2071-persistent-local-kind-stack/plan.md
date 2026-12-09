# Implementation Plan: Persistent local kind stack with the web client

**Branch**: `claude/project-thread-ldd729` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2071-persistent-local-kind-stack/spec.md`

**Bugfix**: 2026-12-09 — BUG-2309 added Design item 9 (state inventory, session recovery as structured Auto, persisted task book, pod-deletion e2e).

## Summary

`mise run local-stack` (kind mode) keeps the `micold-local` cluster at exit by default and stores
all state (Postgres, the orchestrator's data directory, each daemon's data directory) in one host
directory, `MICOLD_LOCAL_DATA_DIR` (default `${XDG_DATA_HOME:-$HOME/.local/share}/micold/local-stack`).
The directory is bind-mounted into the kind node with `extraMounts` at `/var/micold-local`, and the
chart, through one new opt-in value `hostData.path`, swaps its PVC/emptyDir/volumeClaimTemplate
volumes for `hostPath` subdirectories of it. Two new tasks, `local-stack-down` and
`local-stack-reset`, delete the cluster, and the cluster plus the data. An `flock` on `${XDG_RUNTIME_DIR:-/tmp}/micold-local.lock`
refuses a second concurrent run. The seed init container stops overwriting an existing daemon catalog, so
user-made projects and sessions survive. Docs in `docs/user-guide/web-client.md`.
Design decisions: [research.md](research.md).

## Technical Context

**Language/Version**: Bash 4+ (scripts), Helm 4.3.2 chart templates, POSIX sh (seed script). No Rust or TypeScript change.

**Primary Dependencies**: kind 0.33.0, kubectl 1.37.2, helm 4.3.2 (already pinned in `mise.toml`
and `scripts/install-kube-tools.sh`); docker or podman. No new dependency, no new image.

**Storage**: host directory tree (see [data-model.md](data-model.md)); Postgres 18 data under it.

**Testing**: `scripts/tests/local-stack-kind.test.sh` (stub docker/kind/kubectl/helm recording argv),
`scripts/tests/chart-local.test.sh` (`helm template` assertions), `scripts/tests/seed-catalog` case
in `local-stack.test.sh`, `scripts/chart-check.sh` (kubeconform on new render). The live run is CI's
`local-stack-kind` job (`scripts/local-stack-kind-live.sh`), extended with a stop/rerun check.
kube_real/live tests do not run in the cloud thread; they run in CI.

**Target Platform**: Linux developer hosts (docker rootful, rootless podman). Linux only (#1897).

**Project Type**: developer tooling (scripts + Helm chart + docs).

**Performance Goals**: SC-003: rerun with kept cluster at least 30% faster to first HTTP 200 than
a create run (skips `kind create cluster`, ~30-60 s, and image pulls inside the node).

**Constraints**: chart defaults unchanged when `hostData.path` is empty (FR-011); never delete data
outside `reset` (FR-010); no `sudo` (FR-015).

**Scale/Scope**: one developer, one host, one node, `daemons.count` daemons (1 in local values).

## Constitution Check

| Principle | Status | How |
|---|---|---|
| I. Test-first | Pass | Each behaviour gets a failing stub or `helm template` test first (tasks order them); no GUI glue exception needed. |
| II. Multi-session | Pass | Every daemon's sessions persist in its own subdirectory; no shared writer (FR-004). |
| III. Worktrees | Pass | Daemon worktrees live in the daemon's persisted data dir; seed no longer rewrites the catalog. |
| IV. Local-first storage | Pass | State moves from in-cluster volumes to the developer's local filesystem, user-owned and removable. Postgres here is the network-mode store already used by the local kind stack; unchanged. |
| V. Client/Rust | N/A | No client or Rust code. |
| VI. Linux / browsers | Pass | Server-side persistence only; the existing three-browser e2e is unaffected. |
| VII. Docs | Pass | `docs/user-guide/web-client.md` rewritten for keep-by-default, data dir, down/reset (FR-012); mise task descriptions updated. |
| VIII. UI components | N/A | No UI change. |

Post-design re-check: unchanged, no violations; Complexity Tracking empty.

## Project Structure

### Documentation (this feature)

```text
specs/2071-persistent-local-kind-stack/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── cli.md            # mise tasks, env vars, exit codes, messages
│   └── chart-values.md   # hostData.path
└── tasks.md              # next unit
```

### Source Code (repository root)

```text
scripts/local-stack-kind.sh          # keep-by-default, data dir, lock, mount check, stopped node, down/reset subcommands
scripts/local-stack.sh               # passes down|reset to kind mode
deploy/kind/local.yaml               # extraMounts with a __MICOLD_LOCAL_DATA_DIR__ placeholder
deploy/helm/micold/values.yaml       # hostData.path: "" (opt-in)
deploy/helm/micold/values.schema.json
deploy/helm/micold/templates/_helpers.tpl     # micold.hostData helper
deploy/helm/micold/templates/deployment.yaml  # orchestrator data + daemon-<i> -> hostPath
deploy/helm/micold/templates/postgres.yaml    # data -> hostPath, no volumeClaimTemplates
deploy/helm/micold/templates/pvc.yaml         # not rendered when hostData.path is set
deploy/helm/micold/ci/local.yaml     # hostData.path: /var/micold-local
deploy/helm/micold/files/seed-catalog.sh      # keep an existing catalog
mise.toml                            # local-stack-down, local-stack-reset; description
scripts/tests/local-stack-kind.test.sh, chart-local.test.sh, local-stack.test.sh
scripts/local-stack-kind-live.sh     # CI live: stop, rerun, session still listed
docs/user-guide/web-client.md, docs/development/kube-e2e.md (if it names MICOLD_LOCAL_KEEP)
```

**Structure Decision**: extend the existing kind-mode script and chart; no new script file (down
and reset are subcommands of `local-stack-kind.sh`, reached via `scripts/local-stack.sh`).

## Design

1. **Data dir resolution and checks (FR-005, FR-013)**: resolve `MICOLD_LOCAL_DATA_DIR`, create
   it, then canonicalise it with `cd "$dir" && pwd -P` (symlinks resolved) before writing the kind
   config and before the mount comparison; `mkdir -p` it (mode 0700) and its `postgres`, `orchestrator`, `daemon-<i>`
   subdirectories (mode 0777, so container UIDs 70 and 65532 can write on rootful docker; the
   0700 parent keeps other host users out); probe writability with a temp file. Any failure exits
   1 naming the directory, before `kind create`.
2. **Lock (FR-014)**: the script's first step, before the data dir is resolved or created:
   `exec 9>"${XDG_RUNTIME_DIR:-/tmp}/micold-local.lock"; flock -n 9` (util-linux; Linux only, #1897). The path is fixed per cluster
   (`micold-local`) and outside the data dir, so two runs with different `MICOLD_LOCAL_DATA_DIR`
   still exclude each other, and `down`/`reset` lock even when the data dir is absent. The file is
   never unlinked. Held on fd 9 for the script's lifetime; the kernel releases it on exit or crash,
   so there are no stale locks, PIDs or takeover. Long-lived background children (port-forwards)
   start with `9>&-` so they never hold it after the script exits. `flock` failing: exit 1
   "another local-stack is running; stop it first", before any tool call and before writing
   anything. `down` and `reset` take it too. Tests: a second run while one holds the lock refuses
   and writes nothing; two runs with different data dirs exclude each other; a run after a killed
   holder proceeds; a run proceeds after the script exits while a forward child is still alive;
   `down` and `reset` with the data dir absent exit 0.
3. **Cluster lifecycle (FR-001, FR-002, FR-007, FR-008)**: create with a temp config made from
   `deploy/kind/local.yaml` by substituting the placeholder; the extraMount sets
   `selinuxRelabel: true` (SELinux hosts such as Fedora deny the node otherwise; R3), and
   `local-stack-kind.test.sh` asserts the generated config contains it. Existing cluster: if the node
   container `micold-local-control-plane` is not running, `$RT start` it and `kubectl wait
   node --for=condition=Ready --timeout=120s`; failure prints `mise run local-stack-down` and
   exits 1 (data kept). Exit trap deletes the cluster only when `MICOLD_LOCAL_EPHEMERAL=1`;
   otherwise prints "kept cluster micold-local (mise run local-stack-down removes it; mise run
   local-stack-reset also removes its data at <dir>)". `MICOLD_LOCAL_KEEP` is ignored (now the
   default); docs say so.
4. **Mount check (FR-009)**: on reuse, `$RT inspect micold-local-control-plane` (Go template over
   `.Mounts`) must show destination `/var/micold-local` with source equal to the resolved data dir;
   otherwise exit 1 telling the developer to run `mise run local-stack-down` (covers pre-feature
   clusters and a changed `MICOLD_LOCAL_DATA_DIR`).
5. **Chart (FR-003, FR-004, FR-011)**: `hostData.path` empty renders exactly today's manifests
   (asserted by diffing `helm template` of `ci/default.yaml` and `ci/local.yaml` minus the value
   against main). Set: Postgres volume `data` = `hostPath {path}/postgres, type: Directory`, no
   `volumeClaimTemplates`; orchestrator `data` = `{path}/orchestrator`; `daemon-<i>` =
   `{path}/daemon-<i>`; no PVC. `type: Directory` makes a missing directory a visible pod error
   rather than a silent root-owned create.
6. **Seed (US1)**: `seed-catalog.sh` writes `daemon/projects.json` only when absent, so user
   projects and sessions survive; `daemon.toml` is still regenerated on every start (it carries
   config, not user state, and must follow chart changes); the git repo was already guarded. Process mode uses a fresh temp dir, so it is
   unaffected.
7. **down / reset (FR-006, FR-010, FR-015)**: `down` = lock, `kind delete cluster --name
   micold-local` (exit 0 when absent). `reset` = `down`, then, on both docker and podman, remove the
   container-written subdirectories with
   `$RT run --rm -v "$DIR:/d:z" <node image from local.yaml> rm -rf /d/postgres /d/orchestrator /d/daemon-*`
   (pod UIDs 70 and 65532 are foreign host UIDs on rootful docker and subuids on rootless podman, so
   a host `rm` fails on both; the container's root can remove them; the image is already local
   after a run), then host `rm -rf` the rest. A stub test asserts reset invokes the container
   removal when the host `rm` of those files fails. Absent dir: exit 0. Safety:
   refuse to remove a path that is `/`, `$HOME`, or does not end with a non-empty last component
   (guards a bad `MICOLD_LOCAL_DATA_DIR`).
8. **Helm failure**: diagnostics as today; with keep-by-default nothing is deleted.

9. **State inventory and pod deletion (BUG-2309, FR-016 to FR-018, SC-006)**: `bugs/BUG-2309.md` lists every piece of state, where it
   lives and whether it survives; it is the design's source of truth. Changes: (a) `discover_external_sessions` adopts a structured-capable
   CLI's conversation with `catalog::new_session_kind(provider, None)` (Claude Code: structured, Auto) and keeps terminal for the others;
   (b) `restart_task_of` creates the session with the default kind for the location's provider instead of `NewSessionKind::Terminal`;
   (c) `TaskBook` gets `open(path)` and saves `{boots, rows}` (ids, names, paths, never a token) atomically with `store::write_atomic` after
   each change, to `<data_dir>/orchestrator/task-book.json`; a missing file is an empty book, an unreadable one is moved to `.bak` and
   logged; `link.rs` counts a first-seen boot id as a restart (the #2299/#2300 rule, same text); (d) `tokens::pod_recovery` e2e deletes the
   pod; (e) a chart check that only `run`, `tmp` and `tmp-daemon-<i>` are `emptyDir` when persistence is on.

## Complexity Tracking

None.
