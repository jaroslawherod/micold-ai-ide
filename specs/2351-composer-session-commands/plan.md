# Implementation Plan: Web composer lists the session's own commands

**Branch**: `fix/2351_web-client-typing-in-the-composer-lists-a-fixed` | **Date**: 2026-12-11 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2351-composer-session-commands/spec.md`

## Summary

The daemon already builds each session's command list from its event history
(`CommandList::from_history`, #943); the web client never receives it. The orchestrator, which
already reads that history to serve the transcript, computes the same list and sends it to the web
client: as `commands` on `transcript_opened` (only when the list is the session's own) and as a new
`transcript_commands` push from the transcript relay whenever a later `Init` or `CommandsReported`
changes it (R1, R2). A small `CommandTracker` in core holds the latest `Init` and `CommandsReported`
per open transcript and reuses `from_history`, so history replay on reopen and live updates give the
daemon's own answer (R4). The terminal-only reason travels as an identity (`config` … `logout`,
`cli`), which needs core's `Command.terminal_only` to keep the identity instead of English text (R3).
The web composer keeps the list in its transcript state (R5), builds its menu rows from it (no `app`
rows, grouped by kind, alphabetical) or from today's fixed list when there is none (R6), and shows
kind, description and the localized reason in a scrolling palette (R7). No daemon wire change, no
storage. Details: [research.md](research.md), [data-model.md](data-model.md),
[contracts/commands-ws.md](contracts/commands-ws.md), [quickstart.md](quickstart.md).

## Technical Context

**Language/Version**: Rust stable (workspace toolchain); TypeScript (client, `packages/protocol`)

**Primary Dependencies**: existing only: `serde`, `schemars` (client API schema), React Native Web +
`react-native-paper`, Jest, Playwright. No new crate or npm package.

**Storage**: none. The list lives in the relay and the client's transcript state for one open.

**Testing**: core unit tests (`client_api::commands` NEW, `structured::commands`), `client_api_schema`
and `client_api_vectors`; orchestrator integration `crates/micold-daemon/tests/orchestrator/ws_structured.rs`
against the stand-in CLI of `tests/support/structured.rs`; client Jest (`apps/client/tests/transcript/`
`stream.test.ts`, `commands.test.ts`, `commandPalette.test.tsx`); Playwright mock suite
(`apps/client/e2e/composer.spec.ts`) on Chromium, Firefox, WebKit; stack e2e
(`apps/client/e2e/stack/structured.spec.ts`) through the real orchestrator and daemon with the
recorded-output fake CLI.

**Target Platform**: Linux daemon and orchestrator; web client on Chromium, Firefox, WebKit.

**Project Type**: web service (orchestrator + daemon, Rust) with a web client (TypeScript).

**Performance Goals**: a new report reaches an open menu ≤ 2 s (SC-003): one relay hop, no polling.

**Constraints**: the client API types are generated from Rust (`scripts/api-types.sh`); the schema
test fails while they are stale. Old orchestrator ↔ new client and new orchestrator ↔ old client must
keep working (contract *Compatibility*).

**Scale/Scope**: lists of tens of entries (the recorded session reports 70); one new field, one new
push, one core module, four client files, i18n, user guide.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.* Re-checked after Phase 1:
unchanged.

| Principle | Status | How |
|---|---|---|
| **I. Test-First** | PASS | Each layer starts with a failing test: `TerminalMark`/`TerminalReason` mapping and `CommandTracker` (equal to `from_history` for every batch split) in core; `ws_structured.rs` for the open, the push and isolation; Jest for the reducer, rows, sorting, narrowing, refusal and palette; Playwright mock on three engines; the stack e2e picks a reported skill through the real orchestrator and daemon (the CLI is the existing fake that replays recorded Claude Code output; the daemon and orchestrator are real). Real path per milestone: M1 `ws_structured.rs` over `/api/ws` (real orchestrator and daemon; the client is unchanged in M1), M2 and M3 the stack e2e. The stand-in CLIs replay recorded Claude Code output; the feature consumes only the `Init` and `CommandsReported` events derived from it, tested against the real recording (`command-initialize`), so the stand-in hides nothing this feature depends on. |
| **II. Multi-Session** | PASS | The tracker lives in one transcript's relay and the list in that transcript's client state; nothing is shared across sessions. `ws_structured.rs` opens two sessions with different lists on one socket and checks neither sees the other's (FR-011, SC-005); integration test, as the isolation gate requires. |
| **III. Worktree Integration** | PASS | No file, VCS or location operation. The list differs per worktree because each session's CLI reports its own skills; nothing here reads a worktree. |
| **IV. Local-First Storage** | PASS | Nothing stored; no network service. Local mode is unchanged: the orchestrator ↔ daemon link already carries the events. |
| **V. TS + RN Client, Rust Core** | PASS | `SessionCommand`, `TerminalReason` are Rust types with `JsonSchema`; the TS types are generated. The reason is an enum, not text, so every user-visible string is the client's i18n (`commands.why.*`, `commands.kind.*`, en + pl). `TerminalMark` makes "terminal-only without a known reason" unrepresentable. |
| **VI. Linux Daemons, Web Reach** | PASS | No browser-specific code: keyboard selection, scrolling and IME handling reuse today's composer paths; the scroll-into-view helper already handles the three engines. The mock Playwright suite runs the scenarios on Chromium, Firefox and WebKit (FR-013). |
| **VII. Documentation** | PASS | `docs/user-guide/web-client.md` *Slash commands* is rewritten (session list, kinds, fallback, terminal-only reasons) in the client milestone. |
| **VIII. Reusable UI Components** | PASS | `CommandPalette` stays the one palette, extended with typed optional row fields; the scroll-into-view logic private to `components/PickerRow.tsx` is extracted to a shared `components/keepVisible.ts` hook used by both, not copied. |

## Requirement map

| FR | Where |
|---|---|
| FR-001 | R1, R2; `client_api::commands::session_commands` (absent for fallback); `TranscriptOpened.commands` |
| FR-002 | R4; `CommandTracker::observe` in `directory.rs` (open) and `transcript::Relay` (push) |
| FR-003 | R2, R3; `SessionCommand` fields, `TerminalReason` |
| FR-004 | R6; `menuCommands` drops `app` |
| FR-005 | R2, R6; absent `commands` → `FALLBACK_COMMANDS` |
| FR-006 | R7; `CommandPalette` kind label, description, `commands.why.<reason>`; i18n keys |
| FR-007 | R6; `narrow(rows, query)` |
| FR-008 | R6; `menuCommands` sort |
| FR-009 | unchanged `Composer` pick/send, now over the session rows |
| FR-010 | R6; `terminalOnlyOf(rows, draft)`; daemon refusal unchanged |
| FR-011 | R5; per-open relay and client state |
| FR-012 | contract *Compatibility* |
| FR-013 | R8; Playwright mock suite on three engines |

## Design

### Core (`crates/micold-core`)

- `structured/commands/terminal_only.rs`: `TerminalMark { Documented(&'static TerminalOnly), Cli }`,
  `why()`. `structured/commands/mod.rs`: `Command.terminal_only: Option<TerminalMark>`; `completed()`
  sets the identity; `classify_draft` unchanged (`is_some`).
- `client_api/commands.rs` (NEW, `pub mod commands` in `client_api/mod.rs`): `SessionCommand`,
  `CommandKindName`, `TerminalReason`, `session_commands`, `CommandTracker` (data-model).
- `client_api/messages.rs`: `TranscriptOpened.commands`/`commands_seq`, `ServerBody::TranscriptCommands`
  (with `seq`).
- Regenerate `packages/protocol/schema/client-api.schema.json`, `src/generated/client-api.ts` and the
  vectors with `scripts/api-types.sh`.

### Orchestrator (`crates/micold-daemon/src/orchestrator`)

- `directory.rs` (transcript open, ~l. 1645): build the tracker, observe the history, put the result
  in `TranscriptOpened.commands`, move the tracker into the `Relay`.
- `transcript.rs`: `Relay.commands: CommandTracker`; for each batch send `transcript_entries` (when
  non-empty) then `transcript_commands` (when `observe` returns a list), each through the existing
  `send_timeout` path; a full socket still ends in `transcript_reset`.

### Client (`packages/protocol`, `apps/client`)

- `packages/protocol/src/api.ts`: `SessionCommand` export; `TranscriptEvent` `opened.commands?`, new
  `commands` event. `real/RealOrchestratorApi.ts`: map `transcript_opened.commands` and
  `transcript_commands` (raw filter as `transcript_entries`). `mock/`: fixture list on the structured
  mock session and a control to push a new one (R8).
- `features/transcript/stream.ts`: `commands`, `earlyCommands`, ordered by `seq`; `reopenTranscript`
  clears `earlyCommands` (R5).
- `features/transcript/commands.ts`: `menuCommands`, `narrow(rows, …)`, `terminalOnlyOf(rows, …)`,
  `SlashCommand.kind/description`; the header comment drops "the only list".
- `features/transcript/CommandPalette.tsx`: kind label, description, unique keys, bounded height with
  scrolling, highlighted row kept visible via `components/keepVisible.ts` (extracted from
  `PickerRow.tsx`).
- `features/transcript/Composer.tsx`: `commands` prop; rows from `menuCommands`; highlight held by
  `kind:name`, back to row 0 when gone. `TranscriptView.tsx` passes `state.commands`.
- `i18n/en.json`, `pl.json`: `commands.why.cli`, `commands.kind.skill|custom|builtIn`.
- `docs/user-guide/web-client.md`: *Slash commands*.

## Test strategy

| Requirement | Layer | Test |
|---|---|---|
| FR-003, R3 | core unit | `TerminalMark` set by name, alias, CLI list; documented wins; every `TERMINAL_ONLY` → its `TerminalReason` |
| FR-001, FR-005 | core unit | `session_commands(fallback()) == None`; session list → all entries incl. `app`, aliases, hints |
| FR-002, R4 | core unit | `CommandTracker`: init only, report only, both; dedupe; later report replaces; equals `from_history(whole)` for every split of `command-initialize.jsonl` |
| Wire | core | `client_api_schema`, `client_api_vectors` (opened with/without `commands` + `commands_seq`, `transcript_commands` with `seq` and `raw`) |
| FR-001, FR-002, FR-011, SC-005 | orchestrator integration | `ws_structured.rs` with the stand-in of `tests/support/structured.rs`: a first spawn without the `initialize` directive gives the `init` names as the list (open carries it); a relaunch with `initialize` reports the recorded list and pushes `transcript_commands` with a higher `seq`; a further relaunch with `initialize` (same list) pushes nothing; two sessions with different lists stay apart; a session with no report has no `commands` |
| FR-004, FR-005, FR-007, FR-008, FR-010 | client unit | `commands.test.ts`: fallback unchanged; `app` dropped; order; prefix/alias/case; terminal-only by alias and `cli` |
| FR-002, US3-3, R4, R5 | client unit | `stream.test.ts`: opened with/without list; early push newer/older than the open's list; late push from a closed relay (lower `seq`) ignored; reset keeps; reopen clears early; raw filter (in `RealOrchestratorApi` tests) |
| FR-006, FR-009, edge cases | client unit | `commandPalette.test.tsx`: kind label, description, localized reason (en, pl), clash shows two rows, pick inserts `/<name> `, list change moves highlight |
| FR-013, US1–US3 | Playwright mock, three engines | `composer.spec.ts`: session list, narrowing, pick, terminal-only refusal, long list scrolls with keyboard, pushed list replaces |
| SC-004, constitution I | stack e2e | `e2e/stack/structured.spec.ts`: `/gre` lists `greet`; pick, add `hello`, send; the transcript shows `/greet hello` |
| SC-002 | client unit + mock e2e | existing composer tests pass unchanged against the fallback |
| Docs | docs gate | user guide updated; `check-user-guide-updated.sh` |
| Visual | quickstart §B | manual pass on the local stack |

## Milestones (for tasks)

- **M1 — wire**: core (`TerminalMark`, `client_api::commands`, messages, regenerated schema/TS),
  orchestrator open + relay, integration tests. The client ignores the new data (compatible).
- **M2 — web menu**: protocol mapping of `transcript_opened.commands`, mock list, reducer, rows,
  palette (with `keepVisible` extraction), composer, i18n, user guide, Jest, Playwright mock and stack
  e2e (US1, US2).
- **M3 — live list**: `transcript_commands` mapping, mock push control, `seq` ordering and early
  pushes in the reducer, highlight across a row change, Playwright US3 scenarios, user-guide addition
  (US3). Split from M2 by the tasks unit (one milestone per story).

## Project Structure

### Documentation (this feature)

```text
specs/2351-composer-session-commands/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/commands-ws.md
├── checklists/
└── tasks.md             # next unit
```

### Source Code (repository root)

```text
crates/micold-core/src/structured/commands/{mod.rs,terminal_only.rs}
crates/micold-core/src/client_api/{mod.rs,messages.rs,commands.rs (NEW)}
crates/micold-core/tests/{structured_commands.rs,client_api_schema.rs,client_api_vectors.rs}
crates/micold-daemon/src/orchestrator/{directory.rs,transcript.rs}
crates/micold-daemon/tests/orchestrator/ws_structured.rs
packages/protocol/schema/client-api.schema.json
packages/protocol/src/{api.ts,generated/client-api.ts,real/RealOrchestratorApi.ts,mock/}
apps/client/src/components/{PickerRow.tsx,keepVisible.ts (NEW)}
apps/client/src/features/transcript/{commands.ts,CommandPalette.tsx,Composer.tsx,stream.ts,TranscriptView.tsx}
apps/client/src/i18n/{en.json,pl.json}
apps/client/tests/transcript/{commands.test.ts,commandPalette.test.tsx,stream.test.ts}
apps/client/e2e/{composer.spec.ts,stack/structured.spec.ts}
docs/user-guide/web-client.md
```

**Structure Decision**: the existing monorepo layout; one new core module and one new shared client
hook, no new crate or package.

## Complexity Tracking

None: no principle is violated.
