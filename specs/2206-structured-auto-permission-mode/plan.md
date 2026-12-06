# Implementation Plan: Structured Claude sessions run in Auto permission mode by default

**Branch**: `claude/project-thread-gikhsm` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2206-structured-auto-permission-mode/spec.md`

## Summary

`PermissionMode` (`micold-core/src/session.rs`) gains `Auto` (CLI name `auto`), appended **last** so the
postcard index of every existing mode is unchanged. The launch (`structured::permission::launch_args`)
then passes `--permission-mode auto` through the existing non-Default path, `encode_set_mode` already
sends `set_permission_mode` with `cli_name()`, and `from_cli("auto")` maps the CLI's report because
`ALL` lists it. The daemon wire stays Default-when-absent. The **creators** choose Auto: the
orchestrator's client API `create_session` gains an optional `permission_mode` and, **from M2**, when
absent for a structured Claude session on a daemon announcing `permission-auto/1`, asks the daemon for
Auto (`orchestrator/directory.rs:1109` today passes `PermissionMode::default()`; M1 keeps Default for an
absent mode); the web client's New session dialog gets a mode control, pre-selected
Auto, and always sends its choice. The client API gains `set_permission_mode`, and its session row
gains `permission_mode` and `auto_unavailable` (the FR-009 notice). A report of Default for a session
that asked for Auto is a fallback: the daemon follows the report (stored mode Default) and sets a
persisted `auto_unavailable` flag, cleared by the next user mode change. The wire bump 107 → 108 moves
the schema hash; an older daemon is kept from ever seeing `Auto` by a new capability
`permission-auto/1` (the orchestrator refuses an explicit Auto create or switch to a daemon without it; an absent mode resolves to Default there). The
session view gets a mode chip beside the effort chip, and the notice. The kind e2e extends the existing
black-box probe (`scripts/local-stack-session-probe.sh`), which already runs the real daemon image on
kind with a stand-in `claude` that now records its argv. Details: [research.md](research.md),
[data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md).

## Technical Context

**Language/Version**: Rust stable (workspace toolchain); TypeScript + React Native (`apps/client`,
`packages/protocol`).

**Primary Dependencies**: existing only (`serde`, `schemars` for the client API schema,
`json-schema-to-typescript` via `scripts/api-types.sh`, `react-native-paper`). No new crate or npm
package, so no version check is owed (research R9).

**Storage**: catalog `StoredSession` (`micold-core/src/store.rs:333`): `permission_mode` already
persisted by name and skipped when Default; `Auto` serializes as `"Auto"`; a new additive
`auto_unavailable` (skipped when false). No `schema_version` bump; a record without either reads as
before (FR-006, FR-011).

**Testing**: `cargo test` (core unit and fixture tests, daemon integration tests against the stand-in
CLI of `crates/micold-daemon/tests/structured_*.rs`), web client `jest` tests (`apps/client/tests`),
`scripts/api-types.sh --check`, the kind probe.

**Target Platform**: Linux daemons and orchestrator; web client on Chromium, Firefox, Safari.

**Project Type**: daemon + orchestrator (Rust) + web client (TypeScript).

**Performance Goals**: a mode change reaches attached clients within 2 s (SC-004): it rides the
existing catalog broadcast and the orchestrator's snapshot feed, no new path.

**Constraints**: `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97; every existing wire index and stored
name unchanged; allowlist of the session's environment unchanged (FR-004).

**Scale/Scope**: one enum variant, one flag, one capability, two client-API fields, one request, one
chip, one dialog control, two languages of strings, one probe extension, one user-guide section.

## Constitution Check

Gate before research; re-checked after design (unchanged).

| Principle | Verdict | Why |
|---|---|---|
| I. Test-First | PASS | Every task is test-then-code (tasks unit orders them). Glue exempt only where the constitution says; the dialog and chip hold logic (default selection, Bypass confirm, hide for terminal), so they get reducer/component tests first (FR-017). |
| II. Multi-Session | PASS | The mode and flag are per session fields in the catalog; a change touches one session (edge case in spec). |
| III. Worktree | PASS | No worktree or VCS operation touched. |
| IV. Local-First | PASS | No service or network; the kind e2e is CI-only. Local mode launches the same flag. |
| V. TS client, Rust core | PASS | The client reads the mode only through the orchestrator API; its types are generated (`scripts/api-types.sh`), not hand-written; invalid mode names are unrepresentable (a Rust enum, a closed TS union). |
| VI. Linux daemons, web reach | PASS | The control is the shared `ChoiceChip`/`Choice` components, keyboard and touch reachable; the existing browser matrix runs the new tests. |
| VII. Documentation | PASS | `docs/user-guide/web-client.md` (*Structured agent sessions*) gains the Auto default, control and notice in M2 (M1 adds only the explicit-Auto API text); `docs/daemon.md` (*Permission prompts of structured sessions*) is amended. |
| VIII. Reusable UI | PASS | The mode chip reuses `components/ChoiceChip` (as the effort chip does) and the dialog's options reuse `components/Choice`; a shared `PermissionModeChoice` data module (names, order, i18n keys) is used by both, not copied. No bespoke widget. |

No violation, so Complexity Tracking is empty.

## Project Structure

### Documentation (this feature)

```text
specs/2206-structured-auto-permission-mode/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md
├── contracts/{wire.md, client-api.md, e2e.md}
└── tasks.md   # /speckit-tasks
```

### Source Code (existing paths; `new` marks a new file)

```text
crates/micold-core/src/session.rs                 PermissionMode::Auto, ALL (5), cli_name/label/from_cli,
                                                  Session.auto_unavailable
crates/micold-core/src/store.rs                   StoredSession.auto_unavailable (additive)
crates/micold-core/src/structured/permission/mod.rs  launch_args tests for Auto (code unchanged)
crates/micold-core/src/structured/control.rs      encode_set_mode test (loops ALL; unchanged code)
crates/micold-core/src/protocol/messages.rs       SessionSummary.auto_unavailable; docs on SessionCreate default
crates/micold-core/src/protocol/version.rs        PROTOCOL_VERSION 108 + history line
crates/micold-core/src/work_order.rs              CAP_PERMISSION_AUTO = "permission-auto/1"
crates/micold-core/src/client_api/messages.rs     CreateSession.permission_mode, SetPermissionMode request,
                                                  Session.{permission_mode, auto_unavailable},
                                                  ClientPermissionMode (new enum, snake_case)
crates/micold-core/src/client_api/classify.rs     classify SetPermissionMode (as SetEffort)
crates/micold-daemon/src/catalog.rs               create/set mode accept Auto; fallback flag setter
crates/micold-daemon/src/state.rs                 report follow (~8074): Auto maps; fallback detection;
                                                  clear flag on user change (~6026)
crates/micold-daemon/src/server.rs                SessionCreate refuses Auto for a terminal (already via check_mode)
crates/micold-daemon/src/orchestrator_link/mod.rs announce CAP_PERMISSION_AUTO
crates/micold-daemon/src/orchestrator/directory.rs  create default (1109), set_permission_mode op,
                                                  row fields (~3940), capability gate
crates/micold-daemon/src/orchestrator/ws.rs       route SetPermissionMode (as SetEffort, ~668)
crates/micold-daemon/tests/structured_permission_mode.rs (+ structured_session.rs, structured_switch.rs)
crates/micold-core/tests/fixtures/permission-prompt/mode-change.json  + auto case; structured_permission.rs
packages/protocol/{schema/client-api.schema.json, src/generated/client-api.ts}   regenerated
packages/protocol/src/{api.ts, types.ts, wire.ts, mock/index.ts, real/RealOrchestratorApi.ts}
apps/client/src/features/session/NewSessionDialog.tsx   mode control
apps/client/src/features/transcript/Composer.tsx        ModeChip beside EffortChip (+ TranscriptView.tsx props)
apps/client/src/features/session/permissionModes.ts     new: modes, order, i18n keys, Bypass flag
apps/client/src/i18n/{en,pl}.json                       strings
scripts/local-stack-session-probe.sh                    argv-recording stand-in + mode assertions
docs/development/kube-e2e.md, docs/user-guide/web-client.md, docs/daemon.md
```

**Structure Decision**: two milestones on one stack. **M1 — Rust, API, probe, docs of explicit Auto**
(core enum, wire bump and capability, daemon launch/report/fallback, orchestrator explicit
`permission_mode` on create and `set_permission_mode`, generated types, probe extension for explicit
modes, daemon docs and the guide's API text). An absent mode still creates Default in M1. **M2 — web
client and the default** (dialog control, session-view chip and notice, i18n en/pl, mocks, **the flip of
the absent-mode default to Auto** with its probe assertion, docs of the control and the default). The
flip waits for M2 so no session falls back to Default without the notice (FR-009) and without the mode
display (FR-001). M1 alone is correct and shippable: an API client can create in or switch to Auto
explicitly. One milestone would mix a Rust wire bump with a TS UI in a diff too large to
review well (research R8).

## Requirement map

| FR | Where |
|---|---|
| FR-001 | `PermissionMode::Auto` (session.rs); store (`"Auto"` by name); summary carries it already; client row `permission_mode`; chip. |
| FR-002 | `launch_args` non-Default branch emits `--permission-mode auto` on every launch (all launches go through it; test per launch kind: fresh, resume, restart). |
| FR-003 | `encode_set_mode` (`cli_name()`), `state.set_permission_mode` (state.rs:6026) keeps refusal-leaves-mode behavior of 942 FR-017; client API `set_permission_mode`. |
| FR-004 | `launch_args(mode, prompt_tool)`: prompt tool and `--allow-dangerously-skip-permissions` unchanged; test asserts both beside `auto`. |
| FR-005 | Wire absent stays `Default` (`#[serde(default)]` at messages.rs:986 untouched); creators: directory.rs create (R3 lists every creator found; the absent-mode flip is M2), web dialog. |
| FR-006 | No migration code; `store.rs` fixture of the four old modes (SC-003) and a Default session resumed without the flag. |
| FR-007 | `SessionKind::check_mode` refuses any non-Default for Terminal (already, `Auto` included as `!is_default()`); orchestrator refuses `permission_mode` on a terminal or non-Claude create with the 942 FR-018 sentence. |
| FR-008 | `from_cli("auto") = Some(Auto)`; `dontAsk`, `manual`, unknown stay `None` and log once (state.rs:8074). Fixture + test. |
| FR-009 | Fallback rule in R5; `auto_unavailable` on wire, store, client row; notice in the view; FR-009 covers launch and restart only (a switch shows the CLI's answer); tests: stand-in reporting `default` at `init` sets the flag; a `default` status after a switch does not. |
| FR-010 | Dialog pre-selects Auto; Bypass confirm reused from the chip; no default to Bypass anywhere (grep test in the web test). |
| FR-011 | Variant appended last; version 108; capability gate (R2); stored record without the field reads as before (store test). |
| FR-012, FR-013 | M2: dialog control; chip and Bypass confirmation. |
| FR-014 | M2: keys in `en.json` and `pl.json`; `catalog.test.ts` parity check. |
| FR-015 | Core and daemon tests against the stand-in CLI (list in R7). |
| FR-016 | Probe extension, [contracts/e2e.md](contracts/e2e.md). |
| FR-017 | M2 web tests. |
| FR-018 | `docs/daemon.md` and the guide's explicit-Auto API text in M1; `docs/user-guide/web-client.md` (default, control, notice) in M2. |

## Test strategy

| Requirement | Layer |
|---|---|
| FR-001, 002, 004, 008 | core unit (`session.rs`, `permission/mod.rs`, `control.rs`) and the recorded-fixture test `tests/structured_permission.rs` with an `auto` case added to `mode-change.json` |
| FR-003, 006, 007, 009 | daemon integration with the stand-in CLI (`tests/structured_permission_mode.rs`, `structured_switch.rs`, `structured_session.rs`): launch args per mode and per launch kind; fallback report; refused switch; persisted Default catalog; terminal refusal |
| FR-005, 011 | orchestrator ws tests (`tests/orchestrator/`): M2: absent mode creates Auto for structured Claude on a daemon with the capability and Default on one without; M1: explicit mode kept, explicit `auto` to a daemon without the capability refused (`daemon_needs_upgrade`); `protocol_roundtrip.rs`, `schema_hash.rs` (bump moves the hash), `session_store.rs` |
| FR-001 client API | `client_api_schema.rs`, `scripts/api-types.sh --check`, `messages.rs` round-trip examples |
| FR-012–014, 017 | web `jest`: `NewSessionDialog.test.tsx`, a new chip test beside `transcript/composerLayout.test.tsx`, `i18n/catalog.test.ts`; quickstart §B visual pass for the dialog and chip in both languages and both themes |
| FR-016 | kind e2e (`mise run local-stack-kind` CI job, probe) |
| FR-018 | `scripts/check-user-guide-updated.sh` plus docs build in CI |
