# Implementation Plan: Sessions started in worktrees get a git identity and the autopilot toolchain

**Branch**: `claude/project-thread-sdbhwh` | **Date**: 2026-12-07 | **Spec**: [spec.md](spec.md) | **Issue**: #2247

## Summary

Three milestones, each shipping the end-to-end test that would have caught its gap (spec, *End-to-end acceptance*):

- **M1 identity**: a project's `git_identity` already reaches the daemon in the `WorkOrder`; `work_orders::accept` drops it. Turn it into the four `GIT_AUTHOR_*`/`GIT_COMMITTER_*` values held with the task's session environment (`DaemonState::begin_task`, the place that already feeds every shell, AI-CLI and setup spawn through `passed_env_for`). Environment values override every git config, so nothing is written (FR-002, SC-004).
- **M2 image tools**: extend `scripts/image-binaries.list` with a third `session` field, install `jq python3 procps mise` (plus the C toolchain `cargo` needs through mise) in the `daemon` stage of `Dockerfile.orchestrator`, reuse the basic image's pinned `mise` (one pin file, not two).
- **M3 preflight message**: `preflight.sh` reads its tool set from the list, prints one line per missing tool with an install hint, suppresses follow-on problems, and decides "has an identity" with `git var` under `user.useConfigOnly=true`.

## Technical Context

**Language/Version**: Rust 1.97 (builder image `rust:1.97-bookworm`), bash, Debian 12 bookworm packages.
**Primary Dependencies**: existing crates only: `micold-core` (`project_registry::GitIdentity`, `work_order::WorkOrder`, `session_env`), `micold-daemon` (`work_orders.rs`, `state.rs` `begin_task`/`passed_env_for`, `credential_config.rs`). No new crate.
**Storage**: none new. The identity stays in the registry (`projects.json`/Postgres, #2126); the daemon holds it in memory per task, as it holds the task's token environment.
**Testing**: `cargo test` core and daemon unit/integration tests; shell tests under `scripts/tests/`; kind e2e through `scripts/local-stack-session-probe.sh`; `scripts/image-smoke.sh` on the daemon image.
**Target Platform**: Linux daemon image (amd64 and arm64); preflight also runs on a user's host (bash).
**Project Type**: Rust workspace + scripts + container image.
**Performance Goals**: none. Image growth: `jq`, `procps`, `python3` (about 50 MB), `mise` binary (about 30 MB) plus the C toolchain; recorded in research R3.
**Constraints**: no git config written; identity never through a shell string; one tool list; no force-push, no network at session start.
**Scale/Scope**: one daemon, several projects at once (Principle II).

## Constitution Check

*GATE passed before research; re-checked after design (no change).*

| Principle | Verdict | How |
|---|---|---|
| I. Test-First | PASS | Every milestone lists its failing test first (below, *Test strategy*); `tasks.md` orders test tasks before code (`speckit-tdd-plan`). |
| II. Multi-Session | PASS | Identity is held per task and per `cwd` in `task_session_env`, never in the daemon's or HOME's git config. Two projects at once get two identities (US1 scenario 4, tested). |
| III. Worktree Integration | PASS | The session's worktree is where it commits; no manual git step; the repository's config file is never written. |
| IV. Local-First (NON-NEGOTIABLE) | PASS | No remote service: the identity is already in the local registry or the orchestrator's own storage; applying it is an environment value. Image tools need no network at run time; only the first `mise run` of a session does (spec *Assumptions*). |
| V. TS+RN client, Rust core | PASS | No client change. The pure identity-to-environment mapping is Rust in `micold-core`; an invalid identity is unrepresentable (`GitIdentity::new` is the only constructor path for registry writes; the mapping takes `&GitIdentity`). |
| VI. Linux daemons, web reach | PASS | Linux image only; no web surface (spec *Edge Cases*). |
| VII. Documentation | PASS | M1 updates `docs/daemon.md` (session environment: git identity) and M3 the autopilot preflight docs; M2 the daemon-image paragraph of `docs/user-guide/kubernetes-daemons.md`. Doc tasks are in the milestone, not after. |
| VIII. Reusable UI | PASS (N/A) | No UI. |

No violations: Complexity Tracking is empty.

## Requirement map

| Requirement | Where it lands | Contract / entity |
|---|---|---|
| FR-001 | `work_orders::accept` passes the order's `git_identity` into `begin_session_task`; `begin_task` stores the four pairs with the task's env; `ai_cli_env_for`, `shell_env_for`, `setup_env_for` already merge `passed_env_for` | data-model.md *Session git environment* |
| FR-002 | Environment only: no `git config` call anywhere; test reads the config files before and after (SC-004); the pairs are reserved names so an allowlist cannot override them (`session_env::ALSO_RESERVED`) | data-model.md |
| FR-003 | `accept` logs one `tracing::warn!` and returns the same line in the acknowledgement of the order, once per start (clarification Q1); empty name or email counts as none, via `GitIdentity::new` revalidation | contracts/session-git-environment.md |
| FR-004 | `Vec<(String, String)>` values handed to `Command`/`CommandBuilder::env`; the mapping function has no `format!` into a command line | contracts/session-git-environment.md |
| FR-005 | `Dockerfile.orchestrator` `daemon` stage installs `jq python3 procps` (apt) and `mise` (pinned binary, shared pin); `cargo` through `mise` (research R2) | contracts/tool-list.md |
| FR-006 | `scripts/image-binaries.list` third field `session`; `image-smoke.sh` unchanged for the second field; `image_binaries.rs` already reads the first word only; a new drift test `scripts/tests/preflight-tool-list.test.sh` | contracts/tool-list.md |
| FR-007 | `preflight.sh` per-tool lines with a hint column from the list | contracts/preflight-output.md |
| FR-008 | No change (Out of Scope); a test asserts `gh` behaviour is untouched by M1 only through the existing probe steps | n/a |
| FR-009 | `preflight.sh` identity check | contracts/preflight-output.md |

## Project Structure

### Documentation (this feature)

```text
specs/2247-session-environment/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── session-git-environment.md
│   ├── tool-list.md
│   └── preflight-output.md
└── tasks.md            # next unit
```

### Source code (repository root)

```text
crates/micold-core/src/project_registry.rs        # GitIdentity::env_pairs() (new, pure)
crates/micold-core/src/session_env.rs             # reserve the four GIT_* names (ALSO_RESERVED)
crates/micold-daemon/src/work_orders.rs           # pass order.git_identity, report none (FR-003)
crates/micold-daemon/src/state.rs                 # begin_task takes the identity pairs into task_session_env
crates/micold-daemon/tests/                       # session_git_identity.rs: real git commit under the env
scripts/local-stack-session-probe.sh              # per-route commit + author/committer check
scripts/image-binaries.list                       # third field `session`, new rows
scripts/image-smoke.sh                            # prints the tag; behaviour unchanged
scripts/autopilot/preflight.sh                    # list-driven tools, one line each, git var identity
scripts/tests/preflight.test.sh                   # rewritten expectations (FR-007, FR-009)
scripts/tests/preflight-tool-list.test.sh         # new drift test
Dockerfile.orchestrator                           # daemon stage: tools + mise
packaging/basic/mise.sha256                       # unchanged; read by the daemon stage too
docs/daemon.md, docs/user-guide/kubernetes-daemons.md
```

**Structure Decision**: extend the existing seams (`begin_task`, `image-binaries.list`, `preflight.sh`); add no module and no second list.

## Milestones

Each milestone is one PR; a milestone's test is written first and is red on `main`.

### M1: identity (US1; FR-001 to FR-004)

- Core: `GitIdentity::env_pairs(&self) -> [(String, String); 4]` (pure) and unit tests: values pass through unchanged for quotes, newline-free names with a leading `-`; four names; two identities do not share state.
- Daemon: `begin_task` gains the optional identity; `work_orders::accept` and `hold_location` pass `order.git_identity`; no identity logs and acks once. Daemon test `session_git_identity.rs`: build a `DaemonState`, begin a task with an identity, spawn a shell through `shell_env_for`, run a real `git commit` in a temp repo whose own config names someone else; assert `%an,%ae,%cn,%ce` equal the identity, and the repo config file and a fake HOME's `.gitconfig` are byte-identical afterwards (FR-002, SC-004). A second task in another cwd with another identity commits concurrently (US1.4).
- Route audit test: a table of the four routes (app `SessionCreate`, MCP `create_session`, work order, resume re-hand-over, `directory.rs` near line 1595) each asserting it reaches `begin_task` with the order's identity (research R1 records which function each route passes).
- E2E (the test that would have caught #2247): extend `scripts/local-stack-session-probe.sh`: for each route, a scripted session commits in a worktree and the probe reads `git log --format=%an,%ae,%cn,%ce`; include a worktree whose repo config has another identity, and the daemon-0 restart (BUG-2216) before the resume route; a no-identity project must show the named message and a failing commit.
- Docs: `docs/daemon.md`.

### M2: image tools (US2; FR-005, FR-006)

- Test first: `scripts/tests/image-smoke.test.sh` gains a case where the stub image lacks `jq` and the smoke test must fail naming it; `scripts/tests/preflight-tool-list.test.sh` (drift: every tool `preflight.sh` names appears in the list with the `session` tag, and the other direction); `image_binaries.rs` gets a case that a three-field row still parses.
- Change: `image-binaries.list` rows `jq daemon session`, `python3 daemon session`, `mise daemon session`, `uptime daemon session`, `cargo host session # through mise`, and `git`/`gh` get `session`; header reworded (spec FR-006). `Dockerfile.orchestrator` installs `jq python3 procps` and the C toolchain mise's Rust needs, and `mise` from the shared pin.
- E2E: `scripts/image-smoke.sh` on the built `daemon` target (CI's existing image job), and the probe's existing `kx` block gains `kx uptime`, `kx jq --version`, `kx mise --version` so the kind stack proves the same.
- Docs: `docs/user-guide/kubernetes-daemons.md`.

### M3: preflight message (US3, US2 scenario 3; FR-007, FR-009)

- Test first: `scripts/tests/preflight.test.sh` cases: three tools missing gives exactly three lines each with a hint; `mise` missing with `cargo` present gives the `mise` line and no `mise.toml` trust line; `mise` present and `cargo` absent gives no `cargo` line; only `GIT_AUTHOR_EMAIL`/`GIT_COMMITTER_EMAIL` set (and name) gives no identity problem; no identity anywhere still reports it (the `git var` auto-detect trap, with `user.useConfigOnly=true`).
- Change: `preflight.sh` reads the list; the script resolves the list relative to its own path.
- E2E: the shell test above is the end-to-end run (the real script, a restricted `PATH`); plus the probe runs `preflight.sh` in daemon-0 for a project identity session and asserts no tool or identity problem (`gh auth status` may remain, #2126).
- Docs: `.claude/skills/speckit-autopilot` preflight mention and `docs/development` note if one exists (task finds it).

## Test strategy

| Requirement | Layer |
|---|---|
| FR-001, FR-004 | core unit (mapping), daemon integration with a real `git` (`tests/session_git_identity.rs`), kind probe per route |
| FR-002, SC-004 | daemon integration: config files byte-identical; reserved-name unit test in `session_env` |
| FR-003 | daemon unit (log line and ack text once); probe no-identity case |
| FR-005, FR-006 | `image-smoke.test.sh` (stub runtime), `preflight-tool-list.test.sh`, `image_binaries.rs`, CI image smoke |
| FR-007, FR-009 | `preflight.test.sh` (real script, stand-in `PATH`) |
| Geometry gates, quickstart visual pass | not applicable: no UI |

## Complexity Tracking

None.
