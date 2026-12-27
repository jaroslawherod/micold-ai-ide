# Data model (client view models, nothing persisted)

- **ConversationGroup**: `{ role: "user" | "assistant" | "system"; entries: ContentEntry[] }`. Built by `groups.ts` from the shown entries; a new group starts when the role changes. The avatar shows on an assistant group's first entry only.
- **ToolCardModel**: `{ toolUseId: string | null; name: string; summary: string | null; status: "running" | "done" | "failed"; input: string | null; result: string | null; resultTruncated: boolean }`. Joined by `tool_use_id`; the first call with an id owns the card (existing `firstCall` rule); an unmatched call is `running`, an unmatched result is a card with `name` from the result text or the catalog's generic label.
- **RunStatus**: `"running" | "idle" | "needsAnswer" | "ended" | "disconnected"`; precedence disconnected, needsAnswer, ended, running (session state `working`), idle (BUG-2514). Pill shows icon, word and tone.
- **SessionUsage** (extends `usage.ts`): existing tokens and cost, plus `toolCalls` (count of distinct tool-use ids) and `subagents` (spawn runs).
- **SendOption**: `{ id: string; label: MessageId }`; `SplitSendButton` shows the chevron only when more than one exists. Today: `[{ id: "send" }]`.

State transitions: a card goes `running` to `done` or `failed` when its result arrives; it never goes back. Status of the run follows the stream.
