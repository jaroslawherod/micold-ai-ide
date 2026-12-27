# Research

| Decision | Why | Rejected |
|---|---|---|
| A slot store the page publishes into | Keeps transcript and session state where it is; one subscriber | Lifting state into the route (re-renders the transcript, duplicates it); DOM portals (breaks Jest and native primitives); Paper `Portal` (mounts above the app's providers) |
| `AppPopover` on Paper `Menu` | Reuses placement, outside-press and Escape handling of `AppMenu` | `Tooltip` (no interactive content, `pointerEvents="none"`); `AppDialog` (not anchored) |
| Fit from measured widths | CI and Polish widths differ | Breakpoints by assumed text width |
| Filter in memory | Spec: each window its own, kept on return from a session | Address parameter (history entries per filter); persisted preference (shared between windows) |
| Masonry by positions in one container (M2) | A card changing group does not remount and keeps focus | One container per column; CSS multi-column (reorders reading) |
