# Tasks: Web client: finish desktop parity follow-ups

**Input**: `specs/2198-web-client-parity-followups/` (spec.md, plan.md, research.md, data-model.md, contracts/README.md)
**Tests**: mandatory (Constitution I). Each milestone starts with its failing Playwright e2e, then Jest tests, then the code.
**Docs**: each story updates `docs/user-guide/web-client.md` in its own milestone (Constitution VII).
**i18n**: every new string goes into `apps/client/src/i18n/en.json` and `pl.json` (FR-011). Paths below are under `apps/client/` unless they start with `docs/`, `packages/` or `specs/`.

Format: `[ID] [P?] [Story] Description`. `[P]` = disjoint files.

## Phase 1: Setup and foundational (state that outlives the page)

The router remounts the home page per `?session=` entry (plan.md, *Root cause*), so M1 and M2 state moves into stores. These tasks ship inside M1 and M2, never alone.

- [ ] T001 [US1] Add the default-label key `worktree.default` to `src/i18n/en.json` and `src/i18n/pl.json` (see T005)
- [ ] T002 [P] [US1] Create the zustand store `src/features/sidebar/sidebarState.ts` (`revealedSession`, `opened`, `closed`; data-model.md) and the picked-worktree store (`LocationId | undefined`) in the same file or `src/features/sidebar/pickedWorktree.ts`; both reset by `src/features/shell/signOut.ts`

## Phase 2: User Story 1 - Worktree to session flow (P1) 🎯 MVP

**Independent test**: `e2e/worktree-session.spec.ts` on chromium, firefox and webkit.

### Tests first

- [ ] T003 [US1] Write `e2e/worktree-session.spec.ts` (fails before): create worktree, start session, assert worktree expanded + session selected + default sibling reads "default worktree" (scenarios 1, 2, SC-001); expansion and manual collapse kept across a real `?session=` push (scenario 5, FR-002); 400 px drawer pick then New session opens on it (scenario 3, FR-003); `?session=` for a late-listed session is kept, then selected (scenario 4, FR-004). Reproduce the cause first (plan.md, *Risks*, `?session=` drop site)
- [ ] T004 [P] [US1] Jest: `tests/sidebar/sidebarState.test.ts` (reveal once per open id, manual collapse kept, other worktrees keep state, sign-out reset), `tests/sidebar/worktreeLabel.test.ts` (label helper, en + pl), `tests/navigation/home.test.tsx` additions (picked worktree cleared when a session opens elsewhere; `?session=` held until listed, `listed` outlives remount)

### Implementation

- [ ] T005 [US1] Make the default row use the shared label: `src/components/LocationRow.tsx` (`worktreeLabel`), `src/features/sidebar/tree.ts`, `src/features/overview/Overview.tsx`, the worktree picker in `src/features/session/NewSessionDialog.tsx` (FR-001)
- [ ] T006 [US1] Move `opened`/`closed`/`revealed` from component state to the store in `src/features/sidebar/Sidebar.tsx` (lines ~244-279); logic unchanged (FR-002)
- [ ] T007 [US1] In `app/(app)/index.tsx`: `selectedLocation` to the picked-worktree store (read by `src/features/session/NewSessionDialog.tsx`, set by drawer row selection) and the `listed` set to a module/store; fix the `?session=` drop site the e2e names, in `src/features/navigation/history.ts` if it is there (FR-003, FR-004)
- [ ] T008 [US1] User guide: `docs/user-guide/web-client.md` (default worktree label, expanded open session, picked worktree)
- [ ] T009 [US1] Run `mise run client-e2e` for `worktree-session.spec.ts` on all three browsers and the existing `sidebar.spec.ts`, `drawer.spec.ts`, `navigation.spec.ts`

**Checkpoint**: M1 ships.

## Phase 3: User Story 2 - Switching keeps terminals (P2)

**Independent test**: `e2e/terminal.spec.ts` (extended).

### Tests first

- [ ] T010 [US2] Extend `e2e/terminal.spec.ts` (fails before): type, switch away via a real `?session=` push and back, scrollback shown once, typing still works (FR-005); dialog hit-test: no terminal text above the backdrop (FR-006); needs-update note on a needs-update daemon, not "Connection lost" (FR-007); two-transcript isolation guard, which may pass before the change (plan.md, Risks; FR-007)
- [ ] T011 [P] [US2] Jest: `tests/terminal/terminalRegistry.test.ts` (resume cursor, dispose on eviction at cap 8, session end, daemon change, sign-out), `tests/session/keptTerminals.test.ts` (store), `tests/session/errors.test.ts` (each refusal reason mapped), needs-update derivation in `tests/session/TerminalView.test.tsx`

### Implementation

- [ ] T012 [US2] Create `src/features/terminal/terminalRegistry.ts` (Terminal + `next` per session id, module-level, disposal triggers; reset by `src/features/shell/signOut.ts`)
- [ ] T013 [US2] `src/features/terminal/TerminalView.web.tsx`: attach/detach a registry terminal instead of create/dispose, reopen the stream from `next` (FR-005)
- [ ] T014 [US2] `src/features/session/keptTerminals.ts` to a zustand store; `SessionContent.tsx` and `TerminalPanes.tsx` read it, replacing `visited` `useState`; both pass the daemon status in place of `online` to `TerminalView`, which shows the needs-update note (FR-005, FR-007). Strings in en + pl
- [ ] T015 [P] [US2] `src/components/AppDialog.tsx`: raise the dialog layer above the terminal's stacking context (FR-006)
- [ ] T016 [US2] If the isolation guard in T010 fails, add a task for the cause it names (otherwise record "no defect found" in the ledger)
- [ ] T017 [US2] User guide: `docs/user-guide/web-client.md` (terminals kept across session switches)
- [ ] T018 [US2] Run `terminal.spec.ts`, `dialogs.spec.ts`, `stack/terminal.spec.ts` on all three browsers (xterm re-parenting risk, plan.md)

**Checkpoint**: M2 ships.

## Phase 4: User Story 3 - Navigation and settings gaps (P3)

**Independent test**: `e2e/settings-shortcuts.spec.ts`.

### Tests first

- [ ] T019 [US3] Write `e2e/settings-shortcuts.spec.ts` (fails before): 400 px settings drawer; `Choice` selected option `aria-checked`; Edit absent until editability is known; `{issue_body}` substituted in the prefill; Alt+N with no daemon online shows a toast and opens no dialog; `?` and Alt+N typed in a focused terminal reach it (FR-008, FR-009). Find the terminal-key cause here (plan.md, Risks)
- [ ] T020 [P] [US3] Jest: `tests/components/choice.test.tsx` (aria-checked), `tests/settings/startupScript.test.tsx` (Edit gate), `tests/navigation/shortcuts.test.ts` (KeyN predicate, no-daemon toast), `{issue_body}` render beside `packages/protocol/src/promptTemplate.ts` tests

### Implementation

- [ ] T021 [P] [US3] `src/components/Choice.tsx`: expose `aria-checked` as `ChoiceGroup.tsx:37` does (FR-008)
- [ ] T022 [US3] `src/features/settings/SettingsPage.tsx`: drawer button + `ModalDrawer` under 600 px; `src/features/settings/StartupScript.tsx`: Edit only when editability is known (FR-008)
- [ ] T023 [P] [US3] `src/features/projects/NewWorktreeDialog.tsx`, `packages/protocol/src/promptTemplate.ts`: substitute `{issue_body}` (FR-009)
- [ ] T024 [US3] `src/features/navigation/shortcuts.ts`: no-daemon toast; fix the terminal-key cause found by T019 (FR-009). Strings in en + pl
- [ ] T025 [US3] User guide: `docs/user-guide/web-client.md` (settings drawer, shortcuts)
- [ ] T026 [US3] Run `settings-shortcuts.spec.ts`, `shortcuts.spec.ts`, `settings.spec.ts` and the axe specs on all three browsers

**Checkpoint**: M3 ships.

## Phase 5: User Story 4 - Transcript accuracy (P3)

**Independent test**: `e2e/transcript-state.spec.ts`.

### Tests first

- [ ] T027 [US4] Write `e2e/transcript-state.spec.ts` (fails before): crashed turn leaves no subagent running; background subagent stays running past its parent turn; duplicate prefill leaves one copy (FR-010)
- [ ] T028 [P] [US4] Jest: `tests/transcript/spawnTree.test.tsx` (subagent state reducer: crash, background), `tests/transcript/composerLayout.test.tsx` or a new `prefill.test.ts` (dedupe)

### Implementation

- [ ] T029 [US4] `src/features/transcript/spawnTree.ts`, `TranscriptView.tsx`: mark non-finished subagents not running on CLI exit mid-turn; keep a background one running (FR-010)
- [ ] T030 [P] [US4] `src/features/transcript/Composer.tsx`: an identical prefill leaves one copy (FR-010)
- [ ] T031 [US4] User guide: `docs/user-guide/web-client.md` (subagent and prefill state shown truthfully)
- [ ] T032 [US4] Run `transcript-state.spec.ts` on all three browsers

**Checkpoint**: M4 ships.

## Dependencies and order

Within a milestone: e2e and Jest tests, then implementation, then docs, then the browser run. T001-T002 belong to M1 and are used by M2 (registry reset). M2-M4 depend on M1 only through shared stores and the i18n catalogs; M3 and M4 are independent of M2.

## Implementation Strategy

MVP = M1 (T001-T009). Then M2, M3, M4, one PR each, merged before the next starts.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Worktree to session flow 🎯 MVP

- **Tasks**: T001–T009
- **Deliverable**: In the web client, a new worktree's session shows selected under an expanded worktree, the default row reads "default worktree" everywhere, a drawer-picked worktree sticks, and `?session=` is not dropped.
- **Satisfies**: US1 acceptance scenarios 1–5; FR-001, FR-002, FR-003, FR-004; SC-001
- **Verify**: `mise run client-e2e` for `e2e/worktree-session.spec.ts` (chromium, firefox, webkit); Jest `tests/sidebar`
- **Depends on**: —
- **Tier**: full

### M2 — Terminals kept, dialog stacking, needs-update

- **Tasks**: T010–T018
- **Deliverable**: Switching sessions and back keeps a terminal's scrollback and resumes its stream; no terminal text draws above a dialog; a needs-update daemon shows the note; two transcripts never mix.
- **Satisfies**: US2 acceptance scenarios 1–4; FR-005, FR-006, FR-007
- **Verify**: `mise run client-e2e` for `e2e/terminal.spec.ts`; Jest `tests/terminal`, `tests/session`
- **Depends on**: M1
- **Tier**: full

### M3 — Settings and shortcut gaps

- **Tasks**: T019–T026
- **Deliverable**: Settings has a drawer under 600 px, `Choice` reports checked, Edit waits for editability, `{issue_body}` is prefilled, Alt+N toasts with no daemon and `?`/Alt+N reach a focused terminal.
- **Satisfies**: US3 acceptance scenarios 1–6; FR-008, FR-009
- **Verify**: `mise run client-e2e` for `e2e/settings-shortcuts.spec.ts`
- **Depends on**: M1
- **Tier**: full

### M4 — Transcript accuracy

- **Tasks**: T027–T032
- **Deliverable**: A crashed turn shows no running subagent, a background subagent stays running, a duplicate prefill leaves one copy.
- **Satisfies**: US4 acceptance scenarios 1–3; FR-010
- **Verify**: `mise run client-e2e` for `e2e/transcript-state.spec.ts`
- **Depends on**: M1
- **Tier**: full
