# Tasks: token use of tasks, projects and coordinators

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [mockups/token-use.html](mockups/token-use.html), [quickstart.md](quickstart.md)

**Format**: `[ID] [P?] [Story] Description with paths`, then `Verify:`. `[P]` = other files than its neighbours and no dependency on an unfinished task. A task without a story label serves all stories of its milestone.

**Rules for every task**

- Implemented by Sonnet, one task at a time, in order. Read the named contract section first; it holds the exact rules, tables and worked examples. A task repeats none of them. When the text and a contract differ, the contract holds; when a contract cannot be met, stop and say so.
- Tests first (Constitution I): a test task is committed red, before the task that turns it green. The types and signatures it needs come with it as stubs (`todo!()`), so that the workspace builds. "Red" means that the new tests run and fail at the stub.
- Worked examples of a contract are tests with the same numbers. Nothing is asserted as "about".
- Names, file layout: plan.md *Project Structure*. `core` = `crates/micold-core`, `daemon` = `crates/micold-daemon`, `orch` = `crates/micold-orchestrator`, `client` = `apps/client`, `TU` = `crates/micold-core/src/sessions/token_use`.
- Unit tests stand in the `tests` module of the file they test. A new file in a `tests/` directory is wired in its `main.rs`; `token_use_e2e.rs` in `worker_pods.rs` (T046).
- Search for an existing helper before writing one (CLAUDE.md). No new crate, no new package.
- `cargo test -p micold-core token_use` is meant by "core tests green"; no workspace-wide run.

Three milestones, one pull request each, as in plan.md; see [Milestones](#milestones).

## Phase 1: M1 setup

- [x] T001 Recorded transcripts in `crates/micold-core/tests/fixtures/transcripts/` with a `README.md` (how recorded, CLI 2.1.358): `tools-subagent-resume.jsonl` with `subagents/` beside it, `compact.jsonl`, `fork.jsonl`, `tool-reference.jsonl`. Sources, in this order: `1111*`, `2222*`, `3f95e9dd*` (the fork of `2222*`), `3333*` in `/tmp/s/probe/home/.claude/projects/-tmp-s-probe-work/`; if they are gone, record again with the CLI against a stand-in API (research.md, head and R3). The stand-in API began each recording at `msg_0001`: put `a_`, `c_`, `t_` before the message and request ids of the first, second and fourth, and `c_` before those of the fork too, so that only its copied ids are equal to those of `compact` (`msg_0003`, `msg_0006`). Keep the order of lines and every field that contracts/analysis.md names; drop `api-request*` lines; in every long text (system prompt, tool descriptions and schemas, skill and instruction texts) replace each ASCII letter by `x`, so that the bytes and the share of code characters stay and no text of others is in the repository. Verify: `python3 -I` one-liner in the README prints per file the requests and usage sums; they equal those of the source; no file over 600 KB.
- [x] T002 [P] Types with no behaviour in new `TU/{mod,kinds,owner,record}.rs`, exported from `crates/micold-core/src/sessions/mod.rs`: `Kinds`, `Source`, `PartKind`, `Thing`, `Owner`, `Part`, `Rule` (data-model.md *Types*), `Opener` (analysis.md §5, the one of `Inherited` resolved, so it is not in the type), `UseRecord`, `UseBatch`, `ToolUse`, `Saving`, `Entry`, `EntryKind`, `Incomplete` (contracts/link.md, data-model.md *DayUse*), with serde; also with serde `LaunchNote` and `Excess` (both are in the state file, data-model.md *State of the daemon*), `Step`, `StepBlock`, `StepKind` (§8); without it `Input`, `Context`, `SubagentMeta`, `Output` (analysis.md, head). Test first: `Kinds::total`, `Kinds::weighted` in thousandths with the figures of analysis.md §3 (2,000 written for 1 hour + 2,000 read = 4,200 tokens), a JSON round trip of a full `UseBatch`. Verify: core tests green.

## Phase 2: M1 foundation, analysis in core (analysis.md)

- [x] T003 [P] Failing tests in `TU/split.rs` and `TU/estimate.rs`: `split` (§3: sum exact, ties to the earlier, all weights 0, n = 0), both examples of 1,001 tokens and of 3,000; the estimate of prose, code, a message, an image (§2), with bytes just around the 3% bound; `median_difference` (§8: the example, an even number, a boundary and a step without growth left out, none). Verify: red.
- [x] T004 `TU/split.rs`, `TU/estimate.rs`: the constants of context-scope in one place, with its MIT notice (research.md R4). Verify: T003 green.
- [x] T005 [P] Failing tests in `TU/labels.rs` for §6: each prefix that is skipped, each program with a subcommand, `other command`, web origin, path in the repository, in the home, outside; the cut at 96 and 64 bytes inside a multi-byte character; a credential goes through `crates/micold-core/src/sessions/secret_mask.rs`; no argument of a command ever comes out. Verify: red.
- [x] T006 `TU/labels.rs`. Verify: T005 green.
- [x] T007 Failing tests in `TU/transcript.rs` for §1: grouping by id, the largest `output_tokens` also behind a tool result, the two write kinds, what is skipped, *complete*, each way a context ends, *made at*, copied ids, an unreadable line, an unknown `type`. Verify: red.
- [x] T008 `TU/transcript.rs`: lines to requests and raw records. Verify: T007 green.
- [x] T009 Failing tests in `TU/context.rs` for §2: one test for each row of the owner table; *Skills and agents*, *Servers*, *Files*, *Thing*; startup texts by identity (same text again, another text, late `tools`, a later snapshot); the subagent example; a `tool_reference` of a foreign server (400 for the server, and its use), made by hand. The launch note comes as `Input::Launch`. Verify: red.
- [x] T010 `TU/context.rs`, blocks and owners. `RUNTIME_TEXTS` is a new list in `crates/micold-core/src/coordination/briefing.rs` made of the constants that the messages are built from, not of copies. Verify: T009 green.
- [x] T011 Failing tests in `TU/context.rs` for §3: the whole worked example (three requests), each branch of the pseudo-code, a compaction that drops blocks from the list **and** from `new`, preserved messages, the kinds of a block on a border; the `Step` of each request (§8), whose estimates are those that were fitted; the invariant after every step. Verify: red.
- [x] T012 The fitting in `TU/context.rs`. Verify: T011 green.
- [x] T013 Failing tests in `TU/turns.rs` for §5: each opener; a turn closed in each of the four ways; the excess split, and as a record of its own with its id; **each row of the `at_least` table**; the three examples (*killed*, *late look*, 1,001); *No note* and *Killed* as the start; a request of a background subagent open at a `result`; a first turn that ends before the first look; the *late look* (a request that began and ended between the `result` and the look, with the reading as the start and not); `cacheCreationEphemeral…` missing; the same records again from the noted state. Verify: red.
- [x] T014 `TU/turns.rs` with the state `Excess { start, restart, read_to, given }` (data-model.md); readings come from `Input::Reading` and from a `cost-state` line. Verify: T013 green.
- [x] T015 [P] Failing tests in `TU/outputs.rs` for §4: both examples of the spec (US3.4 and analysis.md: 10,000 carried 20 times), every rule just under and just over its bound, a return and a repeat that are no oversized output, identical reads before and after a compaction, each cause and owner of a rebuild, peak, compaction, *used*, *startup*, failed calls. Verify: red.
- [x] T016 `TU/outputs.rs`: tool uses, savings and entries of a request. Verify: T015 green.
- [x] T017 Failing tests in new `crates/micold-core/tests/token_use_transcripts.rs` (wired in `tests/main.rs`) over T001's four files and the hand-made ones of §7: what §7 asserts for each, `fork` with the ids of `compact` as copied and once alone; `in_order` (head of analysis.md): merged files, a line without a time, a `cost-state` in the middle and at the end, a `Reading` between two lines, a subagent first seen when finished (its meta before its first line, its end behind the last), an end and a resume in one look (`ProcessGone` and `Launch` behind the `cost-state`, no `restart`), the first `Launch` of a fork; for every record the sources sum to `kinds`; the records of a conversation with its excess sum to its reported total; two conversations that differ only in 2,000 tokens of CLAUDE.md differ under *Project harness* by that (US2.5); the property of analysis.md's head (the lines cut at random into `Lines`, their order kept, seeded, no new crate, give equal output). Verify: red.
- [x] T018 `State`, `analyze(state, input) -> Output` and `in_order` in `TU/mod.rs` join T008 to T016 for a conversation and its subagents (analysis.md, head). Verify: T017 green.
- [x] T019 [P] Failing tests in `TU/day.rs`: adding a record to a day (data-model.md *DayUse*, link.md *Storing* 4 and 5), an entry that replaces, folding with exact sums, *not used* names kept last, a part never folded, `cut`; the worst body of data-model.md's table at most 200,000 bytes. Verify: red.
- [x] T020 `TU/day.rs`: `DayUse`, merge, folding, compact JSON with `"v": 1`. Verify: T019 green.
- [x] T021 [P] Failing tests in `TU/part.rs`: the example of link.md, each row of both tables, a time equal to a move's, two failed checks (rounds 1 and 2), the first that fits of several waiting messages. Input is plain data (moves; messages with kind, event type, and times). Verify: red.
- [x] T022 `TU/part.rs`. Verify: T021 green.

## Phase 3: M1 foundation, the daemon collects (plan.md §1, §2)

- [x] T023 [P] Failing test in `crates/micold-core/src/coordination/role_prompt.rs`: the pieces of `render_parts` joined are byte for byte what `render` gives, for both roles, with and without extension and added instructions; each piece has its owner. Verify: red.
- [x] T024 `render_parts`; `render` joins it. Verify: T023 green, `crates/micold-core/tests/role_prompt_contract.rs` unchanged and green.
- [x] T025 Failing tests in new `crates/micold-daemon/tests/token_use.rs` (wired in `tests/main.rs`), launch note: sizes of the pieces and of the tools that the tool server lists for this session; owners of servers, skills, agents and hooks of the repository, the additions and the user's directory; no text in the note; the arguments of the launch are byte for byte those of before (FR-004). Verify: red.
- [x] T026 New `crates/micold-daemon/src/sessions/token_use/{mod,launch_note}.rs`, taken in `ai_cli_extra` (`crates/micold-daemon/src/platform/state.rs`); `names_of` in `crates/micold-daemon/src/sessions/additions.rs` is extended, not copied. Verify: T025 green.
- [x] T027 Failing tests in `crates/micold-daemon/tests/token_use.rs`, state file and collector: write and rename; a file that is gone or damaged; `excess` noted before a record is handed out; an empty note at a launch and at `/clear`; `restart` noted when a process went without `cost-state` and at the latest before the next launch; a `result` whose look finds the next turn's first request already in the file (it stands behind the `Reading`); files that grow, a half line at the end, a new subagent file, a late subagent; a restarted collector gives the same records; `stored` skips confirmed ones; the state deleted between two turns with an excess; another CLI gives one `OtherCli`. The sink is a channel, the clock and the look interval are parameters. Verify: red.
- [x] T028 `crates/micold-daemon/src/sessions/token_use/state.rs` (data-model.md *State of the daemon*). Verify: the state cases of T027 green.
- [x] T029 `crates/micold-daemon/src/sessions/token_use/collector.rs`: one task, one look on a blocking thread, one file after the other; it turns what it read and the taps into `Input`s with `in_order` and only then calls `analyze`; batches of at most 100 requests and 200 KB. Verify: T027 green.
- [x] T030 The taps, each with its time, test first in `crates/micold-daemon/tests/token_use.rs`: `result` with its `modelUsage`, and end of a turn in `spawn_structured`'s `on_event`, launch, removal (`crates/micold-daemon/src/platform/state.rs`), `SessionStart` and idle of a terminal session (`crates/micold-daemon/src/sessions/hooks.rs`), start of the collector in `platform/server.rs`. They use `try_send`: a full channel holds no turn (FR-004). Verify: a turn of the stand-in CLI wakes the collector after 1 s; a full channel delays nothing.
- [x] T031 `micold-daemon token-use-check <conversation.jsonl> [--sizes]` in `crates/micold-daemon/src/platform/cli.rs`, test first: prints as JSON the totals, each source and part, `median_difference`; `--sizes` prints the steps (analysis.md §8). It reads the file and the `subagents/` beside it, without a launch note, and ends with `ProcessGone` at the last time read. No text of the file is ever printed. Verify: over T001's files, the sums of the README; `median_difference` computed from the output of `--sizes` alone equals the printed one; a marker text in each kind of block is in neither output.

## Phase 4: M1 foundation, link and store (contracts/link.md, data-model.md)

- [x] T032 Failing tests for the protocol: round trips of `ClientMsg::TokenUse`, `ClientMsg::TokenUseDrain`, `DaemonMsg::TokenUseStored`, `OperationResult::TokenUseDrained` in `crates/micold-core/src/platform/protocol/messages.rs`; version 139 with the minimum still 97 in `crates/micold-core/tests/schema_hash.rs`; `TokenUseDrain` is in `ORCHESTRATOR_ONLY` (`routing.rs`); the two capabilities in `crates/micold-core/src/coordination/work_order.rs`. Verify: red.
- [x] T033 The messages, version, routing and capabilities, with the version's history note in `version.rs`; a daemon refuses `TokenUse` as it does `CoordinatorAreaBundle` (`crates/micold-daemon/src/platform/server.rs`). Verify: T032 and `crates/micold-core/tests/client_routing_contract.rs` green.
- [x] T034 Failing tests in new `crates/micold-daemon/src/fleet/orchestrator_link/token_use.rs`: one batch at a time, the next after `stored: true`; `false`, 30 s without an answer and a new link send the same batch again; nothing to an orchestrator without `token-use/1`; other frames go first. Verify: red.
- [x] T035 The sender in that file, beside `area_backup.rs`, wired in `dial.rs` and `mod.rs`. Verify: T034 green.
- [x] T036 [P] Failing tests for the migration in `crates/micold-orchestrator/tests/orchestrator/store_migrations.rs` and for `at_ms` in `board_store.rs`: tables, keys and indexes on both databases; a new move has `at_ms` between two readings of the clock; an old row reads as `at * 1000`. Verify: red.
- [x] T037 `crates/micold-orchestrator/migrations/{sqlite,postgres}/0049_token_use.sql` (next free number at the merge) and `at_ms` in `crates/micold-orchestrator/src/coordination/board_store.rs`. Verify: T036 green.
- [x] T038 [P] Failing tests in new `crates/micold-orchestrator/src/coordination/token_facts.rs`: moves of a task in the form of `TU/part.rs`; the unit, coordinator and project of a session (link.md *Storing* 2); messages waiting at a time, with one acknowledged, answered, dismissed and left before it, and in the same second. Verify: red.
- [x] T039 `token_facts.rs`, read-only. Verify: T038 green.
- [x] T040 Failing tests in new `crates/micold-orchestrator/tests/orchestrator/token_use_store.rs`, on SQLite and PostgreSQL as `store_suite.rs` does: a batch twice, out of order, from two daemons, two at once; clock offsets of 1,999 and 2,000 ms; a session whose unit is linked late (`stored: false`, then with the task; after 60 s without one); sources that do not sum to `kinds`; an entry of another session's request; a failed transaction stores nothing; `at_least` alone; a second launch note leaves stored days as they are (FR-011); over random batches the parts and the sources sum to the total (FR-008). Verify: red.
- [x] T041 `crates/micold-orchestrator/src/sessions/token_use/{mod,store,ingest}.rs`: the one writer task and the transaction of link.md *Storing*; the push arrives through `crates/micold-orchestrator/src/fleet/link.rs`; wired in `platform/runtime.rs`. Verify: T040 green.
- [x] T042 Failing tests for removal (FR-003): daemon side in `crates/micold-daemon/tests/token_use.rs` (turns without a process are closed, `left` counts); orchestrator side in new `crates/micold-orchestrator/src/sessions/token_use/drain.rs` with a daemon that answers, hangs past 30 s (paused clock), is away, is old, has `left > 0`; once for an instance; `incomplete = 'lost'` only where not all was confirmed; each of the three callers waits for it before the delete (`tests/orchestrator/worker_pods/done.rs`, `tests/orchestrator/coordinator_pods.rs`, `crates/micold-orchestrator/tests/provisioning_stop_remove.rs`). Verify: red.
- [x] T043 The daemon's answer to `TokenUseDrain` in `crates/micold-daemon/src/platform/server.rs`, beside `CheckUnsavedWork`. Verify: the daemon cases of T042 green.
- [x] T044 `drain.rs` and its three callers: `WorkerPods::remove` (`coordination/worker_pods.rs`), `coordination/coordinator_hooks.rs` before `release_row` of a removed coordinator, the removal in `fleet/provisioning/service.rs`. Verify: T042 green.

## Phase 5: M1, a task's and a session's figures over the API (US1, US2, US3)

- [x] T045 [US1] The stand-in CLI writes a transcript: a directive `transcript <file>` in `crates/micold-daemon/tests/support/structured.rs` that appends the next records of a prepared conversation where the real CLI writes its own, with the session's id and the present time, and a `result` with chosen `modelUsage`. Test first in the same file's users: `crates/micold-daemon/tests/token_use.rs` reads what it wrote. And the clock of the e2e stand: the store has times of `TestClock` (messages, acknowledgements) and of the system (`at_ms`, transcripts), which are years apart today. New `TestClock::running()` in `crates/micold-orchestrator/tests/orchestrator/support.rs`: its wall is the system's time plus what `advance` added; in `worker_pods.rs` `Stand` keeps the clock it was made with, also over a restart, uses its start for all that it makes with `1_700_000_000` now (provisioner, authority, provisioning service), and gets `with_office_now(turns)` beside `with_clean_office`, which stays as it is. Verify: that test green; a test beside it that a message sent and one acknowledged on `with_office_now` have times within 2 s of `wall_ms()`; `worker_tuning_e2e` unchanged and green.
- [x] T046 [US1] Failing e2e tests in new `crates/micold-orchestrator/tests/orchestrator/token_use_e2e.rs`, a module of `worker_pods.rs` by `#[path]` as `worker_tuning_e2e.rs` is, since `Stand` and `Office` are private to it; on `Stand::with_office_now` (T045), over the client's web socket as JSON, plan.md *M1* (a) to (d): `a_released_workers_task_keeps_its_figures` (US1.1 to US1.6: a turn shows within 30 s of its end, two workers in turn; restart included), `the_sources_sum_to_the_reported_total` (US2.1 to US2.4; and no marker text of prompt, file, output or command in any table, SC-007), `the_largest_output_and_tool` (US3.1 to US3.4), `a_link_cut_in_a_turn_loses_and_repeats_nothing` (SC-002). Verify: red at the unknown request `get_token_use`, not in the harness.
- [x] T047 [US1] Failing tests in `TU/view.rs`: from sessions with their days to `TokenUseView` as far as M1 fills it (client-api.md §1): total, `subagents`, parts with rounds and models, sources with items and *estimated*, `micold_tool_outputs`, tools, the 20 largest outputs, reads, `more`, a task's `rows`, `incomplete`, `at_least`; weighted rounded once at the end. Verify: red.
- [x] T048 [US1] The view types in new `crates/micold-core/src/platform/client_api/token_use.rs` (M1's fields only) and `TU/view.rs`. Verify: T047 green.
- [x] T049 [US1] Failing tests in new `crates/micold-orchestrator/tests/orchestrator/ws_token_use.rs`: a task, a session, a viewer may read, `not_found`, `nothing` as `not_yet`, `before_recording`, `other_cli`, `old_daemon`; the change `token_use` after a stored batch and in no snapshot. New request in `crates/micold-core/tests/{client_api_schema,client_api_vectors}.rs`. Verify: red.
- [x] T050 [US1] `get_token_use` for a task and a session: `client_api/messages.rs`, `classify.rs`, `diff.rs`; `crates/micold-orchestrator/src/sessions/token_use/view.rs`, `platform/{ws,feed}.rs`; `scripts/dev/api-types.sh`. Verify: T049 and T046 green.
- [x] T051 [US1] The client's side of the wire: `packages/protocol/src/{wire,api}.ts` and `mock/`, with a mock task (all parts, two CI fix rounds, subagents, long names) and a mock session for each `nothing`; test first in `packages/protocol/tests/mockContract.test.ts`. Verify: `pnpm --filter @micold/protocol test`; `scripts/dev/api-types.sh --check`.

## Phase 6: M1, the page (contracts/ui.md) 🎯

- [x] T052 [P] [US1] `ShareBar` in `apps/client/src/ui/ShareBar.tsx`, exported in `ui/index.ts`, with its row in *Primitives kit* of `docs/development/ui-design-rules.md`; test first in `apps/client/tests/ui/kit.test.tsx` (width by share, 0 and over 1 clamped, hidden from a screen reader). Verify: that suite green.
- [x] T053 [US1] Failing Jest in new `apps/client/tests/features/sessions/tokenUse/page.test.tsx`: ui.md *Content* 1 to 3, 5 to 7 and 9 (a task's sessions) in order; *States*, one test each; the word *estimate*; numbers of both languages (999,999 and 1,000,000); the change `token_use` reloads at most every 5 s and keeps the old figures; every key in `en.json` and `pl.json`. Verify: red.
- [x] T054 [US1] Failing Playwright in new `apps/client/e2e/token-use.spec.ts` against the mock: from the board to the most expensive part, source and tool in 2 steps (SC-003), from a worker's row and a session; reload; Back; keyboard only; 360 px and 1,440 px; both languages, light and dark, axe. Verify: red.
- [x] T055 [US1] Route `apps/client/app/(app)/token-use.tsx` and `apps/client/src/features/sessions/tokenUse/{TokenUsePage,TotalCard,PartsCard,SessionsCard,useTokenUse,format}.ts(x)`: bar, notes, total, parts, a task's sessions, states, live. All keys of T053, also those of T056 and T057, in `apps/client/src/i18n/{en,pl}.json`. Verify: the cases of T053 for US1 green.
- [x] T056 [P] [US2] `tokenUse/SourcesCard.tsx`: four rows, folded named parts, *estimate*, the line on the outputs of Micold's tools. Verify: its cases green.
- [x] T057 [P] [US3] `tokenUse/ToolsCard.tsx`: tools, largest outputs, files read again, the two sentences of FR-014 and US3.5. Verify: its cases green.
- [x] T058 [US1] Ways in for a task and a session (ui.md *Address and ways in*): `apps/client/src/features/coordination/{BoardItem.tsx,desk/WorkerList.tsx}`, `apps/client/src/features/sessions/SessionContent.tsx`. Verify: T053 and T054 green in three engines.
- [x] T059 [P] [US1] User guide `docs/user-guide/token-use.md` with its entry in `docs/SUMMARY.md`: a task's and a session's page, what each figure means, estimates and how they are made, what cannot be measured, what is kept, *at least* and *incomplete* (FR-026); a link from `docs/user-guide/web-client.md`. Verify: `scripts/checks/check-doc-set-complete.sh origin/main HEAD`.

## Phase 7: M1, proof with a browser and the real CLI

- [x] T060 [US1] `token_use_in_the_browser` in `token_use_e2e.rs` (ignored like `a_user_confirms_and_reverts_in_the_browser`), its case `real orchestrator` in `apps/client/e2e/token-use.spec.ts`, `testMatch` in `apps/client/playwright.real.config.ts`, a line in the task `client-e2e-real` of `mise.toml` and in `docs/development/client.md`: (a) to (c) read on the page after the release and the restart. Verify: green; the output goes into the ledger, since no CI job runs that task.
- [x] T061 Usage figures in a rule of the fake model: optional `usage` in `crates/micold-e2e/src/sessions/fake_model.rs`, test first there. Verify: `cargo test -p micold-e2e --lib fake_model`.
- [x] T062 `scripts/checks/token-use-smoke.sh <daemon image>` (plan.md *M1*, Smoke), with its own cases in new `scripts/tests/token-use-smoke.test.sh`, and its step beside both `flow-plugin-smoke.sh --images` steps in `.github/workflows/ci.yml`; its paths, and `crates/micold-core/src/sessions/token_use/`, in the `flow_images` rule of `classify`. Verify: the suite green; the smoke itself runs in CI.
- [x] T063 [P] `docs/development/token-use.md` with its `docs/SUMMARY.md` entry: the files of the CLI that are read, how to record new ones, what to do when the smoke check fails. Verify: as T059.

**Checkpoint M1**: the figures of a task stay after its worker, its pod and a restart; parts and sources each sum to the total.

## Phase 8: M2, projects and coordinators over the API (US4, US5)

- [ ] T064 Sizes of real sessions (SC-004): on the installation with M1, `micold-daemon token-use-check --sizes` over at least three conversations of pods (one a coordinator's); its output, which has no text (analysis.md §8), as `crates/micold-core/tests/fixtures/transcripts/real-sizes.json`; a test in `token_use_transcripts.rs` that `median_difference` over its steps, computed from the file alone, is at most 200 thousandths; the constants of `TU/estimate.rs` are set from it when it is not. Without access to a pod, return the one command for the owner to run as a question. Verify: that test green.
- [x] T065 [US4] Failing e2e tests in `token_use_e2e.rs`, plan.md *M2*: `a_coordinators_parts_sources_and_outputs` (US4.1 to US4.4, US4.7, with a replaced session and a restart) and `a_project_is_the_sum_of_its_rows` (US5.1, US5.2, US5.4), on `with_office_now`: a coordinator's parts compare the times of its messages with those of its turns. Verify: red at the unknown subject.
- [x] T066 [US5] Failing tests in `TU/view.rs`: periods at midnight UTC (client-api.md §1), every section by the period (US5.3), the peak as a maximum, `rows` with the parts of each and `rows_left` at 501, `beside` in both directions, turns per part by the day they started, `none_in_period`. Verify: red.
- [x] T067 [US5] `TU/view.rs` and the view types: `project` and `coordinator` as subjects, `period`, `rows`, `beside`. Verify: T066 green.
- [x] T068 [US4] Failing tests in `ws_token_use.rs`: a project and a coordinator; both removed, and a project added again; names of removed ones; a session without a task under its project; a coordinator with two sessions; a viewer may read. Verify: red.
- [x] T069 [US4] Their selection and names in `crates/micold-orchestrator/src/sessions/token_use/{store,view}.rs`. Verify: T068 and T065 green.
- [x] T070 [US5] SC-005 in `token_use_store.rs`: 500 tasks with 1,500 days, and one coordinator with 90 full days: a view under 2 s in a release build; the bound of the debug test is set from that run and noted beside it. If it is missed, say so before adding a cache. Verify: both figures in the ledger.

## Phase 9: M2, measurements (US6, US4.5)

- [x] T071 [US6] Failing tests in `TU/view.rs` for `measures`: each scenario of US6 with its figures; `not_used` over several sessions and for `UserConfiguration`, never for instructions (FR-016); rebuilds by cause, compactions, agents with own and returned size, failed calls, CI fix rounds; the same for a coordinator (US4.5). Verify: red.
- [x] T072 [US6] `measures` in `TU/view.rs` and the view types; generated types; a case in `ws_token_use.rs`. Verify: T071 green.

## Phase 10: M2, the page (contracts/ui.md)

- [x] T073 [US5] The mock's project (tasks, sessions without a task, all periods) and coordinator (all parts, a removed one) with measurements in `packages/protocol/src/mock/`; test first in `mockContract.test.ts`. Verify: green.
- [x] T074 [US5] Failing Jest in `tests/features/sessions/tokenUse/{list,measures}.test.tsx`: period, sorting by each column in the address, stacked rows with *Sort by*, a coordinator's parts with turns, `beside` with its link, FR-018's line on entries (ui.md 7 and 8) for a project and a coordinator and not for a task or session, each measurement and its one line when empty, *Harness* for a coordinator. Failing Playwright in `e2e/token-use.spec.ts`: ways in from the desk and the project card, a row and Back to the same period and sorting (US5.5), a coordinator's most expensive part in 2 steps, widths, languages, axe. Verify: red.
- [ ] T075 [US5] `tokenUse/{PeriodField,UseList}.tsx` in the page, a project's and a coordinator's address; all keys of T074, also those of T076. Verify: `list.test.tsx` green.
- [ ] T076 [P] [US6] `tokenUse/MeasuresCard.tsx`. Verify: `measures.test.tsx` green.
- [ ] T077 [US4] Ways in: the desk's menu (`apps/client/src/features/coordination/desk/useCoordinatorActions.tsx`), the project card in settings (`apps/client/src/features/workspaces/ProjectCard.tsx`), from a task's page to its coordinator, also a removed one. Verify: T074 green in three engines.
- [ ] T078 [P] [US4] User guide: projects, coordinators, their parts, periods and measurements in `docs/user-guide/token-use.md`; a link from `docs/user-guide/coordinators.md`. Verify: as T059.

**Checkpoint M2**: a coordinator's and a project's page answer the owner's questions, workers and coordinators alike.

## Phase 11: M3, suggestions (US7, US4.6; client-api.md §4)

- [ ] T079 [US7] Failing e2e tests in `token_use_e2e.rs`, plan.md *M3*: `an_oversized_output_is_suggested_once` (US7.1, US7.2, and US4.6 for a coordinator) and `a_done_suggestion_shows_before_and_after` (US8.1, after a restart). Days: no clock is moved. The task and the session of the oversized output are real and of today; between stop and start the test writes into the store, as T040's helpers do, five more ended tasks with session and `DayUse` rows: three started on the two days before, two today (`restart_after` and `run_sql` take a `String` for it), and for the coordinator three days before the day of its mark and three after it. The project's suggestion is marked done with today, the coordinator's with the day four days ago. Expected medians are figures in the test. Verify: red.
- [ ] T080 [US7] Failing tests in `TU/suggest.rs`: for each rule of FR-021 one just at and one just under its bound (SC-006), for a task, a session, a project and a coordinator where it applies; owners, a key with two owners, the 1% bound, no `*other*`, the largest case, the order; findings of several tasks are one (US7.3); marks move a suggestion to its list. Verify: red.
- [ ] T081 [US7] `TU/suggest.rs` and `suggestions` in the view and its types. Verify: T080 green.
- [ ] T082 [P] [US8] Failing tests in `TU/compare.rs`: the example of client-api.md §4; 2, 3 and 21 tasks on a side; an even number of values; a task of the mark's day; a task with the key only in `*other*`; a coordinator's days, the day itself, a day without a turn; `still_occurs`. Verify: red.
- [ ] T083 [US8] `TU/compare.rs`, `done` and `not_useful` in the view. Verify: T082 green.
- [ ] T084 [US7] Failing tests in `ws_token_use.rs`: `mark_suggestion` by owner, operator and viewer (`forbidden`), a day after today, an unknown rule, a task as subject, open again, two writers, the change to other clients, a mark after a restart. Verify: red.
- [ ] T085 [US7] `crates/micold-orchestrator/src/sessions/token_use/marks.rs`, the request in `client_api/messages.rs` and `platform/ws.rs`, generated types. Verify: T084 and T079 green.

## Phase 12: M3, the page (contracts/ui.md 4)

- [ ] T086 [US7] The mock's suggestions of every rule, with marks and both kinds of comparison; test first in `mockContract.test.ts`. Verify: green.
- [ ] T087 [US7] Failing Jest in `tests/features/sessions/tokenUse/suggestions.test.tsx`: a sentence for each rule in both languages, owner, tokens and weighted, *weighted only* for a rebuild, evidence link, 5 then *Show all*, *Nothing stands out*, *savings overlap* and no sum, a viewer without actions, the dialog with today and no later day, the lists *Done* (medians, missing, still occurring, left out) and *Not useful*. Failing Playwright: mark, reload, take back; widths, axe. Verify: red.
- [ ] T088 [US7] `tokenUse/SuggestionsCard.tsx`. Verify: the cases of US7 green.
- [ ] T089 [US8] `tokenUse/{DoneDialog,DoneList}.tsx`. Verify: T087 green in three engines.
- [ ] T090 [P] [US7] User guide: suggestions, owners, bounds, marks, before and after, in `docs/user-guide/token-use.md`. Verify: as T059.
- [ ] T091 [US7] The case of `token_use_in_the_browser` reads a suggestion and marks it done. Verify: green, output in the ledger; then quickstart §A in full.

**Checkpoint M3**: the page names what to change and shows whether it helped.

## Dependencies and order

- In order within a milestone, but for `[P]`. M1: T001–T002, then T003–T022 (core), T023–T031 (daemon), T032–T044 (link and store), T045–T051, T052–T063. M2 and M3 each begin after the milestone before is merged.
- T032–T039 need only T002 and T021; they can go beside T003–T031 when two units work.
- The e2e tests (T046, T065, T079) are written before the code that turns them green and stay red until T050, T069 and T085.

## Implementation strategy

One milestone at a time, one pull request each; about 10 to 15 tasks for each fresh implementation unit, with the ledger's `handover` between them. In M1 the natural cuts are after T022, T031, T044 and T051; each leaves the workspace green but for the red e2e tests named above.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). Three by the owner's rule of few, large pull requests; M1 is over rule 3's size on purpose (ledger D19).

### M1 — Every session is recorded; a task and a session show it 🎯 MVP

- **Tasks**: T001–T063
- **Deliverable**: After a task's worker is released and the orchestrator restarted, its page *Token use* shows its tokens by part, by source and by tool, each summing to the reported total.
- **Satisfies**: US1 scenarios 1–7; US2 scenarios 1–5; US3 scenarios 1–5; FR-001, FR-002, FR-003, FR-004, FR-005, FR-006, FR-007, FR-008, FR-009, FR-010, FR-011, FR-012, FR-013, FR-014, FR-019, FR-020; FR-017, FR-018, FR-025, FR-026 for a task and a session; SC-001, SC-002, SC-003, SC-007
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator token_use_e2e`, and with `-- --ignored token_use_in_the_browser`
- **Depends on**: —
- **Tier**: full

### M2 — Coordinators, projects and measurements

- **Tasks**: T064–T078
- **Deliverable**: The page of a coordinator shows what woke it, whose text fills it and what its tasks cost beside it; a project's page lists its tasks by cost; both have the measurements for tuning.
- **Satisfies**: US4 scenarios 1–5 and 7; US5 scenarios 1–5; US6 scenarios 1–6; FR-015, FR-016; FR-012, FR-013, FR-017, FR-018, FR-025, FR-026 for projects and coordinators; SC-004, SC-005
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator token_use_e2e`; `playwright test token-use`
- **Depends on**: M1
- **Tier**: full

### M3 — Suggested changes, before and after

- **Tasks**: T079–T091
- **Deliverable**: A session with an oversized output has a suggestion with owner and saving; marked done, a project or coordinator shows the medians before and after.
- **Satisfies**: US7 scenarios 1–5; US8 scenarios 1–4; US4 scenario 6; FR-021, FR-022, FR-023, FR-024; FR-025, FR-026 for suggestions; SC-006
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator token_use_e2e`, and with `-- --ignored token_use_in_the_browser`
- **Depends on**: M2
- **Tier**: full

All three run on Sonnet whatever the tier (the owner, 2026-12-28; ledger D10).
