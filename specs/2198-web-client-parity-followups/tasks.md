# Tasks: Web client: finish desktop parity follow-ups

**Input**: `specs/2198-web-client-parity-followups/` (spec.md, plan.md, research.md, data-model.md, contracts/README.md)
**Tests**: mandatory (Constitution I). Each milestone starts with its failing Playwright e2e (M2-M4 first add the mock fixture the e2e needs), then Jest tests, then the code.
**Docs**: each story updates `docs/user-guide/web-client.md` in its own milestone (Constitution VII).
**i18n**: every new string goes into `apps/client/src/i18n/en.json` and `pl.json` (FR-011). Paths below are under `apps/client/` unless they start with `docs/`, `packages/` or `specs/`.

Format: `[ID] [P?] [Story] Description`. `[P]` = disjoint files.

## Phase 1: User Story 1 - Worktree to session flow (P1) 🎯 MVP

**Independent test**: `e2e/worktree-session.spec.ts` on chromium, firefox and webkit.

### Tests first

- [x] T001 [US1] Write `e2e/worktree-session.spec.ts` (fails before): create worktree, start session, assert worktree expanded + session selected + default sibling reads "default worktree" (scenarios 1, 2, SC-001); expansion and manual collapse kept across a real `?session=` push (scenario 5, FR-002); 400 px drawer pick then New session opens on it (scenario 3, FR-003); `?session=` for a late-listed session is kept, then selected (scenario 4, FR-004). Reproduce the cause first (plan.md, *Risks*, `?session=` drop site)
- [x] T002 [P] [US1] Jest: `tests/sidebar/sidebarState.test.ts` (new) (reveal once per open id, manual collapse kept, other worktrees keep state, sign-out reset), `tests/sidebar/worktreeLabel.test.ts` (new) (label helper, en + pl), `tests/navigation/home.test.tsx` additions (picked worktree cleared when a session opens elsewhere; `?session=` held until listed, `listed` outlives remount)

### Implementation

- [x] T003 [US1] Add the default-label key `worktree.default` to `src/i18n/en.json` and `src/i18n/pl.json` (see T005)
- [x] T004 [P] [US1] Create the zustand store `src/features/sidebar/sidebarState.ts` (`revealedSession`, `opened`, `closed`; data-model.md) and the picked-worktree store (`LocationId | undefined`) in the same file or `src/features/sidebar/pickedWorktree.ts`; both reset by `src/features/shell/signOut.ts`
- [x] T005 [US1] Make the default row use the shared label: `src/components/LocationRow.tsx` (`worktreeLabel`), `src/features/sidebar/tree.ts`, `src/features/overview/Overview.tsx`, the worktree picker in `src/features/session/NewSessionDialog.tsx` (FR-001)
- [x] T006 [US1] Move `opened`/`closed`/`revealed` from component state to the store in `src/features/sidebar/Sidebar.tsx` (lines ~244-279); logic unchanged (FR-002)
- [x] T007 [US1] In `app/(app)/index.tsx`: `selectedLocation` to the picked-worktree store (read by `src/features/session/NewSessionDialog.tsx`, set by drawer row selection) and the `listed` set to a module/store; fix the `?session=` drop site the e2e names, in `src/features/navigation/history.ts` if it is there (FR-003, FR-004)
- [x] T008 [US1] User guide: `docs/user-guide/web-client.md` (default worktree label, expanded open session, picked worktree)
- [x] T009 [US1] Run `pnpm --filter @micold/client web:export:mock` once, then `pnpm --filter @micold/client e2e e2e/worktree-session.spec.ts e2e/sidebar.spec.ts e2e/drawer.spec.ts e2e/navigation.spec.ts` (all three browsers by the Playwright projects)

**Checkpoint**: M1 ships.

## Phase 2: User Story 2 - Switching keeps terminals (P2)

**Independent test**: `e2e/terminal.spec.ts` (extended).

### Tests first

- [x] T010 [US2] Mock fixture for the M2 e2e: in `packages/protocol/src/mock/fixture.ts` and `index.ts` add a fixed third daemon `d3` with status `needs-update`, owning one project with one terminal session (FR-007), and a second running transcript session for the isolation guard; update the fixture header comment ("2 daemons") and any spec asserting daemon counts (`e2e/sidebar.spec.ts`, `e2e/smoke.spec.ts`, Jest mock tests); no `__micoldMock` hook (plan.md), only fixed fixture data. Existing specs must still pass (no change, see D9)
- [x] T011 [US2] Extend `e2e/terminal.spec.ts` (fails before): type, switch away via a real `?session=` push and back, scrollback shown once, typing still works (FR-005); dialog hit-test: no terminal text above the backdrop (FR-006); needs-update note on a needs-update daemon, not "Connection lost" (FR-007); two-transcript isolation guard, which may pass before the change (plan.md, Risks; FR-007)
- [x] T012 [P] [US2] Jest: `tests/terminal/terminalRegistry.test.ts` (new) (resume cursor, dispose on eviction at cap 8, session end, daemon change, sign-out), `tests/session/keptTerminals.test.ts` (store), `tests/session/errors.test.ts` (new) (each refusal reason mapped), needs-update derivation in `tests/session/TerminalView.test.tsx`

### Implementation

- [x] T013 [US2] Create `src/features/terminal/terminalRegistry.ts` (Terminal + `next` per session id, module-level, disposal triggers; reset by `src/features/shell/signOut.ts`)
- [x] T014 [US2] `src/features/terminal/TerminalView.web.tsx`: attach/detach a registry terminal instead of create/dispose, reopen the stream from `next` (FR-005)
- [x] T015 [US2] `src/features/session/keptTerminals.ts` to a zustand store; `SessionContent.tsx` and `TerminalPanes.tsx` read it, replacing `visited` `useState`; both pass the daemon status in place of `online` to `TerminalView`, which shows the needs-update note (FR-005, FR-007). Strings in en + pl
- [x] T016 [P] [US2] `src/components/AppDialog.tsx`: raise the dialog layer above the terminal's stacking context (FR-006) (guard only, see D10)
- [x] T017 [US2] If the isolation guard in T011 fails, add a task for the cause it names (otherwise record "no defect found" in the ledger)
- [x] T018 [US2] User guide: `docs/user-guide/web-client.md` (terminals kept across session switches)
- [x] T019 [US2] Run `pnpm --filter @micold/client web:export:mock`, then `pnpm --filter @micold/client e2e e2e/terminal.spec.ts e2e/dialogs.spec.ts` on all three browsers (xterm re-parenting risk, plan.md); the real-stack `e2e/stack/terminal.spec.ts` runs through `mise run client-e2e-stack`

**Checkpoint**: M2 ships.

## Phase 3: User Story 3 - Navigation and settings gaps (P3)

**Independent test**: `e2e/settings-shortcuts.spec.ts`.

### Tests first

- [x] T020 [US3] Mock fixture for the M3 e2e: in `packages/protocol/src/mock/fixture.ts` and `index.ts` give issue 42 a `body` (FR-009) and have the mock `renderPromptTemplate` fill `{issue_body}` from the `issueBody` argument (the `api.ts` signature is added here, so T020 typechecks alone; T025 wires the rest) (beside its `issue_title` branch); add a fixture mode in which every daemon is offline, selected by a `?mock-daemons=offline` URL param read once when `createMockApi` runs (no `__micoldMock` hook), so Alt+N with no daemon online is testable (FR-009). Existing specs run in the default mode
- [x] T021 [US3] Write `e2e/settings-shortcuts.spec.ts` (fails before): 400 px settings drawer; `Choice` selected option `aria-checked`; Edit absent until editability is known; `{issue_body}` substituted in the prefill; Alt+N with no daemon online shows a toast and opens no dialog; `?` and Alt+N typed in a focused terminal reach it (FR-008, FR-009). Find the terminal-key cause here (plan.md, Risks)
- [x] T022 [P] [US3] Jest: `tests/components/choice.test.tsx` (new) (aria-checked), `tests/settings/startupScript.test.tsx` (Edit gate), `tests/navigation/shortcuts.test.ts` (KeyN predicate already covered; the no-daemon toast is covered by the Alt+N e2e, see drift-M3.md), `{issue_body}` render beside `packages/protocol/src/promptTemplate.ts` tests; Rust: `GithubIssue` body and `issue_body` roundtrip in `crates/micold-core/tests/protocol_roundtrip.rs`; daemon: a `ws_prompt_prefill` case in `crates/micold-daemon/tests/orchestrator/ws_prompt_prefill.rs` asserting `issue_body` reaches `facts.issue_body`

### Implementation

- [x] T023 [P] [US3] `src/components/Choice.tsx`: expose `aria-checked` as `ChoiceGroup.tsx:37` does (FR-008)
- [x] T024 [US3] `src/features/settings/SettingsPage.tsx`: drawer button + `ModalDrawer` under 600 px; `src/features/settings/StartupScript.tsx`: Edit only when editability is known (FR-008)
- [x] T025 [US3] Carry `{issue_body}` end to end (FR-009; the orchestrator issue list has no body today, and the daemon renders the template): `crates/micold-core/src/client_api/messages.rs` (`GithubIssue.body`, plain text from `Issue::body()`; `RequestBody::RenderPromptTemplate.issue_body: Option<String>`; roundtrip test), `crates/micold-daemon/src/github_reads.rs` (fill `body`), `crates/micold-daemon/src/orchestrator/ws.rs` and `directory.rs` (`prefill`/`render_prompt_template` set `facts.issue_body`), regenerate `packages/protocol/src/generated/client-api.ts` with `mise run api-types`, `packages/protocol/src/api.ts` (`IssueRow.body`; the `renderPromptTemplate(..., issueTitle?, issueBody?)` signature is already added in T020), `real/RealOrchestratorApi.ts` (send `issue_body`, map `body`), `apps/client/src/features/session/NewSessionDialog.tsx` and `src/features/projects/NewWorktreeDialog.tsx` (pass the picked issue body). Not [P]: touches the files T020 and T022 use
- [x] T026 [US3] `src/features/navigation/shortcuts.ts`: no-daemon toast; fix the terminal-key cause found by T021 (FR-009). Strings in en + pl
- [x] T027 [US3] User guide: `docs/user-guide/web-client.md` (settings drawer, shortcuts)
- [x] T028 [US3] Run `pnpm --filter @micold/client web:export:mock`, then `pnpm --filter @micold/client e2e e2e/settings-shortcuts.spec.ts e2e/shortcuts.spec.ts e2e/settings.spec.ts` and the axe specs on all three browsers; also `mise run api-types -- --check`, `mise run test-core` and the `ws_prompt_prefill` daemon test, then `mise run gate` before pushing

**Checkpoint**: M3 ships.

## Phase 4: User Story 4 - Transcript accuracy (P3)

**Independent test**: `e2e/transcript-state.spec.ts`.

### Tests first

- [x] T029 [US4] Mock fixture for the M4 e2e: in `packages/protocol/src/mock/index.ts` make fixed composer texts trigger a CLI exit mid-turn while a subagent runs ("crash") and a background subagent ("background subagent") (FR-010); make the fixture session open with a first-prompt prefill identical to a text the mock already holds (via the default prompt template on a new worktree), so the duplicate case is reproducible; document the triggers in a comment beside them
- [x] T030 [US4] Write `e2e/transcript-state.spec.ts` (fails before): crashed turn leaves no subagent running; background subagent stays running past its parent turn; duplicate prefill leaves one copy (FR-010)
- [x] T031 [P] [US4] Jest: `tests/transcript/spawnTree.test.tsx` (subagent state reducer: crash, background), `tests/transcript/composerLayout.test.tsx` or a new `prefill.test.ts` (dedupe)

### Implementation

- [x] T032 [US4] `src/features/transcript/spawnTree.ts`, `TranscriptView.tsx`: mark non-finished subagents not running on CLI exit mid-turn; keep a background one running (FR-010)
- [x] T033 [P] [US4] `src/features/transcript/Composer.tsx`: an identical prefill leaves one copy (FR-010) — no change: no composer prefill path; guarded by e2e (drift-M4.md)
- [x] T034 [US4] User guide: `docs/user-guide/web-client.md` (subagent and prefill state shown truthfully)
- [x] T035 [US4] Run `pnpm --filter @micold/client web:export:mock`, then `pnpm --filter @micold/client e2e e2e/transcript-state.spec.ts` on all three browsers — Chromium locally; Firefox/WebKit in CI

**Checkpoint**: M4 ships.

## Dependencies and order

Within a milestone: e2e and Jest tests, then implementation, then docs, then the browser run. T003-T004 (i18n key, stores) follow the M1 tests T001-T002 and are used by M2 (registry reset). Each of M2-M4 starts with its mock-fixture task (T010, T020, T029), then its failing e2e. M2-M4 depend on M1 only through shared stores and the i18n catalogs; M3 and M4 are independent of M2.

## Implementation Strategy

MVP = M1 (T001-T009). Then M2, M3, M4, one PR each, merged before the next starts.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Worktree to session flow 🎯 MVP

- **Tasks**: T001–T009
- **Deliverable**: In the web client, a new worktree's session shows selected under an expanded worktree, the default row reads "default worktree" everywhere, a drawer-picked worktree sticks, and `?session=` is not dropped.
- **Satisfies**: US1 acceptance scenarios 1–5; FR-001, FR-002, FR-003, FR-004, FR-011; SC-001, SC-002, SC-003
- **Verify**: `pnpm --filter @micold/client web:export:mock`, then `pnpm --filter @micold/client e2e e2e/worktree-session.spec.ts` (chromium, firefox, webkit); Jest `tests/sidebar`
- **Depends on**: —
- **Tier**: full

### M2 — Terminals kept, dialog stacking, needs-update

- **Tasks**: T010–T019
- **Deliverable**: Switching sessions and back keeps a terminal's scrollback and resumes its stream; no terminal text draws above a dialog; a needs-update daemon shows the note; two transcripts never mix.
- **Satisfies**: US2 acceptance scenarios 1–4; FR-005, FR-006, FR-007, FR-011; SC-002, SC-003
- **Verify**: `pnpm --filter @micold/client web:export:mock`, then `pnpm --filter @micold/client e2e e2e/terminal.spec.ts`; Jest `tests/terminal`, `tests/session`
- **Depends on**: M1
- **Tier**: full

### M3 — Settings and shortcut gaps

- **Tasks**: T020–T028
- **Deliverable**: Settings has a drawer under 600 px, `Choice` reports checked, Edit waits for editability, `{issue_body}` is prefilled, Alt+N toasts with no daemon and `?`/Alt+N reach a focused terminal.
- **Satisfies**: US3 acceptance scenarios 1–6; FR-008, FR-009, FR-011; SC-002, SC-003
- **Verify**: `pnpm --filter @micold/client web:export:mock`, then `pnpm --filter @micold/client e2e e2e/settings-shortcuts.spec.ts`; `mise run api-types -- --check`; `mise run test-core` (T022 roundtrip); the `ws_prompt_prefill` daemon test; `mise run gate` before pushing
- **Depends on**: M1
- **Tier**: full

### M4 — Transcript accuracy

- **Tasks**: T029–T035
- **Deliverable**: A crashed turn shows no running subagent, a background subagent stays running, a duplicate prefill leaves one copy.
- **Satisfies**: US4 acceptance scenarios 1–3; FR-010, FR-011; SC-002, SC-003
- **Verify**: `pnpm --filter @micold/client web:export:mock`, then `pnpm --filter @micold/client e2e e2e/transcript-state.spec.ts`
- **Depends on**: M1
- **Tier**: full
