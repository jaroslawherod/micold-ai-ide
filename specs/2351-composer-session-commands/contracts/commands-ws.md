# Contract: a session's commands on `/api/ws` (#2351)

Extends the structured transcript messages of `specs/2061-web-desktop-parity/contracts/structured-ws.md`.
Rust source of truth: `crates/micold-core/src/client_api/messages.rs` (`ServerBody`) and the new
`crates/micold-core/src/client_api/commands.rs`; the schema and TS types are regenerated with
`scripts/api-types.sh`. The daemon wire is unchanged.

## `transcript_opened` (reply to `open_transcript`): new optional field

```json
{"id":4,"type":"transcript_opened","session":"s9","entries":[],"commands_seq":12,
 "commands":[
   {"name":"greet","kind":"skill","description":"Say hello"},
   {"name":"review","kind":"skill","description":"Review the diff"},
   {"name":"review","kind":"custom","argument_hint":"<pr>"},
   {"name":"compact","kind":"built_in","description":"Clear history but keep a summary"},
   {"name":"config","kind":"built_in","aliases":["settings"],"terminal_only":"config"},
   {"name":"doctor","kind":"built_in","terminal_only":"cli"},
   {"name":"model","kind":"app","description":"Choose the model for this session"}
 ]}
```

- `commands` is present only when the session's list is its own (`ListSource::Session`): built from
  the latest `CommandsReported` and `Init` in the history the open read (research R4).
- Absent: the session has no list of its own, or the orchestrator predates this field. The client
  then shows its fixed list (FR-005, FR-012).
- `commands_seq` (present with `commands`): the daemon event seq of the newer of the `Init` and
  `CommandsReported` the list was built from.
- The opening history is the daemon's first history message only; for a long history the current
  list may come as a `transcript_commands` push right after (research R4).
- Order on the wire: the daemon's list order (no meaning); the client sorts (FR-008).

## `transcript_commands` (new, unsolicited)

```json
{"type":"transcript_commands","session":"s9","seq":40,"commands":[{"name":"new-skill","kind":"skill"}]}
```

- Sent by the open's relay after a `StructuredEvents` batch that changes the session list, and only
  when the new list differs from the last one sent on this open (the opening list included). It may
  follow or precede the batch's `transcript_entries`; the two are independent.
- Never carries a fallback list; once a session list was sent, the open keeps it until a new one.
- `raw`: as on `transcript_entries`, the `raw` of the open whose relay sent it; omitted when false. A
  client drops a push whose `raw` is not its current open's.
- `seq`: as `commands_seq`. A client applies a push only when its `seq` is above the list it holds
  (or holds for an open not yet answered); the open's own list always replaces.
- Each push holds the whole list.

## `SessionCommand`

| Field | Type | Rule |
|---|---|---|
| `name` | string | Without `/`; non-empty (core drops blank names). |
| `kind` | `"skill" \| "custom" \| "built_in" \| "app"` | `CommandKind` in snake_case. `app` = handled by the app (`model`, `effort`, `shortcuts`); the web menu leaves these out (FR-004). |
| `description` | string? | Omitted when unknown; ≤ 512 bytes (`MAX_DESCRIPTION_BYTES`). |
| `argument_hint` | string? | Omitted when unknown. |
| `aliases` | string[]? | Omitted when empty. |
| `terminal_only` | `"config" \| "mcp" \| "agents" \| "login" \| "logout" \| "cli"`? | Omitted for a command that can be sent. A documented terminal-only command (`TERMINAL_ONLY`, matched by name or alias) gives its name; `cli` = marked by the session's Claude Code (`terminal_slash_commands`). |

## Compatibility

| Orchestrator | Client | Result |
|---|---|---|
| new | new | session list when known, fixed list otherwise |
| old (no `commands`, no push) | new | fixed list (FR-012) |
| new | old | unknown field ignored; unknown unsolicited `transcript_commands` falls to the `default:` branch of `RealOrchestratorApi`, which ignores id-less messages |

## Client mapping (`packages/protocol`)

- `TranscriptEvent` `opened` gains `commands?: SessionCommand[]` and `commandsSeq?: number`.
- New `TranscriptEvent` `{ type: "commands"; seq: number; commands: SessionCommand[] }` from `transcript_commands`,
  filtered by `raw` exactly as `transcript_entries`.
- `SessionCommand` is re-exported from the generated types (Principle V: not hand-written).
