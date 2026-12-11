---

description: "Tasks: web composer lists the session's own commands (#2351)"
---

# Tasks: Web composer lists the session's own commands

**Input**: Design documents from `specs/2351-composer-session-commands/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/commands-ws.md](contracts/commands-ws.md),
[quickstart.md](quickstart.md)

**Tests**: Constitution I (Test-First) makes test tasks mandatory. In every phase the test tasks come
first and must fail for the right reason before the implementation tasks after them start.

**Documentation**: Constitution VII. The user guide (`docs/user-guide/web-client.md`, *Slash
commands*) is updated in the milestone that changes what the owner sees (T035, T048).

**Platform**: Constitution VI. Menu behaviour is checked on Chromium, Firefox and WebKit by the
Playwright mock suite (FR-013); WebKit stands in for Safari, as in the rest of the suite.

**Real path** (Constitution I): each milestone has a test through the real orchestrator and daemon.
M1: `ws_structured.rs` over `/api/ws` (the client is unchanged in M1, so `/api/ws` is the delivered
interface). M2 and M3: the stack e2e (`apps/client/e2e/stack/structured.spec.ts`). The CLI in both is
a stand-in that replays recorded Claude Code output; this feature only consumes the `Init` and
`CommandsReported` events the daemon derives from that output, and those are tested against the
real recording (`command-initialize`, T004).

**Organization**: the wire (core + orchestrator) is foundational: every story reads the list it
carries. The client work is grouped by user story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1, US2, US3 from spec.md
- New test code goes into existing test files or inline `#[cfg(test)]` modules:
  `crates/micold-core/tests/every_test_file_is_wired.rs` fails on an unwired new test file.
- Before changing a Rust signature, list its uses with the `LSP` tool (`findReferences`).

---

## Phase 1: Setup

No setup: no new crate, package or dependency (plan *Technical Context*).

---

## Phase 2: Foundational — the list on the wire (core + orchestrator)

**Purpose**: the orchestrator sends each open transcript its session's command list
(`transcript_opened.commands`, `transcript_commands`). The web client ignores the new data until
Phase 3 (contract *Compatibility*). Blocks every user story.

### Tests (write first, see them fail)

- [X] T001 [P] Failing tests for `TerminalMark` in `crates/micold-core/tests/structured_commands.rs`:
  a command matched by name or by alias against `TERMINAL_ONLY` gets
  `Some(TerminalMark::Documented(entry))`; a command named in `terminal_slash_commands` (and not in
  `TERMINAL_ONLY`) gets `Some(TerminalMark::Cli)`; a command that is both gets `Documented`
  (documented wins, today's order in `completed()`); `why()` returns the entry's `why` for
  `Documented` and `CLI_MARKED_WHY` for `Cli` (today's text, unchanged); `classify_draft` results are
  unchanged (research R3).
- [X] T002 [P] Create `crates/micold-core/src/client_api/commands.rs` with stub items (`todo!()`
  bodies, `CommandTracker::observe` included) and declare `pub mod commands;` in `crates/micold-core/src/client_api/mod.rs`, so the
  tests compile and fail on their assertions; then failing unit tests in its `#[cfg(test)]` module: `TerminalReason::from(TerminalMark)` maps every
  `TERMINAL_ONLY` entry to the variant named like it and none of them to `Cli`, and `Cli` → `Cli`;
  `SessionCommand` from a `Command` copies `name`, `kind` (`skill`, `custom`, `built_in`, `app`,
  snake_case), `description`, `argument_hint`, `aliases`, `terminal_only`, and serializes without
  `description`/`argument_hint`/`terminal_only` when `None` and without `aliases` when empty;
  `session_commands(&CommandList::fallback())` is `None`; a session list gives `Some` with every
  command in list order, `app` commands, aliases and hints included (FR-001, FR-003, FR-005).
- [X] T003 Failing unit tests for `CommandTracker` in the same module of
  `crates/micold-core/src/client_api/commands.rs`: init only → the `Init` names; report only → the
  report; both → `from_history` of the two; returned `seq` is the higher `seq` of the held `Init` and
  `CommandsReported`; a batch with neither event → `None`; the same list again → `None` (dedupe); a
  later report with another list → `Some(new)`; a fallback result → `None` (data-model *CommandTracker*).
- [X] T004 Failing split test in `crates/micold-core/tests/command_palette.rs` (it already loads
  the `command-initialize` fixture with `lines_of`/`events_of`): for every split point of the
  fixture's events into two batches (and the one-batch case), feeding the batches to one
  `CommandTracker` ends with the list `session_commands(&CommandList::from_history(whole))` (FR-002,
  research R4).
- [X] T005 [P] Failing wire tests in a `#[cfg(test)]` module of
  `crates/micold-core/src/client_api/messages.rs`: `transcript_opened` without a list has neither
  `commands` nor `commands_seq`; with one it has both; the contract's `transcript_opened` example and
  `{"type":"transcript_commands","session":"s9","seq":40,"commands":[{"name":"new-skill","kind":"skill"}]}`
  deserialize and serialize back equal; `raw` is omitted when false and present when true
  (contracts/commands-ws.md). Extend
  `crates/micold-core/tests/client_api_schema.rs` `the_schema_names_both_frame_types_and_the_feed_types`
  (or a new `#[test]` in that file) to require `SessionCommand`, `TerminalReason` and the
  `transcript_commands` tag in the schema.
- [X] T006 Failing orchestrator integration tests (open) in
  `crates/micold-daemon/tests/orchestrator/ws_structured.rs`, driving the stand-in CLI of
  `crates/micold-daemon/tests/support/structured.rs`: a first spawn without the `initialize`
  directive → `transcript_opened.commands` holds the `init` names (no descriptions) with
  `commands_seq`; a session that has reported nothing → `transcript_opened` without `commands`
  (FR-001, FR-005). Add a stand-in directive only if the existing ones cannot produce these.
- [X] T007 Failing orchestrator integration tests (push) in the same file: a relaunch with
  `initialize` → a `transcript_commands` push with the recorded list and a `seq` above the open's
  `commands_seq`; a further relaunch with `initialize` and the same list → no `transcript_commands`;
  the push carries the open's `raw` (omitted when false) (FR-002).
- [X] T008 Failing orchestrator integration test (isolation) in the same file: two sessions with
  different lists on one socket → each open and push carries only its own session's entries
  (FR-011, SC-005, Constitution II).

### Implementation

- [X] T009 Add `TerminalMark { Documented(&'static TerminalOnly), Cli }` with `why()` in
  `crates/micold-core/src/structured/commands/terminal_only.rs`; change `Command.terminal_only` from
  `Option<&'static str>` to `Option<TerminalMark>` in `crates/micold-core/src/structured/commands/mod.rs`,
  set it in `completed()` (documented first, then `Cli`), keep `classify_draft` on `is_some()`, and
  move every reader of the old text to `.why()` (LSP `findReferences` first). T001 passes.
- [X] T010 Add `SessionCommand`, `CommandKindName`, `TerminalReason` (serde snake_case + `JsonSchema`)
  and `session_commands(&CommandList) -> Option<Vec<SessionCommand>>` (`None` when
  `list.source() == ListSource::Fallback`) in `crates/micold-core/src/client_api/commands.rs`;
  replacing T002's stubs. T002 passes.
- [X] T011 Add `CommandTracker { init, reported, sent }` with
  `observe(&mut self, events: &[SequencedEvent]) -> Option<(u64, Vec<SessionCommand>)>` to
  `crates/micold-core/src/client_api/commands.rs`, built on `CommandList::from_history(&[init, reported])`
  (no second rule). replacing T002's stub. T003 and T004 pass.
- [X] T012 In `crates/micold-core/src/client_api/messages.rs` add to `TranscriptOpened`
  `commands: Option<Vec<SessionCommand>>` and `commands_seq: Option<u64>` (both
  `serde(default, skip_serializing_if = "Option::is_none")`, set together) and the variant
  `ServerBody::TranscriptCommands { session: String, seq: u64, commands: Vec<SessionCommand>, raw: bool }`
  (tag `transcript_commands`, `raw` skipped when false); fill the new fields with `None` at every
  existing `TranscriptOpened` construction until T014. T005's serde tests pass.
- [X] T013 Regenerate `packages/protocol/schema/client-api.schema.json` and
  `packages/protocol/src/generated/client-api.ts` with `scripts/api-types.sh`; T005's schema tests
  pass and the protocol package still type-checks (`pnpm --filter @micold/protocol typecheck` or the
  package's existing check).
- [X] T014 In `crates/micold-daemon/src/orchestrator/directory.rs` (`transcript`, where it builds `ServerBody::TranscriptOpened`) build a
  `CommandTracker`, `observe` the opening history, put the result into
  `TranscriptOpened.commands`/`commands_seq`, and move the tracker into the `transcript::Relay`.
- [X] T015 In `crates/micold-daemon/src/orchestrator/transcript.rs` give `Relay` a
  `commands: CommandTracker`; for each `StructuredEvents` batch send `transcript_entries` (when
  non-empty) and then `transcript_commands` with the open's `raw` (when `observe` returns a list),
  each through the existing `send_timeout` path, so a full socket still ends in `transcript_reset`.
  T006, T007 and T008 pass.
- [X] T016 [P] Compatibility test in `packages/protocol/tests/real/transcript.test.ts`: the current
  `RealOrchestratorApi` given a `transcript_opened` with `commands` and an unsolicited
  `transcript_commands` emits the same events as without them and throws nothing (contract
  *Compatibility*, new orchestrator ↔ old client).

**Checkpoint**: the orchestrator sends each open its session's list; the web menu is unchanged.

---

## Phase 3: User Story 1 — Pick a session skill from the `/` menu (Priority: P1) 🎯 MVP

**Goal**: typing `/` lists the session's own commands and skills (kind, description, localized
terminal-only reason), narrowed by prefix, grouped and sorted; picking one inserts `/<name> `.

**Independent Test**: open the mock structured session (its list has `speckit-autopilot`,
`orchestrator-bot`, a `review` skill and a `review` custom command, `doctor` marked `cli`, `config`,
`model`), type `/` then `/spe`, pick `speckit-autopilot`, send `/speckit-autopilot #2351`.

### Tests (write first, see them fail)

- [X] T017 [P] [US1] Failing tests in `packages/protocol/tests/real/transcript.test.ts`:
  `transcript_opened.commands`/`commands_seq` map to the `opened` event's `commands`/`commandsSeq`;
  without them both are `undefined` (replaces T016's "ignored" expectation for `opened`).
- [X] T018 [P] [US1] Failing test in `packages/protocol/tests/mock.test.ts`: opening the mock's
  structured fixture session yields `opened.commands` with skills `speckit-autopilot` and
  `orchestrator-bot` (with descriptions), a `review` skill and a `review` custom command, `doctor`
  with `terminal_only: "cli"`, `config` with alias `settings` and `terminal_only: "config"`, and an
  `app` command `model`, plus a `commandsSeq`.
- [X] T019 [P] [US1] Failing tests in `apps/client/tests/transcript/commands.test.ts`:
  `menuCommands(list)` drops `app` (FR-004); orders skills, then custom, then built_in, alphabetical
  within each (FR-008); maps `terminal_only` to `commands.why.<reason>` including `commands.why.cli`;
  keeps both `review` rows with their kinds; `narrow(rows, q)` keeps rows whose name or an alias
  starts with `q` ignoring case, in `rows` order (FR-007); `terminalOnlyOf(rows, draft)` finds a
  terminal-only row by name, by alias and for a `cli`-marked command (FR-010); `menuCommands(null)`
  returns `FALLBACK_COMMANDS` unchanged, in order, with no `kind` or `description` (US2-1, SC-002),
  and every existing fixed-list case of `narrow` and `terminalOnlyOf` is kept, now over those rows.
- [X] T020 [P] [US1] Failing tests in `apps/client/tests/transcript/stream.test.ts`: `opened` with
  `commands`/`commandsSeq` sets `state.commands` to `{ seq, list }`; `opened` without them sets
  `null`; `reset` and `disconnected` keep `state.commands`.
- [X] T021 [P] [US1] Failing tests in `apps/client/tests/transcript/commandPalette.test.tsx`: a session
  row shows `/name`, its kind label (`commands.kind.skill|custom|builtIn`) and its description; a row
  without a description shows the name only; a terminal-only row keeps today's marking and shows the
  reason in English and in Polish, including `commands.why.cli`; the `review` clash renders two rows
  (unique keys, no React key warning); picking a row makes the draft `/<name> ` and closes the menu
  (FR-009); fixed-list rows render exactly as today.
- [ ] T022 [P] [US1] Failing Playwright scenarios in `apps/client/e2e/composer.spec.ts` (Chromium,
  Firefox, WebKit) on the mock structured session: `/` lists `speckit-autopilot` and
  `orchestrator-bot` with descriptions and no `model` row (US1-1, FR-004); `/spe` narrows to
  `speckit-autopilot` (US1-2); **Enter** gives the draft `/speckit-autopilot ` (US1-3); sending
  `/speckit-autopilot #2351` sends that text unchanged (US1-4); `/doc` shows `doctor` with the generic
  reason and **Enter** on `/doctor` is refused with it (US1-5, FR-010); `/rev` shows two `review` rows
  with their kinds (US1-6); `/zzz` shows an empty menu and the draft can still be sent as typed (edge
  case *No match*). IME composition is covered by the existing composer scenarios, unchanged.
- [ ] T023 [US1] Failing Playwright scenario in `apps/client/e2e/composer.spec.ts` (three engines):
  with a list of dozens of rows, **ArrowDown** to the last row keeps it visible in the scrolled menu
  (edge case *Long lists*).
- [ ] T024 [P] [US1] Failing stack e2e in `apps/client/e2e/stack/structured.spec.ts` (real orchestrator
  and daemon, recorded-output fake CLI): `/gre` lists `greet`; pick it, type `hello`, send; the
  transcript shows `/greet hello` (SC-004, Constitution I).

### Implementation

- [X] T025 [US1] In `packages/protocol/src/api.ts` re-export `SessionCommand` from
  `packages/protocol/src/generated/client-api.ts` (not hand-written, Constitution V) and add
  `commands?: SessionCommand[]` and `commandsSeq?: number` to the `opened` `TranscriptEvent`; map
  them in `packages/protocol/src/real/RealOrchestratorApi.ts`. T017 passes.
- [X] T026 [US1] Give the structured fixture session in `packages/protocol/src/mock/fixture.ts` the
  T018 list (plus enough extra skills for the *Long lists* scenario, or a second fixture session for
  it) and return it on `opened` from `packages/protocol/src/mock/index.ts`. T018 passes.
- [X] T027 [US1] In `apps/client/src/features/transcript/stream.ts` add
  `commands: { seq: number; list: SessionCommand[] } | null` to `TranscriptState` (initial `null`);
  `opened` sets it from `commandsSeq`/`commands` or `null`; `reset`/`disconnected` keep it. T020 passes.
- [X] T028 [US1] In `apps/client/src/features/transcript/commands.ts` add optional
  `kind?: "skill" | "custom" | "built_in"` and `description?: string` to `SlashCommand`, add
  `menuCommands(list: SessionCommand[] | null)` (`null` → `FALLBACK_COMMANDS` unchanged), and change
  `narrow` and `terminalOnlyOf` to take the rows instead of reading `FALLBACK_COMMANDS`; drop "the only
  list" from the header comment. T019 passes.
- [X] T029 [P] [US1] Extract the scroll-into-view logic private to
  `apps/client/src/components/PickerRow.tsx` (`isScrollList` and its caller) into a shared hook in
  `apps/client/src/components/keepVisible.ts`, and make `PickerRow.tsx` use it; its existing tests pass
  unchanged (Constitution VIII, no copy).
- [X] T030 [P] [US1] Add `commands.why.cli`, `commands.kind.skill`, `commands.kind.custom` and
  `commands.kind.builtIn` to `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json`.
- [X] T031 [US1] In `apps/client/src/features/transcript/CommandPalette.tsx` show the kind label and
  description per row, key rows `${kind ?? "fixed"}:${name}`, bound the list height with scrolling,
  and keep the highlighted row visible with `keepVisible`. T021 passes.
- [X] T032 [US1] In `apps/client/src/features/transcript/Composer.tsx` add the optional prop
  `commands?: SessionCommand[] | null`, build rows with `menuCommands`, use `narrow`/`terminalOnlyOf`
  over those rows for the menu, pick and send refusal, and hold the highlight as `kind:name` (row 0
  when absent); pass `state.commands?.list ?? null` from
  `apps/client/src/features/transcript/TranscriptView.tsx`.
- [ ] T033 [US1] Make T022 and T023 pass on all three engines (`pnpm --filter @micold/client e2e -- composer`).
- [ ] T034 [US1] Make T024 pass (`pnpm --filter @micold/client e2e:stack -- structured`).
- [X] T035 [US1] Rewrite *Slash commands* in `docs/user-guide/web-client.md`: the menu lists the
  session's own commands and skills with kind and description, skills first then custom then
  built-in, app commands (`model`, `effort`, `shortcuts`) left out, terminal-only rows and their
  reasons (including commands Claude Code itself marks), and the fixed list before a session has
  reported one.

**Checkpoint**: US1 works against the mock and the real stack.

---

## Phase 4: User Story 2 — Fall back to the fixed list (Priority: P1)

**Goal**: with no list (none reported, or an older orchestrator) the menu is today's fixed list.

**Independent Test**: open a session with no reported list and type `/`: today's rows in today's
order.

- [ ] T036 [US2] Regression Playwright scenario (written before T032; passes today and must keep
  passing through it; US2's unit cases are in T019) in `apps/client/e2e/composer.spec.ts` (three engines): a mock
  session without `commands` (as an older orchestrator sends) shows exactly today's fixed rows and
  refuses `/config` as today (US2-1, US2-3, FR-012); the composer scenarios that existed before this
  feature pass unchanged.

**Checkpoint**: US1 and US2 both work; nothing that worked before regressed.

---

## Phase 5: User Story 3 — The list follows the session (Priority: P2)

**Goal**: a new report reaches the open menu (≤ 2 s, SC-003); lists stay per session; a reopen shows
the latest list; out-of-order pushes are ordered by `seq`.

**Independent Test**: in the mock, push a new list for one session while its menu is open: the menu
changes, the other session's does not; reload: the latest list shows.

### Tests (write first, see them fail)

- [ ] T037 [P] [US3] Failing tests in `packages/protocol/tests/real/transcript.test.ts`:
  `transcript_commands` maps to `{ type: "commands", seq, commands }` for the open's session; a push
  for another session or whose `raw` is not the current open's is dropped, exactly as
  `transcript_entries` (replaces T016's "ignored" expectation for the push).
- [ ] T038 [P] [US3] Failing tests in `packages/protocol/tests/mock.test.ts`: a new mock control
  (e.g. `control.reportCommands(session, list)`) emits a `commands` event with a higher `seq` to that
  session's open transcript only.
- [ ] T039 [P] [US3] Failing tests in `apps/client/tests/transcript/stream.test.ts` (research R5): a
  push after `opened` with a higher `seq` replaces the list, a lower or equal one is ignored (a late
  push from a closed relay); a push before `opened` is held in `earlyCommands` (newest by `seq`);
  `opened` takes its own list, then the early one if its `seq` is higher, and clears `earlyCommands`;
  `opened` always replaces the held list even with a lower `seq` (daemon restart); `reopenTranscript`
  clears `earlyCommands`; `reset`/`disconnected` keep `commands`.
- [ ] T040 [P] [US3] Failing test in `apps/client/tests/transcript/commandPalette.test.tsx` (or the
  composer test beside it): the rows change while the menu is open; the highlight stays on the same
  `kind:name` when it is still there and moves to row 0 when it is gone (edge case *List changes while
  the menu is open*).
- [ ] T041 [P] [US3] Failing Playwright scenarios in `apps/client/e2e/composer.spec.ts` (three
  engines): two mock sessions with `a-skill` and `b-skill` each list only their own (US3-1, SC-005);
  `control.reportCommands` with `new-skill` and without `old-skill` changes the open menu without a
  reload, asserted with an explicit 2000 ms timeout (US3-2, US2-2, SC-003); a session that showed the fixed list shows the pushed list (US2-2);
  after a page reload the menu shows the session's latest list, not the fixed list (US3-3).

- [ ] T042 [P] [US3] Failing stack e2e in `apps/client/e2e/stack/structured.spec.ts` (real orchestrator
  and daemon): after `/gre` lists `greet`, reload the page and reopen the session; `/gre` still lists
  `greet`, not the fixed list (US3-3: the list is rebuilt from the daemon's history on reopen). The
  push path through the real orchestrator and daemon is T007 (the fake CLI always reports the same
  recorded list).

### Implementation

- [ ] T043 [US3] Add `{ type: "commands"; seq: number; commands: SessionCommand[] }` to
  `TranscriptEvent` in `packages/protocol/src/api.ts` and map `transcript_commands` in
  `packages/protocol/src/real/RealOrchestratorApi.ts` with the `transcript_entries` session and `raw`
  filter. T037 passes.
- [ ] T044 [US3] Add the push control to `packages/protocol/src/mock/index.ts` (declared on
  `MockControl`), with a `seq` above the session's current list. T038 passes.
- [ ] T045 [US3] In `apps/client/src/features/transcript/stream.ts` add `earlyCommands`, apply
  `commands` events by `seq`, let `opened` take the higher of its own and the early list, and clear
  `earlyCommands` in `reopenTranscript`. T039 passes.
- [ ] T046 [US3] Make T040 pass in `apps/client/src/features/transcript/Composer.tsx` (highlight by
  `kind:name` across a row change).
- [ ] T047 [US3] Make T041 pass on all three engines and T042 pass on the stack.
- [ ] T048 [US3] Add to *Slash commands* in `docs/user-guide/web-client.md`: each session has its own
  list; it updates when the session's Claude Code starts again with other skills (a restart, not
  `/reload-skills`, research R4 *Limit*), without a page reload.

**Checkpoint**: all three stories work.

---

## Phase 6: Polish & Cross-Cutting Concerns

- [ ] T049 Run quickstart §B on the local stack (`mise run local-stack`) and record the result in
  `specs/2351-composer-session-commands/quickstart.md`.
- [ ] T050 Run `mise run duplication` and record the result in the close PR; a budget overrun the
  feature caused becomes a new milestone appended to *Milestones* below, not a close-PR change.

---

## Dependencies & Execution Order

- **Phase 2 (wire)** blocks every story: the client reads what T012–T015 send.
- **US1 (Phase 3)** depends on Phase 2. **US2 (Phase 4)** is a regression guard on T028 and T032 (the rows
  and the composer prop) and runs with US1 in one milestone. **US3 (Phase 5)** depends on US1's state, rows
  and palette.
- Within each phase: tests → implementation; in Phase 2, core (T009–T013) before the orchestrator
  (T014–T015); T025 → T026; T027, T028, T029, T030 → T031 → T032 → T033, T034; T036 is written before T032.
- **Polish** after all stories.

### Parallel opportunities

- Phase 2: T001, T002, T005 together (different files); T003 and T004 after T002 (they use its stubs); T006–T008 and T016 beside them.
- Phase 3: T017–T022 and T024 together (T023 after T022, same file); then T029 and T030 beside T025–T028.
- Phase 5: T037–T042 together (T041 and T036 share `composer.spec.ts`: not at once).

```text
# Phase 3 tests, in parallel:
T017 packages/protocol/tests/real/transcript.test.ts
T018 packages/protocol/tests/mock.test.ts
T019 apps/client/tests/transcript/commands.test.ts
T020 apps/client/tests/transcript/stream.test.ts
T021 apps/client/tests/transcript/commandPalette.test.tsx
T022 apps/client/e2e/composer.spec.ts
T024 apps/client/e2e/stack/structured.spec.ts
```

## Implementation Strategy

- **MVP**: Phase 2 then US1 + US2: the menu lists the session's list when the transcript opens, and
  today's fixed list otherwise.
- **Increment**: US3 adds live updates, ordering by `seq` and the reopen path.
- Each milestone below merges green on its own.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Session command list on the transcript wire

- **Tasks**: T001–T016
- **Deliverable**: an `/api/ws` client opening a structured session's transcript receives the
  session's own command list in `transcript_opened.commands`, and a `transcript_commands` push when a
  relaunch reports a different list; the web menu is unchanged.
- **Satisfies**: FR-001, FR-002, FR-003, FR-011, FR-012 (new orchestrator ↔ old client); SC-005 at
  the API
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_structured`;
  `mise run test-core`
- **Depends on**: —
- **Tier**: full

### M2 — Web `/` menu lists the session's commands 🎯 MVP

- **Tasks**: T017–T036
- **Deliverable**: in the web client, typing `/` in a session's composer lists that session's own
  commands and skills (kind, description, localized terminal-only reason, grouped and sorted,
  prefix-narrowed, pickable), or today's fixed list when the session has none.
- **Satisfies**: US1 acceptance scenarios 1–6; US2 acceptance scenarios 1 and 3; FR-004–FR-010,
  FR-012, FR-013; SC-001, SC-002, SC-004
- **Verify**: `pnpm --filter @micold/client e2e -- composer`;
  `pnpm --filter @micold/client e2e:stack -- structured`; `pnpm --filter @micold/client test -- transcript`
- **Depends on**: M1
- **Tier**: full

### M3 — The menu follows the session's latest list

- **Tasks**: T037–T048
- **Deliverable**: when a session reports a new list, its open web menu shows it without a reload;
  pushes are ordered by `seq`; a reload shows the latest list; sessions never show each other's.
- **Satisfies**: US3 acceptance scenarios 1–3; US2 acceptance scenario 2; FR-002 (client side),
  FR-011; SC-003, SC-005
- **Verify**: `pnpm --filter @micold/client e2e -- composer` (the US3 scenarios);
  `pnpm --filter @micold/client e2e:stack -- structured`; `pnpm --filter @micold/client test -- transcript`
- **Depends on**: M2
- **Tier**: full

Polish (T049–T050) changes no code and is left to the close unit.
