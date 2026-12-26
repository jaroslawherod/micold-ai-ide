# Tasks: Remove what desktop windows left in the daemon

**Input**: `specs/2999-desktop-window-leftovers/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)
**Tests**: mandatory (Constitution I): each test task comes before the code it covers and is seen to fail first, or, where it pins
behaviour that must not change, is seen to pass before and after.
**Format**: `- [ ] T### [P?] [US?] description with file path`. `[P]` = different files, no dependency on an open task.
**Paths**: core = `crates/micold-core`, daemon = `crates/micold-daemon`, orch = `crates/micold-orchestrator`.
**Commits**: the branch compiles and its tests pass after every commit. A failing-test task that comes right before its code is
seen red, then committed with that code. Two tests stay red longer and are `#[ignore]`d with the task that turns them green: the
red cases of T002 (until T014) and the tree scan of T004 (until T021).

## Phase 1: Setup

- [x] T001 Save the wire and file of the version before the change as fixtures, produced by running its code, not typed: `orch/tests/fixtures/daemon_v132/{welcome_settings.json,settings.json}` (every setting at a value other than its default, plus one unknown key and `legacy_default_daemon`) and `orch/tests/fixtures/daemon_v132/settings_wrong_types.json` (each removed key with a value of the wrong type). Add `syn` (`full`, `visit`) to `orch/Cargo.toml` dev-dependencies after checking the latest version and licence.

## Phase 2: Foundational (safety net, before anything is removed)

- [x] T002 [US2] NEW `orch/tests/orchestrator/old_settings_file.rs` (add `mod` to `tests/orchestrator/main.rs`): start a real `micold-daemon --config` process as `orch/tests/orchestrator_dial/process.rs` does (move its `start` helper to `orch/tests/support/`), on T001's `settings.json`, linked to an orchestrator without a token store (`Api::start()`), so nothing migrates. Assert first that `settings.json` still exists after the restart (`migrate_linked` would delete it). Then over `/api/ws`: it links and `get_settings` reports each remaining setting as stored (scenario 1, passes now); after one `update_settings` and a restart all are kept (3, passes now); the file then holds none of the 21 removed keys and still the unknown key and `daemons` (5, red); the reported default agent is Claude Code and plan usage warns at 80 (2, red); `settings_wrong_types.json` starts with the remaining settings kept (4, red).
- [x] T003 [P] [US2] Compatibility tests in `orch/tests/orchestrator/ws_settings.rs` and `core/tests/protocol_roundtrip.rs`: `welcome_settings.json` of version 132 decodes and its default agent, plan usage switch and percentage reach the client (P4.3); an `older_daemon` is read and each remaining setting changed (scenario 6); a conversation skips `SettingsChanged`, `AttentionGranted` and `SessionErrorNotice` as raw JSON and goes on (P4.2); the JSON of a `SettingsSet` holds only field names version 97 knew (P4.4).
- [x] T004 [US3] NEW `orch/tests/orchestrator/protocol_senders.rs` per contracts/sender-check.md: first C8's cases on small sources (red), then the scanner until they pass, then the scan of the tree with the allow list of P5. It must list exactly the messages of P1 and the four never sent of P2; anything else it names is looked at before going on.
- [x] T005 [US4] Port the shared helpers `daemon/tests/support/{conn,structured,attention}.rs` to the messages of plan *Design 6* (`TerminalLogOpen`, `ReadStructuredEvents { follow }`, `Welcome`/`CatalogChanged`, `WindowView`), keeping their function names where the meaning is the same.

## Phase 3: User Story 4 - Sessions, terminals and agent tools work as before (P1)

**Goal**: every daemon test of behaviour that stays runs without a removed message. Product code is unchanged, so all pass.
**Independent test**: `cargo test -p micold-daemon` and `-p micold-orchestrator` green with the old code still in place.

- [x] T006 [US4] Port `daemon/tests/connection/{busy_connection,stream_view,unread_state}.rs`, `daemon/tests/history_restart_in_run.rs`, `daemon/tests/{log_events,log_redaction,ai_cli_availability,resume_failure_reported,claude_state_start}.rs`; move the `unread` cases of `daemon/tests/settings/settings_desktop_notifications.rs` into `unread_state.rs` (they hold whatever the switch says, FR-002). Move the cases of data-model *Moved* from `connection/` and `settings/`.
- [x] T007 [P] [US4] Port `daemon/tests/sessions/{busy_session_start,daemon_lifecycle,mutation_atomicity,mutation_semantics,attention_events,attention_write_retry,shell_open_refused_reported,shell_instances}.rs`, `daemon/tests/{one_session_per_worktree,refused_mutations_are_logged}.rs`. Move the cases of data-model *Moved* from `sessions/`.
- [x] T008 [P] [US4] Port `daemon/tests/structured_{lifecycle,input,effort,permission}.rs` and `daemon/tests/mcp/{review_edit,setup_run,env_include_restart_refresh,mcp_confirmations}.rs`. Move the cases of data-model *Moved* from `mcp/`.
- [x] T009 [P] [US4] Port `orch/tests/orchestrator_route/{link_drop,streams}.rs`, `orch/tests/orchestrator_dial/outage.rs`, `orch/tests/orchestrator_resume/`. Add to `orch/tests/orchestrator/ws_viewer.rs`, unless a case has it, two sockets that show and resize terminals of one daemon, neither ended (scenario 1).

## Phase 4: User Story 1 - Only settings that work (P1) 🎯 MVP

**Goal**: no Notifications switch; browser notifications as before.
**Independent test**: Settings › Daemons shows two switches; a waiting session still notifies.

- [x] T010 [P] [US1] Failing tests: `apps/client/tests/features/platform/settings/SettingsPage.test.tsx` and `apps/client/tests/features/fleet/daemonSettingsProvider.test.tsx` (exactly *worktree guard* and *save terminal history*, no Notifications, English and Polish), `apps/client/e2e/settings.spec.ts` (the same, wide and narrow); `orch/tests/orchestrator/ws_settings.rs` (`get_settings` has no `notifications`; an `update_settings` with only `notifications` from an old page changes nothing and is answered with the settings).
- [x] T011 [US1] Remove `notifications` from `Settings` and `SettingsChange` in `core/src/platform/client_api/messages.rs` and from `orch/src/fleet/directory.rs`; regenerate schema, `packages/protocol/src/generated/client-api.ts` and vectors with the client API generator named in `mise.toml`; update `packages/protocol/src/{api.ts,mock/index.ts,real/RealOrchestratorApi.ts}` and their tests; remove the `SWITCHES` entry in `apps/client/src/features/fleet/DaemonSettingsSection.tsx` and `settings.notifications` in `apps/client/src/i18n/{en,pl}.json`.
- [x] T012 [P] [US1] User guide: `docs/user-guide/web-client.md` *Daemons* (switches are worktree guard and terminal history; the default agent shown is Claude Code) and *Claude plan usage* (always read, warns at 80 percent; an older daemon may differ); `docs/user-guide/agent-tools.md` line on "Let agents read and type into other sessions" (always allowed, only for sessions the agent can see), and its lines on "your default AI CLI from Settings" and `no tool server: disabled in settings`; `docs/user-guide/daemon-configuration.md` and `docs/user-guide/sandboxed-daemon.md` where they name Settings → Default AI CLI.

## Phase 5: User Story 2 - An existing daemon keeps running (P1)

**Goal**: 21 settings gone, old files load, T002 green.
**Independent test**: `cargo test -p micold-orchestrator --test orchestrator old_settings_file`.

- [x] T013 [US2] Failing core tests in `core/src/platform/settings.rs`: S1 to S4 of contracts/settings-file.md on T001's files; `REMOVED_SETTINGS_KEYS` equals the keys of the old file minus the kept and the #2492 keys of data-model.md; the retired-key refusal is unchanged (S5). Failing policy tests in `core/tests/mcp_policy.rs` and `daemon/tests/mcp_cross_session.rs`: read and type into a visible session are allowed without a question; an invisible one stays `not_found`. NEW daemon test `daemon/tests/settings_fixed_values.rs` (a target of its own: it sets `PATH` and `HOME`) on T001's file: 10 000 terminal lines, the tool server and the Pi component bound at a session start, plan usage read, Claude Code without a choice (FR-006, scenario 2).
- [x] T014 [US2] Remove the 21 stored settings: `core/src/platform/settings.rs` (fields, defaults, clamps, tests; `REMOVED_SETTINGS_KEYS` in `merged_with_existing`), `daemon/src/platform/{catalog.rs,state.rs,server.rs}` (constants of data-model *Fixed values*; setters only under `test-env` where a test needs one), `SettingsSet` and `DaemonSettings` per P3, `orch/src/fleet/directory.rs`; `ThemePreference`, `DiffLayout`, `SetupCommandChange` where nothing else uses them. Raise `PROTOCOL_VERSION` to 133 with its paragraph in `core/src/platform/protocol/version.rs`. Adjust the tests of data-model *Adjusted* (each group names its task); delete those of *Deleted*, group settings. Take `#[ignore]` off T002's cases.
- [x] T015 [US2] Make cross-session access unconditional in `core/src/platform/mcp/policy.rs` (`CrossSessionAccess`, "Off" and "Confirm" go; `ConfirmOperation::SendInput` stays), `daemon/src/platform/mcp/tools.rs`, and the text of `read_session_output` and any other that names a removed setting in `core/src/platform/mcp/tools.rs`.
- [x] T016 [US2] Remove notification kinds: `NotificationKind(s)`, `LONG_TASK_THRESHOLD`, `AttentionTracker`, `Claim`, `Reveal`, `notification_text` in `core/src/sessions/attention.rs` (`TurnClock` keeps `paused_on_user`; `counts_as_unread` stays); `SessionErrorNotice`, `AttentionClaim`, `AttentionGranted`, `error_notice` and the kind handling of `apply_activity` in `daemon/src/platform/{state.rs,server.rs}` and `daemon/src/sessions/attention.rs`. Delete the tests of data-model *Deleted*, group notifications.

## Phase 6: User Story 3 - The daemon holds only what is used (P2)

**Goal**: no message without a sender, no window state, the check active.
**Independent test**: quickstart A, with the probe message.

Before deleting a function, apply the *Rule* of plan *Design 3*. Each task takes its messages, answers and types out of
`core/src/platform/protocol/messages.rs`, their handlers out of `daemon/src/platform/server.rs`, their cases out of
`core/tests/{protocol_roundtrip,schema_hash}.rs`, and deletes its tests of data-model *Deleted*.

- [x] T017 [US3] Failing tests: `daemon/src/sessions/attention.rs` unit tests for the one-map `Views` (set, replace, remove, two connections on one session); `daemon/tests/connection/handshake_flow.rs`: `{"Attach":…}` as raw JSON ends that connection and no other (P4.1); `core/tests/routed_codec.rs`: a frame of header kind 1 is refused. Then remove the *Windows* messages with `Attached`, `Displaced`, `RevealSession`, `ScrollbackResponse`, `RefusalReason::ProjectBusy` and their state: `daemon/src/platform/{state.rs,catalog.rs}`, `daemon/src/sessions/{attention.rs,terminal.rs}`, `core/src/sessions/pane_layout.rs`, `core/src/workspaces/{store.rs,workspace.rs}`; then `Frame::Grid` in `core/src/platform/protocol/codec.rs` and `orch/src/fleet/client.rs` (port `daemon/tests/connection/framing.rs` to the framer).
- [x] T018 [US3] Remove *Diagnostics and stream ends* and `RepoClone`: `daemon/src/platform/logging.rs` (ring of recent errors, level reload), `daemon/src/workspaces/repo_clone.rs` (only what `project_clone.rs` does not use).
- [x] T019 [US3] Remove the session, project and worktree messages of *No web screen* (`SessionSetMain` to `WorktreeRefresh` in P1's order): `daemon/src/platform/{state.rs,catalog.rs}`, `core/src/workspaces/attach.rs`. The interrupt behind `interrupt_session` and `refresh_worktrees_and_broadcast` stay.
- [x] T020 [US3] Remove the run groups: `RunGroupCreate`, `RunGroupPick`, `RunGroupDismiss`, `RunGroupsChanged`, `daemon/src/coordination/runs.rs`, `core/src/coordination/runs/`; `parse_merge_tree_conflicts` goes too: its only caller served picks (Design 3, *Rule*).
- [x] T021 [US3] Remove `SessionTitleChanged`, `SessionBell`, `SessionExited` and `PeerHidden` (`orch/src/fleet/peer.rs`), and whatever else the scan of T004 names. Take `#[ignore]` off it: green with the allow list of P5.
- [x] T022 [P] [US3] `docs/daemon.md`: rewrite the passages on windows that attach, take over, draw a snapshot, *Session service diagnostics*, the scrollback "configurable line limit", the kind switch and the scrollback line under *current limitations*; describe the orchestrator's connection, the in-view report, the fixed values and the sender check with its allow list. `docs/README.md` and `README.md` where they name a removed setting.

## Phase 7: Close

- [x] T023 Sweep: no message name of P1 and P2 is left as an enum variant or in a doc (`grep -rnE '(ClientMsg|DaemonMsg|OperationResult)::<name>'` over `crates/ docs/`), except in the history paragraphs of `version.rs`; no text in `docs/` names a removed setting by its screen name ("Default AI CLI", "Desktop notifications", "Let agents read and type", "Scrollback", "Tool server"); no removed key is left in the daemon's `Settings` and `StoredSettings`. Names that stay in another meaning are fine: the web client's own theme, the orchestrator's `setup_commands`, the three reported fields of P3. `cargo fmt --check`, clippy with `-D warnings` and the suites of the three crates pass; `scripts/checks/check-ci-paths.py` passes.
- [x] T024 Run quickstart A (with the probe message) and, where a cluster is at hand, B; before and after screenshots of the daemon card, wide and narrow, light and dark. The release notes are made from the conventional commits (release-please), so the squash message, not only the pull request text, says in a `feat` line and its body: the Notifications switch is gone; the fixed values of FR-006; agents may now always read and type into other sessions they can see, also on a daemon whose settings file said "Off", "Confirm each send" or an unrecognised value; removed settings leave the file at its next save.

## Dependencies & Execution Order

- T001 → T002, T003, T013. T004 is independent of T002 and T003.
- T005 → T006, T007, T008. Phase 3 is complete before T014 to T021 delete anything.
- T010 → T011 → T014 (both edit `orch/src/fleet/directory.rs`). T013 → T014 → T015 → T016 → T017 → T018 → T019 → T020 → T021
  (all edit `state.rs` or `messages.rs`) → T023 → T024.
- Parallel: T007, T008, T009 with each other; T012 and T022 with code tasks.

## Implementation Strategy

Net first (Phases 1 to 3, no product change), then the visible part (4), then settings (5), then messages (6). The branch compiles
and its tests pass after every task, so the reviewer can go commit by commit.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Remove the desktop-window leftovers 🎯 MVP

- **Tasks**: T001–T024
- **Deliverable**: On main, a daemon's settings show no Notifications switch, a daemon starts on its old settings file, and a message that nothing sends fails a required check by name.
- **Satisfies**: US1 to US4, all acceptance scenarios; FR-001 to FR-017; SC-001 to SC-005
- **Verify**: quickstart §A, including the probe message
- **Depends on**: —
- **Tier**: full

One milestone although it passes the size rule: the owner asked for one pull request, most of the diff is deletion, and settings
and messages share one protocol number (research D9).
