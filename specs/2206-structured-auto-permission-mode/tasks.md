# Tasks: Structured Claude sessions run in Auto permission mode by default (#2206)

**Input**: [spec.md](spec.md), [plan.md](plan.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)
**Tests**: mandatory (Constitution I): every implementation task is preceded by its failing test task. `[P]` = disjoint files, no dependency.

## Phase 1: Core and wire (M1)

- [ ] T001 [US1] Test first: `PermissionMode::Auto` unit tests (`ALL` has 5 entries, `cli_name` `auto`, `from_cli("auto")`, `dontAsk`/`manual`/unknown stay `None`, postcard indexes of the four old modes unchanged, label) in `crates/micold-core/src/session.rs`
- [ ] T002 [US1] Add `PermissionMode::Auto` (appended last), `Session.auto_unavailable` in `crates/micold-core/src/session.rs`; `StoredSession.auto_unavailable` (additive, skipped when false) in `crates/micold-core/src/store.rs`
- [ ] T003 [P] [US4] Test first: store fixture of the four old modes plus a record without the flag reads unchanged (SC-003) in `crates/micold-core/src/store.rs` tests
- [ ] T004 [P] [US1] Tests for `launch_args` with Auto per launch kind (fresh, resume, restart): `--permission-mode auto`, prompt tool and `--allow-dangerously-skip-permissions` unchanged (FR-002, FR-004) in `crates/micold-core/src/structured/permission/mod.rs`; `encode_set_mode` loops `ALL` in `crates/micold-core/src/structured/control.rs`
- [ ] T005 [P] [US3] Add `auto` case to `crates/micold-core/tests/fixtures/permission-prompt/mode-change.json` and assert in `crates/micold-core/tests/structured_permission.rs`
- [ ] T006 [US4] Test first: `protocol_roundtrip.rs`, `schema_hash.rs` (hash moves), capability constant; then bump `PROTOCOL_VERSION` to 108 with history line (`protocol/version.rs`), `SessionSummary.auto_unavailable` and docs on the `SessionCreate` default (`protocol/messages.rs`), `CAP_PERMISSION_AUTO = "permission-auto/1"` (`work_order.rs`); `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97

## Phase 2: Daemon and orchestrator (M1)

- [ ] T007 [US3] Test first with the stand-in CLI: a launch in Auto whose `init` reports `default` stores Default and sets `auto_unavailable`; a `default` status after a switch does not; a user mode change clears the flag; a refused switch leaves the mode; terminal create with Auto refused; a Default session resumes without the flag, in `crates/micold-daemon/tests/structured_permission_mode.rs`, `structured_session.rs`, `structured_switch.rs`
- [ ] T008 [US3] Implement in `crates/micold-daemon/src/catalog.rs` (create/set accept Auto, flag setter) and `crates/micold-daemon/src/state.rs` (report follow ~8074, fallback detection, clear on user change ~6026); `server.rs` refusal for terminal stays via `check_mode`
- [ ] T009 [US4] Announce `CAP_PERMISSION_AUTO` in `crates/micold-daemon/src/orchestrator_link/mod.rs`
- [ ] T010 [US1] Test first (`tests/orchestrator/`): explicit `permission_mode` kept on create; explicit `auto` to a daemon without the capability refused `daemon_needs_upgrade`; absent mode still Default in M1; `permission_mode` on a terminal or non-Claude create refused with the 942 FR-018 sentence; `set_permission_mode` routed and classified as `SetEffort`; client API schema round-trip (`client_api_schema.rs`)
- [ ] T011 [US1] Implement client API in `crates/micold-core/src/client_api/messages.rs` (`CreateSession.permission_mode`, `SetPermissionMode`, `Session.{permission_mode,auto_unavailable}`, `ClientPermissionMode`), `classify.rs`, `crates/micold-daemon/src/orchestrator/directory.rs` (create passes explicit mode, set op, row fields, capability gate) and `orchestrator/ws.rs`
- [ ] T012 [US1] Regenerate `packages/protocol/schema/client-api.schema.json` and `src/generated/client-api.ts` via `scripts/api-types.sh`; wire `packages/protocol/src/{api.ts,types.ts,wire.ts,mock/index.ts,real/RealOrchestratorApi.ts}` for the new fields and request; `scripts/api-types.sh --check` passes

## Phase 3: Kind e2e and docs for explicit Auto (M1)

- [ ] T013 [US5] Extend `scripts/local-stack-session-probe.sh` per [contracts/e2e.md](contracts/e2e.md): argv-recording stand-in that `exec`s the real `/usr/local/bin/claude`; assertions for create `auto` (argv `--permission-mode auto`, row mode, `system/init` mode or real fallback with `auto_unavailable`), `default` (no flag), `plan`, `set_permission_mode default`, terminal create (no flag; mode `refused`); a build that omits the launch flag fails
- [ ] T014 [US5] Document the new coverage in `docs/development/kube-e2e.md`
- [ ] T015 [US1] [US4] Docs: `docs/daemon.md` (*Permission prompts of structured sessions*: Auto, fallback, capability) and the user guide's explicit-Auto API text in `docs/user-guide/web-client.md` (*Structured agent sessions*)

## Phase 4: Web client and the default (M2)

- [ ] T016 [US2] Test first (`apps/client/tests`): `permissionModes` module order, i18n keys, Bypass flag; `NewSessionDialog.test.tsx` (Auto pre-selected, choice sent, Bypass confirm, control hidden for terminal, never defaults to Bypass); new chip test beside `transcript/composerLayout.test.tsx` (chip shows mode, change sends `set_permission_mode`, Bypass confirm, notice when `auto_unavailable`); `i18n/catalog.test.ts` parity
- [ ] T017 [P] [US2] Create `apps/client/src/features/session/permissionModes.ts` (modes, order, i18n keys, Bypass flag) and add strings to `apps/client/src/i18n/en.json` and `pl.json` (FR-014)
- [ ] T018 [US2] Mode control in `apps/client/src/features/session/NewSessionDialog.tsx` (shared `Choice`, Auto pre-selected, always sends its choice, Bypass confirmation)
- [ ] T019 [US2] [US3] `ModeChip` beside `EffortChip` in `apps/client/src/features/transcript/Composer.tsx` (+ `TranscriptView.tsx` props), the `auto_unavailable` notice, Bypass confirmation reused
- [ ] T020 [US1] Test first: orchestrator ws tests: absent mode creates Auto for a structured Claude session on a daemon with `permission-auto/1` and Default on one without; then flip the absent-mode default at `crates/micold-daemon/src/orchestrator/directory.rs:~1109`
- [ ] T021 [US5] Probe in `scripts/local-stack-session-probe.sh`: create with no mode asserts `--permission-mode auto` (fails on a build whose default is Default); `docs/development/kube-e2e.md` updated
- [ ] T022 [US2] [US1] User guide `docs/user-guide/web-client.md`: Auto default, mode control, chip, Bypass confirmation, unavailable notice, Polish strings named (FR-018, Constitution VII)

## Dependencies and order

T001 → T002 → T006 → T007 → T008 → T009 → T010 → T011 → T012 → T013 → T014/T015. M2: T016 → T017 → T018/T019; T020 after T011; T021 after T020 and T013; T022 last. Test tasks precede the code they cover.

## Implementation Strategy

MVP = M1 (explicit Auto end to end, API only; default stays Default so no session falls back without the notice, FR-009). M2 adds the web client and flips the default.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Auto mode in core, daemon, orchestrator API and kind e2e 🎯 MVP

- **Tasks**: T001–T015
- **Deliverable**: an API client can create a structured Claude session in Auto or switch one to it; the daemon launches `--permission-mode auto`, follows the CLI's report, flags a fallback to Default, refuses Auto for terminals and old daemons; the kind e2e on the real daemon image (real Claude Code exec'd) proves the flag.
- **Satisfies**: US1 scenarios 2–4; US3 scenarios 1–2; US4 scenarios 1–3; US5 scenarios 1–2; FR-001–004, FR-006–009, FR-011, FR-015, FR-016, FR-018 (API text)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-core permission`; `cargo test -p micold-daemon --test structured_permission_mode --test structured_session --test structured_switch`; `scripts/api-types.sh --check`; kind probe (`local-stack-kind`) prints `argv: --permission-mode auto` for explicit `auto`, none for Default
- **Depends on**: —
- **Tier**: full
- **e2e**: kind, real daemon image, real Claude Code exec'd by the stand-in for structured launches (T013)

### M2 — Web client mode control and Auto as the default

- **Tasks**: T016–T022
- **Deliverable**: the New session dialog offers the mode control with Auto pre-selected, the session view shows a mode chip and the unavailable notice (en and pl), and a structured Claude session created with no mode starts in Auto.
- **Satisfies**: US1 scenario 1; US2 scenarios 1–6; US5 scenario 1 (default); FR-005, FR-010, FR-012–014, FR-017, FR-018, SC-001, SC-005, SC-006
- **Verify**: `pnpm --filter @micold/client test -- NewSessionDialog composerLayout catalog`; ws test of the absent-mode default; kind probe prints `argv: --permission-mode auto` for a create with no mode; quickstart §B
- **Depends on**: M1
- **Tier**: full
- **e2e**: kind, real daemon image, real Claude Code exec'd by the stand-in for structured launches; no-mode create asserts Auto (T021)
