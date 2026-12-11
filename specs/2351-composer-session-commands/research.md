# Research: Web composer lists the session's own commands (#2351)

Every decision was settled by reading the code on `origin/main` 03f61a8ce. No recording was needed:
the session's list is built by existing, tested code (#943), and the stack e2e's fake CLI already
answers `initialize` with the recorded `command-initialize.jsonl`.

## What exists and what does not

| Piece | Where | State |
|---|---|---|
| A session's list from its history | `micold_core::structured::commands::CommandList::from_history` (latest `CommandsReported`, latest `Init`, else `fallback()`), `ListSource::{Session, Fallback}` | exists |
| The daemon's copy, used to refuse sends | `micold-daemon/src/structured.rs` `EventStream::command_list`; `state.rs` `command_list_of` → `classify_draft` | exists |
| Terminal-only reason | `Command.terminal_only: Option<&'static str>`: the English `why` text (`TERMINAL_ONLY[i].why` or `CLI_MARKED_WHY`) | **text, not identity** (FR-003 needs identity) |
| Transcript open | `orchestrator/directory.rs` (~l. 1600–1666) reads the history with `ReadStructuredEvents { follow: true }`, builds `ServerBody::TranscriptOpened` | exists, **no list** |
| Live relay | `orchestrator/transcript.rs` `Relay::run`: each `StructuredEvents` batch → `transcript_entries` via `Cursor::next` | exists, **no list** |
| Client API types | `client_api/messages.rs`; schema `packages/protocol/schema/client-api.schema.json`; TS `packages/protocol/src/generated/client-api.ts` (both by `scripts/api-types.sh`; `tests/client_api_schema.rs` fails when stale) | exists |
| Web fixed list | `apps/client/src/features/transcript/commands.ts` `FALLBACK_COMMANDS`, `narrow`, `terminalOnlyOf`; `CommandPalette.tsx`; `Composer.tsx` | exists, **the only list** |
| Real-path CLI | `apps/client/e2e/stack/fake-cli/claude` answers `initialize` from `crates/micold-core/tests/fixtures/stream-json/command-initialize.jsonl`: 70 commands, skills `greet`, `deep-research`, …, CLI-marked terminal-only `doctor`, `color`, `focus`, `reload-plugins` | exists |

## R1 — Transport: the list rides on the transcript, no daemon wire change

- **Decision**: the orchestrator computes the list from the structured events it already reads for
  the transcript: from the opening history for `transcript_opened`, and from each later
  `StructuredEvents` batch in the relay. The daemon wire (`protocol/messages.rs`, postcard) is
  unchanged, so no `PROTOCOL_VERSION` bump and no daemon/orchestrator version check.
- **Rationale**: the composer exists only while its transcript is open (FR-001 "for each open session
  transcript"); `CommandsReported` and `Init` are in the very event stream the relay follows, and
  `CommandList::from_history` is the daemon's own rule, so web and daemon (which refuses sends with
  it) cannot disagree. This is the same transport #1737 R3 chose for the reported model list.
- **Rejected**:
  - A new daemon message carrying `EventStream::command_list()`: needs a postcard bump and a version
    check for data the orchestrator can derive from what it already receives.
  - A field on the session row (`client_api::Session`): every row of every listing would carry a list
    only the open composer reads (dozens of skills × every session), and it needs the daemon's
    `SessionSummary` to carry it (wire bump).
  - A `list_commands` request: a round trip per composer and a second, pollable source; it cannot
    meet "again whenever the list changes" (FR-002) without also pushing.
  - Parsing Claude Code events in the web client: spec *Assumptions* rules it out (one source of truth).

## R2 — Wire shape: `transcript_opened.commands` and a `transcript_commands` push

- **Decision**: `transcript_opened` gains `commands?: SessionCommand[]`, present only when the list's
  source is `ListSource::Session`; absent means "no list of the session's own" (fallback, or an
  orchestrator that predates this). `transcript_opened` also gains `commands_seq?` and a new unsolicited
  `transcript_commands { session, seq, commands, raw? }`
  carries a session list whenever it differs from the last one sent on that open. Each
  `SessionCommand` is `{ name, kind, description?, argument_hint?, aliases?, terminal_only? }` with
  `kind ∈ skill | custom | built_in | app` and `terminal_only ∈ config | mcp | agents | login |
  logout | cli`. Contract: [contracts/commands-ws.md](contracts/commands-ws.md).
- **Rationale**:
  - Absent-for-fallback lets the client tell the session's own list from the fallback (FR-001) with
    one rule that also covers older orchestrators (FR-012): absent → `FALLBACK_COMMANDS`. The web's
    fixed list is not the daemon's `fallback()` (it omits the app commands and has its own order,
    FR-005), so sending the daemon's fallback would only be thrown away.
  - The whole list, app commands included, is sent "as the daemon holds it" (FR-001); the client
    drops `app` rows (FR-004). That keeps the wire usable for #2333 (web `/model`, `/effort`).
  - The reason is an identity (FR-003), so the client words it in English or Polish (FR-006,
    Principle V); `cli` stands for `CLI_MARKED_WHY`.
  - The whole list per push, not a diff: lists are tens of entries, a diff needs ordering state on
    both sides, and a full list makes every push self-sufficient after a missed one.
  - `seq` / `commands_seq` is the daemon event seq of the newer of the `Init` and `CommandsReported`
    the list was built from (daemon seqs are per session, shared by every relay of it). It orders a
    push against an open's list (R5); entries order by `seq` for the same reason.
  - `raw` is echoed as on `transcript_entries`/`transcript_reset`, so the client drops a push from a
    relay superseded by an open with the other `raw` (same rule, same code path).
  - The push name follows the transcript family (`transcript_opened`, `_entries`, `_reset`).
- **Rejected**:
  - Sending `source` explicitly with the fallback list: a second representation of "no list" beside
    "field absent" (which old orchestrators produce anyway).
  - The English `why` text on the wire: not translatable (Principle V i18n rule, FR-006).
  - A free-form reason string: the type system would not tie each reason to a client message id; a
    new `TERMINAL_ONLY` entry now changes the schema and fails `client_api_schema.rs` until the
    client gets its wording.
  - Leaving out `app` rows on the wire: the orchestrator would encode a web presentation decision.

## R3 — The reason's identity in core: `TerminalMark`

- **Decision**: `Command.terminal_only` becomes `Option<TerminalMark>`, `enum TerminalMark {
  Documented(&'static TerminalOnly), Cli }` with `fn why(&self) -> &'static str` (the text of today).
  `completed()` sets `Documented(entry)` / `Cli`. `client_api::commands::TerminalReason` (the wire
  enum) is made from it; a unit test checks every `TERMINAL_ONLY` entry maps to a reason whose
  snake_case name is the entry's `name`.
- **Rationale**: identity made unrepresentable-wrong by the type (Principle V) instead of recovering
  it by comparing English strings. Callers today only test `is_some()` (`classify_draft`,
  `tests/structured_commands.rs`), so the change is local to `structured/commands`.
- **Rejected**: mapping `why` text back to a name in `client_api`: two equal texts or an edited text
  silently breaks the mapping.

## R4 — History replay: the relay tracks the latest `Init` and `CommandsReported`

- **Decision**: new `client_api::commands::CommandTracker` holds clones of the latest `Init` event
  and the latest `CommandsReported` event seen, and the last list it reported. `observe(&[SequencedEvent])
  -> Option<Vec<SessionCommand>>` updates them and, when one of them changed, rebuilds the list with
  `CommandList::from_history(&[init, reported])` and returns it only if it is a session list that
  differs from the last one. `directory.rs` calls it on the opening history (its result, if any, is
  `transcript_opened.commands`) and hands the tracker to the `Relay`, which calls it on each batch and
  sends `transcript_commands` when it returns a list.
- **Rationale**:
  - `from_history` looks only at the latest of each event kind, so feeding it those two events gives
    exactly the list the whole history gives (the daemon's answer): no second rule to drift.
  - Replay on reopen (US3 scenario 3, page reload, `transcript_reset`) is the opening path. The daemon
    answers `ReadStructuredEvents` with its retained history cut into messages under `MESSAGE_LIMIT`
    (`structured.rs` `history_messages`); `directory.rs` takes only the first as the opening history
    and the relay receives the rest. So for a long history `transcript_opened.commands` may be older
    or absent and the current list arrives as a `transcript_commands` push right after; the tracker
    sees the same events either way, and the client keeps the newer list by `seq` (R5). Tested in
    core (every split) and in the client reducer (push newer than the open's list).
  - Dedupe: every spawn re-reports, usually the same list; a push only when it changed keeps the
    socket quiet and the menu stable.
  - Bounded memory: two events per open transcript.
  - Push latency is the relay's own (milliseconds), well inside SC-003's 2 s.
- **Limit**: the daemon writes `CommandsReported` once per spawn, from the answer to its `initialize`
  (`structured.rs` ~l. 647), and `from_history` takes names from the latest report over later `Init`
  names. A list therefore changes on a new spawn (restart, resume), not on `/reload-skills` within a
  running CLI. Changing that is spec 943's rule (out of scope here); the spec's US3 example was
  adjusted to a restart.
- **Edge**: a new spawn's `Init` arrives before its `CommandsReported`; for that moment the list is the
  new `Init` with the earlier report's details, as on the daemon today. The report that follows
  replaces it (pushed if different). A history whose `Init`/`CommandsReported` were evicted gives the
  fallback (absent), the "history holds" rule of the spec's last edge case.
- **Rejected**: keeping the whole history in the relay (unbounded); recomputing on every batch
  (wasted work for batches with neither event); a per-batch `from_history(batch)` (loses the other
  event when a batch holds only one of them).

## R5 — Client state: the list lives in `TranscriptState`

- **Decision**: `TranscriptEvent` gains `commands?`/`commandsSeq?` on `opened` and `{ type: "commands";
  seq; commands }`. `stream.ts` keeps `commands: { seq: number; list: SessionCommand[] } | null` and
  `earlyCommands` (same shape). A push before `opened` is held in `earlyCommands` (the newest by
  `seq`); `opened` takes its own list, then the early one if its `seq` is higher. A push after
  `opened` replaces the held list only if its `seq` is higher. `reset`/`disconnected` keep the last
  list until the next `opened`; `reopenTranscript` clears `earlyCommands`. `TranscriptView` passes the
  list to `Composer` as a new optional prop.
- **Rationale**: per open transcript, so per session (FR-011, Principle II) and nothing persisted (spec
  *Assumptions*). Ordering by the daemon's `seq` handles both races: a push still in flight from a
  closed relay with the same `raw` (its `seq` is not above the new open's) and the split history of
  R4 (the push's `seq` is above). `opened` itself always replaces, so a lower seq after a daemon
  restart cannot pin a stale list.
- **Rejected**: "early push wins" without ordering (a closed relay's late push would override a fresher
  open); a global store keyed by session (lives past the open transcript, against the spec).

## R6 — Menu rows: one model for both lists

- **Decision**: `commands.ts` gets `menuCommands(list: SessionCommand[] | null): SlashCommand[]`:
  `null` → `FALLBACK_COMMANDS` unchanged (FR-005, SC-002); otherwise drop `app`, sort by kind group
  (skill, custom, built_in) then name (FR-008), map `terminal_only` to `commands.why.<reason>`.
  `SlashCommand` gains optional `kind` and `description`. `narrow(rows, query)` and
  `terminalOnlyOf(rows, draft)` take the rows instead of reading `FALLBACK_COMMANDS` (FR-007, FR-010).
  Matching stays prefix, case-insensitive, name or alias.
- **Rationale**: one row type keeps `CommandPalette` and `Composer` unaware of where rows came from;
  the fixed list's rows carry no `kind`, so they render exactly as today.
- **Rejected**: adopting the desktop palette's contains-matching and ranking (spec FR-008 excludes it).

## R7 — Palette display, long lists and the moving selection

- **Decision**: each session row shows `/name`, a per-row kind label (`commands.kind.skill|custom|builtIn`,
  FR-006 lets a label stand for a heading) and the description; terminal-only rows keep today's
  marking and reason. Row React keys become `${kind ?? "fixed"}:${name}` so a skill and a custom
  command of one name both render (scenario 6). The list gets a bounded height and scrolls; the
  highlighted row is kept visible with the scroll-into-view logic now private to
  `components/PickerRow.tsx` (`isScrollList` and its caller), extracted to a shared
  `components/keepVisible.ts` hook and reused by both (Principle VIII). `Composer` tracks the
  highlighted row by `kind:name`; when a new list lacks it, the highlight goes to row 0.
- **Rationale**: per-row labels survive narrowing (a heading over one row reads oddly); extracting
  the scroll helper avoids a second copy (`mise run duplication`).
- **Rejected**: group headings (extra rows to skip in keyboard navigation); a new virtualized list
  (dozens of rows do not need it).

## R8 — Mock backend and tests on the real path

- **Decision**: the mock backend (`packages/protocol/src/mock`) gives its structured fixture session a
  session list (skills, a custom command, a name clash, a CLI-marked command) on `opened`, and a mock
  control to push a new list, so the Playwright mock suite exercises US1–US3 on Chromium, Firefox and
  WebKit (FR-013). The stack e2e (`apps/client/e2e/stack/structured.spec.ts`) types `/gre` against
  the real orchestrator and daemon, whose fake CLI reports the recorded list, picks `greet` and sends
  `/greet hello` (SC-004).
- **Rationale**: Principle I requires the real path; the fake CLI is the existing stand-in and reports
  real Claude Code output.

## R9 — Coexistence with #1737 (model list)

#1737 (design merged, code not yet on main) adds `models` to `transcript_opened` and a
`models_reported` push from the same relay. The two are independent fields and pushes; whichever
lands second rebases over `Relay::run` and `TranscriptOpened`. Nothing here blocks it, and its model
list could later move into the same tracker; not done here (scope).
