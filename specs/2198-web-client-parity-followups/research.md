# Research: #2198

| Decision | Chosen | Rejected |
|---|---|---|
| Default label | One i18n key (`worktree.default`) read through the shared `worktreeLabel` and row helpers | Per-screen strings (drift); renaming the location server-side (protocol change, desktop affected) |
| Remount cause (M1, M2) | State that must outlive a session switch moves into zustand stores / module registries, as `usePanePair` did (M5g2) | `router.navigate` instead of `push` (replaces the entry, breaks Back); lifting state into a layout above the router (the router owns the remount) |
| Open-session expansion | The existing reveal-once-per-open-id and manual-collapse logic (Sidebar.tsx:267-279) kept, its `opened`/`closed`/`revealed` moved to a store so it survives the remount | Expand all worktrees with sessions (breaks scenario 5); persisting expansion across reloads (out of scope) |
| Picked worktree | Zustand store, set by a worktree row selection, read by the New session FAB, cleared when a session opens elsewhere or on reload | URL param (leaks into history); localStorage (outlives reload, contradicts clarification); AppShell state (it remounts too) |
| `?session=` | Reproduce first; keep the id until listed; the per-mount `listed` set moves out of the page. Not-found stays the Overview | New not-found screen (not asked) |
| Terminal keep | Registry of xterm `Terminal` + `next` per session outside the page; hidden stream closed, resumed from `next` on return (screen kept) | Holding up to 8 hidden sockets open (cost, no user value); re-attach with server replay (loses nothing but needs a replay contract) |
| Dialog over terminal | Raise dialog layer above the terminal's stacking context | Hide terminals while a dialog is open (flicker, loses focus) |
| Needs-update note | Client only: a terminal on a daemon whose snapshot status is `needs-update` shows the note, as the transcript does (SessionContent.tsx:157). The daemon sends plain `refused` with no reason (directory.rs `missing()`) | A Rust change to `ApiError::refused("needs_update")` (protocol note, daemon test, Constitution V row for little gain); parsing message text |
| Other refusal reasons | Already mapped in `errors.ts`; add Jest cases only | Re-implementing the mapping |
| Transcripts | No store: `TranscriptView` is keyed by session and owns its state; an e2e guards isolation | A `Map<SessionId, Transcript>` store (fixes code that does not exist); clearing on switch |
| Settings drawer | Reuse `ModalDrawer` and the existing section list | New navigation component (Principle VIII) |
| `Choice` | Expose `aria-checked` as `ChoiceGroup.tsx:37` does (it already sets `accessibilityState`) | A second pattern |
| Shortcuts | `KeyN` physical key; no-daemon toast; terminal-key cause found by the e2e | `key === "n"` (dead keys in Safari) |
| Dependencies | None added; no version check needed | Any new lib |
