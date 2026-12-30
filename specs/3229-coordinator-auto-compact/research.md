# Research: auto-compact threshold for coordinator sessions

Checked on 2026-12-30 against Claude Code 2.1.358 and the code at `origin/main`. "Seen" means the output of
`<variables> claude -p --model <m> "/context"`, which prints the window the CLI works with and the room it keeps free, without a model turn.

## R1. How the threshold is told to Claude Code

**Decision**: `CLAUDE_CODE_AUTO_COMPACT_WINDOW=<tokens>`, key `window_tokens`, at least 100,000, no upper limit.

| Seen (sonnet unless named) | Window | Autocompact buffer |
|---|---|---|
| nothing set, no credential | 1M | 33K |
| `…WINDOW=180000`; also with haiku and opus | 180K | 33K |
| `…WINDOW=400000` (haiku) | 400K | 33K |
| `…WINDOW=90000` | 100K, with the warning "treats it as the 100k minimum" | 33K |
| `CLAUDE_CODE_DISABLE_1M_CONTEXT=1` (a 200K window) with `…WINDOW=180000` / `500000` | 180K / 200K, no error | 33K |
| `DISABLE_AUTO_COMPACT=1` | 1M | none; a 3K "Compact buffer" for the manual one |

So the number means the same on each model, a larger one is capped at the model's window, and compaction starts at the window less 33K. The issue's
evidence agrees: a 400K window compacted near 367K. An actual compaction was not run here; quickstart B does.

**Rationale**: the target is a number of tokens (FR-003). The key says what the number is: the window the CLI is told, not the compaction point,
so it stays right when a version changes the 33K.

**Rejected**:
- `CLAUDE_AUTOCOMPACT_PCT_OVERRIDE`: another number of tokens on each model.
- A key that names the compaction point, with Micold adding 33K: wrong as soon as the CLI changes the distance.
- `autoCompactWindow` in a settings file: Claude Code has it, but the workers' setting uses the environment, and the variable takes precedence.

## R2. The default

**Decision**: 180,000, which compacts near 147K.

**Rationale**: inside the band of SC-001 (135K to 165K), and fits a 200K window.

**Rejected**: 183,000 (150K to the token, but the 33K is the CLI's and may move); 150,000 (compacts near 117K, more often than the issue asks); no
default (the gain then needs a setup, against US1).

## R3. Which variables put the setting aside

**Decision**: for Claude Code `CLAUDE_CODE_AUTO_COMPACT_WINDOW`, `CLAUDE_AUTOCOMPACT_PCT_OVERRIDE`, `DISABLE_AUTO_COMPACT` and `DISABLE_COMPACT`.
Any of them, whatever its value, and Micold adds none.

**Rationale**: FR-010. These are the names in the CLI's binary that decide whether or when it compacts. `/context` does not show what a percentage
does, so how a percentage and a window combine was not seen here; with the setting aside it does not matter.

**Rejected**:
- The workers' rule (only the same name counts): a user's percentage would work together with the default window.
- Any name that contains `COMPACT`: would count names that a later version uses for something else.
- `CLAUDE_CODE_DISABLE_1M_CONTEXT` and `CLAUDE_CODE_MAX_CONTEXT_TOKENS`: they size the model's window. Seen: the first works together with the
  setting (R1), the second changed nothing on sonnet.

## R4. Where it is applied

**Decision**: at the two places that start an AI CLI, `start_session` and `respawn_primary` in `crates/micold-daemon/src/platform/state.rs`, by
`role_of_launch`.

**Finding**: `worker_auto_compact_for` has one caller, `start_session`. `respawn_primary` builds its environment with `ai_cli_env_for` and applies
nothing, so a worker that crashed comes back without its setting.

**Rationale**: FR-007 wants the coordinator's setting after a crash. FR-009 and SC-003 want workers unchanged, so their gap is filed and not mended here.

**Rejected**:
- In `ai_cli_env_for`: it does not know the session, and also serves checks that start nothing.
- One function for both roles and both places: mends the workers' respawn, against FR-009.
- By worktree, as for workers: a coordinator can stand in a task's worktree (spec, *Terms*).

## R5. What reaches a session from the user

**Finding**: the environment is assembled from the environment-include script, `[[ai.cli]].env`, the daemon-wide and the task's allowlist and the
confirmed variables of the project's workers. `[session.env]` and `[session.secret_env]` are not in it: they are parsed, validated and printed, and
only the daemon's own proxy settings read them (`session_extras/mod.rs`, `Egress::of`). `specs/1533-start-script/spec.md` noted at its close that
only the tiers that exist in the code are applied.

**Decision**: look at the assembled environment, not at the configuration. A variable in `[session.env]` does not reach the coordinator, so it is
not one that it "would start with" (spec, *The user's compaction variable*), and the setting applies. When `[session.env]` is delivered one day,
before the same point, it counts without a change here. The guide's section on this setting says that `[session.env]` does not override it today, because the same page says
elsewhere that it reaches every session. US2 scenario 6 is tested with `[[ai.cli]].env` and an allowlisted variable.

**Rejected**:
- Deliver `[session.env]` here: changes what every session is started with, against SC-003; it is a defect of its own.
- Count a name in `[session.env]` although it is not delivered: the coordinator would get neither the user's variable nor the setting.

## R6. The type

**Decision**: one `AutoCompact` with `Threshold::{Pct, Tokens}`; a config struct per table.

**Rationale**: the issue asks for one mechanism, shared with #2940. A struct per table lets serde refuse the other table's key.

The coordinator's struct is declared in `platform/daemon_config` and gets its `setting()` in `sessions/auto_compact.rs`. Principle IX, rule 4, forbids a
new import of a domain from `platform`, and `scripts/checks/check-platform-imports.py` refuses one by the item's full path: seen with the struct in
`sessions`, it exits 1 and names `crate::sessions::auto_compact::CoordinatorAutoCompactConfig`.

**Rejected**:
- A second enum for coordinators: two copies of the modes and of `env`.
- One struct with both keys: a check by hand for what serde does.
- The struct beside the workers' one in `sessions`: a new import from `platform`. The workers' one is in the check's baseline, which may only shrink.
