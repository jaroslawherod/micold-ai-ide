# Implementation Plan: Finish web client follow-ups: background subagent edge cases and e2e gaps

**Branch**: `claude/project-thread-sfgq18` | **Date**: 2026-12-07 | **Spec**: [spec.md](spec.md)

## Summary

Mostly `apps/client` (Expo / React Native Web) plus two small additive Rust/protocol changes, both for
FR-001/FR-002: `ContentEntry.is_error` and a daemon idle-exit note (see [research.md](research.md) R1).
Four milestones: M1 background subagent end states (FR-001, FR-002); M2 terminal input while opening,
phone drawer pick, Settings drawer (FR-003 to FR-005); M3 pins for Alt+N without a daemon, xterm keys
and RTL (FR-006 to FR-008); M4 test debt of #2174 and the #2206 SC-002 steps (FR-010, FR-011). Every
milestone starts with its failing test (FR-009) and carries its en/pl strings and docs (FR-012).

## Technical Context

**Language/Version**: TypeScript, React 19, react-native-web 0.21, Expo 58; Rust (edition of the workspace) for the two additive changes.
**Primary Dependencies**: none added. Existing: zustand, `@xterm/xterm`, react-native-paper, `@formatjs/intl`, `@micold/protocol`.
**Storage**: none new. Spawn end state is derived from the transcript; the pick is the in-memory `usePickedWorktree` store; the unsent-input note is component state.
**Testing**: Rust unit tests in `micold-core` (`client_api/content.rs`, `structured/turn.rs`, `structured/insights/usage.rs` for insights counting only an open turn) and `micold-daemon` integration tests (idle exit appends the note; a requested stop does not; a turn-end with no open spawn is a no-op); Jest in `apps/client/tests` (spawnTree, terminal stream, Settings shell); Playwright mock e2e in `apps/client/e2e` on chromium, firefox, webkit; mock server in `packages/protocol/src/mock/index.ts` gets the two new cases.
**Target Platform**: web client in Chromium, Firefox, WebKit; Linux daemon.
**Project Type**: existing web client + Rust daemon/core.
**Constraints**: strings via `src/i18n/en.json` and `pl.json` only; Alt+N on `code === "KeyN"`; state that must survive a `?session=` remount lives in module stores; generated types regenerated, never hand-edited (`packages/protocol/src/generated/client-api.ts`).
**Scale/Scope**: about 14 source files, 8 to 10 new e2e cases, three daemon tests plus the insights unit test.
**Cloud limits**: Firefox and WebKit cannot be downloaded in the cloud container, so their results come from CI (T129 records the links).

## Constitution Check

- [x] I. Test-First: each milestone's first tasks are its failing tests (Rust unit, Jest, e2e that fail without the fix; pins fail when the behaviour is removed, FR-009).
- [x] II. Multi-Session: end state derived per session transcript; idle-exit note is appended to one session's history; e2e covers two sessions (US1 scenario 4).
- [x] III. Worktree: the pick store keeps worktree ids (`LocationId`); Default stays the sanctioned location; no git operation touched.
- [x] IV. Local-First: no remote service; the idle-exit note is local daemon history.
- [x] V. TS + RN client, Rust core: UI in the one client; `is_error` crosses through the generated types; the idle exit reuses the existing `TurnEndedWithoutResult` event, no new wire variant.
- [x] VI. Web reach: new e2e run on all three browsers; the xterm case is the one to watch; RTL via a `dir` helper behind `src/platform/`.
- [x] VII. Docs: `docs/user-guide/web-client.md` updated in M1 (subagent end states), M2 (unsent input, Settings drawer), M3 (shortcuts in the terminal); M4 adds the SC-002 manual steps to #2206's `quickstart.md` section B.
- [x] VIII. Reusable UI: the Settings drawer reuses `AppShell`'s `drawer` prop and one shared drawer-content builder extracted from `app/(app)/index.tsx`, not a second copy; `ModalDrawer`, `ResizeHandle`, `NavigationRail` fixed in place.

No violations; Complexity Tracking not needed.

## Requirement map

| FR | Where |
|---|---|
| FR-001 | R1; `structured/turn.rs` `on_exit`, `client_api/content.rs`, `spawnTree.ts`, mock; contracts/client-api.md |
| FR-002 | R2; `ContentEntry.is_error`, `spawnTree.ts`; contracts/client-api.md; data-model.md |
| FR-003 | R3; `TerminalView.web.tsx` `send`, `terminal/stream.ts`; data-model.md (Terminal input state) |
| FR-004 | R4; `Sidebar.tsx` `onActivate`, `sidebarState.ts`, `app/(app)/index.tsx`; reproduce first |
| FR-005 | R5; `app/(app)/settings.tsx`, new `features/shell/useShellDrawer.tsx` shared with `index.tsx` |
| FR-006 | R6; e2e on `newSessionShortcut` (exists, #2198 FR-009) |
| FR-007 | R7; e2e; `shortcuts.ts` text-field guard already matches xterm's textarea |
| FR-008 | R8; `src/platform/direction.ts` (new) replacing `I18nManager.isRTL` defaults |
| FR-009 | each milestone's test-first tasks; quickstart.md |
| FR-010 | R9; M4 |
| FR-011 | R10; M4 |
| FR-012 | each milestone; `src/i18n/en.json`, `pl.json` |

## Project Structure

### Documentation (this feature)

```text
specs/2232-web-client-followups/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/client-api.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/micold-core/src/
├── structured/turn.rs              # on_exit: also the idle exit (M1)
├── structured/insights/usage.rs    # count only an open turn (M1)
└── client_api/{content.rs,messages.rs}   # ContentEntry.is_error (M1)
crates/micold-daemon/src/{structured.rs,state.rs}   # requested-stop vs idle exit (M1)
crates/micold-daemon/tests/structured_session.rs   # idle-exit, requested-stop, turn-end no-op tests (M1)
packages/protocol/src/{generated/client-api.ts,mock/index.ts}   # regenerated type; mock cases
apps/client/
├── src/features/transcript/{spawnTree.ts,TranscriptView.tsx}   # end states (M1)
├── src/features/terminal/{TerminalView.web.tsx,stream.ts}       # pending input (M2)
├── src/features/shell/{AppShell.tsx,useShellDrawer.tsx (new)}   # shared drawer content (M2)
├── src/features/sidebar/{Sidebar.tsx,sidebarState.ts}           # pick (M2)
├── src/platform/direction.ts (new), components/{ModalDrawer,NavigationRail,ResizeHandle,TreeView}.tsx   # RTL (M3)
├── app/(app)/{index.tsx,settings.tsx}
├── src/i18n/{en,pl}.json
├── e2e/{background-subagent,terminal-opening,phone,settings-drawer,shortcuts,rtl,md3}.spec.ts (new or extended)
└── tests/{transcript,terminal,shell,sidebar,settings}/
docs/user-guide/web-client.md
specs/2206-structured-auto-permission-mode/quickstart.md   # SC-002 steps (M4)
specs/2174-web-client-usability/tdd/cycle-log.md           # T125 evidence (M4)
```

**Structure Decision**: extend the existing client and core modules; two new client files only (`useShellDrawer.tsx`, `direction.ts`), both because the existing code would otherwise be copied (Settings drawer) or read a constant that is always false on web (RTL).

## Milestones

| M | FRs | Deliverable | Tier |
|---|---|---|---|
| M1 | FR-001, FR-002, FR-012 | Background subagent ends on idle CLI exit (only an unrequested exit; insights count only an open turn; the turn.rs:321 pin updated) and on an error result; Rust + protocol + client + mock + e2e | Rust + client |
| M2 | FR-003, FR-004, FR-005, FR-012 | Pending terminal input with failure note; phone drawer pick kept (root cause found by the failing e2e); Settings drawer | client |
| M3 | FR-006, FR-007, FR-008 | e2e pins for Alt+N with no daemon, `?` and Alt+N in xterm, RTL mirroring; `direction.ts` | client |
| M4 | FR-010, FR-011 | md3 wait, value assertions, deterministic latency test, M4a conformance record, T125/T129 evidence, #2206 SC-002 steps | tests + docs |
