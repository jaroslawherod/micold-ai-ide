# Tasks: Web client replaces the desktop app (#2061)

**Input**: plan.md, research.md, data-model.md, contracts/terminal-ws.md, quickstart.md.
Tasks are detailed for US1 (milestones M1a, M1b, M1c and M2). US2-US4 are listed as one planning task each:
their specs are provisional and each gets its own spec/plan pass (plan.md *Milestones*).

Format: `[ID] [P?] [Story] Description`. [P] = different files, no dependency on an unfinished task.
Every implementation task is preceded by the failing test that covers it (Constitution I).

## Phase 1: Setup

- [X] T001 Confirm how the daemon creates a shell-primary ("Terminal") session (research R3): trace `SessionProcess::Primary` and the regular-terminal mode in `crates/micold-core/src/protocol/messages.rs` and `crates/micold-daemon/src/server.rs`; record the chosen `ClientMsg` sequence in research.md R3 (replace the "T001 confirms" sentence)

## Phase 2: US1 backend (M1a, M1b; tests only, no UI)

### M1a: daemon byte log, protocol, authz

- [X] T002 [P] Failing unit tests for `TerminalLog` in `crates/micold-core/src/terminal_log.rs`: append/read_from contiguity, ring eviction at `TERMINAL_LOG_BYTES`, gap when `r < start`, clamp when `r > end`, exactly-once replay+live (data-model invariant)
- [X] T003 Implement `TerminalLog` in `crates/micold-core/src/terminal_log.rs` and export it from `crates/micold-core/src/lib.rs`
- [X] T004 [P] Failing serde round-trip tests for the new daemon messages `TerminalLogOpen`, `TerminalLogClose`, `TerminalLogBytes`, `TerminalLogGap`, `TerminalLogReset` in `crates/micold-core/src/protocol/messages.rs` tests
- [X] T005 Add those variants to `ClientMsg`/`DaemonMsg` in `crates/micold-core/src/protocol/messages.rs` (schema hash moves)
- [X] T006 [P] Failing tests for the client API types in `crates/micold-core/src/client_api/messages.rs` (each JSON example of contracts/terminal-ws.md parses/serializes exactly) and `classify.rs` (new kinds are `Access::Write`, `list_providers` is `Read`)
- [X] T007 Add the request/server variants, `Session.display_name`, `Session.exit_status`, `refused.reason` to `crates/micold-core/src/client_api/messages.rs` and classify them in `classify.rs`; regenerate `packages/protocol/schema/client-api.schema.json` and `src/generated/client-api.ts` with `scripts/api-types.sh` (`tests/client_api_schema.rs` green)
- [X] T008 Failing daemon test `crates/micold-daemon/tests/sessions/terminal_log_stream.rs`: a PTY session's output is served by `TerminalLogOpen` from 0, from a mid position, with a gap past the ring, and with `TerminalLogReset` after a restart (new epoch)
- [X] T009 Tap the reader thread in `crates/micold-daemon/src/supervisor.rs` (append before `parser.advance`), keep the log and epoch on the supervised process, and serve `TerminalLogOpen/Close` per connection in `crates/micold-daemon/src/server.rs`
- [X] T010 [P] Failing unit tests for `authz::may_drive` (visible daemon true; unknown or invisible false) in `crates/micold-daemon/src/orchestrator/authz.rs`, plus a regression test that existing `Access::Write` requests (those already served on `/api/ws` before this feature) still succeed for a signed-in user once the check is in place (green before and after; it guards T011)
- [X] T011 Implement `crates/micold-daemon/src/orchestrator/authz.rs` (D1, research R8) and call it in `ws.rs` for every `Access::Write` request; refusal is `error {code: "refused"}`; T010's regression test stays green

### M1b: orchestrator control and terminal over WS

- [X] T012 Failing integration test `crates/micold-daemon/tests/orchestrator/ws_session_control.rs`: `list_providers`, `create_session` (terminal and a provider) gives `session_created` and a feed `upsert`; `end_session` gives `ok` and `remove`; ending twice gives `ok`; daemon refusal gives `refused` with `reason`; unauthorized gives `refused`
- [X] T013 Implement session control in `crates/micold-daemon/src/orchestrator/directory.rs` (translate to `AiCliAvailabilityRequest`, `SessionCreate`/T001 sequence, `SessionKill`+`SessionDelete`) and dispatch in `ws.rs`
- [X] T014 Failing integration test `crates/micold-daemon/tests/orchestrator/ws_terminal.rs`: `open_terminal` replays then streams live with contiguous `pos`; `from` resumes; old `from` gives `terminal_gap`; other epoch gives `terminal_reset`; `terminal_input` reaches the PTY (echo); `terminal_resize` changes `stty size`; `terminal_ended` with exit status; input after end gives `refused`/`session_ended`; >1 MiB unsent gives `terminal_gap`
- [X] T015 Implement `crates/micold-daemon/src/orchestrator/terminal.rs` (per-socket `OpenTerminal`, base64, 64 KiB chunks, 1 MiB cap to gap) and wire `open_terminal`/`close_terminal`/`terminal_input`/`terminal_resize` into `ws.rs` and `directory.rs`
- [X] T016 Amend `specs/1732-client-ws-api/contracts/ws-protocol.md` line 30 per contracts/terminal-ws.md *Amendment to 1732* (FR-012)

## Phase 3: US1 client (M1c, M2)

### M1c: client UI and e2e (start, type, resize, scrollback, end)

- [x] T017 [P] Add `@xterm/xterm@6.0.0`, `@xterm/addon-fit@0.11.0`, `@xterm/addon-unicode11@0.9.0` to `apps/client/package.json` as exact pins (no `^`/`~`) and the lockfile. The pins are the reviewed versions (plan.md *Technical Context*): never auto-drift; changing a pin needs a note in the ledger *Decisions* (versions, `npm view` date, why) and the plan.md line updated in the same commit
- [x] T018 [P] [US1] Failing Jest tests `apps/client/tests/terminal/stream.test.ts` for `apps/client/src/features/terminal/stream.ts`: trim overlap, gap marker, reset, `pos > next` reopens, input refused unless `live`, serial monotonic, reconnect reopens with `from = next`
- [x] T019 [US1] Implement `apps/client/src/features/terminal/stream.ts`
- [x] T020 [P] [US1] Failing protocol tests `packages/protocol/tests/` for the new `OrchestratorApi` methods (`listProviders`, `createSession`, `endSession`, `openTerminal` returning a handle with `write`, `resize`, `close`, `onOutput`) in the real client (fake socket) and the mock (echo terminal)
- [x] T021 [US1] Extend `packages/protocol/src/api.ts`, `src/real/RealOrchestratorApi.ts`, `src/mock/` accordingly
- [x] T022 [P] [US1] Failing tests `apps/client/tests/i18n/refusal-reasons.test.ts`: every daemon refusal `reason` code (the snake_case `ErrorKind` set listed in contracts/terminal-ws.md, plus `session_ended`, `not_authorized`, `no_daemon`) has a non-empty key in both `en.json` and `pl.json`, and an unknown code falls back to a translated generic refusal
- [x] T023 [US1] Add the refusal-reason catalog keys (en + pl) and the `refusalMessage(reason)` helper used by every dialog and the terminal view
- [x] T024 [P] [US1] Failing component tests `apps/client/tests/session/NewSessionDialog.test.tsx` (kinds from `listProviders` + Terminal; disabled with a reason when no daemon is online; daemon refusal shown translated via T023, form stays open) and `EndSessionDialog.test.tsx` (confirm ends, cancel keeps)
- [x] T025 [US1] Implement `apps/client/src/features/session/NewSessionDialog.tsx`, `EndSessionDialog.tsx`, the "New session" and "End session" actions in `features/sidebar/Sidebar.tsx` and the session header, with en+pl strings in `src/i18n/en.json`, `pl.json`
- [x] T026 [P] [US1] Failing component test `apps/client/tests/session/TerminalView.test.tsx` (xterm mocked: output written in order, onData writes, fit resizes, ended state blocks input and shows the exit status) and `TerminalView.native.test.tsx` (native build renders the translated "web only" note); the strings (ended state, exit status with a number, native web-only note) are asserted in en and pl
- [x] T027 [US1] Implement `apps/client/src/features/terminal/TerminalView.web.tsx` (xterm + fit + unicode11, 10 000-line scrollback) and the native placeholder `TerminalView.tsx`, with the en+pl strings of T026 in `src/i18n/en.json`, `pl.json`. Not yet shown in `SessionContent.tsx`
- [x] T028 [US1] Red e2e: write `apps/client/e2e/stack/terminal.spec.ts` for SC-001 (start terminal, `echo hello`, end, under 30 s), SC-003 (full-screen redraw after resize) and reload shows scrollback then live (US1-3), and extend `apps/client/e2e/pseudo.spec.ts` to walk the new-session dialog, terminal view and end dialog (SC-005 for this slice). Run both and record that they fail because `SessionContent.tsx` does not yet show the terminal (failing step)
- [x] T029 [US1] Green: show `TerminalView` in `features/session/SessionContent.tsx` for terminal sessions; T028's specs pass in Chromium, Firefox and WebKit
- [x] T030 [US1] Update `docs/user-guide/web-client.md`: starting, typing in and ending sessions; the 4 MiB / 10 000-line caps; `needs_update` daemons

### M2: rename, paste, several sessions, lost connection, resume proof

Each pair below is red then green: the test task is committed and run failing before its implementation task.

- [x] T031 [US1] Red: test in `ws_session_control.rs`: `rename_session` sets/clears the display name via `WorktreeRename`, feed `upsert` carries `display_name`
- [x] T032 [US1] Green: implement rename in `directory.rs`/`ws.rs`
- [x] T033 [P] [US1] Red: component test `apps/client/tests/session/RenameDialog.test.tsx` and sidebar label precedence (display name, then label, then translated "Untitled session")
- [x] T034 [US1] Green: implement `features/session/RenameDialog.tsx` and the sidebar label, en+pl strings
- [x] T035 [P] [US1] Red: tests in `TerminalView.test.tsx` for paste (one write, bracketed when mode 2004 is on) and the clipboard-permission refusal message (en+pl)
- [x] T036 [US1] Green: implement paste handling in `TerminalView.web.tsx`
- [x] T037 [US1] Red: tests for switching sessions (only the shown session's stream is open; input goes to it only; switching back resumes from `next`) in `apps/client/tests/session/`
- [x] T038 [US1] Green: implement switching in `SessionContent.tsx`
- [x] T039 [US1] Red: tests for lost connection (terminal shows disconnected, typing refused, reconnect resumes or shows the gap marker, all translated)
- [x] T040 [US1] Green: implement in `TerminalView.web.tsx` and `stream.ts` wiring
- [x] T041 [US1] Stack e2e additions in `e2e/stack/terminal.spec.ts` (written failing against the unwired features if run before T032-T040, else asserting the finished behavior): SC-004 marker stream with mid-stream attach and forced reconnect; SC-002 200-keystroke echo latency p95 < 100 ms; two tabs on one session both see output and see "ended" (Edge *Concurrency*); rename and paste. Evidence: CI run 47532954764 on main 2b79c5240, job `web client e2e on the real stack` (145714064245): 57 passed on chromium, firefox and webkit, `terminal.spec.ts` SC-001 to SC-004, Edge *Concurrency*, rename and paste green on each
- [x] T042 [US1] Extend `e2e/pseudo.spec.ts` to the rename dialog and the disconnected/ended states (SC-005 for all US1 screens); update `docs/user-guide/web-client.md` for rename and lost connection
- [x] T042a [US1] Red then green: after a supervised restart of the primary, the orchestrator reopens the log on the new epoch and the client gets `terminal_reset` (from M1b review)
- [x] T042b [US1] Red then green: two sockets typing into one session share one input serial and neither goes stale (from M1b review)

## Phase 4+: Later stories (provisional)

- [x] T043 [US2] Spec and plan pass for US2 (projects and worktrees, FR-020, FR-021); tasks below (plan.md *M4 plan*, contracts/projects-ws.md)
- [x] T044 [US3] Spec and plan pass for US3 (structured sessions, FR-030); tasks below (plan.md *M3 plan*, contracts/structured-ws.md)
- [x] T045 [US4] Spec and plan pass for US4 (review, navigation, settings, FR-040; SC-006 sign-offs); append its tasks here (plan.md *M5 design*; split M5a-M5g)

### M5a: quick switcher

- [x] T085 [US4] Red then green: `QuickSwitcher` dialog lists every session of the snapshot as "project / worktree / session", filters by every typed word (case-insensitive, matches session, worktree or project name), arrow keys move the pick, Enter opens it; Ctrl+K / Cmd+K and a header button open it; en+pl
- [x] T086 [US4] Pseudo-locale Playwright check of the switcher; user guide section

### M5b: navigation

- [x] T087 [US4] Red then green: `features/navigation/history.ts`: opening a session (or the Overview) pushes a browser history entry `?session=<id>`; Back/Forward (popstate) reopen the entry's session or the Overview; a page loaded with `?session=` opens it; an id no longer in the snapshot falls back to the Overview
- [x] T088 [US4] Red then green: a session reached by Back/Forward keeps keyboard focus with the app: `TerminalView` takes `focus` (default true) and is not focused on show when false (jaro's decision)
- [x] T089 [US4] Red then green: Alt+ArrowDown / Alt+ArrowUp open the next / previous session in sidebar order (`neighbourSession` in `matches.ts`); the sidebar's open session row is marked selected
- [x] T090 [US4] Red then green: session header breadcrumb "[daemon /] project / worktree" above the title; status bar at the foot of the home screen: connection, daemons online "n of m", sessions, sessions needing attention; en+pl
- [x] T091 [US4] Playwright: open two sessions, Back returns to the first, Forward to the second, focus not in the terminal; pseudo-locale check of breadcrumb and status bar; user guide section

### M5c: settings relay (tests only)

- [x] T092 [US4] Design pass for M5c: plan.md *M5c design*, contracts/settings-ws.md; split M5c2 (Jira token save, label mapping)
- [x] T093 [P] [US4] Red then green: `client_api::messages` round-trips every example of contracts/settings-ws.md; `classify` marks `get_settings` Read and `update_settings` Write; schema and TS types regenerated. Files: `crates/micold-core/src/client_api/messages.rs`, `client_api/classify.rs`, `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts`, contracts/settings-ws.md
- [x] T094 [US4] Red: `crates/micold-daemon/tests/orchestrator/ws_settings.rs`: `get_settings` answers the daemon's switches; `update_settings` changes only the named ones, answers the new settings and a second client reads them; a foreign daemon's write is `not_permitted` and d1's settings stay unchanged; an unknown daemon is `not_found`
- [x] T095 [US4] Green: `LinkDirectory::get_settings`/`update_settings` in `orchestrator/directory.rs` (fresh `Welcome`, `SettingsSet`) and `ws.rs`; `Conversation::welcome_settings` in `orchestrator/list.rs`; test module registered in `tests/orchestrator/main.rs`. The daemon's `io_failed` save refusal is relayed by the shared `operation` path and not tested here (no fault hook on the settings file over WS); deferred to M5d's client error state

### M5c2: Jira token and label mapping (tests only)

- [x] T096 [US4] Design pass for M5c2: plan.md *M5c2 design*, contracts/settings-ws.md *M5c2*
- [x] T097 [P] [US4] Red then green: protocol 90 → 91, `ClientMsg::{JiraTokenState, JiraTokenSet, LabelMappingGet, LabelMappingSet}`, `OperationResult::{JiraToken, LabelMapping}` in `protocol_roundtrip`; `client_api::messages` round-trips every M5c2 example of contracts/settings-ws.md; `classify` marks `get_jira_token`, `get_label_mapping` Read and `set_jira_token`, `set_label_mapping` Write; schema and TS types regenerated
- [x] T098 [US4] Red: `crates/micold-daemon/tests/orchestrator/ws_settings.rs`: `set_jira_token` writes the daemon's token file (mode 0600), answers `saved: true` and never the token; `get_jira_token` reads `saved`; a `null` token removes the file; a blank token is `invalid_token`; `get_label_mapping` answers the default; `set_label_mapping` saves it and a second client reads it; a blank or repeated label is `invalid_mapping`; a foreign daemon's writes are `not_permitted` and change nothing
- [x] T099 [US4] Green: daemon handlers in `server.rs` (`DaemonState::{jira_token_saved, set_jira_token, set_label_mapping}`, `Catalog::set_label_mapping`), relay in `orchestrator/directory.rs` and `ws.rs`

### M5d: settings in the web client

- [x] T100 [US4] Design pass for M5d: plan.md *M5d design* (what shows, GitHub API base and container name deferred, GitHub tokens proposed as M5d2)
- [x] T101 [P] [US4] Red then green: `OrchestratorApi` `getSettings`/`updateSettings`/`getJiraToken`/`setJiraToken`/`getLabelMapping`/`setLabelMapping` on the real client (`packages/protocol/tests/real/settings.test.ts`) and the mock (`mockProjects.test.ts`, `control.failSettingsSave`)
- [x] T102 [US4] Red then green: settings dialog (`apps/client/src/features/settings/`, header **Settings**): switches saved as flipped, "PR status off", the `io_failed` save refusal as an error state (T095 deferral), Jira token save/remove, label mapping editor; en + pl; `tests/settings/settings.test.tsx`, pseudo and axe e2e
- [x] T103 [US4] Issue type from the daemon's own mapping: `typeForLabels`/`issueBranch`/`ticketBranch` take it, `NewWorktreeDialog` reads it (the mirrored default stays only as the fallback while it is read or if the read fails); user guide *Settings*

### M5d2: GitHub token

- [x] T104 [US4] Design pass for M5d2: plan.md *M5d2 design*, contracts/settings-ws.md *M5d2* (opt-in and token on the daemon, protocol 93)
- [x] T105 [P] [US4] Red then green: protocol 91 → 92 (`crates/micold-core/tests/schema_hash.rs`, `protocol_roundtrip.rs`), `ClientMsg::{GithubTokensState, GithubTokensEnable, GithubTokenSet}`, `OperationResult::GithubTokens` in `protocol_roundtrip`; `client_api::messages` round-trips every M5d2 example; `classify` marks `get_github_tokens` Read, `set_github_tokens`, `set_github_token` Write; schema and TS types regenerated
- [x] T106 [US4] Red then green: `micold_core::github_tokens` store (owner-only token file, opt-in marker, `active_entry`); daemon handlers (`server.rs`, `DaemonState::{github_tokens_state, set_github_tokens_enabled, set_github_token}`), relay in `orchestrator/directory.rs` and `ws.rs`; `ws_settings.rs`: state, opt-in, save/remove (mode 0600), blank and malformed refused `invalid_token`, foreign daemon `not_permitted`, token never in a reply, never in a log or a refusal
- [x] T107 [US4] Red then green: git, `gh`, session git env and add by URL use the stored token while the opt-in is on (`credential_config::with_stored_token` called from `git_credential.rs`, `gh_shim.rs` and `supervisor::config_git_edits`; `repo_clone::stored_token_credential_config` from `project_clone.rs`); tests for each
- [x] T108 [US4] Red then green: `OrchestratorApi` `getGithubTokens`/`setGithubTokensEnabled`/`setGithubToken` real and mock; `features/settings/GithubTokens.tsx` in `DaemonSettingsSection.tsx`, mock `packages/protocol/src/mock/index.ts`, en + pl; `tests/settings/settings.test.tsx`, axe and pseudo e2e; user guide *Settings*
- [x] T109 [US4] Design pass for M5e: plan.md *M5e design* (review backend cut M5e daemon read, M5e2 web relay, M5e3 marks/PR diff/send, M5f client; protocol 94)
- [x] T110 [P] [US4] Red then green: protocol 93 → 94 (`schema_hash.rs`, `protocol_roundtrip.rs`): `ClientMsg::ReviewRead {req, project, worktree_dir}`, `OperationResult::Review {comments, sending, marks}` round-trip (empty and filled); `version.rs` note
- [x] T111 [US4] Red then green: `Reviews::read` and `DaemonState::review_read` (W2 `NotFound` for an unlisted project or a worktree the catalog lacks, loads the review file on first use, writes nothing, empty lists for an empty entry) and the `server.rs` handler answering `OperationOk(Review)`; daemon lib tests
- [x] T112 [US4] Red then green: `crates/micold-daemon/tests/mcp/review_edit.rs` (its `Fixture`) over the daemon connection: `ReviewEdit` add/set text/delete/mark/`SetReviewed`, then `ReviewRead` returns them; a Sent entry reads `sending: false`; unknown project and worktree refused `NotFound`; docs/daemon.md line
- [x] T113 [P] [US4] Red then green: `client_api::messages` round-trips `get_review`, `edit_review` (each edit kind: `add`, `set_text`, `delete`, `clear_sent`, `discard_pending`, `mark`) and the `review {comments, sending}` answer with the web-shaped `ReviewComment` (id, path, side, start, end, quote, text, status draft/sent/applied/answered, reply, pr number); `classify` marks `get_review` Read and `edit_review` Write; schema and TS types regenerated (`scripts/api-types.sh`)
- [x] T114 [US4] Red then green: `LinkDirectory::{get_review, edit_review}` (`orchestrator/directory.rs`: location check as `changes_location`, an edit through `ClientMsg::ReviewEdit` then `ClientMsg::ReviewRead` on the same conversation, wire to web comment) and the `ws.rs` arms; `tests/orchestrator/ws_review.rs` over `/api/ws`: edit each kind and read back, a Sent comment's status, a foreign daemon `not_permitted`, an unknown project or location `not_found`, a refused edit (blank text, unknown id) carries the daemon's reason and changes nothing
- [x] T115 [US4] Red then green: `OrchestratorApi` `getReview`/`editReview` real and mock (`packages/protocol/src/{api.ts,real/RealOrchestratorApi.ts,mock/index.ts}`, the mock keeps comments per location and applies each edit kind), tests in `packages/protocol/tests/real/review.test.ts` and `mockProjects.test.ts`; `contracts/review-ws.md`

- [x] T116 [US4] Design pass for M5e3: plan.md *M5e3 design* (cut M5e3 working-tree marks and send, M5e4 pull request diff; protocol 95)
- [x] T117 [P] [US4] Red then green: protocol 94 → 95 (`schema_hash.rs`, `protocol_roundtrip.rs`): `ClientMsg::ChangeIds`, `OperationResult::ChangeIds {ids}`; `change_reads::change_ids` (scope as `list_changes`, unreadable ids left out) and the `server.rs` handler; daemon lib tests
- [x] T118 [P] [US4] Red then green: `client_api::messages` round-trips `set_reviewed`, `send_review` and `review {comments, sending, marks}` (`ReviewMark {path, pr?, current?}`); `classify` marks both Write; schema and TS types regenerated
- [x] T119 [US4] Red then green: `LinkDirectory::{set_reviewed, send_review}` and marks in `get_review`/`edit_review` (`orchestrator/directory.rs`, `review_relay.rs`, `ws.rs`); `tests/orchestrator/ws_review.rs`: mark, unmark, `not_changed`, a mark goes not current after the file changes, send with no session refused
- [x] T120 [US4] Red then green: `OrchestratorApi` `setReviewed`/`sendReview` real and mock, tests in `packages/protocol/tests/real/review.test.ts` and `mockProjects.test.ts`; `contracts/review-ws.md`

- [x] T121 [US4] Design pass for M5e4: plan.md *M5e4 design* (cut M5e4 daemon pull request read, M5e5 web relay scoped to a pull request; protocol 96)
- [x] T122 [P] [US4] Red then green: protocol 95 → 96 (`schema_hash.rs`, `protocol_roundtrip.rs`): `ClientMsg::PrChanges {number}`, `OperationResult::PrChanges {files, total, omitted, ids}`
- [x] T123 [US4] Red then green: `github_reads::pr_changes` (diff through `github_source`, `split_pr_diff`, `pr_change_ids`; refusals `github_disabled`, `pr_too_large` and the reads' codes) and the `server.rs` handler; daemon lib tests with `FakePullRequestSource`; docs/daemon.md line

- [x] T124 [US4] Design pass for M5e5: plan.md *M5e5 design* (cut M5e5 pull request files and marks over the web, M5e6 per-file pull request diff, anchors and send; no protocol change)
- [x] T125 [P] [US4] Red then green: `client_api::messages` round-trips `list_pr_changes {pr}`, its `pr_change_list` answer and `set_reviewed` with `pr`; `classify` marks `list_pr_changes` Read; schema and TS types regenerated
- [x] T126 [US4] Red then green: `LinkDirectory::list_pr_changes`, `set_reviewed` with `pr`, `current` on pull request marks (`orchestrator/directory.rs`, `review_relay.rs`, `ws.rs`); `tests/orchestrator/ws_review_pr.rs` with a scripted pull request source: file list, refusals, mark, `not_changed`, a mark goes not current after the pull request changes
- [x] T127 [US4] Red then green: `OrchestratorApi` `listPrChanges` and `setReviewed` with `pr`, real and mock, tests in `packages/protocol/tests/real/review.test.ts` and `mockProjects.test.ts`; `contracts/review-ws.md`

- [x] T128 [US4] Design pass for M5e6: plan.md *M5e6 design* (cut M5e6a daemon reads, M5e6b web relay, anchor and send; protocol 97)
- [x] T129 [P] [US4] Red then green: protocol 96 → 97 (`schema_hash.rs`, `protocol_roundtrip.rs`): `ClientMsg::PrHead`, `ClientMsg::PrFileDiff`, `OperationResult::PrHead {pr}`, `OperationResult::PrFileDiff {diff, pr}`
- [x] T130 [US4] Red then green: `github_reads::pr_head` and `pr_file_diff` (head from `list_branches` on the worktree's branch, `pr_not_found`, `not_in_pr`, `diff_too_large`, `github_disabled`) and the `server.rs` handlers; daemon lib tests with `FakePullRequestSource`; docs/daemon.md line

- [x] T131 [P] [US4] Red then green: `client_api::messages` round-trips `pr_file_diff` and its answer, `edit_review` `add` with `pr`, `send_review` with `pr`; `classify` marks `pr_file_diff` Read; schema and TS types regenerated
- [x] T132 [US4] Red then green: `LinkDirectory::pr_file_diff`, `add` with a pull request anchor, `send_review` with `pr` (`PrHead` then `ReviewSend`); `tests/orchestrator/ws_review_pr.rs`: diff with head, `pr_not_found`, `not_in_pr`, anchored comment, send
- [x] T133 [US4] Red then green: `OrchestratorApi` `prFileDiff`, `editReview` add with `pr`, `sendReview` with `pr`, real and mock; en and pl text for `pr_not_found`, `not_in_pr`, `pr_moved`; `contracts/review-ws.md`

### M5f1: the working tree's review in the Changes view

- [x] T134 [US4] Design pass for M5f: plan.md *M5f design* (cut M5f1 working-tree review in the Changes view, M5f2 a pull request in the same view, M5f3 review drawer and hand marks; no protocol change)
- [x] T135 [P] [US4] Red then green: `apps/client/src/features/review/useReview.ts` (entry read on open and Refresh, writes one at a time each replacing the entry, a refused write keeps it and shows its reason, an answer for a left location dropped); `apps/client/tests/review/useReview.test.tsx`
- [x] T136 [US4] Red then green: reviewed marks in the Changes view (`apps/client/src/components/ChangedFileList.tsx`, `apps/client/src/features/changes/ChangesView.tsx`): "reviewed" and "changed since review" on file rows, "n of m reviewed" in the header, a mark/unmark toggle above the selected file's diff, `not_changed` shown; `apps/client/tests/changes/ReviewMarks.test.tsx`
- [x] T137 [US4] Red then green: line comments in `apps/client/src/components/DiffView.tsx`: a comment button per text line, an inline editor, `add` with side/line/quote, the file's working-tree comments under their line with status and reply, edit and delete of a draft, comments off the diff listed above the hunks; `apps/client/tests/changes/LineComments.test.tsx`
- [x] T138 [US4] Red then green: the send bar (drafts count, **Send to session**, **Clear sent**, sending state); en + pl for every M5f1 string (`apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`); `apps/client/tests/changes/ReviewSend.test.tsx`; mock e2e in `apps/client/e2e/changes.spec.ts` (comment a line, mark the file, send); user guide `docs/user-guide/web-client.md` *Reviewing the changes*

### M5f2: a pull request in the Changes view

- [x] T139 [US4] Red then green: `useChanges` with a pull request as its source (`apps/client/src/features/changes/useChanges.ts`): the list from `listPrChanges`, a file's diff from `prFileDiff` with the `pr` head it was read at kept beside it, a source change resets the selection and drops the other source's answers, the pull request refusals (`github_disabled` as pull request status off, `pr_moved`, `pr_not_found`, `not_in_pr`, `pr_too_large`) in words; `apps/client/tests/changes/PrSource.test.tsx`
- [x] T140 [US4] Red then green: the source switch in `apps/client/src/features/changes/ChangesView.tsx`: **Working tree** / **Pull request #n** when the location's review row has a pull request, back to the working tree once the row has none (or another number); in pull request mode the header names the pull request and the head commit its diff was read at instead of the branch and base; en + pl for every M5f2 string (`apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`); `apps/client/tests/changes/PrSource.test.tsx`
- [x] T141 [US4] Red then green: the review tools scoped to the source (`apps/client/src/features/review/useReview.ts`, `apps/client/src/features/review/ReviewBar.tsx`, `ChangesView.tsx`): marks, comments and the draft count of the shown pull request only, `add` anchored on the open diff's `pr` head, `setReviewed`, `sendReview` and `clear_sent` with `pr`; `apps/client/tests/changes/PrReview.test.tsx`
- [x] T142 [US4] Mock e2e in `apps/client/e2e/changes.spec.ts` (switch to the pull request, comment a line, mark the file, send); user guide `docs/user-guide/web-client.md` *Reviewing the changes* (a pull request)

### M5f3: the review drawer and hand marks

- [x] T143 [US4] Design pass for M5f3: plan.md *M5f3 design* (drawer as a panel in the Changes view, Open through the source's list, hand marks, discard, range comments; no protocol change)
- [x] T144 [P] [US4] Red then green: `useReview` `mark` and `discardPending`, `add` with a range (`apps/client/src/features/review/useReview.ts`, `apps/client/src/components/LineComments.tsx`, `DiffView.tsx`: Shift+click widens the open comment to the line, same side and hunk); `apps/client/tests/review/useReview.test.tsx`, `apps/client/tests/changes/LineComments.test.tsx`
- [x] T145 [US4] Red then green: the drawer `apps/client/src/features/review/ReviewDrawer.tsx` (every comment by source and file, Open, mark applied / answered with a note, Discard drafts after a second press) and its use in `ChangesView.tsx` (Comments (n) toggle, a pick waits for its source's list, `ListState.pr`, focused card, missing file named); `apps/client/tests/changes/ReviewDrawer.test.tsx`
- [x] T146 [US4] en + pl for every M5f3 string (`apps/client/src/i18n/en.json`, `pl.json`); mock e2e in `apps/client/e2e/changes.spec.ts`; user guide `docs/user-guide/web-client.md` *Review comments drawer and hand marks*

### M5b-M5g (tasks written by each one's own pass)

- M5b navigation: back/forward over opened sessions (browser history), keyboard moves in the sidebar, session header and breadcrumb, status bar
- M5c settings relay: done above (T092–T095)
- M5c2 Jira token save and label mapping: tasks below (T096–T099)
- M5d settings in the web client (tasks above, T100–T103); shows `pull_requests: false` as "PR status off"; issue type from the daemon's own label mapping
- M5d2 GitHub token: paste a fine-grained token per daemon, per-daemon opt-in, used by the daemon's git and `gh` (tasks above, T104–T108)
- M5e review backend, cut by plan.md *M5e design*: M5e daemon read (T109–T112); M5e2 web relay of comments; M5e3 working-tree marks and send (T116–T120); M5e4 pull request diff, its marks and send; M5f review client (tasks by each pass)
- M5f review client, cut by plan.md *M5f design*: M5f1 working-tree review in the Changes view (T134–T138); M5f2 a pull request in the same view (T139–T142); M5f3 review drawer and hand marks (T143–T146)
- M5g cut by plan.md *M5g design*: M5g1 web view report (T147–T150); M5g2 terminal extras (T151–T154); M5g3 daemon connections, cut by plan.md *M5g3 design*: M5g3a list, forget, reconnect (T155–T161), M5g3b add by enrollment (own pass); M5g4 closing SC-006 (tasks by each pass); M6b large editor and commands fallback (T230–T236), M6c cut by plan.md *M6c design*: M6c1 settings half of the default template (T238, T250); M6c2 raw events, new-worktree prefill, spawn tree, plan usage (T251–T254)

### M5g1: the web view report

- [x] T147 [US4] Design pass for M5g: plan.md *M5g design* (cut M5g1 view report, M5g2 terminal extras, M5g3 daemon connections, M5g4 SC-006; overlap with #2126 recorded; SC-006 questions)
- [x] T148 [US4] Red then green: `report_view` request (`crates/micold-core/src/client_api/messages.rs`, `classify.rs` write, `KINDS`), `LinkDirectory::report_view` and `InProcess` (`crates/micold-daemon/src/orchestrator/directory.rs`), the socket's `ViewHandle` (`orchestrator/view.rs`, `ws.rs`); `crates/micold-daemon/tests/orchestrator/ws_view.rs` (an unread session reported in view is read; half, unknown and empty reports); schema and TypeScript regenerated
- [x] T149 [P] [US4] Red then green: `reportView` on `OrchestratorApi`, real (`RealOrchestratorApi.ts`) and mock; `packages/protocol/tests/real/transcript.test.ts`
- [x] T150 [US4] Red then green: `useViewReport` (`apps/client/src/features/attention/useViewReport.ts`, `platform/focus.ts`) used by `SessionContent`: reports while the window has focus, the daemon is online and the connection is up, withdraws on unmount; `apps/client/tests/attention/viewReport.test.tsx`; user guide *Sessions that need you*; `contracts/structured-ws.md` *Report what is in view*

### M5g2: terminal links and two panes

- [x] T151 [US4] Design pass for M5g2: plan.md *M5g2 design* (links through `@xterm/addon-web-links` 0.12.0 with a `noopener` handler; two panes side by side, active pane = the route's session; file drop and pasted paths dropped, D11)
- [x] T152 [P] [US4] Red then green: `openLink` (`apps/client/src/platform/openLink.ts`) and the web-links addon loaded by `TerminalView.web.tsx`; `apps/client/tests/platform/openLink.test.ts`, `apps/client/tests/session/TerminalView.test.tsx`
- [x] T153 [US4] Red then green: two panes in `SessionContent` (`apps/client/src/features/session/TerminalPanes.tsx`: **Side by side** menu, **One pane**, **Switch to**, focus-in opens the other pane's session; `onFocusIn` on `TerminalView`; `onOpenSession` from `app/(app)/index.tsx`; the pair in a store so a remount keeps it); `apps/client/tests/session/Switching.test.tsx`; `scripts/client/bundle-check.mjs` allows the addon
- [x] T154 [US4] en + pl for every M5g2 string (`apps/client/src/i18n/en.json`, `pl.json`); mock e2e `apps/client/e2e/terminal.spec.ts` (a typed URL opens a new tab without an opener; two panes, clicking the other makes it active); user guide `docs/user-guide/web-client.md` *Starting, typing in and ending sessions*

### M5g3a: list, forget and reconnect daemons

- [x] T155 [US4] Design pass for M5g3: plan.md *M5g3 design* (cut M5g3a, M5g3b; overlap with #2126 in ledger D14)
- [x] T156 [US4] Red then green: `Registry::forget` (refused while online or linking, closes a silent link) and `Registry::reset` (`crates/micold-core/src/orchestrator/registry.rs` tests)
- [x] T157 [US4] Red then green: client API `list_daemon_details`, `forget_daemon`, `reconnect_daemon` (`messages.rs`, `classify.rs`; schema and TypeScript regenerated); `Hub::reset_link` and the link loop's reset (`hub.rs`, `link.rs`); `InProcess` serves them (`directory.rs`, `ws.rs`); `crates/micold-daemon/tests/orchestrator/ws_daemons.rs`
- [x] T158 [P] [US4] Red then green: `listDaemonDetails`, `forgetDaemon`, `reconnectDaemon` on the real and mock `OrchestratorApi` (`packages/protocol/tests/real/daemons.test.ts`)
- [x] T159 [US4] Red then green: **Daemons** section in the settings dialog (`apps/client/src/features/settings/DaemonConnections.tsx`; `apps/client/tests/settings/daemons.test.tsx`)
- [x] T160 [US4] en + pl for every M5g3a string and the `daemon_online` refusal; mock e2e `apps/client/e2e/daemons.spec.ts`
- [x] T161 [US4] User guide `docs/user-guide/web-client.md` *Daemons*; ledger D14 (overlap with #2126)

### M5g3b: add a daemon by enrollment (moved to #1729)

No tasks: the design pass (plan.md *M5g3b design*) found the work is #1729's and #1730's; ledger D15.

### M5g4: SC-006 sign-off

- [x] T162 [US4] Audit every inventory line of spec.md against the delivered milestones; write plan.md *M5g4: SC-006 sign-off* (delivered with milestone and PR, dropped or moved with the sign-off, and lines not traceable to a task)
- [x] T163 [US4] Record "add a daemon by enrollment" as moved to #1729 (D15, issuecomment-7419949161) in the sign-off, spec.md SC-006 and the user guide's *Settings* (Daemons)
- [x] T164 [US4] Ledger: sign-off items open for jaro, M5 closed, close-out next

### M3a: structured backend (create, follow transcript, send prompt)

- [x] T046 [US3] Red: test `crates/micold-daemon/tests/orchestrator/read_structured_events.rs` (`a_follow_read_pushes_later_events_live`): `ReadStructuredEvents { follow: true }` serves the history then each later event live on that connection, without attaching; `follow: false` stays one-shot
- [x] T047 [US3] Green: `follow` on `ReadStructuredEvents` (serde default) and the per-connection follow stream in `server.rs`
- [x] T048 [P] [US3] Red then green: `client_api::messages` round-trips every example of contracts/structured-ws.md; `classify` marks `open_transcript`, `send_prompt` Write; schema regenerated (`packages/protocol`)
- [x] T049 [US3] Red: `crates/micold-daemon/tests/orchestrator/ws_structured.rs`: create with `structured: true` makes a structured session; `open_transcript` answers the history and pushes a later event as `transcript_entries`; `send_prompt` answers `ok` and the daemon receives the text; a terminal session is refused; `close_transcript` of a transcript not open is `not_found`
- [x] T050 [US3] Green: implement in `orchestrator/directory.rs` (structured create, transcript relay, send prompt) and `ws.rs`

### M3b: transcript and composer in the web client

- [x] T051 [US3] Red then green: `features/transcript/stream.ts` (pure): merge `transcript_opened`/`transcript_entries` by `seq`, drop repeats, reset on `transcript_reset` and reconnect
- [x] T052 [US3] Red then green: `TranscriptView` renders text (markdown), tool calls and results collapsed, status lines; `Composer` sends on Ctrl/Cmd+Enter, disabled while disconnected; `RealOrchestratorApi`/mock gain `openTranscript`, `sendPrompt`
- [x] T053 [US3] Red then green: New session offers "Structured" for providers that support it; `SessionContent` shows the transcript for a structured session; en+pl strings
- [x] T054 [US3] Stack e2e `e2e/stack/structured.spec.ts` with a fake stream-json CLI: start structured, send a prompt, reply appears without reload; pseudo-locale run; user guide section

### M3c: permission prompts and effort

- [x] T055 [US3] Red then green: relay `permission_requested`/`permission_resolved` to sockets with the session's transcript open; `answer_permission` (Allow, Always allow, Deny with message, plan and question choices) answered `ok`/`refused`
- [x] T056 [US3] Red then green: `set_effort` over `SetSessionEffort`; the session row carries its effort
- [x] T057 [US3] Red then green: client permission card under its tool call, answered state, effort picker; en+pl; stack e2e approve-and-continue

### M3d: attention, usage, attachments

- [X] T058 [US3] Red then green: attention flag on the session row and an attention list in the sidebar; browser notification when permitted and the session is not in view
- [X] T059 [US3] Red then green: usage (tokens, cost) and subagent rows in the transcript header
- [X] T060 [US3] Red then green: composer attachments (pick and drop pictures) sent as `images` within the daemon's limits; translated refusal

### M3e: terminal carry-overs

- [x] T061 [US1] Red then green: daemon lifecycle `restarting` signal; the orchestrator re-opens the primary's log on the new epoch and the client gets `terminal_reset` (T042a)
- [x] T062 [US1] Red then green: M1b review-A items: a daemon error sets `ended`; `Terminals.open` keyed by a parsed session id; the relay control channel bounded
- [x] T063 [US1] Red then green: LRU cap on hidden terminals in the client; the `.xterm` test hook only in e2e builds

### M4a: projects and worktrees backend

- [x] T064 [US2] Red then green: `client_api::messages` round-trips every example of contracts/projects-ws.md; `classify` marks `add_project`, `forget_project`, `create_worktree` Write and `list_branches` Read; `Location.status`; schema regenerated (`packages/protocol`)
- [x] T065 [US2] Red: `crates/micold-daemon/tests/orchestrator/ws_projects.rs`: a repository is added and appears in the feed, a plain folder is refused `not_a_repository`; branches are listed with `blocked`; a worktree is created from a new and from an existing branch and its location appears; forgetting a project removes it from the feed and leaves its folder; a foreign daemon is refused
- [x] T066 [US2] Green: implement in `orchestrator/directory.rs` (add, forget, branches, create worktree, location status) and `ws.rs`
- [x] T067 [US1] Carry-overs: the terminal's `busy` note says the terminal was closed (en+pl); `web:export:e2e` script for a hand-run stack e2e

### M4b: projects and worktrees in the web client

- [x] T068 [US2] Red then green: `OrchestratorApi` (real and mock) gains `addProject`, `forgetProject`, `listBranches`, `createWorktree` (waits up to 5 minutes for `worktree_created`, not the usual request timeout); refusal keys `not_a_repository`, `invalid_path`, `invalid_branch` (en+pl)
- [x] T069 [US2] Red then green: Add project dialog (daemon, path) and Forget project confirmation (says sessions stop, files stay); en+pl
- [x] T070 [US2] Red then green: New worktree dialog (new branch, or an existing one by typeahead over `list_branches`, blocked ones shown disabled), then New session in it; worktree state icon in the sidebar; en+pl
- [x] T071 [US2] Stack e2e `e2e/stack/projects.spec.ts`: add a repository, create a worktree, start a session in it, forget the project; pseudo-locale run; user guide section

### M4c: issues, tickets, PR and CI status (provisional)

- [x] T072 [US2] Design pass: where `gh` and Jira run for the web (daemon-side), create a worktree from a GitHub issue or Jira ticket, PR/CI/issue status on locations (FR-021); see plan.md *M4c design*. M4c split into M4c1 (GitHub backend), M4c2 (client), M4c3 (Jira); their tasks are written once D7 (credential) is answered

### M4c1: GitHub issues and PR/CI status backend

- [x] T073 [US2] Red then green: protocol 87 → 88, `ClientMsg::{IssueList, ReviewStatus}`, `OperationResult::{Issues, ReviewStatus}` (`ReviewStatus {rows, pull_requests, issues}`; a PR row has `number, title, url, state, checks, review, conflict`) and their row types; roundtrip test
- [x] T074 [US2] Red then green: the daemon answers `IssueList` and `ReviewStatus` with its own machine's `gh` (D7 A; an injected `GithubSource` in tests); refusals `github_disabled`, `no_github_remote`, `gh_missing`, `not_signed_in`, `no_access`, `offline`, `rate_limited`, `timed_out`, `github_unavailable`, `github_failed`
- [x] T075 [US2] Red then green: the orchestrator relays `list_issues` (optional `search`) → `issues` and `review_status` → `review_status` (rows by location id); read access; contracts/projects-ws.md; generated client types

### M4c2: issue picker and PR/CI status in the web client

- [x] T076 [US2] Red then green: the protocol client's `listIssues(daemon, project, search?)` → `IssueListing` and `reviewStatus(daemon, project)` → `ReviewReading` (rows by location id, `pullRequests`, `issues`), real (35 s deadline) and mock
- [x] T077 [US2] Red then green: New worktree dialog *From a GitHub issue*: the open issues, narrowed locally when the listing is complete and by a GitHub search otherwise; the branch is named from the issue as the desktop does (`{type}/{number}_{name}`, editable) and created as a new branch; the ten GitHub refusals translated; en+pl
- [x] T078 [US2] Red then green: sidebar review badges per worktree (PR number, state, checks, review, conflict; a closed issue), read on change and every 3 minutes; `pull_requests: false` shows "PR status off", never "no PR"; a failed read translated; en+pl
- [x] T079 [US2] Stack e2e in `e2e/stack/projects.spec.ts`: a project without a GitHub remote says why in the sidebar and in the issue picker; user guide section

### M4c3: Jira tickets

M4c3a (backend, tests only) is built first; M4c3b (client ticket picker) builds on M4c2's New worktree issue picker and waits for it to merge.

- [x] T080 [US2] Red then green: protocol 88 → 89, `ClientMsg::TicketList {project, search}`, `OperationResult::Tickets {tickets, total_open, complete}`, `TicketRow {key, number, title, labels, updated_at, author, type_name}`; roundtrip test
- [x] T081 [US2] Red then green: the daemon answers `TicketList` with the project's saved Jira connection and the API token in its own machine's token file (`<data_dir>/jira/<project id>.token`, D7 A; Jira Cloud adapter ported from the desktop, an injected `JiraSource` and token dir in tests); refusals `jira_disabled`, `not_connected`, `no_token`, `credentials_refused`, `no_access`, `offline`, `rate_limited`, `timed_out`, `not_jira_cloud`, `jira_failed`; the token never in a frame
- [x] T082 [US2] Red then green: the orchestrator relays `list_tickets` (optional `search`) → `tickets`; read access; contracts/projects-ws.md; generated client types
- [x] T083 [US2] Red then green (M4c3b): the protocol client's `listTickets(daemon, project, search?)`, real and mock; New worktree dialog *From a Jira ticket* beside M4c2's issue picker, branch named from the ticket as the desktop does; the ten Jira refusals translated; en+pl
- [x] T084 [US2] Stack e2e (M4c3b): a project without a Jira connection says why in the ticket picker; user guide section

### M6a1: environment-include settings

- [x] T200 [US4] Design pass for M6a: plan.md *M6a design* (cut M6a1 environment-include settings, M6a2 project setup command, M6a3 start script; the sandbox bring-up needs nothing in the web)
- [x] T201 [US4] Red then green: `Settings` and `SettingsChange` carry `env_include_enabled`, `env_include_script_path`, `env_include_timeout_secs` (`crates/micold-core/src/client_api/messages.rs`; schema and TypeScript regenerated); `InProcess` reads them from the `Welcome` and sends them in the one `SettingsSet` (`crates/micold-daemon/src/orchestrator/directory.rs`); `crates/micold-daemon/tests/orchestrator/ws_settings.rs` (changed, clamped timeout read back, a second client sees it)
- [x] T202 [P] [US4] Red then green: the three fields on `DaemonSettings`/`SettingsChange` (`packages/protocol/src/api.ts`), real and mock (`RealOrchestratorApi.ts`, `mock/index.ts`); `packages/protocol/tests/real/settings.test.ts`
- [x] T203 [US4] Red then green: **Environment include** group in `DaemonSettingsSection` (`apps/client/src/features/settings/DaemonSettingsSection.tsx`, `apps/client/src/features/settings/EnvIncludeSettings.tsx`: switch, script path, timeout seconds, **Save**); `apps/client/tests/settings/envInclude.test.tsx`
- [x] T204 [US4] en + pl for every M6a1 string; user guide `docs/user-guide/web-client.md` *Settings*; `specs/2061-web-desktop-parity/contracts/settings-ws.md` *M6a1*

### M6a2: project setup command

- [x] T210 [US4] Design pass for M6a2: plan.md *M6a2 design* (watch relayed on the socket like the transcript; the run state in a Setup dialog per project, not on the sidebar rows; the command held by the orchestrator; no desktop notification)
- [x] T211 [US4] Tests with the code, no red recorded (daemon): a `SetupOutputWatch` is answered first with the location's `SetupChanged` (`run: None` without a record), so a connection that never attached reads an ended run's state; `crates/micold-daemon/src/setup.rs` (unit test `a_watch_starts_with_the_runs_state_or_none`)
- [x] T212 [US4] Tests with the code, no red recorded (orchestrator): client API `get_project_setup`, `set_project_setup`, `run_setup`, `stop_setup`, `open_setup`, `close_setup` and `project_setup`, `setup_opened`, `setup_changed`, `setup_output` (`crates/micold-core/src/client_api/messages.rs`, `crates/micold-core/src/client_api/classify.rs`; schema and TypeScript regenerated); the relay `crates/micold-daemon/src/orchestrator/setup.rs`, `crates/micold-daemon/src/orchestrator/directory.rs`, `crates/micold-daemon/src/orchestrator/ws.rs`, `crates/micold-daemon/src/orchestrator/mod.rs`; `crates/micold-daemon/tests/orchestrator/ws_setup.rs` (set, run, follow, a later client reads the ended run, stop, busy, refusals) and `crates/micold-daemon/tests/orchestrator/main.rs`; `specs/2061-web-desktop-parity/contracts/setup-ws.md`
- [x] T213 [P] [US4] Tests with the code, no red recorded: `getProjectSetup`, `setProjectSetup`, `runSetup`, `stopSetup`, `openSetup` (and its handle's close) on the client API, real and mock (`packages/protocol/src/api.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts`); `packages/protocol/tests/real/setup.test.ts`, `packages/protocol/tests/mockProjects.test.ts`, `packages/protocol/tests/api.test.ts`
- [x] T214 [US4] Tests with the code, no red recorded: a **Setup** button on each project opens a dialog with the command (Save, Clear) and, per worktree, its state, Run, Stop and live output (`apps/client/src/features/setup/run.ts`, `apps/client/src/features/setup/useSetupRun.ts`, `apps/client/src/features/setup/ProjectSetupDialog.tsx`, `apps/client/src/features/sidebar/Sidebar.tsx`); `apps/client/tests/setup/run.test.ts`, `apps/client/tests/setup/projectSetup.test.tsx`
- [x] T215 [US4] en + pl for every M6a2 string (`apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`); user guide `docs/user-guide/web-client.md` *Project setup*
- [x] T216 [US4] Review fixes (red first): the orchestrator sends only a command it holds, so the daemon's own command is never wiped by a run or a new worktree (`crates/micold-daemon/src/orchestrator/directory.rs`; `ws_setup` `a_command_the_daemon_holds_survives_a_web_run_and_a_new_worktree`); a lost daemon ends the relay with `setup_reset`, mapped to `disconnected` so `useSetupRun` opens again (`crates/micold-core/src/client_api/messages.rs`, `crates/micold-daemon/src/orchestrator/setup.rs`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `apps/client/src/features/setup/useSetupRun.ts`; `ws_setup` `a_followed_setup_is_reset_when_its_daemon_is_lost`, `packages/protocol/tests/real/setup.test.ts`); contracts/setup-ws.md, user guide

### M6a2b: setup follow-ups (D17: build all three, plan.md *M6a2b design*)

- [x] T217 [US4] A setup tag on each worktree row of the sidebar (state: setting up, failed), from a setup watch per visible worktree; en + pl; user guide *Project setup* (jaro agreed: ledger D17, plan.md *Open for jaro* 6)
- [x] T218 [US4] A notification when a setup run fails, through the web's notification machinery; en + pl (jaro agreed: ledger D17, plan.md *Open for jaro* 6)
- [x] T219 [US4] The command durable and readable: the orchestrator persists the setup command (or reads it from the daemon with a new request) so `get_project_setup` answers after an orchestrator restart and a daemon restart; red first
- [x] T221 [US4] Stack e2e for the Setup dialog against a real orchestrator and daemon (deferred from M6a2)

### M6a3: start script, read side

- [x] T220 [US4] Design pass for M6a3: plan.md *M6a3 design* (the daemon wire has no message that writes its configuration file, so this PR reads the start script and last run; editing is cut to M6a3b)
- [x] T222 [US4] Red then green: `get_startup` answered `startup` (`StartupState`, `StartupRun`): the daemon's resolved `startup:` line, the last `StartupReport` (outcome, reason, time) and its output only for `warned` and `failed`, `restart_needed`; read access (`crates/micold-core/src/client_api/messages.rs`, `crates/micold-core/src/client_api/classify.rs`); relayed from the daemon's `ConfigRequest` (`crates/micold-daemon/src/orchestrator/directory.rs`, `crates/micold-daemon/src/orchestrator/ws.rs`); `crates/micold-daemon/tests/orchestrator/ws_startup.rs` (declared in `crates/micold-daemon/tests/orchestrator/main.rs`); schema and TypeScript regenerated
- [x] T223 [P] [US4] Red then green: `getStartup` on the client API, real and mock (`packages/protocol/src/api.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts` with `control.setStartup`); `packages/protocol/tests/real/settings.test.ts`
- [x] T224 [US4] Red then green: **Start script** group in `DaemonSettingsSection` (`apps/client/src/features/settings/StartupScript.tsx`, `apps/client/src/features/settings/DaemonSettingsSection.tsx`): policy line, last run with reason and time, output of a run that went wrong, restart note, refresh; `apps/client/tests/settings/startupScript.test.tsx`
- [x] T225 [US4] en + pl for every M6a3 string (`apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`); user guide `docs/user-guide/web-client.md` *Settings*; `specs/2061-web-desktop-parity/contracts/settings-ws.md` *M6a3*

### M6a3b: edit the start script

- [x] T226 [US4] Design pass for M6a3b (a daemon wire message that writes the `[startup]` table and an inline script file on the daemon's machine, protocol bump, who may write it), then tasks written here: plan.md *M6a3b design*
- [x] T227 [US4] Red then green: daemon wire `ClientMsg::{StartupScriptGet, StartupScriptSet}`, `OperationResult::StartupScript`, `StartupScriptForm`, `StartupScriptSource`, `StartupOnFailure`, `StartupRunPolicy` (`crates/micold-core/src/protocol/messages.rs`), `PROTOCOL_VERSION` bumped to 101 with its line, capability `startup-edit/1` (`crates/micold-daemon/src/startup_edit.rs`, `CAPABILITY`); `crates/micold-core/tests/protocol_roundtrip.rs`; `docs/daemon.md`
- [x] T228 [US4] Red then green: the daemon reads and writes its `[startup]` table (`crates/micold-daemon/src/startup_edit.rs`, `toml_edit` keeping the rest of the file and `env_file`; inline script `web-startup.sh` beside the file, owner-only, the file's mode kept; checked with `validate_text` before the file is replaced; `not_editable` for no file or a sandbox kind, `invalid_startup`, `io_failed`; `ConfigRuntime::check` after a write so `restart_needed` shows), answered in `crates/micold-daemon/src/server.rs`; unit tests in `startup_edit.rs`
- [x] T229 [US4] Red then green: client API `get_startup_script` / `set_startup_script` answered `startup_script` (`crates/micold-core/src/client_api/messages.rs`), both write access (`classify.rs`, D1 `may_drive`), relayed in `crates/micold-daemon/src/orchestrator/directory.rs` and `ws.rs`; `crates/micold-daemon/tests/orchestrator/ws_startup.rs` (write, read back, restart flag, not permitted for an unseen daemon); schema and TypeScript regenerated
- [x] T241 [P] [US4] Red then green: `getStartupScript` / `setStartupScript` on the client API, real and mock (`packages/protocol/src/api.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts`); `packages/protocol/tests/real/settings.test.ts`
- [x] T242 [US4] Red then green: **Edit** in the Start script group (`apps/client/src/features/settings/StartupScript.tsx`, `apps/client/src/features/settings/StartupScriptForm.tsx`): inline text or a path, shell, timeout, on failure, when to run, export environment; Save, Remove script, Cancel; refusal shown; read-only when not editable; `apps/client/tests/settings/startupScript.test.tsx`
- [x] T243 [US4] en + pl for every M6a3b string; user guide `docs/user-guide/web-client.md` *Settings*; `specs/2061-web-desktop-parity/contracts/settings-ws.md` *M6a3b*

## Dependencies

T001 gates T013. T002 to T003 to T008/T009. T004 to T005 to T009. T006 to T007 to T012-T015, T020-T021. T010 to T011 to T012. T009, T011 to T013-T015. M1b needs M1a; M1c needs M1b. T018 to T019; T020 to T021 to T025, T027; T022 to T023 to T024-T025; T026 to T027 to T028 to T029. M2 depends on M1c. T043-T045 depend on M2. M3a to M3d in order; M3e needs only M2; M4a needs M3e; M4b needs M4a; M4c needs M4b.

## Implementation Strategy

Three backend-first, test-only-UI-free milestones (M1a, M1b) keep each PR near 800 lines; M1c makes
the web client work end to end (the MVP: it can do work). M2 completes US1 (rename, paste,
multi-session, connection loss, the resume proof and latency budget). Each later story gets its own
planning pass before tasks.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). Size target: about 800 changed lines or fewer per PR.

### M1a: daemon byte log, protocol, authz

- **Tasks**: T001-T011
- **Deliverable**: the daemon keeps a byte-addressed output log per PTY process and serves it (`TerminalLog*` messages); the client API types and regenerated schema carry the new request kinds; `authz::may_drive` guards every write request. Tests only, no UI.
- **Satisfies**: FR-005, FR-006 (daemon side), FR-011, FR-012 (types); data-model invariants
- **Verify**: `mise run test-core`; `terminal_log_stream.rs`; `client_api_schema.rs`
- **Depends on**: none
- **Tier**: full

### M1b: orchestrator session control and terminal over WS

- **Tasks**: T012-T016
- **Deliverable**: over `/api/ws` a signed-in client can list providers, create and end sessions, and open, drive, resize and resume a terminal stream. Tests only, no UI.
- **Satisfies**: FR-001, FR-002, FR-003, FR-004, FR-007, FR-008 (server side), FR-012
- **Verify**: `ws_session_control.rs`, `ws_terminal.rs`
- **Depends on**: M1a
- **Tier**: full

### M1c: client UI and e2e (start, type, resize, scrollback, end) (MVP)

- **Tasks**: T017-T030
- **Deliverable**: in the web client a user starts a session (provider or Terminal) on a daemon, types into its live xterm terminal, resizes, reloads and sees scrollback then live output, and ends it after a confirmation, in en and pl, with translated daemon refusals.
- **Satisfies**: US1 acceptance scenarios 1, 2, 3, 4, 6, 8; FR-001 to FR-008, FR-010, FR-011; SC-001, SC-003
- **Verify**: quickstart §A, §B steps 1, 2, 4, 5 (End), 6; `mise run client-e2e-stack` (`terminal.spec.ts`)
- **Depends on**: M1b
- **Tier**: full

### M2: rename, paste, switching and lost connection

- **Tasks**: T031-T042b
- **Deliverable**: sessions can be renamed, pasted into, switched between with isolated input, and survive a dropped connection with no repeated or missing output (or a visible gap).
- **Satisfies**: US1 acceptance scenarios 5, 7, 8; FR-009, FR-013; SC-002, SC-004, SC-005; Edge *Connection lost*, *Concurrency*
- **Verify**: quickstart §B steps 3, 5 (rename), §C
- **Depends on**: M1c
- **Tier**: full

### M3a: structured backend (create, follow transcript, send prompt)

- **Tasks**: T044, T046-T050
- **Deliverable**: over `/api/ws` a signed-in client creates a structured session, follows its transcript live and sends it a prompt (contracts/structured-ws.md). Tests only, no UI.
- **Satisfies**: US3 scenario 1 (server side); FR-030 (transcript, prompt)
- **Verify**: `read_structured_events.rs`, `orchestrator/ws_structured.rs`, `mise run test-core`
- **Depends on**: M2
- **Tier**: full

### M3b: transcript and composer in the web client

- **Tasks**: T051-T054
- **Deliverable**: in the web client a user starts a structured session, sends a prompt and sees the reply stream into the transcript without a reload, in en and pl.
- **Satisfies**: US3 scenario 1; FR-030, FR-010
- **Verify**: `mise run client-e2e-stack` (`structured.spec.ts`); quickstart (added by T054)
- **Depends on**: M3a
- **Tier**: full

### M3c: permission prompts and effort

- **Tasks**: T055-T057
- **Deliverable**: a pending permission prompt shows under its tool call; answering it lets the agent continue and marks it answered; the effort can be switched.
- **Satisfies**: US3 scenario 2; FR-030
- **Verify**: `ws_structured.rs` permission cases; stack e2e approve-and-continue
- **Depends on**: M3b
- **Tier**: full

### M3d: attention, usage, attachments

- **Tasks**: T058-T060
- **Deliverable**: a session needing attention is flagged in the attention list and notified when allowed; usage and subagents show; prompts carry pictures.
- **Satisfies**: US3 scenario 3; FR-030; M3 inventory
- **Verify**: client tests; stack e2e attention case
- **Depends on**: M3c
- **Tier**: full

### M3e: terminal carry-overs

- **Tasks**: T042a, T061-T063
- **Deliverable**: a terminal survives a supervised restart of its process (reset, then live output); hidden terminals are capped; the test hook is absent from production builds.
- **Satisfies**: FR-009, Edge *Connection lost*; M1b/M2 review follow-ups
- **Verify**: `ws_terminal.rs` restart case; client tests
- **Depends on**: M2
- **Tier**: full

### M4a: projects and worktrees backend

- **Tasks**: T043, T064-T067
- **Deliverable**: over `/api/ws` a signed-in client adds a repository as a project, lists its branches, creates a worktree from a new or existing branch, and forgets the project; locations carry their state (contracts/projects-ws.md). Tests only, no UI (plus two M3e carry-overs).
- **Satisfies**: US2 scenarios 1, 2 (branches), 4 (server side); FR-020 (projects, branches); FR-021 (state)
- **Verify**: `orchestrator/ws_projects.rs`, `mise run test-core`
- **Depends on**: M3e
- **Tier**: full

### M4b: projects and worktrees in the web client

- **Tasks**: T068-T071
- **Deliverable**: in the web client a user adds a project, creates a worktree on a new or existing branch, sees it with its state icon, starts a session in it and forgets the project, in en and pl.
- **Satisfies**: US2 scenarios 1, 2 (branches), 4; FR-020, FR-010
- **Verify**: `mise run client-e2e-stack` (`projects.spec.ts`)
- **Depends on**: M4a
- **Tier**: full

### M4c: issues, tickets, PR and CI status (provisional)

- **Tasks**: T072 (design pass); the rest is split into M4c1, M4c2 and M4c3 below. The M4c3 task section is not written yet (it waits on its Jira design).
- **Deliverable**: per its design pass: a worktree from a GitHub issue or Jira ticket; PR, CI and issue status on worktrees.
- **Satisfies**: US2 scenarios 2 (issue, ticket), 3; FR-020, FR-021
- **Verify**: the verify of M4c1, M4c2 and M4c3
- **Depends on**: M4b
- **Tier**: full

### M4c1: GitHub issues and PR/CI status backend

- **Tasks**: T073–T075
- **Deliverable**: over `/api/ws` a client lists and searches a project's open GitHub issues and reads each worktree's PR, CI and issue status, through the daemon's own `gh` login; tests only.
- **Satisfies**: US2 scenarios 2 (issue, server side), 3 (server side); FR-021
- **Verify**: `cargo test -p micold-daemon --test orchestrator ws_github`
- **Depends on**: M4b
- **Tier**: full

### M4c2: issue picker and PR/CI status in the web client

- **Tasks**: T076–T079
- **Deliverable**: in the web client a user creates a worktree from a GitHub issue (branch named from it) and sees each worktree's PR, CI and issue status, or "PR status off", in en and pl.
- **Satisfies**: US2 scenarios 2 (issue), 3; FR-021
- **Verify**: `pnpm --filter @micold/client test` (`tests/projects/issues.test.tsx`, `tests/review/review.test.tsx`); `mise run client-e2e-stack` (`projects.spec.ts`)
- **Depends on**: M4c1

### M4c3: Jira tickets

- **Tasks**: T080–T082 (M4c3a, backend); T083–T084 (M4c3b, client, after M4c2 merges)
- **Deliverable**: over `/api/ws` a client lists and searches a project's open Jira tickets, read by the daemon with its own stored token (M4c3a, tests only); in the web client a user creates a worktree from a Jira ticket, in en and pl (M4c3b).
- **Satisfies**: US2 scenario 2 (ticket); FR-021
- **Verify**: `cargo test -p micold-daemon --test orchestrator ws_jira` (M4c3a); client tests and stack e2e (M4c3b)
- **Depends on**: M4c1 (M4c3a); M4c2 (M4c3b)
- **Tier**: full

### M5: review, navigation, settings (provisional)

- **Tasks**: T045 (design pass, done); split into M5a-M5g below (plan.md *M5 design*)
- **Deliverable**: per US4 after its spec pass; SC-006 inventory closed.
- **Satisfies**: US4; FR-040; SC-006
- **Verify**: set by each part
- **Depends on**: M4c
- **Tier**: full

### M5a: quick switcher

- **Tasks**: T085–T086
- **Deliverable**: Ctrl+K / Cmd+K (or the header button) opens a quick switcher; typing part of a session, worktree or project name lists the matching sessions; Enter opens the picked one
- **Satisfies**: US4 scenario 2; FR-040 (quick switcher)
- **Verify**: `npm test -- tests/navigation` in apps/client; Playwright pseudo check
- **Depends on**: M4c
- **Tier**: full

### M5b: navigation

- **Tasks**: T087–T091
- **Deliverable**: Back/Forward move between opened sessions (browser history), Alt+ArrowUp/Down move through the sidebar's sessions, the session header shows its breadcrumb, a status bar shows connection, daemons, sessions and attention
- **Satisfies**: FR-040 (keyboard, back/forward); SC-006 inventory (breadcrumb, status bar)
- **Verify**: `npm test -- tests/navigation` in apps/client; Playwright `e2e/navigation.spec.ts` and pseudo check
- **Depends on**: M5a
- **Tier**: full

### M5c: settings relay

- **Tasks**: T092–T095
- **Deliverable**: over `/api/ws` a client reads a daemon's settings and turns its switches (pull request status, GitHub issues, Jira, worktree guard, notifications, terminal history) on or off; tests only
- **Satisfies**: FR-040 (settings, server side); SC-006 inventory (settings)
- **Verify**: `cargo test -p micold-daemon --test orchestrator ws_settings`
- **Depends on**: M5b
- **Tier**: full

### M5c2: Jira token and label mapping

- **Tasks**: T096–T099
- **Deliverable**: over `/api/ws` a client saves or removes a project's Jira API token on the owning daemon's machine (never read back) and reads and saves the label-to-type mapping; tests only
- **Satisfies**: FR-040 (settings, server side); SC-006 inventory (settings: Jira token, label mapping)
- **Verify**: `cargo test -p micold-daemon --test orchestrator ws_settings`
- **Depends on**: M5c
- **Tier**: full

### M5d: settings in the web client

- **Tasks**: T100–T103
- **Deliverable**: the Settings dialog shows each daemon's switches, "PR status off", the `io_failed` save refusal, the Jira token and the label mapping, and names a worktree branch's type from the daemon's mapping
- **Satisfies**: FR-040 (settings); SC-006 inventory (settings)
- **Verify**: `pnpm --filter @micold/client test -- tests/settings` and `playwright test e2e/smoke.spec.ts e2e/pseudo.spec.ts`
- **Depends on**: M5c2
- **Tier**: full

### M5d2: GitHub token

- **Tasks**: T104–T108
- **Deliverable**: per daemon, the web client pastes a GitHub token and switches on "use the stored GitHub token for git and gh"; the daemon stores it (owner-only, never sent back or logged) and its git, `gh`, session git and add by URL use it while the opt-in is on (protocol 93)
- **Satisfies**: FR-040 (settings); SC-006 inventory (GitHub tokens)
- **Verify**: `cargo test -p micold-daemon --test orchestrator ws_settings`; `cargo test -p micold-daemon --lib stored`; `cargo test -p micold-core --test protocol_roundtrip`; `pnpm --filter @micold/client test -- tests/settings packages/protocol`; `playwright test e2e/smoke.spec.ts e2e/pseudo.spec.ts`
- **Depends on**: M5d
- **Tier**: full

### M5e: review comments, daemon read

- **Tasks**: T109–T112
- **Deliverable**: a client of the daemon reads an entry's review comments and reviewed marks without attaching (`ReviewRead`, protocol 94); tests only
- **Satisfies**: FR-040 (review, server side)
- **Verify**: `cargo test -p micold-daemon --test mcp m5e`; `cargo test -p micold-daemon --lib review::tests`; `cargo test -p micold-core --test main protocol_roundtrip`; `cargo test -p micold-core --test main schema_hash`
- **Depends on**: M5d2
- **Tier**: full

### M5e2: review comments, web relay

- **Tasks**: T113–T115
- **Deliverable**: over `/api/ws` a client reads a location's review comments (`get_review`) and edits them (`edit_review`: add, set text, delete, clear sent, discard pending, mark), each answered `review {comments, sending}` read after the edit through the daemon's `ReviewRead`; real and mock `OrchestratorApi`; no UI yet
- **Satisfies**: FR-040 (review, server side)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_review`; `mise run test-core`; `pnpm --filter @micold/client test -- packages/protocol`; `scripts/api-types.sh --check`
- **Depends on**: M5e
- **Tier**: full

### M5e3: reviewed marks and send, web relay

- **Tasks**: T116–T120
- **Deliverable**: over `/api/ws` a client marks a working-tree file reviewed (`set_reviewed`, the daemon's change id via `ChangeIds`, protocol 95), reads marks with `current` in `review`, and sends the drafts to the entry's session (`send_review`); real and mock `OrchestratorApi`; no UI yet
- **Satisfies**: FR-040 (review, server side)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_review`; `cargo test -p micold-daemon --lib change_reads`; `cargo test -p micold-core --test main protocol_roundtrip`; `pnpm --filter @micold/client test -- packages/protocol`; `scripts/api-types.sh --check`
- **Depends on**: M5e2
- **Tier**: full

### M5e4: a pull request's files, daemon read

- **Tasks**: T121–T123
- **Deliverable**: design pass (plan.md *M5e4 design*: cut M5e4 daemon read, M5e5 web relay scoped to a pull request); the daemon answers `PrChanges {number}` with a pull request's files and change ids from its own `gh` (protocol 96); tests only, no web relay yet
- **Satisfies**: FR-040 (review, server side)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --lib github_reads`; `scripts/build-lock.sh cargo test -p micold-core --test main protocol_roundtrip schema_hash`
- **Depends on**: M5e3
- **Tier**: full

### M5e5: a pull request's files and marks, web relay

- **Tasks**: T124–T127
- **Deliverable**: design pass (plan.md *M5e5 design*); over `/api/ws` a client lists a pull request's files (`list_pr_changes`) and marks them reviewed (`set_reviewed` with `pr`), with `current` on a pull request's marks in `review`; real and mock `OrchestratorApi`; no UI, no protocol change
- **Satisfies**: FR-040 (review, server side)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_review`; `scripts/build-lock.sh cargo test -p micold-core --test main client_api`; `pnpm --filter @micold/client test -- packages/protocol`; `scripts/api-types.sh --check`
- **Depends on**: M5e4
- **Tier**: full

### M5e6a: a pull request file's diff and head, daemon read

- **Tasks**: T128–T130
- **Deliverable**: design pass (plan.md *M5e6 design*: cut M5e6a daemon reads, M5e6b web relay); the daemon answers `PrHead` and `PrFileDiff` with a pull request's head (from the worktree branch's pull requests) and one file's diff (protocol 97); tests only, no web relay yet
- **Satisfies**: FR-040 (review, server side)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-core --test protocol_roundtrip`; `scripts/build-lock.sh cargo test -p micold-core --test schema_hash`; `scripts/build-lock.sh cargo test -p micold-daemon --lib github_reads`
- **Depends on**: M5e5
- **Tier**: full

### M5e6b: a pull request file's diff, anchors and send, web relay

- **Tasks**: T131–T133
- **Deliverable**: over `/api/ws` a client reads one pull request file's diff with its head (`pr_file_diff`), adds a comment anchored to it (`add` with `pr`) and sends a pull request's drafts (`send_review` with `pr`); real and mock `OrchestratorApi`; en and pl refusal text; no UI
- **Satisfies**: FR-040 (review, server side)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_review`; `scripts/build-lock.sh cargo test -p micold-core --lib client_api`; `pnpm --filter @micold/client test -- packages/protocol`; `scripts/api-types.sh --check`
- **Depends on**: M5e6a
- **Tier**: full

### M5f1: the working tree's review in the Changes view

- **Tasks**: T134–T138
- **Deliverable**: design pass (plan.md *M5f design*: cut M5f1, M5f2, M5f3); in the web client's Changes view a user marks a working-tree file reviewed (and sees "changed since review"), comments on a diff line, edits or deletes a draft, and sends the drafts to the location's session; en and pl
- **Satisfies**: US4 acceptance scenario 1 (working tree); FR-040 (review)
- **Verify**: `pnpm --filter @micold/client test -- tests/review tests/changes`; `pnpm --filter @micold/client e2e -- changes.spec.ts`; `pnpm --filter @micold/client typecheck`
- **Depends on**: M5e6b
- **Tier**: full

### M5f2: a pull request in the Changes view

- **Tasks**: T139–T142
- **Deliverable**: in the web client's Changes view of a worktree with a pull request, a user switches to **Pull request #n**, sees its files and a file's diff, marks files reviewed, comments on a line (anchored on the head commit the diff was read at) and sends the pull request's drafts to the location's session; the pull request refusals in words; en and pl
- **Satisfies**: US4 acceptance scenario 1 (pull request); FR-040 (review)
- **Verify**: `pnpm --filter @micold/client test -- tests/changes tests/review`; `pnpm --filter @micold/client e2e -- changes.spec.ts`; `pnpm --filter @micold/client typecheck`
- **Depends on**: M5f1
- **Tier**: full

### M5f3: the review drawer and hand marks

- **Tasks**: T143–T146
- **Deliverable**: in the web client's Changes view a user opens a drawer of every review comment of the location (by source and file), goes to a comment's file and line, marks a sent comment applied or answered by hand, discards a source's drafts, and comments on a range of lines (Shift+click); en and pl
- **Satisfies**: US4 acceptance scenario 1 (review drawer); FR-040 (review)
- **Verify**: `pnpm --filter @micold/client test -- tests/changes tests/review`; `pnpm --filter @micold/client e2e -- changes.spec.ts`; `pnpm --filter @micold/client typecheck`
- **Depends on**: M5f2
- **Tier**: full

### M5g1: the web view report

- **Tasks**: T147–T150
- **Deliverable**: a session open in a focused browser window is read on its daemon: its `needs you` flag clears and no new one is raised while the window shows it; a window without focus reports nothing
- **Satisfies**: FR-030 (attention, from the web); ledger follow-ups M3d and M3e
- **Verify**: `cargo test -p micold-daemon --test orchestrator ws_view`; `pnpm --filter @micold/client test -- tests/attention`; `pnpm --filter @micold/protocol test`; `pnpm --filter @micold/client typecheck`
- **Depends on**: M5f3
- **Tier**: full

### M5g2: terminal links and two panes

- **Tasks**: T151–T154
- **Deliverable**: in the web client a URL in terminal output opens in a new tab (no opener), and two terminal sessions show side by side in the content pane, the route's session active; file drop and pasted paths dropped (D11); en and pl; client only
- **Satisfies**: FR-040 (terminal extras, #2061 inventory M5); ledger D11, D13
- **Verify**: `pnpm --filter @micold/client test -- tests/session tests/platform`; `pnpm --filter @micold/client e2e -- terminal.spec.ts`; `pnpm --filter @micold/client typecheck`
- **Depends on**: M5g1
- **Tier**: full

### M5g3a: list, forget and reconnect daemons

- **Tasks**: T155–T161
- **Deliverable**: in the web client's settings a **Daemons** section lists each daemon with its status, kind, protocol version, last seen and capabilities, forgets an offline daemon (an online one is refused `daemon_online`) and reconnects a linked one (its link ends and it dials again); no daemon wire change; en and pl
- **Satisfies**: FR-040 (daemon connections, #2061 inventory M5); ledger D12, D14
- **Verify**: `cargo test -p micold-daemon --test orchestrator ws_daemons`; `pnpm --filter @micold/client test -- tests/settings/daemons`; `pnpm --filter @micold/protocol test`; `pnpm --filter @micold/client typecheck`; `pnpm --filter @micold/client e2e -- daemons.spec.ts`
- **Depends on**: M5g2
- **Tier**: full

### M5g3b: add a daemon by enrollment (moved to #1729)

- **Tasks**: none (design pass only; plan.md *M5g3b design*)
- **Deliverable**: none in #2061. No daemon can link over the network yet (#1730) and enrollment is #1729's mTLS design; jaro handed it over (ledger D15, comment https://github.com/jaroslawherod/micold-ai-ide/issues/1729#issuecomment-7419949161), which now carries the web part (create, list, revoke tokens in the Daemons section, en + pl)
- **Satisfies**: FR-040 (daemon connections) except add by enrollment, recorded as moved in the SC-006 sign-off
- **Depends on**: M5g3a
- **Tier**: full

### M5g4: SC-006 sign-off

- **Tasks**: T162–T164
- **Deliverable**: every #2061 inventory line is delivered (milestone, PR) or dropped or moved with jaro's sign-off, written in plan.md *M5g4: SC-006 sign-off*; spec.md SC-006 points to it; the ledger records the open sign-off items; no code
- **Satisfies**: SC-006; ledger D2, D11, D15
- **Verify**: `scripts/check-criteria-observables.sh specs/2061-web-desktop-parity/spec.md`; every inventory line of spec.md appears in the plan's table
- **Depends on**: M5g3a
- **Tier**: docs

### M6a1: environment-include settings

- **Tasks**: T200–T204
- **Deliverable**: each daemon's settings in the web client show the environment-include switch, script path and timeout (seconds) as the daemon holds them, and saving them changes them on the daemon (the timeout as the daemon clamps it), as the desktop's Settings did; en and pl
- **Satisfies**: FR-040 (settings, #2061 inventory M4 env-include scripts); ledger D16 item 2
- **Verify**: `cargo test -p micold-daemon --test orchestrator ws_settings`; `pnpm --filter @micold/client test -- tests/settings/envInclude`; `pnpm --filter @micold/protocol test`; `pnpm --filter @micold/client typecheck`
- **Depends on**: M5g4
- **Tier**: full

### M6a2: project setup command

- **Tasks**: T210–T216
- **Deliverable**: in the web client a project's Setup dialog sets and clears its setup command, runs and stops it at each worktree, and shows each worktree's run state and the live output of its latest run, as the desktop's setup did; en and pl
- **Satisfies**: FR-040 (sandbox project setup); ledger D16 item 2
- **Verify**: `cargo test -p micold-daemon --test orchestrator ws_setup`; `cargo test -p micold-daemon --lib setup`; `pnpm --filter @micold/client test -- tests/setup`; `pnpm --filter @micold/protocol test`; `pnpm --filter @micold/client typecheck`
- **Depends on**: M6a1
- **Tier**: full

### M6a2b: setup follow-ups (D17: build all three)

- **Tasks**: T217–T219, T221
- **Deliverable**: the sidebar row tag and the failure notification the desktop had for setup runs, a durable setup command, and a stack e2e for the Setup dialog (plan.md *M6a2b design*)
- **Satisfies**: FR-040 (sandbox project setup); SC-006 (plan.md *Open for jaro* 6)
- **Verify**: `cargo test -p micold-daemon --test orchestrator ws_setup`; `cargo test -p micold-daemon --test orchestrator every_shipped_version_upgrades`; `pnpm --filter @micold/client test -- tests/setup`; `pnpm --filter @micold/client typecheck`; `pnpm --filter @micold/client e2e:stack -- setup.spec.ts`
- **Depends on**: M6a2
- **Tier**: full

### M6a3: start script, read side

- **Tasks**: T220, T222–T225
- **Deliverable**: each daemon's settings in the web client show its start script as the daemon resolved it (script, shell, timeout, failure and run policy) and how this start's run went (outcome, reason, time, and the end of the output of a run that went wrong), as the desktop's Settings -> Daemons -> Start script showed it; en and pl
- **Satisfies**: FR-040 (start scripts, read side); ledger D16 item 2
- **Verify**: `cargo test -p micold-daemon --test orchestrator ws_startup`; `pnpm --filter @micold/client test -- tests/settings/startupScript`; `pnpm --filter @micold/protocol test`; `pnpm --filter @micold/client typecheck`
- **Depends on**: M6a1
- **Tier**: full

### M6a3b: edit the start script

- **Tasks**: T226–T229, T241–T243
- **Deliverable**: edit a daemon's start script (inline text or a path on its machine) and its run policy from the web client; the daemon writes its own `[startup]` table and says a restart is needed; en and pl
- **Satisfies**: FR-040 (start scripts, write side); ledger D16 item 2
- **Verify**: `cargo test -p micold-daemon --test orchestrator ws_startup`; `cargo test -p micold-daemon --lib startup_edit`; `cargo test -p micold-core --test main protocol_roundtrip`; `pnpm --filter @micold/client test -- tests/settings/startupScript`; `pnpm --filter @micold/protocol test`; `pnpm --filter @micold/client typecheck`
- **Depends on**: M6a3
- **Tier**: full

### M6b: large editor and commands fallback

- **Tasks**: T230–T236
- **Deliverable**: in the web client's composer a **Large editor** button opens a modal copy of the draft (Done or Ctrl/Cmd+Enter writes it back, Cancel or Escape drops it, pictures untouched), and a draft of `/` and a name lists Claude Code's fallback commands (arrows, Enter/Tab/press fill `/<name> `, Escape closes; terminal-only commands show why, fill nothing and are not sent); en and pl; client only
- **Satisfies**: FR-040 (composer extras, #2061 inventory M3); ledger D16 item 3
- **Verify**: `pnpm --filter @micold/client test -- tests/transcript`; `pnpm --filter @micold/client typecheck`; `pnpm --filter @micold/client lint`
- **Depends on**: M5g4
- **Tier**: full

### M6c1: default prompt template in settings

- **Tasks**: T238, T250
- **Deliverable**: the default prompt template is a daemon setting read and saved over the settings relay and edited in the web Settings with placeholder help; en and pl
- **Satisfies**: FR-040 (composer extras, #2061 inventory M3); ledger D16 item 3
- **Verify**: `pnpm --filter @micold/client test -- tests/settings`; `cargo test -p micold-daemon --test orchestrator ws_settings`
- **Depends on**: M6b
- **Tier**: full

### M6c2: Claude plan usage in the status bar

- **Tasks**: T254–T259
- **Deliverable**: each online daemon's Claude plan usage in the web status bar: its headline window and when it resets, refreshed every minute, in the error colour with a note once a window reaches the daemon's warning threshold; nothing while plan usage is off or no reading is held; en and pl; no daemon wire change
- **Satisfies**: FR-040 (status bar extras, #2061 inventory M3); ledger D16 item 3
- **Verify**: `pnpm --filter @micold/client exec jest tests/navigation/planUsage`; `pnpm --filter @micold/protocol test -- tests/real/planUsage`; `cargo test -p micold-daemon --test orchestrator ws_plan_usage`
- **Depends on**: M6c1
- **Tier**: full

### M6c3: new-worktree prefill, spawn tree design

- **Tasks**: T260–T265
- **Deliverable**: the new worktree's session step offers a first prompt prefilled from the daemon's default template (`render_prompt_template`, `SessionCreate.first_prompt`, `PROTOCOL_VERSION` 101 → 102), en and pl; plan.md *M6c3 design* with the spawn tree design; raw events and the spawn tree build cut to M6c3b and M6c3c (the 800-line split rule)
- **Verify**: `cargo test -p micold-daemon --test orchestrator ws_prompt_prefill`; `cargo test -p micold-daemon --test mcp_default_prompt a_wire_session_create`; `cargo test -p micold-core --test main prompt_template`; client jest `tests/projects/promptPrefill.test.tsx`, protocol jest `tests/real/promptPrefill.test.ts`
- **Satisfies**: FR-040 (transcript extras, #2061 inventory M3); ledger D16 item 3; 1161 FR-006, FR-007, FR-011, FR-012
- **Depends on**: M6c2
- **Tier**: full

### M6c3b: raw events

- **Tasks**: T266–T267
- **Deliverable**: a "Show raw events" toggle in the transcript showing the entries `content::entries` leaves out, with the CLI's line; client API only (the daemon already sends `raw`); en and pl
- **Verify**: `cargo test -p micold-core --lib client_api::content`; `cargo test -p micold-daemon --test orchestrator ws_structured`; `cd packages/protocol && pnpm test -- tests/rawEvents.test.ts`; `cd apps/client && pnpm exec jest tests/transcript/rawEvents.test.tsx`
- **Satisfies**: FR-040; ledger D16 item 3
- **Depends on**: M6c3
- **Tier**: full

### M6c3c: spawn tree

- **Tasks**: T268–T269
- **Deliverable**: the subagent runs of a structured session as a tree in the transcript header, each run's entries nested under it (plan.md *M6c3 design*, *Spawn tree*); client API only; en and pl
- **Satisfies**: FR-040; ledger D16 item 3
- **Depends on**: M6c3
- **Tier**: full

### M6b: large editor and commands fallback

- [x] T230 [US3] Design pass for M6b: plan.md *M6b design* (each *Open for jaro* 3 item against the web client and the desktop at `f2deb55ff^`; cut M6b client-only, M6c next)
- [x] T231 [US3] Red then green: `apps/client/src/features/transcript/commands.ts`: the fallback list, `paletteQuery`, `narrow`, `terminalOnlyOf` (`apps/client/tests/transcript/commands.test.ts`)
- [x] T232 [US3] Red then green: the palette in the composer: open on `/name`, arrows, Enter/Tab/press accept, Escape closes, terminal-only row fills nothing, a terminal-only draft is refused, other drafts sent as written (`apps/client/src/features/transcript/CommandPalette.tsx`, `apps/client/src/features/transcript/Composer.tsx`; `apps/client/tests/transcript/commandPalette.test.tsx`)
- [x] T233 [US3] Red then green: large editor dialog (`apps/client/src/features/transcript/LargeEditor.tsx`): Done and Ctrl/Cmd+Enter write back, Cancel and Escape drop, text only, pictures kept (`apps/client/tests/transcript/largeEditor.test.tsx`)
- [x] T234 [US3] en + pl for every M6b string (`apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`; palette note, rows' reasons, large editor); pseudo-locale and catalog tests stay green
- [x] T235 [US3] User guide `docs/user-guide/web-client.md` (slash commands, large editor); plan.md *M5g4* table rows for the large editor and commands fallback updated; ledger notes in the return
- [x] T236 [US3] Reviews A and B, findings fixed

### M6c: raw events, default template, spawn tree, plan usage (cut by plan.md *M6c design*)

M6c is built in slices, each a PR. Slice M6c1 (this pass) delivers the settings half of T238; the
rest is M6c2 (T250 onward), each item its own pass.

- [x] T237 [US3] Superseded, moved to T251: Raw events: daemon read of a session's raw event lines, `OrchestratorApi` request, a toggle in the transcript, en + pl
- [x] T238 [US3] Composer default template, settings half (M6c1): settings relay field (`Settings.default_prompt_template`, `SettingsChange`, `ws_settings.rs`), Settings field with placeholder help (`PromptTemplateField.tsx`), en + pl; the prefill of the new-worktree dialog is T252 (M6c2)
- [x] T239 [US3] Superseded, moved to T253: Spawn tree: parent id on `AgentRow` (wire, mock, real), nested rows in the transcript header, en + pl
- [x] T240 [US3] Superseded, moved to T254: Plan usage: daemon push of the plan reading, protocol type, status-bar label and warning look, en + pl
- [x] T250 [US3] Reviews A and B for M6c1, findings fixed: late reviews on 647c4dd^..647c4dd (A opus, B sonnet, round 1, CHANGES), fixed in the close-out PR #2173 (template refused on save `unknown_placeholder`/`unbalanced_brace`, field names the placeholder, help on literal braces, `setDone(false)` on save, contract rows; M6c1 reds after the fact in `tdd/cycle-log.md`); scoped round 2 by the orchestrator

### M6c2: Claude plan usage (cut by plan.md *M6c2 design*)

- [x] T251 [US3] Superseded, moved to T261: Raw events
- [x] T252 [US3] Superseded, moved to T260: Prefill of the new-worktree dialog's first prompt
- [x] T253 [US3] Superseded, moved to T262 and T263: Spawn tree
- [x] T254 [US3] Design pass for M6c2: plan.md *M6c2 design* (cut: plan usage here, the rest M6c3; the usage is read from the daemon's own `Welcome`, so no daemon wire change and `PROTOCOL_VERSION` stays 97)
- [x] T255 [US3] Red then green, daemon relay: `get_plan_usage` and `plan_usage` in the client API (`crates/micold-core/src/client_api/messages.rs`, `crates/micold-core/src/client_api/classify.rs`), answered by the orchestrator from the daemon's `Welcome` (`crates/micold-daemon/src/orchestrator/directory.rs`, `crates/micold-daemon/src/orchestrator/list.rs`, `crates/micold-daemon/src/orchestrator/ws.rs`; `crates/micold-daemon/tests/orchestrator/ws_plan_usage.rs`, `crates/micold-daemon/tests/orchestrator/main.rs`); contract `specs/2061-web-desktop-parity/contracts/plan-usage-ws.md`
- [x] T256 [US3] Red then green, API: `getPlanUsage` on the real client and the mock with `control.setPlanUsage` (`packages/protocol/src/api.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts`; `packages/protocol/tests/real/planUsage.test.ts`); the schema and generated types regenerated (`packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts`)
- [x] T257 [US3] Red then green, status bar: `PlanUsageStatus.tsx` per online daemon, refreshed every minute, warning look and words (`apps/client/src/features/navigation/PlanUsageStatus.tsx`, `apps/client/src/features/navigation/StatusBar.tsx`; `apps/client/tests/navigation/planUsage.test.tsx`)
- [x] T258 [US3] en + pl for every M6c2 string (`apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`); user guide `docs/user-guide/web-client.md` (status bar)
- [x] T259 [US3] Reviews A and B for M6c2, findings fixed (round 1 of both done; fixes in the "M6c2 review round 1 fixes" commit)

### M6c3: new-worktree prefill, spawn tree design (cut by plan.md *M6c3 design*)

- [x] T260 [US3] Red then green: the new worktree's first prompt: `render_prompt_template` → `rendered_prompt` answered by the orchestrator from the daemon's `Welcome` (`WorktreeFacts::for_worktree` in `crates/micold-core/src/prompt_template.rs`, shared with the daemon's MCP facts; `crates/micold-core/src/client_api/messages.rs`, `classify.rs`; `crates/micold-daemon/src/orchestrator/directory.rs`, `ws.rs`; `crates/micold-daemon/tests/orchestrator/ws_prompt_prefill.rs`); `create_session.prompt` → daemon `SessionCreate.first_prompt`, typed once the CLI is ready (`crates/micold-core/src/protocol/messages.rs`, `version.rs` 99 → 100, `crates/micold-daemon/src/server.rs`, `ops.rs`; `crates/micold-daemon/tests/mcp_default_prompt.rs`); `renderPromptTemplate` and `createSession({ prompt })` on the real client and the mock (`packages/protocol/tests/real/promptPrefill.test.ts`); the First prompt field in `NewSessionDialog.tsx` after `NewWorktreeDialog.tsx` (`apps/client/tests/projects/promptPrefill.test.tsx`, `crates/micold-core/tests/prompt_template.rs`, `crates/micold-daemon/tests/orchestrator/main.rs`); schema regenerated (`packages/protocol/schema/client-api.schema.json`); en + pl (`apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`); contract `specs/2061-web-desktop-parity/contracts/prompt-prefill-ws.md`; the `SessionCreate` test literals per the milestone's drift file
- [x] T261 [US3] Superseded, moved to T266: Raw events (no daemon wire change needed: plan.md *M6c3 design*)
- [x] T262 [US3] Spawn tree design (T239): plan.md *M6c3 design*, *Spawn tree*: the tree comes from the structured stream's `parent_tool_use_id`, not the hook rows
- [x] T263 [US3] Superseded, moved to T268: Spawn tree build (`AgentRow` gains no parent: the hooks share no key with the tool calls)
- [x] T264 [US3] User guide `docs/user-guide/web-client.md` for the first prompt (raw events and the spawn tree go with T266 and T268)
- [x] T265 [US3] Reviews A and B for M6c3, findings fixed

### M6c3b: raw events

- [x] T266 [US3] Raw events (T237): `read_session`/`open_transcript` option for the entries `client_api::content::entries` leaves out (thinking, system init and status, unreadable lines) with the CLI's raw line; a "Show raw events" toggle in the transcript (desktop `structured/transcript/visibility.rs`); mock and real; en + pl; user guide
- [x] T267 [US3] Reviews A and B for M6c3b, findings fixed

### M6c3c: spawn tree

- [x] T268 [US3] Spawn tree build per plan.md *M6c3 design*: `ContentEntry.parent_tool_use_id`, `turn_end` and a tool result's `tool_use_id` (`crates/micold-core/src/client_api/content.rs`); the client's tree of agent tool calls in the transcript header (`apps/client/src/features/transcript/spawnTree.ts`), each run's entries folded under it; mock and real; en + pl; user guide
- [x] T269 [US3] Reviews A and B for M6c3c, findings fixed

## Phase TDD-R: TDD remediation (from `tdd/verification.md`, verdict FAIL)

The feature is not done until the blocking findings (T270 to T272) are cleared. Each box is ticked with its evidence or disposition (close-out, 2026-12-05).

- [x] T270 [US1-US4] Finding 1 (HIGH): write `tdd/test-list.md` (behaviours with ids, state, `traces` to FR/SC/US scenarios) from spec.md and plan.md, and classify the behaviours the cycle log records as "no red run" (M1b T012-T015, M3d T058-T060, M4b T068-T070, M4c1 T073-T075, M5d2 T105-T108, M5e2 T113-T115, M6a2 T211-T215, M6c1 T238, M6a3 T222-T224) as TEST_AFTER. Done when `/speckit-tdd-verify specs/2061-web-desktop-parity` finds the list and reports no `NO_TEST`. Disposition: waived, see `tdd/verification.md` *Dispositions* (1).
- [x] T271 [US1-US4] Finding 2 (HIGH): for each TEST_AFTER behaviour in T270, do a red-after-the-fact run (revert the source file to the commit before, run the named test, record the failure in `tdd/cycle-log.md`) as M5e6b/M6c3 already did. Done when every row has a recorded failing assertion or a reasoned waiver for a compile-only red, and `cd apps/client && pnpm jest <path>` / `cargo test -p <crate> <filter>` is green again afterwards. Disposition: M6c1 reds run after the fact (cycle log); the rest waived, see `tdd/verification.md` *Dispositions* (2).
- [x] T272 [US1] Finding 3 (HIGH, unmeasured): SC-001 to SC-004 (`apps/client/e2e/stack/terminal.spec.ts`, `stack.spec.ts`) were never run in this audit (no Playwright browsers) and never in Firefox/WebKit locally. Run `cd apps/client && pnpm playwright test e2e/stack/terminal.spec.ts e2e/stack/stack.spec.ts` where browsers exist and record the p95 latency and marker-stream results in the cycle log. Done by CI: CI run 47532954764 on main 2b79c5240, job `web client e2e on the real stack` (145714064245): 57 passed on chromium, firefox and webkit; see `tdd/verification.md` *Dispositions* (3).
- [x] T273 [US3] Finding 4 (MED): tick T250 or record why it stays open (M6c1 behaviours are DONE in the cycle log, T250 is unticked, `tasks.md:800`). Done when `grep -n 'T250' tasks.md` shows `[x]` or a reason. Done: T250 ticked with the late M6c1 reviews.
- [x] T274 Finding 5 (MED): replace the fixed 300 ms sleep in `crates/micold-daemon/tests/orchestrator/ws_setup.rs:218` (and the 50 ms poll at :362 if it is not a condition wait) with a wait on the daemon link state. Done when `cargo test -p micold-daemon --test orchestrator ws_setup` passes 5 of 5 runs. Done: the 300 ms sleep is a wait until a second client reads `daemon_unreachable`; the 50 ms poll at :362 already waits on a condition (offline listing) bounded by 15 s, kept. `ws_setup` 8 passed 5 of 5 runs.
- [x] T275 Finding 6 (MED): mutant `crates/micold-daemon/src/orchestrator/terminal.rs:151` `>` to `>=` hung the `orchestrator::` lib run past 500 s instead of failing an assertion. Make `terminal.rs` test at :366 fail fast (bounded loop) so a boundary slip is reported. Done when the mutant fails `cargo test -p micold-daemon --lib orchestrator::terminal` within 10 s. Done: the fill loop is bounded and asserts exactly `UNSENT_CAP` is held; the `>=` mutant fails `exactly the cap is held` (`left: 0`, `right: 1048576`) in 0.13 s.
