# Implementation Plan: MCP chooses model, effort and permission mode for new sessions

**Branch**: `claude/project-thread-kkz7cd` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

**Input**: GitHub issue #2226.

## Summary

`create_session` and `create_worktree` (inside `start`) gain optional `model`, `effort`,
`permission_mode`, `confirm_bypass`. Parsing and validation live in `micold-core::mcp::tools`
(render-free, unit-tested); the daemon applies them in `mcp/tools.rs` through the creation path the
web client already uses: `DaemonState::create_session_in_mode` (kind Structured + mode) then the
stored picks `keep_model` / `keep_effort` (made `pub(crate)`, see Design 2), then the fresh start. Today MCP creates only Terminal
sessions (`ops::create_session_with_prompt` -> `DaemonState::create_session`); a parameter makes it
Structured. **#2225 has not landed on main** (checked after `git merge origin/main`: up to date,
no #2225 commit). The plan touches only the parameter path, so #2225 later changes the
no-parameter kind default without conflict (FR-012); a no-parameter call is not edited here.

## Technical Context

**Language/Version**: Rust (workspace edition as in `Cargo.toml`). **Dependencies**: existing only
(`serde_json`, `micold-core`, `micold-daemon`). **Storage**: the existing catalog (session `kind`,
`permission_mode`, `model`, `effort` fields); no new field (spec Key Entities). **Testing**: core
unit tests; in-process e2e `crates/micold-daemon/tests/mcp_session_parameters.rs`. **Target**:
Linux daemon. **Constraints**: no new daemon wire message; validation before any write (FR-007).

## Constitution Check

- **I Test-First**: PASS. Tasks order a failing e2e and core parser tests before each code change.
- **II Multi-Session**: PASS. State is the session's own existing fields; nothing shared.
- **III Worktree Integration**: PASS. `create_worktree` creates the worktree and its session as
  today; validation runs before the worktree exists (FR-007), so no stray worktree.
- **IV Local-First**: PASS. No network, no service; local daemon only.
- **V TS/RN client, Rust core**: PASS. Rust only; no client change (spec Out of scope).
- **VI Linux/Web reach**: PASS. No browser surface; daemon is Linux.
- **VII Documentation**: PASS. `docs/user-guide/agent-tools.md` and the tool descriptions updated
  in the same change (spec Assumptions).
- **VIII Reusable UI**: N/A (no UI).

No violations; Complexity Tracking is empty.

## Project Structure

```text
specs/2226-mcp-session-parameters/
  plan.md  research.md  data-model.md  quickstart.md  contracts/mcp-tools.md  tasks.md (next unit)

crates/micold-core/src/mcp/tools.rs     # SessionParameters type + parser (extend)
crates/micold-daemon/src/mcp/tools.rs   # create_session / create_literal/derived_worktree apply it
crates/micold-daemon/src/ops.rs         # NewSession gains `parameters`; create_session_with_prompt
crates/micold-daemon/tests/mcp_session_parameters.rs   # new e2e; wired in Cargo.toml [[test]]
docs/user-guide/agent-tools.md          # document the arguments
```

**Structure Decision**: extend the existing MCP layers; no new crate or module except the one test
file.

## Design

1. **Core (`micold-core::mcp::tools`)**: new `SessionParameters { model: Option<ModelChoice>,
   effort: Option<EffortChoice>, permission_mode: Option<PermissionMode>, confirm_bypass: bool }`
   with `fn forces_structured(&self)` (true iff model, effort or permission_mode is `Some`;
   `confirm_bypass` alone is false) and `fn audit_fields()`. Parser `session_parameters(args)`
   reuses `ModelName::parse` (FR-004), `EffortLevel::parse` (FR-003) and a new
   `parse_permission_mode` for the five names (FR-002). Bypass without `confirm_bypass: true` is a
   parse refusal naming `confirm_bypass` (FR-005). `default` model/effort map to the `Default`
   choice. `Operation::CreateSession` gains `parameters: SessionParameters`; `StartSession` gains
   the same field. Schemas and descriptions list accepted values (FR-001).
2. **Daemon create path**: `ops::NewSession` gains `parameters: &SessionParameters`.
   `create_session_with_prompt` picks `SessionKind::Structured` when `forces_structured()`, else
   the kind it picks today (#2225's seam; unchanged), and calls `create_session_in_mode` with
   `parameters.permission_mode` or, for a structured session with none, `PermissionMode::Auto`
   (FR-011). Model/effort are stored with `keep_model`/`keep_effort` after the record exists and
   before `start_announced`, so the first launch carries them (FR-009). `keep_model` and
   `keep_effort` are private `DaemonState` fns (`state.rs:5800`, `:5857`): the plan makes them
   `pub(crate)` (no new public entry). Both only write the catalog row (`set_model` /
   `set_effort`) and broadcast the catalog when it changed; neither sends a control request, so
   storing a pick on a never-started session reaches no CLI (the first launch reads it through
   `launch_identity`). A failed store rolls back with `DaemonState::delete_session`
   (`state.rs:7401`, public): it archives the just-created record, removes live state and calls
   `broadcast_origin_events`, so clients see the catalog row appear and disappear; `remove_session`
   (`:8725`) only drops live process state and is not the rollback. `create_worktree_with_session`
   (`StartDefinition`) carries the same parameters.
3. **Refusals before writes (FR-006, FR-007)**: in `mcp/tools.rs::create_session` and the worktree
   start path, before the occupancy check/worktree creation: a forcing parameter with a CLI whose provider
   `structured_args()` is `None` is refused with the existing structured-mode refusal sentence
   (`ModeRefusal::NotStructured`). Parse errors (bad value, unconfirmed Bypass) already arrive
   before any state is touched.
4. **Reply (FR-010)**: `session_reply` adds `permission_mode`, `model`, `effort` read from the
   catalog row when `forces_structured()`.
5. **Audit (FR-013)**: `Operation::audit_target`/audit line gains the parameter names and values
   (never the prompt) when `forces_structured()`, plus `bypass` marker whenever the created mode is
   Bypass.

## Requirement map

| FR | Where | Test layer |
|---|---|---|
| FR-001 | core schema + descriptions | core unit (schema lists values) |
| FR-002/003/004/005 | core parser | core unit, e2e refusals |
| FR-006/007 | daemon `create_session`, worktree start | e2e (catalog + worktree list unchanged) |
| FR-008/009 | ops create path | e2e (daemon state, `argv-record` launch args) |
| FR-010 | `session_reply` | e2e reply JSON |
| FR-011/012 | create path default branch | e2e no-parameter call; existing tests unchanged |
| FR-013 | audit line | e2e in the style of `mcp_audit_log.rs` |
| FR-014 | `tests/mcp_session_parameters.rs` | in-process e2e |

## E2E design (FR-014)

New `mcp_session_parameters.rs`, patterned on `mcp_default_prompt.rs` (Sandbox, `ENV` mutex,
`support/mcp.rs` helpers) but using the structured stand-in `fake_stream_cli()` from
`support/structured.rs` (which records argv in `argv-record`, as `structured_permission_mode.rs`
does) because only structured sessions have these flags. Cases: each of the five modes (daemon
mode via the session list and the launch's `--permission-mode` value or absence); model; effort;
all three; `create_worktree` with `start`; refusals (bad mode, bad effort, blank model, bypass
unconfirmed, non-structured CLI, bad worktree parameter) with an unchanged catalog and worktree
list; no-parameter call keeps main's kind and has no `--model`/`--effort`; audit line content.

## Risks

Auto mode needs the daemon's `permission-auto` capability (#2206); the e2e asserts the
stand-in's launch, and the CLI-side fallback to Default is unchanged. If #2225 lands first, the
no-parameter branch in step 2 is the only merge point.
