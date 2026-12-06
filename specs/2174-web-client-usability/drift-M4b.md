# Plan drift, M4b

| Path | Reason |
|---|---|
| `apps/client/src/components/ResizeHandle.tsx` | The drag is a captured pointer (`onPointerDown` + `setPointerCapture`), not a `PanResponder`: in Chromium the drawer's and the page's scroll views took the responder over mid-drag (a drag to 240 px stopped at 360). T110 says so now. RTL is a prop defaulting to `I18nManager.isRTL`, which react-native-web pins to `false`: mirroring is covered by jest, not e2e (no RTL locale exists). |
| `apps/client/src/components/NavigationDrawer.tsx` | Holds the drag's live width itself and calls `onResize` on commit only, so the remembered width is written once per drag or key. |
| `apps/client/src/features/shell/AppShell.tsx` | The page's one shortcut handler (`useShortcuts`) and the "?" sheet live in the shell, so the Settings page has them too; it takes `onNewSession` (absent while no daemon is online, so Alt+N does nothing then) and `onStep`. `useSwitcherShortcut` and `useSessionStepShortcut` are gone from `QuickSwitcher.tsx`, `keys.ts` is gone. |
| `apps/client/src/features/navigation/shortcuts.ts` | Session step is two rows (next, previous). Guarded keys also stay with xterm's field, except the session steps the terminal leaves to the page, so "?" and Alt+N type into the terminal. |
| Settings shortcut (T114, T117) | Settings has no shortcut (data-model *Shortcut* lists none), so its tooltip names none (D20). `IconAction`'s `shortcut` prop exists per the contract; no M4b icon button has a shortcut. Go to keeps "Ctrl+K" on its face (plan FR-032 row). |
| `apps/client/src/features/sidebar/{tree.ts,Sidebar.tsx}` | UNPLANNED (M4a open question, D19): `ancestorKeys` opens the open session's worktree and the rows above it once per session opened. |
| `e2e/drawer.spec.ts` | No RTL case (see ResizeHandle). Run in Chromium locally; Firefox and WebKit are left to CI. |
| `e2e/sidebar.spec.ts`, `e2e/pseudo.spec.ts` | Folded M4a review B MINORs: header and Add project in view while the tree scrolls; pseudo-locale over the tree, plain and filtered. |
| Settings route drawer (M3b follow-up) | Not folded: still needs the filter and home navigation lifted out of `index.tsx`; M4b's work did not touch that. |
