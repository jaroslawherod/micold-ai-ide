# UI contracts: shared components

All props typed; all strings are catalog `MessageId`s resolved by the caller or `useT`; colours from `useTheme()` tokens.

- `ToolCard({ card: ToolCardModel; open?: boolean; onToggle(): void })`: header row (status icon + word, name, one-line summary, ellipsized), `accessibilityState={{ expanded }}`, body in `monoFamily`; keeps `testID="transcript-entry"`.
- `StatusPill({ status: RunStatus })`: icon + word + tone; `role="status"`.
- `SplitSendButton({ options: SendOption[]; onSend(id): void; busy?: boolean; disabled?: boolean })`: arrow always; chevron + menu only when `options.length > 1`.
- `AvatarMark({ label: string })`: decorative mark, hidden from the accessibility tree; the entry keeps its role name (FR-001).
- `TranscriptHeader({ title; status; usage; agents; runs; showRaw; onShowRawChange })`: sticky; "Raw events" `Switch` with `accessibilityLabel`.
- Unchanged testIDs: `transcript-view`, `transcript-scroll`, `transcript-entry`, `transcript-earlier`, `transcript-header`, `transcript-usage`, `composer-scroll`, `effort-chip`, plus the composer and prompt ids listed in the existing e2e specs.
- New catalog keys (en and pl): `transcript.rawEvents`, `status.running|needsAnswer|ended|disconnected`, `toolCard.running|done|failed|noResult`, `composer.menu`, `composer.send`, `composer.sendOptions`, `usage.toolCalls`, `usage.subagents`.
