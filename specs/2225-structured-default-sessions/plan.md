# Implementation Plan: Structured is the default session kind

**Branch**: `claude/project-thread-qhnep7` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)
**Input**: Feature specification from `specs/2225-structured-default-sessions/spec.md`

## Summary

Move the "terminal unless asked" default out of every create path and into one core decision:
`structured: Option<bool>` resolved by a pure function in `micold-core`
(`session::resolve_new_kind`, [data-model.md](data-model.md)). Omitted ⇒ `Structured` for Claude
Code, `Terminal` for other CLIs and plain shell; `Some(false)` ⇒ `Terminal`; `Some(true)` for a CLI
without structured mode or plain shell ⇒ refused (938 FR-003 sentence). Every daemon create path
(`Catalog`/`DaemonState::create_session`, `ops::create_session_with_prompt`,
`ops::create_worktree_with_session`, `runs.rs`, MCP tools) and the orchestrator's client API go
through it. Default-structured Claude sessions start in Auto (#2206), never Bypass. The web dialog
drops its structured checkbox. Restore paths are untouched (FR-004).

## Technical Context

**Language/Version**: Rust (workspace edition, stable); TypeScript/React Native Web (`apps/client`)
**Primary Dependencies**: serde, tokio, rmcp-style MCP server in `micold-daemon`; Playwright for web e2e
**Storage**: daemon catalog (postcard/JSON records); `SessionKind` already persisted (938)
**Testing**: `cargo test` (micold-core unit, micold-daemon integration under `crates/micold-daemon/tests/`, `crates/micold-e2e`), Playwright (`apps/client/e2e`), vitest for client units
**Target Platform**: Linux daemon + orchestrator, web client
**Project Type**: multi-crate workspace + web app
**Performance Goals**: none new (default resolved per request, O(1))
**Constraints**: wire-compatible: older clients sending `structured:false` keep terminal; old records without kind restore terminal
**Scale/Scope**: ~8 entry points, ~10 files of Rust, 2 web files, 2 locale files

## Constitution Check

| Principle | Status |
|---|---|
| I. Test-First | Pass: core resolver unit tests, then one failing test per entry point (FR-009) before each change. Web checkbox removal covered by Playwright, not the GUI exception. |
| II. Multi-Session | Pass: per-request decision, no shared state; restore keeps recorded kind. |
| III. Worktree Integration | Pass: no change to worktree lifecycle; MCP `create_worktree` exception unchanged. |
| Others (security, i18n) | Pass: Auto not Bypass (FR-008); new/changed web strings in `en.json` and `pl.json` (+pseudo). |

Post-design re-check: still passes; no complexity entries.

## Design

1. **Core resolver** (`crates/micold-core/src/session.rs`): `resolve_new_kind(provider: Option<AiCli>, structured: Option<bool>) -> Result<SessionKind, KindRefusal>` where `None` provider = plain shell. Unit tests cover the 3×3 table in data-model.md.
2. **Daemon wire** (`crates/micold-core/src/protocol/messages.rs` `ClientMsg::SessionCreate.kind`): becomes `Option<SessionKind>` (`#[serde(default)]`, absent ⇒ resolver default). Postcard is positional, so this is a protocol change: gate on a new capability `structured-default/1`; the orchestrator always sends the kind explicitly to a daemon that lacks it (research R2).
3. **Daemon create paths**: `Catalog::create_session` / `DaemonState::create_session` (catalog.rs ~939, state.rs ~6236) take `Option<bool>` and call the resolver instead of hard-coding `SessionKind::Terminal`. `ops::NewSession` gains `structured: Option<bool>`; `create_session_with_prompt`, `create_worktree_with_session`, `runs.rs:478`, `state.rs:4716`, `server.rs:2382` pass it (None everywhere except explicit callers). Default-structured Claude sessions get `PermissionMode::Auto` when the Auto mode is available, with #2206's fallback flag otherwise; never Bypass.
4. **MCP tools** (`crates/micold-daemon/src/mcp/tools.rs` create_session ~2208, create_worktree ~1548, schemas in `crates/micold-core` tools catalog): optional boolean `structured` in both input schemas; non-boolean rejected by schema validation with a reason.
5. **Client API** (`crates/micold-core/src/client_api/messages.rs:112`): `structured: Option<bool>`, `skip_serializing_if = Option::is_none`; non-boolean fails deserialization ⇒ `bad_request`. Orchestrator `CreateOptions.structured: Option<bool>` (`orchestrator/directory.rs:139`), resolution via the core resolver at ~1162-1225; the Auto default at ~1220 uses the resolved kind.
6. **Orchestrator-started sessions** (dispatch / work orders, worktree first start in `directory.rs`): pass `None`; resumes/restarts keep the record's kind (no change, test asserts it).
7. **Web** (`apps/client/src/features/session/NewSessionDialog.tsx`): remove the checkbox and `structured` state; send no `structured` field; keep the mode chooser for Claude (Auto preselected) and plain-shell kind. FAB, shortcut and `NewWorktreeDialog` (from issue) go through the same create call and send nothing. Remove `session.new.structured`/`structuredHint` from `en.json`, `pl.json`; any new string added in both (+ pseudo check).

## Test plan (FR-009, SC-001..005)

| # | Entry point | Test |
|---|---|---|
| core | resolver | `micold-core` unit tests: table of provider × structured |
| core | `DaemonState::create_session` omitted | `crates/micold-daemon/tests/structured_default.rs` (new): kind Structured, mode Auto |
| 1 | web New session dialog | `apps/client/e2e/worktree-session.spec.ts`/new `structured-default.spec.ts`: no checkbox, created session shows transcript; locale `pl` + pseudo text check |
| 2 | web FAB | same spec, FAB path |
| 3 | web shortcut | same spec / `shortcuts.spec.ts` |
| 4 | worktree from issue | same spec, IssuePicker → NewWorktreeDialog path |
| 5 | client API omitted / `false` / `"yes"` | `crates/micold-daemon/tests/orchestrator/ws_structured.rs` (update ~599, ~628 old-default asserts) |
| 6 | MCP create_session omitted / false | `crates/micold-daemon/tests/mcp_create_session.rs` + `crates/micold-e2e` new `tests/ops/mcp_structured.rs` (real stack) |
| 7 | MCP create_worktree omitted / false | same two files |
| 8 | orchestrator-started | `ws_work_orders.rs` dispatch asserts Structured; restart keeps Terminal |
| R | restore | `crates/micold-daemon/tests/` restore test: saved Terminal and Structured, no-kind record ⇒ Terminal |
| P | permission | default-structured mode Auto, never Bypass (in structured_default.rs and ws_structured.rs) |
| N | non-Claude/plain shell | omitted ⇒ Terminal; `true` ⇒ refused (codex_opencode_start.rs) |

## Project Structure

### Documentation (this feature)

```text
specs/2225-structured-default-sessions/
├── plan.md  research.md  data-model.md  quickstart.md
└── contracts/  client-api.md  mcp-tools.md  daemon-protocol.md
```

### Source Code (touched)

```text
crates/micold-core/src/{session.rs, protocol/messages.rs, client_api/messages.rs, mcp tools catalog}
crates/micold-daemon/src/{catalog.rs, state.rs, ops.rs, runs.rs, server.rs, mcp/tools.rs, orchestrator/directory.rs}
crates/micold-daemon/tests/{structured_default.rs, mcp_create_session.rs, orchestrator/ws_structured.rs, orchestrator/ws_work_orders.rs, codex_opencode_start.rs}
crates/micold-e2e/tests/ops/mcp_structured.rs
apps/client/src/features/session/NewSessionDialog.tsx, apps/client/src/i18n/{en,pl}.json
apps/client/e2e/structured-default.spec.ts
```

## Complexity Tracking

None.
