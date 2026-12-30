# Implementation Plan: Auto-compact threshold for coordinator sessions

**Branch**: `task-3cb0808e` | **Date**: 2026-12-30 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/3229-coordinator-auto-compact/spec.md`

## Summary

A new table `[session.coordinator_auto_compact]` (`mode`, `window_tokens`) beside the workers' one. Without it a coordinator is on at
180,000 tokens, which Claude Code compacts near 147K. The setting is one more form of the threshold in the existing `AutoCompact` type, told to
Claude Code as `CLAUDE_CODE_AUTO_COMPACT_WINDOW`. The daemon picks it by the session's stored role at every start and at the respawn after a
crash, and leaves it out whole when the environment already holds a compaction variable. One sentence of the coordinator's role prompt changes.

One milestone, M1. No visual change, no protocol change, no migration.

## Technical Context

**Language/Version**: Rust (stable, the workspace's toolchain)

**Primary Dependencies**: `serde` and `toml`, as today; no new one

**Storage**: none; `daemon.toml` is read, never written

**Testing**: `cargo test` in `micold-core`, `micold-daemon` and `micold-orchestrator`, with stand-in CLIs; by hand with the real Claude Code

**Target Platform**: the daemon in its Kubernetes pod (Linux)

**Project Type**: Rust workspace, `crates/`

**Performance Goals**: none of its own: a start does one more lookup in memory

**Constraints**: what worker and ordinary sessions are started with stays the same, byte for byte (SC-003)

**Scale/Scope**: one setting, two launch sites, 16 requirements

## Constitution Check

| Principle | Before research | After design |
|---|---|---|
| I. Test-First | PASS: each rule is a pure function or a visible launch environment, with a failing test first | PASS: *Test strategy*, with an end-to-end test over a real orchestrator and daemon |
| II. Multi-Session | PASS: decided per session from its own stored role | PASS: added to the environment of one launch; nothing is shared |
| III. Worktrees | PASS: no worktree operation | PASS |
| IV. Kubernetes, user-owned data | PASS: no runtime, no store, nothing leaves the cluster | PASS |
| V. TypeScript client, Rust core | PASS: Rust only | PASS: a threshold is either a percentage or tokens by type |
| VI. Browsers | PASS: nothing in the client | PASS |
| VII. Documentation | PASS: guide in the same pull request | PASS: *Documentation* |
| VIII. Reusable components | PASS: no UI | PASS |
| IX. Domain layout | PASS: the rule is in `sessions` | PASS: `platform` gets no new import of a domain (rule 4): the table's plain struct is declared in `platform/daemon_config`, its meaning in `sessions` (*Design* 1, 2) |

No violation, so no *Complexity Tracking*.

## Project Structure

```text
specs/3229-coordinator-auto-compact/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md
├── contracts/daemon-toml.md     # the table, its messages, what each CLI is started with
└── tasks.md                     # tasks unit

crates/micold-core/
├── src/sessions/auto_compact.rs                      # Threshold, what the coordinator's table means, apply_unless_set
├── src/platform/daemon_config/{mod,validate,tests}.rs  # CoordinatorAutoCompactConfig, the field, V21
├── prompts/coordinator.md                            # one sentence
└── tests/role_prompt_contract.rs
crates/micold-daemon/
├── src/platform/state.rs                             # the choice by role, start and respawn
├── tests/mcp_binding_spawn.rs                        # launch environment by role, in a terminal
├── tests/support/structured.rs                       # the stand-in records the compaction variables
└── tests/respawn_backoff_ladder.rs                   # a crashed coordinator in the structured view
crates/micold-orchestrator/tests/orchestrator/ws_coordinator_runtime.rs  # end to end
docs/user-guide/{daemon-configuration,coordinators}.md
```

**Structure Decision**: extend the files of the workers' setting. No new module: `auto_compact.rs` has 220 lines.

## Design

### 1. The setting (core, `sessions/auto_compact.rs`)

Types and rules: [data-model.md](data-model.md). Keys and messages: [contracts/daemon-toml.md](contracts/daemon-toml.md).

- `AutoCompact::On` holds `threshold: Option<Threshold>`, and `Threshold` is `Pct(u8)` or `Tokens(u64)` (FR-003). The modes are read in one place
  for both tables; `AutoCompact::parse` keeps its signature and results for the workers (FR-001, FR-002, FR-009).
- `impl CoordinatorAutoCompactConfig { fn setting() }` stands here, beside the workers' rule, for the struct that *Design* 2 declares: a domain may
  use `platform`, not the reverse. No mode is `on`, and `on` without `window_tokens` gets `COORDINATOR_WINDOW_TOKENS` = 180,000
  (FR-004, FR-005; research R2). Below `MIN_WINDOW_TOKENS` = 100,000 it is refused, as is a threshold with `default` or `off` (FR-006).
- `env()` maps `Tokens(n)` to `CLAUDE_CODE_AUTO_COMPACT_WINDOW=<n>`. `Off` stays `DISABLE_AUTO_COMPACT=1`, which leaves a manual `/compact`
  (FR-012). Any other CLI gets nothing (FR-011).
- `apply_unless_set(cli, env)`, new: adds the variables only when `env` has none of the CLI's four compaction variables (FR-010; research R3).
  The workers keep `apply`, which looks at the same name only: changing it would change what they start with (FR-009).

### 2. The configuration (core, `platform/daemon_config`)

`mod.rs` declares `CoordinatorAutoCompactConfig` (`mode`, `window_tokens`; only data) and `Session` gets the field `coordinator_auto_compact` of
that type, `#[serde(default)]`. The workers' `AutoCompactConfig` stays where it is. `scripts/checks/check-platform-imports.py` refuses a new path
into `sessions` from any `platform` file, and its baseline is not extended: `validate.rs` and `state.rs` only call `setting()` through the field, and
`daemon_config/tests.rs` names no more than `AutoCompact`, which the baseline has (so `AutoCompact::parse(…)` as the expected value, not `Threshold`). `validate.rs` reports a refusal as `V21` at
`session.coordinator_auto_compact`. The printed error has no key in it, only file, line and message, so the message itself starts with the
setting's name (FR-006). An unknown key (`threshold_pct` here, `window_tokens` in the workers' table) is refused by `deny_unknown_fields`.

### 3. The launch (daemon, `platform/state.rs`)

- `coordinator_auto_compact_for(id, cwd) -> Option<AutoCompact>`: `Some` when `role_of_launch(id, cwd)` is `Role::Coordinator`, with the setting
  of the configuration in force, or that of the field's `Default` when the daemon has no configuration (FR-004, FR-007).
- `start_session`, where `worker_auto_compact_for` is applied today: a coordinator gets `apply_unless_set`, every other session exactly the
  present call. So a coordinator in a task's worktree gets its own setting and not the workers', and an ordinary session gets nothing (FR-009).
  It is one place for new, resumed and restarted sessions, in the structured view and in a terminal.
- `respawn_primary` builds its environment apart from that and applies **no** auto-compact setting today. It gets the coordinator's (FR-007).
  The workers' stays absent there, as today (FR-009); that gap is a follow-up (research R4).
- Both calls come after the whole user environment is assembled (the environment-include script, `[[ai.cli]].env`, the allowlists, the confirmed
  variables), so every source that reaches the session counts (FR-010). `role_of_launch` takes the state lock: neither site holds it.
- The setting is read at each launch, and nothing watches it, so a running coordinator is not touched (FR-008).

### 4. After a compaction

The role prompt is passed with `--append-system-prompt` at every launch and is not part of the conversation, so it stays (FR-013; no code). In
`prompts/coordinator.md`, *Your state area*, "Read all three when you start or resume." becomes "Read all three when you start or resume, and
again after your context was compacted." (FR-014).

### 5. Documentation (FR-015)

- `daemon-configuration.md`: a row in the `[session]` table and a section *Auto-compact of coordinator sessions* after the workers' one: modes, the
  limit, the default and why, about 33K between threshold and compaction point, effect at the next start or resume, the table per CLI, what wins
  over it (a variable of the user's; not what is in Claude Code's own settings: its size option there loses to this setting while it is on, another compaction variable there combines with it), `mode = "default"` as the way back, and the two differences from the workers' setting.
  Ways to override it are `[[ai.cli]].env`, `session.env_allowlist` and the environment-include script. The page says elsewhere that `[session.env]`
  reaches every session, so the section says that a compaction variable in `[session.env]` or `[session.secret_env]` does not reach a session
  today and does not override this setting (research R5).
- `coordinators.md`: one sentence and a link where the session's cost or state area is described.

## Test strategy

| Requirement | Layer | Where |
|---|---|---|
| FR-002 to FR-006, FR-010 to FR-012 | core unit | `auto_compact.rs`: both tables read from TOML and what they mean, default, limits 99,999 and 100,000, `env` per CLI and mode, each of the four variables alone puts the setting aside, also when empty or `0` |
| FR-001, FR-006, SC-005 | core unit | `daemon_config/tests.rs`: V21 for each bad value, message names the setting; unknown keys; a good value of each table is accepted beside the other |
| FR-001, FR-007, FR-009 to FR-011, SC-003 | daemon, stand-in CLI that records its environment | `mcp_binding_spawn.rs`, in a terminal, with both tables set to different values: coordinator, worker, ordinary session, coordinator in a task's worktree, each with its own setting only; fresh, resume, crash respawn; `[[ai.cli]].env` and an allowlisted variable win, the former also at the crash respawn; Copilot, which the sandbox has, gets nothing. `install_recording_cli` and `launched_env` are extended by the four variables |
| FR-007 in the structured view | daemon, structured stand-in | `respawn_backoff_ladder.rs`: a coordinator, started and then respawned after a crash, has the setting at both launches. The stand-in's `env-record` is extended by the four variables |
| FR-008 | daemon | `mcp_binding_spawn.rs`: the configuration changes, the process is the same, the next launch has the new value |
| FR-013, FR-014 | core contract | `role_prompt_contract.rs`; the launch tests of #2894 already show the prompt at start, resume and respawn |
| US1.1 end to end | real orchestrator and daemon over sockets, stand-in CLI | `ws_coordinator_runtime.rs`: a coordinator started over `/api/ws`, in the structured view, has the default window |
| SC-001, SC-002, SC-004 | real Claude Code, by hand | [quickstart.md](quickstart.md) B |
| FR-015 | docs build in CI, review | |

The existing tests of the workers' setting stay as they are, but for the shape of `On`: they are the proof of FR-009.

## Follow-ups (not in this plan)

- A worker loses `[session.worker_auto_compact]` when it is respawned after a crash (research R4).
- `[session.env]` and `[session.secret_env]` are documented for every session, but no launch reads them (research R5).
- The workers' `threshold_pct` on models with a 1M window (already in the ledger).
