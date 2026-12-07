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
through it. The daemon wire keeps `kind: SessionKind`: the orchestrator resolves and sends it, as it
does today (no protocol change). Default-structured Claude sessions start in Auto (#2206), never Bypass. The web dialog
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
| IV. Local-First Storage | Pass: no new storage; `SessionKind` is already in the local catalog record (938); no cloud dependency. |
| V. TS + RN client, Rust core | Pass: decision in `micold-core` (pure, render-free); web change is a removal in the existing RN-Web dialog. |
| VI. Linux daemons, web reach | Pass: no platform-specific code; daemon wire unchanged, so mixed-version daemons keep working. |
| VII. Documentation | Pass, with work: the changed default is user-facing. `docs/user-guide/web-client.md` (~86, ~123, ~133-139: "in **New session** ... checkbox") and the MCP tool reference in `docs/user-guide/` are updated in the same change to say sessions start structured, `structured:false` opts out, and the checkbox is gone. |
| VIII. Reusable UI components | Pass: no new component; the dialog loses a checkbox and keeps the shared mode chooser. Removed strings dropped from `en.json`/`pl.json`; any new string goes in both (no pseudo-locale check exists in this repo, so none is claimed). |

Post-design re-check: still passes; no complexity entries.

## Design

1. **Core resolver** (`crates/micold-core/src/session.rs`): `resolve_new_kind(provider: Option<AiCli>, structured: Option<bool>) -> Result<SessionKind, KindRefusal>` where `None` provider = plain shell. Unit tests cover the 3×3 table in data-model.md.
2. **Daemon wire** (`crates/micold-core/src/protocol/messages.rs:981` `ClientMsg::SessionCreate.kind`): unchanged, stays `SessionKind` (postcard is positional; an `Option` would break old/new skew both ways). The orchestrator already resolves the kind (`orchestrator/directory.rs` ~1206-1230) and keeps sending it explicitly; only the resolution changes. No new capability (research R2).
3. **Daemon create paths**: `Catalog::create_session` / `DaemonState::create_session` (catalog.rs ~939, state.rs ~6236) take `Option<bool>` and call the resolver instead of hard-coding `SessionKind::Terminal`. `ops::NewSession` gains `structured: Option<bool>`; `create_session_with_prompt`, `create_worktree_with_session`, `runs.rs:478`, `state.rs:4716`, `server.rs:2382` pass it (None everywhere except explicit callers). Default-structured Claude sessions get `PermissionMode::Auto` when the Auto mode is available, with #2206's fallback flag otherwise; never Bypass.
4. **MCP tools.** Core (`crates/micold-core/src/mcp/tools.rs`): `Operation::CreateSession` (:186) gains `structured: Option<bool>`; `StartSession` inside `CreateWorktreeRequest` (:244) gains the same field; parsing of `create_session` (:938) and `create_worktree_request` (:993) reads an optional boolean `structured` (non-boolean ⇒ `OpError::invalid_input` with a reason), and a `structured` key alone defines a worktree session as `ai_cli`/`prompt` do; both input schemas list it. Daemon (`crates/micold-daemon/src/mcp/tools.rs`): the `CreateSession` handler (~1527) and `create_worktree` session start (~290, via `ops::create_worktree_with_session`) pass `structured` into `ops::NewSession`, which resolves with `resolve_new_kind`; the internal `Operation::CreateSession` built at ~2163 passes `None`. So an MCP worktree session gets its kind from `start.structured` resolved in the daemon (omitted ⇒ Structured for Claude), never from the orchestrator.
5. **Client API** (`crates/micold-core/src/client_api/messages.rs:112`): `structured: bool` becomes `Option<bool>` (`#[serde(default, skip_serializing_if = Option::is_none)]`). Semantic change: omitted used to mean `false`, now means "resolve" (Structured for Claude). JSON stays non-breaking: an old client sending `false` or `true` gets the same result as before; only omission changes. Non-boolean fails deserialization ⇒ `bad_request`. Orchestrator `CreateOptions.structured: Option<bool>` (`orchestrator/directory.rs:139`). The refusal at directory.rs ~1162 fires only on explicit `Some(true)` with a Terminal (plain-shell) kind; the permission check at ~1180 and the Auto default at ~1220 use the resolved kind, so an omitted `structured` with an explicit `permission_mode` on Claude is accepted.
6. **Orchestrator-started sessions.** (a) `ws.rs:550` → `Directory::create_session` (directory.rs:180/3474) is the client-API path of step 5; the orchestrator keeps its capability-gated mode choice (directory.rs:1222-1226: Auto only when the daemon announces `permission-auto/1`). (b) Orchestrator worktree creation (`directory.rs` ~2987-3012) sends `session: None` in both `WorkOrder` and `WorktreeCreate`: it starts no session, so it needs no change. A work order that does carry a session definition (`OrderRequest.session`, `crates/micold-core/src/work_order.rs:299-309`) is started by the daemon through `ops::create_worktree_with_session`, which now resolves via `resolve_new_kind` with `structured: None`. Resumes/restarts keep the record's kind (no change, test asserts it). Failing-before test: a daemon test that sends a hand-built work order carrying a Claude session definition gets a `Structured` session; today it is `Terminal` (catalog.rs:950 hard-codes it).
6a. **Daemon-picked Auto supersedes #2206 FR-005.** #2206 FR-005 said the daemon never picks Auto itself; the orchestrator names the mode. This feature deliberately supersedes that for daemon-internal default-structured Claude sessions (MCP `create_session`/`create_worktree`, work-order session definitions): the daemon picks `PermissionMode::Auto` when its own local check finds Auto available, else Default with #2206's fallback flag; never Bypass. The `ClientMsg::SessionCreate.permission_mode` doc comment (`crates/micold-core/src/protocol/messages.rs` ~982-985) is updated to say so; explicit `SessionCreate` modes are unchanged.
6b. **Session tools on structured sessions (D23, FR-007a).** `crates/micold-daemon/src/mcp/tools.rs`: `read_session_output`, `deliver_input` (so `send_session_input` and `send_parent_input`) and `interrupt_session` branch on `session_kind == Structured`. Read: the session's event stream (`event_stream_loading`), rendered by the new core `micold_core::structured::plain` (`plain_lines`, `tail`). Send: after the policy and confirmation, `DaemonState::send_user_message` (no trust check: no terminal question to answer). Interrupt: after the confirmation, new `DaemonState::ask_open_turn_interrupt` (the open `TurnId` into the window path's `ask_interrupt`), written by `input_driver::interrupt`. Tests: `mcp_session_parameters.rs` (send+read, interrupt against the stand-in), core unit tests in `plain.rs`, and the kind e2e `tokens/mcp_structured.rs` drives send, read and interrupt (to its confirmation) on the structured session it created.
7. **Web** (`apps/client/src/features/session/NewSessionDialog.tsx`): remove the checkbox and `structured` state (today `useState(true)` at :93); send no `structured` field; keep the mode chooser for Claude (Auto preselected) and plain-shell kind. Entry points: `NewSessionFab` (`apps/client/src/components/NewSessionFab.tsx`, `onPress` opens the dialog), the shortcut, and the issue worktree (`NewWorktreeDialog.tsx:105` `onCreated` → `Sidebar.tsx:415` opens the same `NewSessionDialog` with a first prompt). All reach one create call. Remove `session.new.structured`/`structuredHint` from `en.json`, `pl.json`.

## Test plan (FR-009, SC-001..005)

| # | Entry point | Test |
|---|---|---|
| core | resolver | `micold-core` unit tests: table of provider × structured |
| core | `DaemonState::create_session` omitted | `crates/micold-daemon/tests/structured_default.rs` (new): kind Structured, mode Auto |
| 1 | web New session dialog | new `apps/client/e2e/structured-default.spec.ts`. Failing before: "the dialog has no structured checkbox" (it exists today) and "the request has no `structured` field" (today it sends `structured: true`). Created session shows transcript; locale `pl` |
| 2 | web FAB | same spec, FAB path; same two failing-before asserts |
| 3 | web shortcut | same spec; same two failing-before asserts |
| 4 | worktree from issue | same spec, NewWorktreeDialog `onCreated` → NewSessionDialog; same two failing-before asserts (the transcript assert already passes today, since the dialog defaults to true) |
| 5 | client API omitted / `false` / `"yes"` | `crates/micold-daemon/tests/orchestrator/ws_structured.rs` (update ~599, ~628 old-default asserts) |
| 6 | MCP create_session omitted / false | `crates/micold-daemon/tests/mcp_create_session.rs` (daemon level) + `crates/micold-e2e/tests/tokens/mcp_structured.rs` (real kind stack, CI's kind job; `mod mcp_structured;` in `tests/tokens/main.rs`). The `tokens` suite is the one with a deployed daemon: the test reads the micold MCP URL from a session's `--mcp-config` (`exec_daemon`, as `relay.rs` does) and reaches it with `pod_port`. The `ops` suite reaches only the orchestrator's ops listener, not a daemon's MCP |
| 7 | MCP create_worktree omitted / false | same two files |
| 8 | work-order session | `crates/micold-daemon/tests/work_order_session.rs` (new): with a hand-built `WorkOrder` carrying a Claude session definition ⇒ Structured + Auto (fails today: Terminal); restart of a Terminal session keeps Terminal. Orchestrator worktrees send `session: None` (no test change) |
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
crates/micold-core/src/{session.rs, client_api/messages.rs, mcp/tools.rs}
crates/micold-daemon/src/{catalog.rs, state.rs, ops.rs, runs.rs, server.rs, mcp/tools.rs, orchestrator/directory.rs}
crates/micold-daemon/tests/{structured_default.rs, mcp_create_session.rs, orchestrator/ws_structured.rs, work_order_session.rs, codex_opencode_start.rs}
crates/micold-e2e/tests/tokens/{mcp_structured.rs, main.rs}
docs/user-guide/{web-client.md, orchestrator-mode.md, agent-tools.md}
generated client API schema/TS types (regenerated)
crates/micold-core/src/protocol/messages.rs (doc comment only)
docs/user-guide/web-client.md, MCP tool docs in docs/user-guide/
apps/client/src/features/session/NewSessionDialog.tsx, apps/client/src/i18n/{en,pl}.json
apps/client/e2e/structured-default.spec.ts
```

## Complexity Tracking

None.
