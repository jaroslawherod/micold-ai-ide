# Data model: #2198

Client state only; no protocol or storage change.

- **Sidebar reveal state**: `{ revealedSession?: SessionId; opened: Set<RowKey>; closed: Set<RowKey> }`
  (exists). Change: the reveal runs once per open-session id and clears `closed` for that session's
  ancestors only; other worktrees keep their state. Manual collapse after reveal is kept until
  `open` changes (FR-002).
- **Pending session id**: `?session=<id>` held until a snapshot contains it (FR-004).
- **Picked worktree**: `LocationId | undefined` in the shell, set by a worktree row selection (also
  in the modal drawer), cleared when a session opens elsewhere or on reload (FR-003).
- **Kept terminal**: `KeptTerminal {id, daemon, shown}` (exists, cap 8) (FR-005).
- **Terminal refusal**: `{code: ApiErrorCode, reason?: string}`; message by `streamRefusalMessage` (FR-007).
- **Transcript store**: `Map<SessionId, Transcript>` instead of a single transcript (FR-007).
- **Subagent**: `{id, state: running | finished, background: boolean}`; on CLI exit mid-turn all
  non-finished are marked not running; a background one survives its parent turn's end (FR-010).
