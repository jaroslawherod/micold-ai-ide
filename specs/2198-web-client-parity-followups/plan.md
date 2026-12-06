# Implementation Plan: Web client: finish desktop parity follow-ups

**Branch**: `claude/project-thread-sz5kvf` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

## Summary

Four client-only milestones in `apps/client` (Expo / React Native Web). M1 makes the worktree to
session flow clear (shared "default worktree" label, expansion of the open session's worktree,
drawer-picked worktree kept, `?session=` kept until it appears). All of M1/M2's state that must
survive a session switch lives in stores outside the page (see Root cause). M2 keeps terminals across session
switches, fixes dialog stacking, refusal reasons and transcript keying. M3 closes settings and
shortcut gaps. M4 makes transcript state truthful. Each milestone ships a Playwright e2e in
`apps/client/e2e/` that fails before its change, plus Jest unit tests for the pure logic.

## Technical Context

**Language/Version**: TypeScript, React 19, react-native-web 0.21, Expo 58.
**Primary Dependencies**: none added. Existing: zustand, `@xterm/xterm`, react-native-paper,
`@formatjs/intl`, `@micold/protocol`. No dependency change, so no version check is needed.
**Storage**: none new (Principle IV: no remote service; picked worktree is in-memory client state).
**Testing**: Jest (`apps/client/tests`, pure logic and component tests), Playwright against the mock
API (`apps/client/e2e`, projects chromium, firefox, webkit).
**Target Platform**: web client in Chromium, Firefox, WebKit.
**Project Type**: web client of the existing workspace. Web client, plus one additive Rust/protocol change for `{issue_body}` only (M3: `GithubIssue.body`, `RenderPromptTemplate.issue_body`). The needs-update note needs no change (F4: it comes from the snapshot's daemon status, not a new refusal reason).
**Constraints**: strings only via `src/i18n/en.json` and `pl.json`; Alt+N matched on `code === "KeyN"`.

## Constitution Check

- [x] I. Test-First: each milestone starts with its failing e2e and unit tests (tasks order them first).
- [x] II. Multi-Session: transcripts already keyed by session id (`key={sessionId}`), guarded by an e2e (FR-007); kept terminals per session id in a registry (FR-005); no cross-session state.
- [x] III. Worktree: the default row stays the sanctioned Default location; only its label changes.
- [x] IV. Local-First: client-only, in-memory state, no new service.
- [x] V. TS + RN client: UI, plus the additive `{issue_body}` fields (optional, backward compatible); generated types regenerated with `mise run api-types` in M3 only.
- [x] VI. Web reach: e2e runs on all three browsers; Alt+N on `KeyN`; WebKit dialog/drawer cases covered.
- [x] VII. Docs: `docs/user-guide/web-client.md` updated in M1 (worktree label, expansion), M2 (terminals kept) and M3 (shortcuts); a task in each.
- [x] VIII. Reusable UI: `Choice` fixed in place (shared); drawer reuses `ModalDrawer`; one shared label helper, no feature-local fork.

No violations; Complexity Tracking not needed.

## Project Structure

Docs: `plan.md`, `research.md`, `data-model.md`, `contracts/README.md`, `tasks.md` (next unit).

## Root cause shared by M1 and M2 (review F1-F3)

The router mounts the home page, and `AppShell`, afresh for each `?session=` history entry
(`app/(app)/index.tsx` comment on `listMemory`; 2061 autopilot.md:420). Anything held in component
state is therefore reset on every session switch. That is the suspected cause of FR-002 (Sidebar
`opened`/`closed`/`revealed`, Sidebar.tsx:244-279), FR-003 (`selectedLocation` in `Home`), FR-004
(the per-mount `listed` ref in index.tsx:75-89 forgets what the snapshot listed) and FR-005
(`visited` in `SessionContent` is `useState`; `usePanePair` already solved this for M5g2 with a
zustand store). Fix: the state moves into stores/registries that outlive the page. Rejected:
`router.navigate` instead of `push` (replaces the entry; breaks Back, `navigation.spec.ts`).
Each milestone's first task is the failing e2e driving a real `?session=` push, which confirms the
cause before the fix.

Source touched (all exist; **new** marked):

```text
apps/client/src/
  components/LocationRow.tsx        # worktreeLabel: default row uses i18n label (FR-001)
  components/Choice.tsx             # aria-checked via the shared pattern of ChoiceGroup.tsx:37 (FR-008)
  components/AppDialog.tsx          # stacking vs terminal (FR-006)
  features/sidebar/Sidebar.tsx      # reveal/collapse state moved to a store (FR-002)
  features/sidebar/sidebarState.ts  # NEW zustand store: opened/closed/revealed, outlives the page
  features/sidebar/tree.ts          # default label source (FR-001)
  features/overview/Overview.tsx    # default label (FR-001)
  ../app/(app)/index.tsx            # (apps/client/app/(app)/index.tsx) selectedLocation to a store (FR-003); `listed` to module/store, ?session= kept (FR-004)
  features/navigation/history.ts    # ?session= parsing, if the e2e shows the drop is here (FR-004)
  features/session/NewSessionDialog.tsx  # reads the picked-worktree store (FR-003)
  features/session/{SessionContent,TerminalPanes,keptTerminals}.tsx/ts  # kept list to a store (FR-005); SessionContent/TerminalPanes pass the daemon status (replacing the `online` boolean) down to TerminalView for the needs-update note (FR-007)
  features/terminal/terminalRegistry.ts  # NEW: Terminal instance + `next` per session, outlives the page (FR-005)
  features/terminal/TerminalView.web.tsx # attach/detach a registry terminal instead of create/dispose (FR-005); needs-update note from the status prop (FR-007)
  features/transcript/*             # subagents, prefill (FR-010); no store change (FR-007 is a guard test)
  features/settings/{SettingsPage,StartupScript}.tsx                   # drawer, Edit gate (FR-008)
  features/navigation/shortcuts.ts  # no-daemon toast (FR-009); terminal keys: cause unknown until the e2e (see Risks)
  features/projects/NewWorktreeDialog.tsx, packages/protocol/src/{promptTemplate,api}.ts, real/RealOrchestratorApi.ts, generated/client-api.ts # {issue_body} (FR-009)
crates/micold-core/src/client_api/messages.rs, crates/micold-daemon/src/{github_reads.rs,orchestrator/ws.rs,orchestrator/directory.rs} # additive issue_body (FR-009, M3)
  i18n/{en,pl}.json
apps/client/e2e/{worktree-session,settings-shortcuts,transcript-state}.spec.ts  # new
apps/client/e2e/terminal.spec.ts   # extended for M2 (its mock echoes typed input)
apps/client/tests/                  # Jest unit tests beside existing ones
docs/user-guide/web-client.md
```

## Milestones (4)

| ID | Scope | FRs | e2e (new, fails before) |
|---|---|---|---|
| M1 | Worktree to session flow: shared "default worktree" label (sidebar, Overview, picker); open session's worktree expanded, others collapsed, manual collapse kept until open session changes; drawer-picked worktree persists; `?session=` not dropped | 001-004 | `worktree-session.spec.ts`: create worktree, start session, assert expanded + selected + "default worktree" sibling; expansion and manual collapse kept across a real `?session=` push; 400 px drawer pick then New session; late `?session=` |
| M2 | Terminals kept on switch (registry); no terminal above dialog backdrop; needs-update note for a terminal on a needs-update daemon; two-transcript isolation guard | 005-007 | `terminal.spec.ts` (extended): type, switch away via `?session=` push and back, same scrollback shown once, typing still works; dialog hit-test; needs-update note; two transcripts (a guard: may pass before the change, see Risks) |
| M3 | Settings drawer under 600 px; `Choice` checked state; Edit gated on known editability; `{issue_body}` prefill; Alt+N no-daemon toast; `?`/Alt+N reach focused terminal | 008, 009 | `settings-shortcuts.spec.ts`: 400 px drawer, aria-checked, editability, prefill, shortcuts; `api-types --check`, `test-core` roundtrip, daemon `ws_prompt_prefill` |
| M4 | Crashed turn clears running subagents; background subagent stays running; duplicate prefill leaves one copy | 010 | `transcript-state.spec.ts`: crashed turn, background subagent, duplicate prefill |

M1 is first and independently shippable. Each milestone's tasks begin with its failing tests. FR-011
(i18n, e2e) applies to all: the tasks add keys to both catalogs and the existing key-parity test
guards it.

## Test strategy

| Layer | Covers |
|---|---|
| Jest unit | label helper, sidebar reveal/collapse store, picked-worktree store, terminalRegistry (resume cursor, dispose on eviction, session end, daemon change, sign-out), needs-update derivation from daemon status, refusal mapping, `{issue_body}` render, subagent state reducer, prefill dedupe, shortcut predicates |
| Playwright (mock API, 3 browsers) | every acceptance scenario, one spec per milestone |
| Existing axe/geometry specs | stay green; a11y of `Choice` and drawers |
| quickstart visual pass | not used: no visual redesign |

## Risks

- **Additive wire change (M3).** `issue_body` is optional on both messages, so older clients and daemons interoperate; the generated TS types are regenerated and checked with `mise run api-types -- --check`.
- **Hidden-terminal streams (F1).** A hidden `TerminalView` closes its stream on purpose
  (TerminalView.web.tsx:57), so FR-005 is "resume from `next`, screen kept", not "one connection
  held open": at most 8 hidden sockets are not worth holding. The registry keeps the xterm
  `Terminal` and its `next`; a returning view moves `term.element` into its container and reopens
  the stream from `next`. Risk: re-parenting an xterm element misrenders in one browser; the e2e
  runs on all three. Fallback (record, do not pre-build): replay from the daemon if the contract
  allows. Registry entries are disposed on eviction (cap 8), session end, daemon change, or sign-out (module-level stores outlive `features/shell/signOut.ts`, so it resets the sidebar, picked-worktree and registry stores too). An offline or needs-update daemon never opens a stream, so no refusal arrives: the note is derived from the snapshot status passed to `TerminalView`, not from a refusal.
- **`?session=` drop site (F3).** `index.tsx:75-89` already keeps a not-yet-listed id and replaces
  only a listed-then-dropped one (put back on purpose in 2061). The first M1 task is a failing e2e
  that reproduces the loss; likely sites are the `listed` ref reset by the remount, or a
  `SnapshotProvider` remount. "Not-found state" in the spec's edge case means today's behaviour: the
  Overview, with `endedNotice` only for a listed-then-dropped id; a never-appearing id stays on the
  Overview without a notice. No new not-found screen is added.
- **Transcript mixing (F5).** `TranscriptView` is `key={sessionId}` with its own state, and events
  from a stale handle are ignored (`handle !== h`), so no defect is visible in the code. M2 adds the
  two-transcript e2e as a guard. If it fails, the failure names the cause and a task is added; if it
  passes, no transcript change ships and the ledger records "no defect found".
- **Terminal keys (F7).** `keptByTarget` already leaves `?` and Alt+N to `.xterm` (shortcuts.ts:71).
  The cause of FR-009's terminal case is unknown until the e2e shows it (another keydown listener,
  or xterm's helper textarea outside `.xterm`).
- No `__micoldMock` hook: the mock terminal echoes typed input (terminal.spec.ts:20), enough to
  type text and check scrollback.
