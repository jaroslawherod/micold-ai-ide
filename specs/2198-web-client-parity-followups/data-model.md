# Data model: #2198

Client state only; no protocol or storage change. All stores below outlive the page, because the
router remounts the home page and `AppShell` for each `?session=` entry.

- **Sidebar reveal state** (zustand, new): `{ revealedSession?: SessionId; opened: Set<RowKey>; closed: Set<RowKey> }`.
  Today component state in Sidebar.tsx:244-279 with the logic already right (reveal once per open id,
  manual collapse kept); it only needs to survive the remount. Other worktrees keep their state
  (FR-002).
- **Seen session ids** (module/store): the ids a snapshot has listed, so a remount does not forget
  them; `?session=<id>` is held until listed (FR-004).
- **Picked worktree** (zustand, new): `LocationId | undefined`, set by a worktree row selection (also
  in the modal drawer), cleared when a session opens elsewhere or on reload (FR-003).
- **Kept terminals** (zustand): `KeptTerminal {id, daemon, shown}`, cap 8, replacing `visited`
  `useState` (FR-005).
- **Terminal registry** (module): per session id `{ term: Terminal, next: position }`; the xterm
  instance and its resume cursor. Disposed on eviction, session end, daemon change or sign-out (FR-005); the sidebar, picked-worktree and registry stores are reset on sign-out (`features/shell/signOut.ts`).
- **Terminal needs-update**: derived from the snapshot's daemon status `"needs-update"`; no new
  state (FR-007). `SessionContent` and `TerminalPanes` pass the status (or a `needsUpdate` prop)
  to `TerminalView` in place of the `online` boolean; no stream opens, so no refusal carries it.
- **Subagent**: `{id, state: running | finished, background: boolean}`; on CLI exit mid-turn all
  non-finished are marked not running; a background one survives its parent turn's end (FR-010).
