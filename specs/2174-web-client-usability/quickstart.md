# Quickstart: validating 2174

Commands from the repository root. In a cloud container without `mise`, use the `scripts/` and
`pnpm` forms given; `cargo-nextest` may be missing there, so run the Rust tests named below with
`scripts/build-lock.sh cargo test`.

## A. Unit and integration

1. Client (every milestone): `pnpm --filter @micold/client typecheck`, `... lint`, `... test`.
   The catalog parity test fails on any key missing from `en.json` or `pl.json` (SC-009); the
   colour-literal lint rule fails on any colour outside `src/theme/` (SC-014, from M3).
2. Protocol package (M2): `pnpm --filter @micold/protocol test` (wire mapping of `parent_id`).
3. Rust (M2): `scripts/build-lock.sh cargo test -p micold-core worktree_parent`,
   `... --test protocol_roundtrip`, `... --test schema_hash`, `... --test client_api_schema`;
   `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_projects`;
   `scripts/api-types.sh --check` is clean. Before push: `mise run gate` (cloud: `scripts/gate.sh`).
4. Mock e2e in three browsers: `pnpm --filter @micold/client web:export:mock` then
   `pnpm --filter @micold/client e2e` (Chromium, Firefox, WebKit per `playwright.config.ts`).

## B. Visual pass (mock API; each milestone checks its own lines)

Build `EXPO_PUBLIC_API_MODE=mock npx expo export --platform web --output-dir /tmp/dist-mock` in
`apps/client`, serve it, sign in with the mock's GitHub button. Check at 1440 × 900 and 390 × 844,
in light and dark, and once with the locale set to Polski and once to the pseudo locale.

**M1**
1. Overview: counts on top; groups needs you, errors, working, idle; "Need you: N" equals the
   needs-you group's session count (SC-001); pressing a session line opens it, pressing the card
   opens Changes; Tab reaches each card and line with a ring; Enter and Space activate (SC-006).
2. Every dialog of US3 scenario 1 closes on Escape; a busy dialog does not (SC-004).
3. New session from a selected worktree: that worktree and the daemon's default kind are selected,
   Start is the only filled button; Start alone starts it (SC-005). The search box narrows locations.
4. Agent session with a long transcript: composer pinned; effort chip beside Send; "Enter to send,
   Alt+Enter for a new line" hint. Terminal session: framed, "Connecting…" then "No output yet"; Paste in the header.
5. Changes: first file selected and diff shown; side by side at 1440; no-changes message.

**M2** (real stack, `apps/client/e2e/stack` setup) — create worktree B from worktree A: the
snapshot's `B.parent_id` is A's id (devtools WebSocket frame); remove A: B's `parent_id` disappears.

**M3**
1. Top app bar ≤ 48 px with navigation icon, app name, Go to… Ctrl+K, Settings, account; account
   menu → Sign out lands on sign-in (SC-007). Sign-in is a centred card ≤ 400 px with no language
   picker; a browser set to Polish shows it in Polish.
2. Settings page at `/settings`: sections Account, Appearance, Daemons, Integrations, Tokens;
   Back leaves it; Appearance switches language and theme at once; System follows the OS live;
   both survive reload (SC-008); language names are endonyms in every locale; last-seen times are
   relative with the full time on hover and focus.
3. 390 px: list level is the Overview with a bottom-end FAB not covering the last row; tapping a
   session shows its header at the top with no scrolling (SC-002); back arrow and browser Back
   return to the list at its scroll position; widening past 600 px keeps the session open beside
   the drawer. The navigation icon opens the modal drawer (focus on Overview destination, trapped;
   Escape, scrim and Back close it and refocus the icon; the FAB is under the scrim).
4. Session header: back arrow and breadcrumb whose project and worktree parts open them.
5. Surface tones: drawer, content, cards, menus and dialogs distinct in both themes; top app bar
   tone changes on scroll (SC-013 via axe in e2e). One filled button per view, at most one text
   button per header or card (SC-012).

**M4**
1. Sidebar: tree daemon › project › worktree › session with worktrees nested by parent; one Tab
   stop crosses it (SC-003); arrows, Home/End, Enter work; filter keeps matches and ancestors,
   "No matches" on none, clearing restores expansion.
2. Project row: New worktree icon button, Setup and Forget in the overflow menu, full name
   readable at 240 and 480 px. Changes badge on rows with changes, no "Changes" line.
3. Drag the edge to 400 px and with the keyboard; collapse to the rail (FAB, Overview, expand);
   reload: collapsed; expand: 400 px. At 1440 × 900 content ≥ 1100 px (rail: ≥ 1340 px), chrome
   above session content ≤ 112 px (SC-011).
4. `?` opens the shortcut sheet listing every shortcut (SC-010); Alt+N opens New session, AltGr+N
   does not; tooltips name shortcuts.
5. Switch the locale to a right-to-left pseudo direction if available, else check in devtools with
   `dir="rtl"`: drawer side, resize direction, back arrow, breadcrumb, rail and phone FAB mirror.

## C. Geometry and accessibility gates (automated, Chromium)

`apps/client/e2e/screenshots.spec.ts` measures with `boundingBox()` at 1440 × 900 and 390 wide in
light and dark: top bar height, session header top at 390, content pane width with the drawer at
300 px and chrome height above an open session (all M3); content pane width with the rail (M4). `@axe-core/playwright` runs on Overview, a session, Changes,
Settings and the open modal drawer with the `color-contrast`, `button-name` and `aria-*` rules.

## D. Docs

`docs/user-guide/web-client.md` updated in each milestone's PR for what it ships (FR-037);
`scripts/check-user-guide-updated.sh` passes.
