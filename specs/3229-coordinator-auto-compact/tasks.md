# Tasks: Auto-compact threshold for coordinator sessions

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/daemon-toml.md](contracts/daemon-toml.md), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). Write each test task first, see it fail, then implement. A guard test (US3) pins behaviour that must not
change: prove it by breaking the choice it guards once and seeing it fail.

No setup tasks: no new crate, dependency or tool.

## Phase 2: Foundational

- [X] T001 [B1] In the tests of `crates/micold-core/src/sessions/auto_compact.rs`, write failing tests for the new shape `On { threshold: Option<Threshold> }`
  with `Threshold::Pct(u8)` (1 to 95) and `Threshold::Tokens(u64)` (at least 100,000): `Tokens(180000).env(ClaudeCode)` is
  `CLAUDE_CODE_AUTO_COMPACT_WINDOW=180000`, every other CLI gets nothing, and `Off` stays `DISABLE_AUTO_COMPACT=1`. Change the existing tests only for
  the shape of `On` (they prove FR-009).
- [X] T002 [B1] In `crates/micold-core/src/sessions/auto_compact.rs`, add `Threshold`, `MIN_WINDOW_TOKENS = 100_000` and `COORDINATOR_WINDOW_TOKENS = 180_000`,
  and change `On` and `env()` to match. `AutoCompact::parse` keeps its signature and results. Adapt the `Ok(AutoCompact::On { .. })` expectation in
  `v21_the_worker_auto_compact_default_is_validated` in `crates/micold-core/src/platform/daemon_config/tests.rs` without naming `Threshold` there
  (`AutoCompact::parse(…)` as the expected value).

## Phase 3: User Story 1 - A coordinator stays cheap without any setup (P1) 🎯 MVP

**Goal**: with nothing configured, a Claude Code coordinator starts with a window of 180,000 tokens and is told to re-read its notes after a compaction.

**Independent Test**: start a coordinator on a configuration without the table and read what it was started with.

- [X] T003 [P] [US1] [B2] In the tests of `crates/micold-core/src/sessions/auto_compact.rs`, write a failing test: `[session.coordinator_auto_compact]` read
  from TOML as absent, empty, or `mode = "on"` without `window_tokens` means `On` with `Tokens(180000)`.
- [X] T004 [P] [US1] [B3] In `crates/micold-daemon/tests/mcp_binding_spawn.rs`, extend `install_recording_cli` and `launched_env` to record the four
  compaction variables (`CLAUDE_CODE_AUTO_COMPACT_WINDOW`, `CLAUDE_AUTOCOMPACT_PCT_OVERRIDE`, `DISABLE_AUTO_COMPACT`, `DISABLE_COMPACT`), unset all
  four in `Sandbox::new` (the test process may carry them), and write failing tests: a coordinator in a terminal has
  `CLAUDE_CODE_AUTO_COMPACT_WINDOW=180000` at a fresh start, a resume and a crash respawn, with and without a daemon configuration.
- [X] T005 [P] [US1] [B3] Extend the `env-record` of `crates/micold-daemon/tests/support/structured.rs` by the same four variables and, in
  `crates/micold-daemon/tests/respawn_backoff_ladder.rs`, write a failing test: a coordinator in the structured view has the default window at its
  start and at the respawn after a crash. Take the four variables out of the test's own environment first.
- [X] T006 [US1] [B4] After T005 (this test binary includes that stand-in by `#[path]`), in `crates/micold-orchestrator/tests/orchestrator/ws_coordinator_runtime.rs`, write a failing end-to-end test: a coordinator
  started over `/api/ws`, in the structured view, has `CLAUDE_CODE_AUTO_COMPACT_WINDOW=180000` in its `env-record`.
- [X] T007 [P] [US1] [B5] In `crates/micold-core/tests/role_prompt_contract.rs`, write a failing test: the coordinator prompt says to read `memory.md`,
  `decisions.md` and `notes/` when it starts or resumes, and again after its context was compacted (FR-014).
- [X] T008 [US1] [B2] Declare `CoordinatorAutoCompactConfig` (`mode: Option<String>`, `window_tokens: Option<i64>`, `deny_unknown_fields`, only data) in
  `crates/micold-core/src/platform/daemon_config/mod.rs`, add `Session::coordinator_auto_compact` with `#[serde(default)]`, and give it `setting()`
  in `crates/micold-core/src/sessions/auto_compact.rs`, for the default only (T003). `platform` gains no import of a domain
  (`scripts/checks/check-platform-imports.py`).
- [X] T009 [US1] [B3] [B4] In `crates/micold-daemon/src/platform/state.rs`, add `coordinator_auto_compact_for(id, cwd) -> Option<AutoCompact>`: `Some` when
  `role_of_launch` is `Role::Coordinator`, from the configuration in force, else from the field's `Default`. Apply it in `start_session`, in place of
  the workers' call for a coordinator only, and in `respawn_primary` (with `apply` here; T015 replaces it with `apply_unless_set`), after the whole user environment is assembled and without the state lock held.
- [X] T010 [P] [US1] [B5] In `crates/micold-core/prompts/coordinator.md`, change "Read all three when you start or resume." to "Read all three when you
  start or resume, and again after your context was compacted."
- [X] T011 [P] [US1] In `docs/user-guide/daemon-configuration.md`, add the `session.coordinator_auto_compact` row to the `[session]` table and a section
  *Auto-compact of coordinator sessions* after the workers' one: the default 180,000 and why, about 33K between it and the compaction point near 147K.
  In `docs/user-guide/coordinators.md`, add one sentence and a link where the session's state area is described.

**Checkpoint**: the default reaches every coordinator start.

## Phase 4: User Story 2 - Choose another compaction point, or the CLI's own (P2)

**Goal**: `mode` and `window_tokens` work, bad values are refused, and a compaction variable of the user's wins.

**Independent Test**: set each mode, start a coordinator, compare what it was started with; write bad values and read the refusals.

- [X] T012 [P] [US2] [B6] In the tests of `crates/micold-core/src/sessions/auto_compact.rs`, write failing tests for every row of data-model.md, *What the
  coordinator's table means* (99,999 refused as `WindowTokens`, 100,000 accepted, no upper limit, zero and negative refused, a threshold with
  `default` or `off` refused, unknown mode refused), and for `apply_unless_set`: each of the four variables alone leaves the environment as it was,
  also when empty or `0`.
- [X] T013 [P] [US2] [B7] In `crates/micold-core/src/platform/daemon_config/tests.rs`, write failing tests: `V21` at `session.coordinator_auto_compact` for
  each bad value of contracts/daemon-toml.md (test names start with `v21_` and contain `auto_compact`), with a message that starts with the setting's name; `threshold_pct` in this table and `window_tokens`
  in the workers' table are refused as unknown keys; a good value of each table is accepted beside the other. Only the `V21`
  tests can be red: the unknown-key and side-by-side tests are guards that T008 already satisfies; prove the unknown-key ones by removing the
  `deny_unknown_fields` they rest on once, and the side-by-side one by renaming the `coordinator_auto_compact` field once.
- [X] T014 [US2] [B8] In `crates/micold-daemon/tests/mcp_binding_spawn.rs`, write failing tests: a configured `window_tokens` reaches the coordinator;
  `off` gives `DISABLE_AUTO_COMPACT=1` alone; `default` gives none of the four; a compaction variable from `[[ai.cli]].env` and one from an
  allowlisted variable each arrive alone, the `[[ai.cli]].env` one (a percentage, so the names differ) at a fresh start and again
  at the respawn after a crash; after a configuration change the running process is the same and the next launch has the new value (FR-008).
- [X] T015 [US2] [B6] [B7] [B8] In `crates/micold-core/src/sessions/auto_compact.rs`, complete `CoordinatorAutoCompactConfig::setting()` (read the modes in one place
  for both tables), add `AutoCompactError::WindowTokens(i64)`, and add `apply_unless_set(cli, env)`; `apply` stays as it is for the workers.
  In `crates/micold-core/src/platform/daemon_config/validate.rs`, report a refusal as `V21` at `session.coordinator_auto_compact`, the message
  starting with that name. In `crates/micold-daemon/src/platform/state.rs`, use `apply_unless_set` for the coordinator at both launch sites.
- [X] T016 [US2] Complete the section in `docs/user-guide/daemon-configuration.md` (FR-015): the three modes, the limit of 100,000, the difference from
  the workers' setting (no mode is `on`; `on` without a threshold is the default), effect at the next start or resume, the table per CLI, what wins over
  it (`[[ai.cli]].env`, `session.env_allowlist`, the environment-include script; not the CLI's own settings, which combine with it), `mode = "default"`
  as the way back; that a size set with Claude Code's own size option in its own settings loses to this setting while it is on and
  applies again with `default`; and that a compaction variable in `[session.env]` or `[session.secret_env]` does not reach a session today (research R5). Correct what the page's workers' row and section then say wrongly: that a variable in
  `[session.env]` wins, that other sessions are not touched, and that a per-coordinator setting follows.

## Phase 5: User Story 3 - Nothing else changes (P2)

**Goal**: workers, ordinary sessions and CLIs without a control start as before.

**Independent Test**: with two different settings, start each kind of session and compare with what it got before the change.

- [X] T017 [US3] [B9] In `crates/micold-daemon/tests/mcp_binding_spawn.rs`, add guard tests with both tables set to different values: a worker gets the
  workers' variable only; an ordinary session gets none; a coordinator in a task's worktree gets the coordinator's only; a Copilot coordinator starts
  without error and gets none. Cover each mode of the coordinator's setting for the worker and the ordinary session (SC-003), fresh and resumed. A worker and an ordinary session get at a crash respawn what they got
  before (nothing), with both tables set; a session a user opened in a task's worktree gets the workers' setting.

## Phase 6: Polish (close unit, no code)

- [ ] T018 Run [quickstart.md](quickstart.md) B with the real Claude Code and record what it showed (SC-001, SC-002, SC-004), or record that it was not
  run and why.

## Dependencies

T001 → T002 → US1 (T003 to T007 before T008 to T011) → US2 (T012 to T014 before T015, T016) → US3 (T017) → T018.

## Parallel examples

US1: T003, T004, T005 and T007 touch different files; T010 and T011 too. US2: T012 and T013.

## Implementation Strategy

One pull request: the plan cuts one milestone. MVP is US1; US2 and US3 follow in the same branch.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Coordinator auto-compact setting 🎯 MVP

- **Tasks**: T001–T017
- **Deliverable**: a Claude Code coordinator starts with an auto-compact window of 180,000 tokens, or with what `[session.coordinator_auto_compact]` says.
- **Satisfies**: US1 acceptance scenarios 1–4; US2 1–6; US3 1–3; FR-001 to FR-016
- **Verify**: [quickstart.md](quickstart.md) A, and B step 1 where a signed-in Claude Code is at hand
- **Depends on**: —
- **Tier**: full
