# Data model: Web composer lists the session's own commands (#2351)

No storage. Every entity lives in memory for as long as one open transcript.

## Core (`micold-core`)

### `TerminalMark` (new, `structured/commands/terminal_only.rs`)

Why a command needs the terminal, by identity (research R3).

| Variant | Meaning | `why()` |
|---|---|---|
| `Documented(&'static TerminalOnly)` | One of `TERMINAL_ONLY` (`config`, `mcp`, `agents`, `login`, `logout`), matched by name or alias | that entry's `why` |
| `Cli` | Named in the session's `terminal_slash_commands` | `CLI_MARKED_WHY` |

`Command.terminal_only: Option<&'static str>` becomes `Option<TerminalMark>`. A documented match wins
over `Cli` (today's order in `completed()`).

### `SessionCommand` (new, `client_api/commands.rs`; serde + `JsonSchema`)

| Field | Rust type | From `Command` |
|---|---|---|
| `name` | `String` | `name` |
| `kind` | `CommandKindName` (`skill`, `custom`, `built_in`, `app`) | `kind` |
| `description` | `Option<String>` (skip if none) | `description` |
| `argument_hint` | `Option<String>` (skip if none) | `argument_hint` |
| `aliases` | `Vec<String>` (default, skip if empty) | `aliases` |
| `terminal_only` | `Option<TerminalReason>` (skip if none) | `terminal_only` |

`TerminalReason` (wire enum, snake_case): `Config`, `Mcp`, `Agents`, `Login`, `Logout`, `Cli`.
`From<TerminalMark>`: `Documented(t)` → the variant whose name is `t.name` (unit test: every
`TERMINAL_ONLY` entry maps, and none to `Cli`); `Cli` → `Cli`.

`fn session_commands(list: &CommandList) -> Option<Vec<SessionCommand>>`: `None` when
`list.source() == ListSource::Fallback`, else every command in list order (app commands included).

### `CommandTracker` (new, `client_api/commands.rs`)

The relay's view of one session's list (research R4).

| Field | Type | Meaning |
|---|---|---|
| `init` | `Option<SequencedEvent>` | Latest `StructuredEvent::Init` seen |
| `reported` | `Option<SequencedEvent>` | Latest `StructuredEvent::CommandsReported` seen |
| `sent` | `Option<Vec<SessionCommand>>` | Last list reported to the caller |

The list is returned with its `seq`: the higher `seq` of the held `init` and `reported`.

`observe(&mut self, events: &[SequencedEvent]) -> Option<(u64, Vec<SessionCommand>)>`:

1. Keep the last `Init` and the last `CommandsReported` of `events`, if any, in place of the held ones.
2. Neither changed → `None`.
3. `list = session_commands(&CommandList::from_history(&[init, reported]))` (the ones held).
4. `list` is `None` or equals `sent` → `None`; else `sent = list.clone()` and return it.

Validation: same result as `CommandList::from_history(whole history)` for any split of the history into
batches (property-style unit test over the recorded fixture split at every point).

### `ServerBody` changes (`client_api/messages.rs`)

- `TranscriptOpened` gains `commands: Option<Vec<SessionCommand>>` and `commands_seq: Option<u64>`
  (both `serde(default, skip_serializing_if = "Option::is_none")`, present together).
- New `TranscriptCommands { session: String, seq: u64, commands: Vec<SessionCommand>, raw: bool }` (`raw`
  skipped when false), tag `transcript_commands`.

## Orchestrator (`micold-daemon/src/orchestrator`)

- `directory.rs` open: `let mut commands = CommandTracker::default(); let opening = commands.observe(&history);`
  → `TranscriptOpened.commands = opening`; the tracker moves into `transcript::Relay`.
- `transcript.rs` `Relay` gains `commands: CommandTracker`; per `StructuredEvents` batch it sends
  `transcript_entries` (when non-empty) and `transcript_commands` (when `observe` returns a list).

## Client (`apps/client`, `packages/protocol`)

### `TranscriptState` (`features/transcript/stream.ts`)

| Field | Type | Transitions |
|---|---|---|
| `commands` | `{ seq: number; list: SessionCommand[] } \| null` | `opened` → its own (`commandsSeq`, `commands`) or `null`, then `earlyCommands` if its `seq` is higher; `commands` push after opened → replaces only if `seq` is higher; `reset`, `disconnected` → kept; initial → `null` |
| `earlyCommands` | same shape \| `null` | `commands` push before `opened` → kept if newer by `seq`; `opened` and `reopenTranscript` → cleared |

### `SlashCommand` (`features/transcript/commands.ts`)

Gains optional `kind?: "skill" | "custom" | "built_in"` and `description?: string`; `terminalOnly?:
MessageId` now also `commands.why.cli`. Fixed-list rows carry no `kind` and no `description`.

| Function | Rule |
|---|---|
| `menuCommands(list \| null)` | `null` → `FALLBACK_COMMANDS`; else drop `app`, sort by group (skill, custom, built_in) then name, map reason → `commands.why.<reason>` |
| `narrow(rows, query)` | rows whose name or an alias starts with `query`, case-insensitive, in `rows` order |
| `terminalOnlyOf(rows, draft)` | the terminal-only row the draft's first word names (name or alias), or null |

### Composer

- `ComposerProps.commands?: SessionCommand[] | null` (from `TranscriptView`'s `state.commands`).
- The highlight is held as the row's `kind:name`; a new row set without it highlights row 0.

### i18n (`apps/client/src/i18n/en.json`, `pl.json`)

New keys: `commands.why.cli`, `commands.kind.skill`, `commands.kind.custom`, `commands.kind.builtIn`.
