# Research: #2198

| Decision | Chosen | Rejected |
|---|---|---|
| Default label | One i18n key (`worktree.default`) read through the shared `worktreeLabel` and row helpers | Per-screen strings (drift); renaming the location server-side (protocol change, desktop affected) |
| Open-session expansion | Track the revealed session id and the user's manual collapse per open session in `Sidebar` state; reveal only the open session's ancestors | Expand all worktrees with sessions (breaks scenario 5); persisting expansion (out of scope) |
| Picked worktree | Client in-memory selection store reused by the New session FAB, cleared when a session opens elsewhere | URL param (leaks into history); localStorage (outlives reload, contradicts clarification) |
| `?session=` | Keep the id while snapshots are loading; resolve on arrival, fall back to existing not-found state | Drop on first miss (current bug) |
| Terminal keep | Keep xterm mounted hidden per `keptTerminals`; fix the remount cause | Re-attach with server replay (reconnects, loses process identity per FR-005) |
| Dialog over terminal | Raise dialog layer above the terminal's stacking context | Hide terminals while a dialog is open (flicker, loses focus) |
| Refusals | Carry `{code, reason?}` through the stream event; `needs_update` maps to its own note | Parse message text |
| Transcripts | Key the store by session id | Clear on switch (loses state) |
| Settings drawer | Reuse `ModalDrawer` and the existing section list | New navigation component (Principle VIII) |
| Shortcuts | `KeyN` physical key; skip when target is inside `.xterm`; no-daemon toast | `key === "n"` (dead keys in Safari) |
| Dependencies | None added; no version check needed | Any new lib |
