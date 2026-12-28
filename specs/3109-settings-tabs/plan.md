# Implementation Plan: Settings with Real Tabs, Loaded When Opened

**Branch**: `claude/project-thread-g5953f` | **Date**: 2026-12-28 | **Spec**: [spec.md](spec.md) | **Research**: [research.md](research.md)

## Summary

The Settings page stops being one scrolling grid. A new kit primitive, `AppTabs` with `AppTabPanel`, replaces the
section index: it draws today's row, but as a real tab list. The page mounts a section's panel when its tab is first
opened and then keeps it mounted and hidden (`display: none`), so unsaved text, running saves and loaded data stay.
Because a section is not mounted before it is opened, its reads do not start; the reads that sit above the sections
today move into them or become lazy. One hook, `useRead`, and one line, `ReadNote`, give every read the same life:
loading indicator, then data or the reason, asked again when the tab is opened again after a failure.

## Technical Context

**Language**: TypeScript, React 19, React Native for web (Expo), React Native Paper. **Storage**: none new.
**Testing**: Jest (`apps/client/tests`), Playwright on the mock export (`apps/client/e2e`; Chromium, Firefox, WebKit),
the kind stack's browser check (`scripts/e2e/e2e-desk-browser.mjs`).
**Scope**: `apps/client`, test hooks in `packages/protocol/src/mock`, docs. No server, daemon, wire, token or Rust
change, no new dependency. **Milestones**: three (M1, M2, M3), all in one pull request.
**Constraints**: the existing section tests keep their assertions on what a section offers (FR-013); a hidden section
must not lose text on a refresh.

## Constitution Check

| Principle | Result |
|---|---|
| I Test-first | PASS. Each task writes its failing test first. End to end: Playwright on the mock for every behaviour in three browsers, and the kind stack's browser check for the lazy load over the real socket. |
| II Multi-session | PASS. No session state. Which tabs were opened is state of the mounted page, so two windows are independent. |
| III Worktrees | PASS. Not touched. |
| IV Kubernetes, user-owned data | PASS. No runtime or storage change; nothing typed is stored anywhere new. |
| V TypeScript client, Rust core | PASS. Client only, through the existing `Api`; every new text goes through i18n (en, pl). |
| VI Browser reach | PASS. Same behaviour in the three engines; the two places engines differ (scroll offset of a hidden element, focusable scrollers) are handled in `AppTabPanel` (research R3, R4). |
| VII Documentation | PASS. `web-client.md`, `client.md` and the primitives table change in the same PR. |
| VIII Shared UI | PASS. `SectionIndex` is promoted to the kit as `AppTabs`; `AppLoading` and `ReadNote` are kit components with typed props. No local copies stay. |
| IX Layout | PASS. Kit parts in `src/ui`, hooks in `src/platform`, section code stays in its domain; `platform` imports no domain. |

No violations.

## Design rules (ui-design analysis)

Rules from `docs/development/ui-design-rules.md`. The mockup covers this page: the "Settings (full width)" boards
(`#settings-light`, `#settings-dark`) of `specs/2381-ui-design-rules/mockups/layout-1.html` show the title bar, the tab
row and, under it, section cards in three columns. The title bar, the tab row and the cards keep that look.

**Deviations** (two; the milestone that brings each records it in `ui-design-rules.md`, which otherwise says the mockup wins):

1. One section at a time in place of the card grid. The user asked for it in #3109 ("redesign the settings to use real
   tabs with lazy load"), and that request is the approval a change of the look needs.
2. The banner of a failed `ReadNote` under a tab has no retry button (R-STATE-3: "a retry or next step"). FR-007 sets
   the next step: opening the tab again asks again. The project list and the worker settings keep their Retry, and the
   two places where no tab asks again have one: the viewer's page and `SnapshotNote`.

| Element | Rules (section) | Use |
|---|---|---|
| Tab row | *Type scale and roles*, R-COLOR-1, R-COLOR-4 (*Colour roles*), R-DENS-1 (*Density*), R-SPACE-1/3 (*Spacing scale*) | As today: `AppText` `bodyStrong` and tone `default` with a 2 px `primary` line when selected, else `body` and `muted`; 40 px high; gap `spacing.sm`, row padding `spacing.md` |
| Focus | R-COLOR-1, R-COLOR-3 | `useFocusRing(colors.primary)`, drawn inside, on a tab and on the panel for its own focus only |
| Panel | R-SPACE-2, R-CARD-1 (*Cards*), R-TYPE-2 | padding `spacing.lg` (wide) or `spacing.sm`; one `SettingsCard level="section"`, its groups as today |
| Waiting | R-STATE-2 (*Empty, loading and error states*), R-MOTION-3 (*Motion*) | `AppLoading` where the data will be, never full screen; with reduced motion a still `timer-sand` mark, as `NoDaemonNotice` does |
| Failed read | R-STATE-3, R-BANNER-1 (*Banners*) | `AppBanner tone="error"` in the place of the indicator, above the fields that do not need the data |
| Empty | R-STATE-1 | the texts of today (FR-013) |

**Recorded conflict.** The type table gives tabs `labelMedium` (12 / 16). The row keeps `body` / `bodyStrong` as
today: the mockup draws the selected tab at weight 600, and where the page and the mockup disagree, the mockup wins.
This change does not settle the table.

**Narrow** (below `BREAKPOINT`, down to 360 px): the row scrolls sideways and brings the selected tab into view; the
panel is one column. **Wide**: the section fills the width; `SettingsColumns` lays its groups in columns as today.
Labels never wrap. Both schemes come from the same roles (R-THEME-1). Before/after screenshots go in the PR.

## Design

### 1. Tabs (`src/ui/AppTabs.tsx`, new; exported from `src/ui/index.ts`)

- `AppTabs<Id>`: `tabs: {id, label}[]`, `selected: Id | undefined`, `onSelect(id)`, `label`, `idPrefix`,
  `testIDPrefix`, `testID`. A horizontal `ScrollView` with `role="tablist"`; each tab a `Pressable` with `role="tab"`,
  `aria-selected`, the id `<idPrefix>-tab-<id>`, and `aria-controls` on the selected one only (no other is sure to
  have a panel).
- Keyboard (FR-010, story 3): one tab stop, the focused tab while focus is in the row, else the selected one, else the
  first. Left and Right wrap and follow the reading direction (`useIsRtl`, as `SegmentedChoice`); Home and End. They
  move focus only. Enter and Space select; Space is handled in the key handler with `preventDefault`, so the page does
  not scroll and a press is never counted twice.
- In view (FR-011): when the selection, the labels or the row's width change, the selected tab is revealed inside the
  row. `src/platform/reveal.ts` gains the inline axis for this; it scrolls that list only.
- `AppTabPanel<Id>`: `id`, `idPrefix`, `shown`, `label?`, `testID`, `children`. A vertical `ScrollView` with
  `role="tabpanel"`, `tabIndex={0}`, and `aria-labelledby` its tab, or `aria-label={label}` when it has none (Users
  for an operator). Hidden: `display: "none"`, so it is not visible, focusable or announced (FR-001). It keeps its own
  offset and restores it when shown (FR-004, research R3). It provides `ShownContext`.
- `src/platform/shown.ts` (new): `ShownContext`, `true` by default, and `useShown()`.

### 2. The page (`features/platform/settings/SettingsPage.tsx`)

- `SettingsPage` keeps its props. The selected section is `section ?? "account"`, straight from the address: picking
  a tab calls `onSection`, whose route handler (`app/(app)/settings.tsx`) changes the address's `section` with
  `router.setParams`, so Back leaves in one step (FR-003) and the page stays mounted. Today's `router.replace` builds
  the page anew: it would lose the opened tabs, their text, their place and the focus. The page keeps no second copy of the selection.
- Under the title bar, by role (`useCallerRole`):
  - unknown: `AppLoading` named "Loading Settings…", and nothing once `connection.kind` is `offline`: the app's
    `ConnectionBanner`, above every page, then says "Cannot reach the orchestrator" with **Retry**;
  - viewer: `ViewerSettings`, whatever the address names;
  - owner or operator: `SettingsTabs`.
- `SettingsTabs` (same file) holds `opened`, the set of sections opened so far: the current one is added while
  rendering, and a panel is rendered for each member. It is unmounted for a viewer, so a person raised again starts
  with one opened tab. The Users tab is there for role `owner` only, and no request decides it (FR-002). For an operator at Users: no
  selected tab, the Users panel with `label` "Users".
- Exported `SettingsSection({id})` replaces `SettingsSections`: the section's card and body. The scroll-follow code
  goes: `SHORT`, `rowsOf`, `currentSection`, `topsOf`, `FOLLOW_MS`, `SectionIndex.tsx`, and `half` and `onLayout` of
  `SettingsCard` (with `AppCard`'s `fill`, if nothing else uses it).

### 3. Reads (`src/platform/api/useRead.ts`, new; `src/ui/AppLoading.tsx`, `src/ui/ReadNote.tsx`, new)

- `useLazyRead(read)` returns `{ value, failure, loading, ensure(), reload(), set(value) }`. `ensure()` asks unless a
  read is under way, or a value is there and the last read did not fail. So a `reload()` that failed with a value on
  screen is asked again when the tab is opened again, and the value stays meanwhile. `set` (a save's answer) also drops a read under way. Only the latest read lands,
  and one lands whether its tab is shown or not. While a failed read is asked again, `failure` stays set and `loading`
  is true, so what stands on it is not unmounted. A new `read` starts over.
- `reload()` asks again and keeps the value on screen while it does.
- `useRead(read)` is that with `ensure()` called on mount and each time `useShown()` turns true: FR-007's three cases.
- `AppLoading({ label, testID })`: the indicator with `role="progressbar"` and its name, in a polite live region.
- `ReadNote({ read, name, testID, onRetry? })`: `AppLoading` before the first answer and while a failed first read is asked again, else the reason, else nothing.
  `onRetry` adds the banner's button, off while the read is asked again. Three new texts: `settings.loading`
  "Loading {name}…", `settings.partFailed` "{name} unavailable: {reason}" and `settings.retryPart` "Retry loading {name}".

| Read | Today | Change |
|---|---|---|
| Token list (`OrchestratorTokensProvider`) | on page open | The provider stays above the panels, on `useLazyRead`; `useOrchestratorTokens` calls `ensure()` when its section is shown. So whichever of Tokens and Projects opens first asks, once; a failure is asked again from either. Projects shows its projects once the first answer came, good or bad, and has its own `ReadNote` for the tokens. |
| Daemon settings (`DaemonSettingsProvider`) | on page open | Moves inside Integrations, its only reader. Its effect also runs when shown and clears a failure before asking again. A daemon's card holds an `AppLoading` while it has neither settings nor a failure. |
| Project list (`OrchestratorProjects`) | on mount, every 5 s | Keeps its save numbering. Runs only while shown; shown again it reads at once (FR-009); hiding does not drop a first read under way, and no second read starts while one runs. `ReadNote`-like: indicator before the first answer; the banner with Retry stays. |
| Viewer's projects (`ViewerProjectRepositories`) | silent; read again when the sidebar's project set changes | `useRead` + `ReadNote`; the empty text of Projects when there are none. A change of the sidebar's project set calls `reload()`, so the list on screen stays until the new one lands. The list's and the warnings' `ReadNote` have `onRetry` there. |
| Upstream credentials and their projects (`OrchestratorUpstreams`), per project (`ProjectMcpGroup`) | silent wait | `useRead` + `ReadNote` each. |
| Users (`useUsers`) | page and section | M1: `Users` checks the role first and says "not allowed" without a request. M2: the list on `useRead`, kept on screen while it is read again. |
| Label mapping, Jira token, GitHub token, held tokens, interrupted tasks, project warnings | silent or partly silent wait | `useRead` + `ReadNote`; "no warnings" only once read. Held tokens: a `refused` answer still means the daemon keeps its own token; any other error is a failed read (research R6). |
| Worker settings (`WorkerSettingsGroup`) | own indicator and Retry | Uses `AppLoading`; also asks again after a failure when shown. |
| Default models; the daemon parts of Integrations and Tokens | from the snapshot | Not a request of the section. Before the first snapshot: the reason when it failed (`SnapshotState.failure`), else an `AppLoading` unless the connection is `offline`. The reason has a retry, `SnapshotState.reload()`, which asks once at a time; none while `offline`, where `ConnectionBanner` has the Retry. |
| Why no daemon is online (Integrations only; `useNoDaemon`'s offer read, `listProvisioners`) | silent; retried every 5 s | See below. |

**The offer read (Integrations).** `useNoDaemon()` is `null` when the connection is not `connected`, and stays so
while `listProvisioners` keeps failing, so it cannot drive an indicator. `features/fleet/noDaemon.ts` keeps the offer
read's `failure` (the error's message id, set on a refusal that is asked again, cleared by an answer) and gains
`useNoDaemonRead()`, returning `{ notice, pending, failure }`; `useNoDaemon()` stays for its other callers.
Integrations shows: an `AppLoading` only while `connected`, no daemon online, `notice` unknown and no `failure`
(`pending`, the first offer read); the reason in its place once that read failed; the notice once known. On a lost
connection it shows nothing, as today: `ConnectionBanner` speaks. The call moves into the Integrations body (today every
section makes it) and asks only while that panel is shown: hiding stops the 5 s retry and nothing else. A read under way
when the tab is hidden still lands, and `ask()` starts none while one runs, so a quick return sends no second request.

Account and Appearance read nothing. Reads that follow a word of the feed (worker settings, a daemon that comes online)
go on in opened tabs as today; only the timer stops (FR-009).

### 4. Tests and test hooks

- `packages/protocol/src/mock/index.ts`: `control.requestLog(): string[]` (names of the orchestrator calls since the
  last look), and `control.holdRequests(names)` with `control.releaseRequests()`, which hold back and then give the
  answers of the named calls. They wrap the methods in place, so `jest.spyOn` keeps working. Tested in `packages/protocol/tests`.
- Panel testIDs are `settings-panel-<id>` (`AppTabPanel`); `settings-body-<id>` stays on the section's card.
  `settings-content` goes, since there is no one scroller any more.
- `tests/support/settings.tsx` renders `SettingsSection` for the listed ids, so the section tests keep their content.

## Requirements to design and tests

Jest = component test; PW = Playwright mock export, three engines.

| FR | Design | Proven by |
|---|---|---|
| FR-001, 002 | 1, 2 | Jest `SettingsPage.test`, `Users.test` (roles, no `listUsers`, demotion to operator and to viewer), `readOnly.test`; PW one panel visible |
| FR-003 | 2 | Jest `SettingsRoute.test`; PW address, reload, one Back |
| FR-004 | 1 | PW: scroll Projects, leave, return; first open at the top; row and back control stay |
| FR-005 | 2 | Jest and PW: text kept in two tabs |
| FR-006 | 2, 3 | Jest: calls of the spied API per opened tab; PW `requestLog`; kind stack: frames of the real socket |
| FR-007, 008 | 3 | Jest `useRead.test`, and per section held, failed, reopened; role unknown and offline; a project added while a viewer has Settings open (list stays, new one appears); Integrations with no daemon: offer read pending, failed (reason, no indicator), then answered, and connection lost (no indicator); PW `holdRequests` |
| FR-009 | 3 | Jest with fake timers: no poll while hidden, a read on return, text kept |
| FR-010 | 1 | Jest `appTabs.test` (roles, roving stop, wrap, RTL, no select on arrows); PW keyboard and axe |
| FR-011 | 1 | PW 360 and 1920 px: no sideways overflow, last tab in view |
| FR-012 | 1, 3 | Jest catalog and `contrast.test`; PW axe on every tab, light and dark, 360 and 1280 px; `pseudo.spec` |
| FR-013 | 2, 3 | the existing section tests, unchanged in what they assert is offered |
| FR-014 | 4 | PW `settings-tabs.spec.ts` (new) |
| FR-015 | docs | review; docs build |

Existing end-to-end tests that change:

| File | Change |
|---|---|
| `e2e/settings-layout.spec.ts` | loses its grid, scroll-follow and shared-row cases; keeps full window, regions, columns of groups, unsaved text over a resize and overflow, on `settings-panel-<id>`; Tab order is back, one tab, panel; `aria-selected` |
| `e2e/settings.spec.ts` | `aria-current` becomes `aria-selected`; "each section and group is a named region" opens each tab in turn |
| `e2e/settings-tokens.spec.ts` | `settings-content` becomes `settings-panel-tokens`; "maps a project to a second token" switches to Projects for the project card and back to Tokens for "Used by" |
| `e2e/settings-allowlist.spec.ts`, `settings-project-config.spec.ts` | `settings-content` becomes `settings-panel-projects` |
| `e2e/settings-upstreams.spec.ts` | `settings-content` becomes `settings-panel-tokens` |
| `e2e/smoke.spec.ts` | the keyboard path reaches Appearance by arrow key and Enter, not Tab |
| `e2e/visual/screens.ts` | adds `settings-coordinators` |
| `scripts/e2e/e2e-desk-browser.mjs` | `aria-selected`; sees no section request on the socket until Tokens is opened |

`sectionIndex.test.tsx` becomes `tests/ui/appTabs.test.tsx`; `kit.test.tsx` gains the new parts.

## Project Structure

```text
apps/client/src/ui/            AppTabs.tsx AppLoading.tsx ReadNote.tsx (new), SettingsCard.tsx, index.ts
apps/client/src/platform/      shown.ts, api/useRead.ts (new), reveal.ts
apps/client/src/features/platform/settings/   SettingsPage.tsx; SectionIndex.tsx removed
apps/client/src/features/platform/sidebar/    store.ts (`failure` beside `failed`, from `errorKeyOf`), SnapshotNote.tsx (new)
apps/client/src/features/fleet/               noDaemon.ts (the offer read's `failure`, `useNoDaemonRead`)
apps/client/src/features/      access/{Users,useUsers,OrchestratorUpstreams}, coordination/DefaultModelsSettings,
                               fleet/{DaemonSettingsSection,InterruptedTasks}, trackers/{OrchestratorGithubTokens,
                               GithubTokens,HeldTokens,JiraTokens,LabelMappingEditor}, workspaces/{OrchestratorProjects,
                               ProjectMcpGroup,ProjectRepositories,WorkerSettingsGroup}
apps/client/src/i18n/          en.json, pl.json
packages/protocol/src/mock/index.ts
docs/user-guide/web-client.md (Settings, and "The project list follows…"), docs/development/client.md (Settings),
docs/development/ui-design-rules.md (primitives table: AppTabs, AppLoading, ReadNote; the two deviations)
apps/client/e2e/, scripts/e2e/e2e-desk-browser.mjs (the changed specs: Design 4)
```

No data model or contract document: no stored data and no interface outside the client changes; the props above are
the contract of the primitives.

## Milestones

The whole feature is well over one milestone's size (about 800 changed lines), so it is built and reviewed as three. The
three, the design and the close ship in one pull request (issue #3109): the user asked for more per pull request.

- **M1, real tabs** (stories 1 and 3): `ShownContext`, `AppTabs` and `AppTabPanel`, the page, the changed
  end-to-end specs, the role check of `Users`, docs. A section is built on first opening, so its own reads are lazy
  already; the token list and daemon settings are still read on page open, as today.
- **M2, nothing requested before opening** (story 2, scenarios 1, 2, 4 and 5): `requestLog`, `useRead`, the token list,
  the daemon settings and the users on it, the offer read inside Integrations, the project list's poll only while shown,
  the no-request end-to-end case and the kind check, docs.
- **M3, an indicator or a reason for every wait** (story 2, scenario 3): `holdRequests`, `AppLoading`, `ReadNote`, the
  rest of the reads table, the unknown role, the held end-to-end cases, docs.
