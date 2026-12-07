# Tasks: Structured is the default session kind

**Input**: specs/2225-structured-default-sessions/ (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)
**Tests**: required (FR-009, Constitution I): every test task comes before the code it covers and must fail first.

## Phase 1: Setup

None: no new crate, dependency or config.

## Phase 2: Foundational (core default, blocks every story)

- [x] T001 [P] Write failing unit tests for `resolve_new_kind(provider: Option<AiCli>, structured: Option<bool>) -> Result<SessionKind, KindRefusal>` over the 3×3 table of data-model.md (Claude/non-structured CLI/plain shell × omitted/`false`/`true`; `true` for a non-Claude CLI or plain shell ⇒ `KindRefusal` with a reason) in `crates/micold-core/src/session.rs`
- [x] T002 Implement `resolve_new_kind` in `crates/micold-core/src/session.rs` (plan Design 1); `SessionKind::default()` stays `Terminal` (research R1)
- [x] T003 [P] Write failing test `crates/micold-daemon/tests/structured_default.rs`: `DaemonState::create_session` for Claude with `structured` omitted ⇒ kind `Structured`, permission mode `Auto` (Default + #2206 fallback flag when Auto is unavailable), never `Bypass`; `Some(false)` ⇒ `Terminal`, mode unchanged from today; a structured session that fails to start shows the failure and never falls back to Terminal (FR-001, FR-008); also keep `crates/micold-daemon/tests/structured_permission_mode.rs` (#2206) green
- [x] T007 [P] Failing-first tests in `crates/micold-daemon/tests/structured_default.rs` (D17): non-Claude CLI and plain shell with `structured` omitted ⇒ `Terminal`; `true` ⇒ refused with reason, no record (FR-005)
- [x] T020 [US3] Restore test `crates/micold-daemon/tests/restore_keeps_kind.rs` (new): saved Terminal ⇒ Terminal, saved Structured ⇒ Structured, record without kind ⇒ Terminal (FR-004); a guard test: it passes before and after (FR-004 forbids a behaviour change), the Constitution I fail-first exception for a regression guard
- [x] T004 Make `Catalog::create_session` (`crates/micold-daemon/src/catalog.rs` ~939, drop the hard-coded `SessionKind::Terminal` at ~950) and `DaemonState::create_session` (`crates/micold-daemon/src/state.rs` ~6236) take `structured: Option<bool>` and call `resolve_new_kind`; pick Auto by the daemon's local availability check for default-structured Claude sessions (plan 6a)
- [x] T005 Add `structured: Option<bool>` to `ops::NewSession` in `crates/micold-daemon/src/ops.rs`; pass it from `create_session_with_prompt`, `create_worktree_with_session`, `crates/micold-daemon/src/runs.rs:478`, `crates/micold-daemon/src/state.rs:4716`, `crates/micold-daemon/src/server.rs:2382` (`None` except explicit callers)
- [x] T006 Update the `ClientMsg::SessionCreate.permission_mode` doc comment in `crates/micold-core/src/protocol/messages.rs` ~982-985: daemon-internal default-structured Claude sessions get Auto from the daemon's local check, superseding #2206 FR-005 for them; an explicit `SessionCreate` mode is unchanged; the `kind` field stays `SessionKind` (plan Design 2)

## Phase 3: User Story 1 — web sessions start structured (P1) 🎯 MVP

**Independent test**: quickstart steps 3 and 5.

- [x] T008 [US1] Update `crates/micold-daemon/tests/orchestrator/ws_structured.rs` (old-default asserts ~599, ~628) to fail first: client API create with `structured` omitted ⇒ Structured + Auto; `false` ⇒ Terminal; `"yes"` ⇒ `bad_request`; omitted with explicit `permission_mode` on Claude accepted; concurrency: two simultaneous creates, one with explicit `false` and the other omitted, yield Terminal and Structured respectively (the explicit `false` does not leak into the other) (FR-002 (5), FR-003)
- [x] T009 [US1] Make `structured` `Option<bool>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`) in `crates/micold-core/src/client_api/messages.rs:112` and `CreateOptions.structured` in `crates/micold-daemon/src/orchestrator/directory.rs:139`; resolve with `resolve_new_kind`; refusal (~1162) only on explicit `Some(true)` with a plain-shell kind; keep the capability-gated mode choice at directory.rs:1222-1226 using the resolved kind (plan Design 5, 6(a))
- [x] T009a [US1] Regenerate the client API JSON Schema, TypeScript types and vectors with the mise task at `mise run api-types` (`-- --check` must pass); commit the generated files (Constitution V)
- [x] T010 [P] [US1] Write failing Playwright spec `apps/client/e2e/stack/structured-default.spec.ts` (D18; issue-worktree via promptPrefill unit test) for the dialog, FAB, shortcut and issue-worktree (`NewWorktreeDialog` `onCreated` → `Sidebar.tsx:415`) paths: no structured checkbox, request carries no `structured` field, created Claude session shows a transcript; one test case per entry point; red asserts for FAB and shortcut: the structured checkbox is absent, and the request carries no `structured` field; also run under locale `pl` (the web locales are `en` and `pl`; this feature adds no string) (FR-002 (1)-(4), FR-006, SC-001)
- [x] T011 [US1] [US4] Remove the checkbox and `structured` state (`useState(true)` at :93) from `apps/client/src/features/session/NewSessionDialog.tsx`; send no `structured`; keep the Claude mode chooser (Auto preselected) and the plain-shell kind
- [x] T012 [P] [US1] [US4] Remove `session.new.structured` and `session.new.structuredHint` from `apps/client/src/i18n/en.json` and `pl.json` (locate with `grep -rn structuredHint apps/client/src`)
- [x] T013 [US1] User guide: say new sessions start structured and how to get a terminal session (`structured: false`) in `docs/user-guide/web-client.md` and `docs/user-guide/orchestrator-mode.md`

## Phase 4: User Story 2 — agents and clients start structured (P1)

**Independent test**: quickstart steps 2 and 4.

- [x] T014 [P] [US2] Write failing tests in `crates/micold-daemon/tests/mcp_session_parameters.rs` and core `mcp_tools_catalog.rs::structured_flag` (D20): MCP `create_session` and `create_worktree` with `structured` omitted ⇒ Structured + Auto; `false` ⇒ Terminal; non-boolean ⇒ invalid-input error with reason; both schemas list `structured` (FR-002 (6)(7), FR-007)
- [x] T015 [P] [US2] Write failing test in `crates/micold-daemon/tests/one_session_per_worktree.rs` (D20): a hand-built `ClientMsg::WorkOrder` whose `OrderRequest.session` is a Claude session definition ⇒ session kind Structured + Auto (today Terminal); restarting a saved Terminal session keeps Terminal (FR-002 (8): the orchestrator's own creates go through the client API, entry 5 / T008; its worktrees carry `session: None`, so work-order session definitions are the remaining orchestrator-started path)
- [x] T018 [US2] Real-stack e2e `crates/micold-e2e/tests/tokens/mcp_structured.rs` + `mod mcp_structured;` in `crates/micold-e2e/tests/tokens/main.rs`, written failing first (omitted `structured` is Terminal today; the MCP schemas lack `structured`). Precondition: create a session first to obtain its `--mcp-config` binding file (`binding_files` + `exec_daemon`, the `relay.rs:45-50` pattern), read the micold MCP URL from it and, if its entry carries `headers.Authorization` (Bearer), send that token with each call (as `relay.rs` does for upstreams); reach it via `pod_port`. Call `create_session` and `create_worktree` with `structured` omitted and `false`, assert kinds through the client API (the kind tokens suite; runs in CI's kind job via `scripts/e2e-kind.sh`)
- [x] T016 [US2] Core MCP: add `structured: Option<bool>` to `Operation::CreateSession` (:186) and `StartSession` (:244), parse it in `create_session` (:938) and `create_worktree_request` (:993) (a lone `structured` key defines a worktree session), list it in both input schemas, in `crates/micold-core/src/mcp/tools.rs`
- [x] T017 [US2] Daemon MCP: pass `structured` into `ops::NewSession` from the `CreateSession` handler (~1527) and the `create_worktree` session start (~290); the internal `Operation::CreateSession` at ~2163 passes `None`, in `crates/micold-daemon/src/mcp/tools.rs`
- [x] T019a [US2] D23 / FR-007a: tests first in `crates/micold-daemon/tests/mcp_session_parameters.rs` (`send_and_read_drive_a_structured_session`, `interrupt_reaches_a_structured_session_in_a_turn`) and core `structured/plain.rs`; then structured paths in `read_session_output`, `deliver_input` and `interrupt_session` (`crates/micold-daemon/src/mcp/tools.rs`), `DaemonState::ask_open_turn_interrupt`/`structured_running`; extend `tokens/mcp_structured.rs` to send, read and interrupt the structured session; document in `docs/user-guide/agent-tools.md`
- [x] T019 [US2] User guide: document the optional `structured` argument of `create_session`/`create_worktree` in `docs/user-guide/agent-tools.md`

## Phase 5: User Story 3 — existing sessions keep their kind (P2)

T020 (restore guard test) is placed in Foundational and ships in M1.


## Phase 6: User Story 4 — no structured checkbox (P3)

Covered by T010-T012 (dialog checkbox removal is the same change as US1).

## Phase 7: Polish

- [x] T021 Run quickstart.md steps 1-5 and record results in `specs/2225-structured-default-sessions/quickstart.md`

## Dependencies

Foundational (T001-T007, T020) → US1 (T008-T013) → US2 (T014-T019); T021 closes M2. Within Foundational, T007 precedes T004; within US2, T018 precedes T016. Tests precede their implementation tasks within each phase.

## Parallel examples

- Foundational: T001, T003, T007 together.
- US1: T010 and T012 beside T008/T009.
- US2: T014 and T015 together.

## Implementation Strategy

MVP = Foundational + US1: the core default plus the web client. Then US2 (MCP and work orders, with real e2e), with the US3 guard test (T020) in Foundational. T021 runs at the close of M2.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Core default and web sessions 🎯 MVP

- **Tasks**: T001–T013 (incl. T009a), T020
- **Deliverable**: a Claude session created from the web app (dialog, FAB, shortcut, issue worktree) or the client API without `structured` starts structured in Auto; the dialog has no checkbox
- **Satisfies**: US1 scenarios 1-4, US2 scenarios 4-5, 7-8, US3 scenarios 1-2, US4 scenarios 1-2; FR-004; FR-001, FR-002 (1)-(5), FR-003, FR-005, FR-006; FR-008 and FR-009 partly (web and client API), completed in M2
- **Verify**: quickstart steps 1, 3, 5
- **Depends on**: —
- **Tier**: full

### M2 — MCP and work-order sessions start structured

- **Tasks**: T014–T019, T021
- **Deliverable**: MCP `create_session`/`create_worktree` and work-order session definitions start Claude sessions structured unless `structured: false`; restored sessions keep their kind (guard test T020 lands in M1)
- **Satisfies**: US2 scenarios 1-3, 6; FR-002 (6)-(8), FR-007, FR-009
- **Verify**: quickstart steps 2, 4
- **Depends on**: M1
- **Tier**: full

## Phase 8: TDD remediation

Source: `tdd/verification.md` (verdict FAIL). T022, T023, T026-T028 are follow-ups (ledger *Follow-ups not done*): T022 cannot be recovered from squashed history beyond the ledger's red runs.

- [ ] T022 [TDD-1] Record test-first evidence: write `tdd/test-list.md` and `tdd/cycle-log.md` for T001, T003, T007, T008, T018 and re-run each on the pre-change parent (`bacdd38` plus tests only, or `git stash` of the source) so its red command and output are in the log; prove with `ls specs/2225-structured-default-sessions/tdd` and a red line per behavior
- [ ] T023 [TDD-3] Give the work-order entry (FR-002 (8)) its own test in `crates/micold-daemon/tests/one_session_per_worktree.rs:598` area, plus a restart of a saved Terminal session keeping Terminal; prove with `scripts/build-lock.sh cargo test -p micold-daemon --test one_session_per_worktree work_order`
- [x] T024 [TDD-2] Make `tasks.md` true: update T007, T010, T014, T015 to the files that hold their tests (`structured_default.rs`, `stack/structured-default.spec.ts`, `mcp_session_parameters.rs`, `one_session_per_worktree.rs`); prove with `grep -n` of each named path
- [x] T025 [TDD-5] Run `tokens::mcp_structured` in the kind job (`scripts/e2e-kind.sh`) and record its result; prove with the CI job link in `quickstart.md`
- [ ] T026 [TDD-6] Add a restore test that goes through a `DaemonState` restore (not only `Catalog::load`) with a saved Terminal and Structured session; prove with `scripts/build-lock.sh cargo test -p micold-daemon --test restore_keeps_kind`
- [ ] T027 [TDD-4] Cover the issue-worktree entry (FR-002 (4)) against the real stack in `apps/client/e2e/stack/structured-default.spec.ts`; prove with `pnpm --filter client exec playwright test stack/structured-default`
- [ ] T028 [TDD-7] Drop or exercise `KindRefusal::PlainShell`/`resolve_new_kind(None, ..)` (no production caller); prove with `grep -rn PlainShell crates` and `mise run test-core`
