# Contract: client UI surface (shared components, routes, keys, storage)

The web client's own interfaces that this feature adds or changes. Components live in
`apps/client/src/components/`, are function components with a named, typed props interface, take the
theme from Paper's context, and every user-visible string comes from the i18n catalog (en + pl).

## Shared components (FR-036, Principle VIII)

| Component | Props (required **bold**) | Behaviour |
|---|---|---|
| `AppDialog` | **`visible`**, **`onDismiss()`**, `busy?`, `title?`, `children`, `actions?`, `testID?` | Paper `Dialog`; Escape calls `onDismiss` when topmost and not `busy` (R4). |
| `IconAction` | **`icon`**, **`label`** (accessible name and tooltip), **`onPress()`**, `shortcut?: ShortcutId`, `disabled?`, `disabledReason?`, `selected?`, `testID?` | Paper `IconButton` in a `Tooltip`; 48 px target; tooltip shows on hover, focus and long press; appends the shortcut's keys. |
| `OverflowMenu` | **`label`**, **`items: { id; label; icon?; onPress(); destructive?; disabled? }[]`** | `IconAction` "dots-vertical" opening a Paper `Menu`; stays on screen; Escape/outside press closes and refocuses the button. |
| `TopAppBar` | **`navigation: { label; onPress(); expanded? }`**, **`title`**, **`home: { label; onPress() }`** (BUG-2231), `children` (trailing actions), `scrolled?` | Paper `Appbar.Header`, height 48 px; `scrolled` switches to the surface-container tone (FR-041). `home` wraps `MicoldMark` and the title in one `accessibilityRole="link"` (`testID="home-link"`, 48 px tall); the title is its text, no longer a heading. |
| `NewSessionFab` | **`variant: "extended" \| "icon" \| "floating"`**, **`onPress()`**, `disabledReason?` | Paper `FAB`; extended shows "New session"; `floating` sits at the bottom end corner and reserves list padding so it never covers the last row; tooltip names Alt+N. |
| `NavigationDrawer` | **`width`**, **`onResize(width)`**, **`header`** (FAB, Overview destination, filter), **`children`** (tree) , `footer?` | Standard drawer on `surfaceContainerLow`, divider at its end edge, `ResizeHandle` on that edge; header stays fixed while the body scrolls. |
| `NavigationRail` | **`fab`**, **`destinations: { id; icon; label; selected?; onPress() }[]`**, **`onExpand()`** | ≤ 80 px column; order FAB, destinations, expand control. |
| `ModalDrawer` | **`open`**, **`onClose()`**, **`returnFocusTo`** (ref), **`children`** | Portal + scrim; slides from the start edge; focus to first destination on open, trapped, returned on close; Escape and scrim press close. |
| `ResizeHandle` | **`value`**, **`min`**, **`max`**, **`onChange(v)`**, **`onCommit(v)`**, **`label`**, `step?` (16) | `role="separator"`; pointer drag, Left/Right by `step` (mirrored in RTL), Home/End. |
| `TreeView<T>` | **`rows: VisibleRow<T>[]`**, **`renderRow(row, state)`**, **`onToggle(key)`**, **`onActivate(key)`**, **`label`**, `focusedKey?`, `onFocusChange?` | `role="tree"`, one Tab stop (roving `tabIndex`), Up/Down/Left/Right/Home/End/Enter per US6 scenario 2; `aria-level`, `aria-expanded`, `aria-setsize/posinset`. |
| `ShortcutSheet` | **`visible`**, **`onDismiss()`** | `AppDialog` listing the shortcut registry with platform keys. |
| `RelativeTime` | **`at`** (epoch ms), `testID?` | "3 hours ago"; full date and time in a tooltip on hover and focus; focusable. |
| `ChoiceChip` | **`label`**, **`value`**, **`options`**, **`onChange(v)`** | Paper `Chip` opening a `Menu`; used for effort beside Send (FR-028). |

Existing components reused: `OverviewCard` (becomes pressable; session lines become pressable rows),
`LocationRow` (sidebar worktree row content: name, branch, `ReviewBadges`, Changes badge),
`ChangedFileList`, `DiffView`, `LocalePicker` (moves to Settings › Appearance; language names come
from a fixed endonym table, never through `t()`, FR-015), `StateIndicator`, `Choice`.

## Routes and URL parameters

| Address | Shows |
|---|---|
| `/` | Overview (list level); the top bar's Micold mark and name (`home-link`) go here from anywhere (BUG-2231) |
| `/?session=<id>` | session (detail level below 600 px) — existing |
| `/?changes=<locationId>` | Changes view of a location (new) |
| `/?changes=<locationId>&file=<path>` | below 600 px: that file's diff as its own level (new) |
| `/settings?section=account\|appearance\|daemons\|integrations\|tokens` | Settings page (new; default `account`) |
| `/sign-in` | centred card, no language picker |

The modal drawer pushes one history entry while open; Back pops it and closes the drawer.

## Keyboard

| Keys | Where | Action |
|---|---|---|
| Escape | any `AppDialog`, `ModalDrawer`, `OverflowMenu`, `ChoiceChip` menu, `ShortcutSheet` (all registered in one overlay stack, R4) | close the topmost only |
| Ctrl/Cmd+K | global | quick switcher (existing) |
| Alt+Down / Alt+Up | global | next / previous session (existing) |
| Alt+N (Option+N), `code === "KeyN"`, no Ctrl/Meta/Shift | global, not in a text field, no overlay open (R4 stack empty) | New session dialog |
| `?` (typed character) | global, not in a text field, no overlay open (R4 stack empty) | shortcut sheet |
| Enter (Ctrl/Cmd+Enter too) | composer | send (BUG-2208; hinted) |
| Alt+Enter, Shift+Enter | composer | new line at the caret (BUG-2208) |
| Up/Down/Left/Right/Home/End/Enter | sidebar tree | tree navigation |
| Left/Right, Home/End | resize handle | width −/+ 16 px, min/max |

## Browser storage keys

`micold.locale` (existing), `micold.theme`, `micold.drawer.width`, `micold.drawer.collapsed`;
values and validation in [data-model.md](../data-model.md) *Browser preferences*.

## Test hooks (`testID`)

Kept: `sidebar`, `overview-pane`, `overview-card`, `status-bar`, `quick-switcher-open`,
`add-project-action`, `new-worktree-action`. Renamed or new: `top-app-bar`, `nav-toggle`,
`settings-open` (now an icon button), `account-menu`, `sign-out`, `new-session-fab`, `drawer`,
`rail`, `drawer-resize`, `sidebar-tree`, `sidebar-filter`, `modal-drawer`, `triage-counts`,
`triage-group-<id>`, `need-you-jump`, `settings-page`, `settings-section-<id>`, `theme-choice`,
`shortcut-sheet`, `session-back`, `breadcrumb`, `terminal-placeholder`, `effort-chip`.
`project-setup-action` and `forget-project-action` become overflow-menu items with the same ids.
