# Implementation Plan: Web client: finish desktop parity follow-ups

**Branch**: `claude/project-thread-sz5kvf` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

## Summary

Four client-only milestones in `apps/client` (Expo / React Native Web). M1 makes the worktree to
session flow clear (shared "default worktree" label, expansion of the open session's worktree,
drawer-picked worktree kept, `?session=` kept until it appears). M2 keeps terminals across session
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
**Project Type**: web client of the existing workspace. No Rust or protocol change.
**Constraints**: strings only via `src/i18n/en.json` and `pl.json`; Alt+N matched on `code === "KeyN"`.

## Constitution Check

- [x] I. Test-First: each milestone starts with its failing e2e and unit tests (tasks order them first).
- [x] II. Multi-Session: transcripts keyed by session id (FR-007); kept terminals per session (FR-005); no cross-session state.
- [x] III. Worktree: the default row stays the sanctioned Default location; only its label changes.
- [x] IV. Local-First: client-only, in-memory state, no new service.
- [x] V. TS + RN client: UI only; no protocol change; generated types untouched.
- [x] VI. Web reach: e2e runs on all three browsers; Alt+N on `KeyN`; WebKit dialog/drawer cases covered.
- [x] VII. Docs: user guide page for worktrees/sessions and shortcuts updated in M1 and M3 (task in each).
- [x] VIII. Reusable UI: `Choice` fixed in place (shared); drawer reuses `ModalDrawer`; one shared label helper, no feature-local fork.

No violations; Complexity Tracking not needed.

## Project Structure

Docs: `plan.md`, `research.md`, `data-model.md`, `contracts/README.md`, `tasks.md` (next unit).

Source touched (all exist; **new** marked):

```text
apps/client/src/
  components/LocationRow.tsx        # worktreeLabel: default row uses i18n label (FR-001)
  components/Choice.tsx             # accessibilityState checked (FR-008)
  components/AppDialog.tsx          # stacking vs terminal (FR-006)
  features/sidebar/Sidebar.tsx      # reveal logic, scenario 5 (FR-002)
  features/sidebar/tree.ts          # ancestorKeys/default label source (FR-001/002)
  features/overview/Overview.tsx    # default label (FR-001)
  features/session/NewSessionDialog.tsx, features/shell/AppShell.tsx  # picked worktree, ?session= (FR-003/004)
  features/session/{SessionContent,TerminalPanes,keptTerminals}.tsx/ts # keep terminals (FR-005)
  features/session/errors.ts, features/terminal/TerminalView.web.tsx   # refusals (FR-007)
  features/transcript/*             # keyed transcripts, subagents, prefill (FR-007, FR-010)
  features/settings/{SettingsPage,StartupScript}.tsx                   # drawer, Edit gate (FR-008)
  features/navigation/shortcuts.ts  # Alt+N/? in terminal, no-daemon toast (FR-009)
  features/projects/NewWorktreeDialog.tsx, packages/protocol/src/promptTemplate.ts # {issue_body} (FR-009)
  i18n/{en,pl}.json
apps/client/e2e/{worktree-session,terminals,settings-shortcuts,transcript-state}.spec.ts  # new
apps/client/tests/                  # Jest unit tests beside existing ones
```

## Milestones (4)

| ID | Scope | FRs | e2e (new, fails before) |
|---|---|---|---|
| M1 | Worktree to session flow: shared "default worktree" label (sidebar, Overview, picker); open session's worktree expanded, others collapsed, manual collapse kept until open session changes; drawer-picked worktree persists; `?session=` not dropped | 001-004 | `worktree-session.spec.ts`: create worktree, start session, assert expanded + selected + "default worktree" sibling; 400 px drawer pick then New session; late `?session=` |
| M2 | Terminals kept on switch; no terminal above dialog backdrop; needs-update vs other refusal reasons; per-session transcripts | 005-007 | `terminals.spec.ts`: mock terminal socket, type, switch away/back, same scrollback and one connection; dialog hit-test; refusal reasons; two transcripts |
| M3 | Settings drawer under 600 px; `Choice` checked state; Edit gated on known editability; `{issue_body}` prefill; Alt+N no-daemon toast; `?`/Alt+N reach focused terminal | 008, 009 | `settings-shortcuts.spec.ts`: 400 px drawer, aria-checked, editability, prefill, shortcuts |
| M4 | Crashed turn clears running subagents; background subagent stays running; duplicate prefill leaves one copy; remove unused `attentionSessions` | 010 | `transcript-state.spec.ts`: crashed turn, background subagent, duplicate prefill |

M1 is first and independently shippable. Each milestone's tasks begin with its failing tests. FR-011
(i18n, e2e) applies to all: the tasks add keys to both catalogs and the existing key-parity test
guards it.

## Test strategy

| Layer | Covers |
|---|---|
| Jest unit | label helper, reveal/collapse reducer, `showTerminal`, refusal mapping, `{issue_body}` render, subagent state reducer, prefill dedupe, shortcut predicates |
| Playwright (mock API, 3 browsers) | every acceptance scenario, one spec per milestone |
| Existing axe/geometry specs | stay green; a11y of `Choice` and drawers |
| quickstart visual pass | not used: no visual redesign |

## Risks

- M2 keeping terminals mounted: `keptTerminals.ts` already caps at 8; the failure is likely a remount
  from a changed React key or conditional render in `TerminalPanes`; confirm by the failing e2e first.
- Mock terminal socket may need a test hook in the mock API (`__micoldMock`), added test-side only.
