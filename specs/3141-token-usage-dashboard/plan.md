# Implementation Plan: token use of tasks, projects and coordinators

**Branch**: `claude/project-thread-duu3a2` | **Date**: 2026-12-28 | **Spec**: [spec.md](spec.md)

## Summary

The daemon reads the transcripts that Claude Code writes for every session and subagent, turns each request into a *use record* of sizes and labels, and pushes it over the existing link. The orchestrator adds a record to a day's sums only if its request id is new, and decides from the board or the inbox which part it
belongs to. A page **Token use** shows a task, session, project or coordinator from these sums.

Three pull requests: (1) recording everything, and the page of a task and a session; (2) coordinators, projects and measurements; (3) suggestions with before and after.
The first records all fields that the later ones show, because a request is counted once and cannot be enriched afterwards.

## Technical Context

**Language/Version**: Rust (workspace toolchain), TypeScript + React Native client.
**Primary Dependencies**: serde, serde_json, sqlx, tokio, sha2, schemars; no new crate or package.
**Storage**: SQLite or PostgreSQL of the orchestrator: four tables and one column (migration 0049). A small state file of the daemon.
**Testing**: cargo test, e2e without a cluster (R10), Jest and Playwright, the real CLI in the image check.
**Target Platform**: Linux daemons in pods; Chromium, Firefox, WebKit.
**Performance Goals**: recorded within 30 s after a turn, 60 s after a link; a view in 2 s for 500 tasks, or 90 days with 50,000 requests.
**Constraints**: no text leaves the daemon; at most 200 KB for a session and day; removal waits at most 30 s; nothing in a session's launch changes.
**Scale/Scope**: tens of projects, one or two coordinators, up to 10 workers at a time, transcripts of up to some 100 MB.
No open question blocks the design.

## Constitution Check

| Principle | Result |
|---|---|
| I. Test-First | PASS. Analysis, parts, folding and suggestions are pure functions in `micold-core` with worked examples to test first. |
| II. Multi-Session | PASS. State is per session and context; each request counts for one; parallel subagents, resume and fork are test cases. |
| III. Worktree Integration | PASS. No file is written into a worktree; transcripts are found by the session's directory. |
| IV. Kubernetes Runtime, User-Owned Data | PASS. Records are in the orchestrator's database, files on the pods' volumes; nothing leaves the cluster; no new service. |
| V. TypeScript Client, Rust Core | PASS. Generated types; the client only shows what `get_token_use` gives. |
| VI. Linux Daemons, Web Reach | PASS. Playwright on three engines; no browser code beyond `Intl`. |
| VII. Documentation | PASS. `docs/user-guide/token-use.md` grows with each pull request. |
| VIII. Reusable Components | PASS. The `ui/` kit; one new primitive, `ShareBar`, in the kit. |
| IX. Standard, Domain-Named Layout | PASS. New code is in the domain `sessions` of each crate and of the client; the board's and inbox's facts come through one narrow interface, wired in `runtime.rs`. |
| Task size gate | PASS. Each step under *Milestones* is cut to one session. |

Checked again after the design: no change.

## Project Structure

```text
crates/micold-core/
├── src/sessions/token_use/                                  # NEW, pure
│   ├── {mod,kinds,owner,estimate,split}.rs                  # types, weights, bytes to tokens, split()
│   ├── {transcript,context,turns,labels}.rs                 # contracts/analysis.md §1-§3, §5, §6
│   ├── {outputs,record}.rs                                  # §4; UseRecord, UseBatch, Entry
│   ├── {day,part}.rs                                        # DayUse with its limits; parts of tasks and coordinators
│   └── {view,suggest,compare}.rs                            # sums for a view; M3: contracts/client-api.md §4
├── src/coordination/role_prompt.rs                          # render_parts(); render() joins them
├── src/platform/client_api/token_use.rs                     # NEW; request, answer and change in messages.rs
├── src/platform/protocol/{messages,routing,version}.rs, src/coordination/work_order.rs   # link, 139, capabilities
└── tests/fixtures/transcripts/                              # NEW: recorded from the real CLI against the stand-in API
crates/micold-daemon/src/
├── sessions/token_use/{mod,collector,launch_note,state}.rs  # NEW: when to read, what a launch passes, the state file
├── fleet/orchestrator_link/{token_use,dial,mod}.rs          # NEW sender beside area_backup.rs; its answer; the push
└── platform/{state,server,cli}.rs                           # taps: launch, result, idle, removal; drain; token-use-check
crates/micold-orchestrator/
├── migrations/{sqlite,postgres}/0049_token_use.sql          # NEW
├── src/sessions/token_use/{mod,store,ingest,drain,view,marks}.rs   # NEW
├── src/coordination/{board_store,token_facts}.rs            # at_ms; NEW: moves, units, waiting messages for ingest
├── src/coordination/{worker_pods,coordinator_hooks}.rs, src/fleet/provisioning/service.rs   # drain before removal
├── src/fleet/link.rs, src/platform/{ws,feed,runtime}.rs
└── tests/orchestrator/{token_use_e2e,token_use_store,ws_token_use}.rs   # NEW
apps/client/
├── app/(app)/token-use.tsx, src/features/sessions/tokenUse/  # NEW route and page
├── src/ui/ShareBar.tsx                                       # NEW
└── e2e/token-use.spec.ts, src/i18n/{en,pl}.json
packages/protocol/src/{wire.ts,mock/}, scripts/checks/token-use-smoke.sh, docs/user-guide/token-use.md
```

## Design

### 1. Reading and analyzing (FR-001, FR-004, FR-005, FR-009, FR-010, FR-012 to FR-016)

[contracts/analysis.md](contracts/analysis.md). `ContextState` keeps the blocks of one context; feeding it lines gives `UseRecord`s and `Entry`s. A daemon that starts reads a file from its beginning: the state is a function of the file, the launch notes and the noted excess, and startup texts count by identity, however often the CLI writes them, so nothing else has to be saved.

**Micold's text** is sized at launch from the exact bytes passed (the launch note), then fitted to the growth that Claude Code reported. Reported: totals, kinds, parts, models. Estimated and marked: every source and part of a source, outputs, savings, and the split of an excess (R4).

### 2. The collector (FR-001 to FR-003)

One task in the daemon. It is woken by a turn's `result` or end (1 s later, so that the file is complete), by a launch, by a removal, and every 10 s. A look compares the length of each known file with what was read, on a blocking thread, and reads what was added; `subagents/` is listed for new files. What it read goes into the analysis in the order of analysis.md's head, a `result` with the time at which it arrived. New sessions come from the
catalog; conversations from it, from the `init` line and from the `SessionStart` hook (`crates/micold-daemon/src/sessions/hooks.rs`), and stay in the state file after the catalog forgot them. Only `AiCli::ClaudeCode` is read. The taps are in `spawn_structured`'s `on_event` (state.rs) and in the hook receiver; they send to a channel and never wait (FR-004).

`launch_note` is taken in `ai_cli_extra`, where all added arguments are made. `role_prompt::render_parts` returns the pieces, and `render` joins them, so that the note and the argument cannot differ. The tool sizes are those of the list that the tool server gives this session. The repository's skills, agents, hooks and servers
are listed by name as `sessions/additions.rs::names_of` does (extended, not copied).

### 3. The link and the store (FR-002, FR-006 to FR-008, FR-011)

[contracts/link.md](contracts/link.md), [data-model.md](data-model.md). Parts are decided once, when a record is stored. Earlier days are never computed again, so a change of a prompt changes no history (FR-011).

A batch is small, waits for its answer and yields to every other frame, so a first collection of old transcripts does not slow the link.

### 4. Removal (FR-003)

`drain(daemon)` before the instance is deleted, at the three places of the contract. For a worker it comes after its sessions ended and nothing is unsaved (`Effect::Remove`). It runs in the driver's own task, bounded by 30 s, so a pod that hangs keeps its place that long and no longer.

### 5. Views (FR-017 to FR-019, FR-024)

[contracts/client-api.md](contracts/client-api.md). `view.rs` in the orchestrator selects the sessions of the subject, reads their days of the period, merges the bodies on a blocking thread and hands the sum to pure code. No cache at first: the test for SC-005 decides. Names of tasks, projects and coordinators come from their tables while they are there; a
removed project shows its identity's last part, a removed coordinator *Removed coordinator*.

### 6. The page (FR-013, FR-014, FR-017 to FR-020)

[contracts/ui.md](contracts/ui.md). Rules cited there: R-PRIN-2/3, R-SPACE-1/2, R-TYPE-1/2, R-CARD-1, R-TABLE-1, R-COLOR-1/2/4, R-STATE-1..3, R-DENS-1, R-CHIP-1. No deviation, so nothing to approve.

### 7. Suggestions (FR-021 to FR-024)

Sizes and carries are summed when a record is made; bounds on counts, the 1%, owners and marks are applied when a view is made (contracts/client-api.md §4). A changed bound needs no new recording.

## Requirements to design and tests

| Requirement | Design | Tests |
|---|---|---|
| FR-001, FR-002 | §2, §3 | daemon: restart, late subagent, `/clear`; terminal at idle, sent, process end; the state file deleted between two turns with an excess, and a process killed in a turn and resumed: the total has no excess twice and says *at least*, also after the next `result`; a `result` while a background subagent's request is open; a first turn that ends before the first look; a request that begins and ends between a `result` and the look; orchestrator: a batch twice, out of order, by two daemons; e2e: link cut in a turn |
| FR-003 | §4 | driver tests with a daemon that answers, hangs, is away; e2e: release |
| FR-004 | §2 | daemon: arguments of a launch are byte for byte those of before; a full channel does not hold a turn |
| FR-005 | analysis §6 | core: labels; e2e: marker texts in prompt, file, output and command are not in the database (SC-007) |
| FR-006 | data-model | core: the worst body (data-model, its table) ≤ 200,000 bytes, sums exact after folding |
| FR-007, FR-008 | link.md tables | core: every cause and opener, ties, clocks; property: parts sum to the total |
| FR-009, FR-010 | analysis §2, §3, §5 | core: examples, property: sources sum to `kinds` for random transcripts; recorded transcripts with the CLI's order of lines (analysis §7: late tools, compaction, subagent); SC-004 |
| FR-011 | §3 | orchestrator: a second launch note leaves stored days as they are |
| FR-012 to FR-016 | analysis §4 | core: examples of the spec (US3.4, US6), just under and over each bound |
| FR-017, FR-019 | §5, ui.md | `ws_token_use.rs`: roles, removed project and coordinator, each `nothing`, the feed; Playwright: ways in, reload, live |
| FR-018 | client-api §1 | core: days at midnight UTC |
| FR-020 | ui.md | Jest: catalogues, states; Playwright: 360 px and 1,440 px, both languages, axe; `ui-review` |
| FR-021 to FR-024 | client-api §4 | core: each rule at its bound (SC-006), owners, order, medians; ws: marks and roles |
| FR-025 | milestones | the e2e tests named there |
| FR-026 | docs | link check, `docs/SUMMARY.md` |
| SC-005 | §5 | orchestrator: 500 tasks, and 90 full days, under 2 s in a release build; the debug bound is set from it |

## Milestones

Each is one pull request, green by itself, with e2e tests that fail without it. All e2e tests but the smoke script need no cluster (R10). Implementation on Sonnet.

### M1 Every session is recorded; a task and a session show it (US1, US2, US3)

| Step | Content | Done when |
|---|---|---|
| 1 | `token_use/` in core: kinds, split, estimate, transcript, context, turns; recorded transcripts as fixtures; the constants of context-scope | examples and properties pass |
| 2 | outputs, savings, labels, `DayUse`, parts | the bounds, the worst day |
| 3 | launch note, collector, state file, `token-use-check` | daemon tests with files |
| 4 | link messages, sender, migration, ingest, `at_ms`, facts of board and inbox | a batch twice changes nothing, on both databases |
| 5 | drain at the three places; *incomplete* | driver tests |
| 6 | `get_token_use` for a task and a session, feed, mock; page with total, subagents, parts, sources, tool outputs; ways in; `ShareBar`; docs | Jest, Playwright |
| 7 | the stand-in CLI writes transcripts; e2e; smoke script in the image job of `ci.yml` | below |

E2e: (a) a task goes plan, implement, failed check, fix, merge; its worker is released, the orchestrator restarts: same figures, CI fixes apart, parts add up (US1.1, US1.2); (b) sources add up to the reported total, marked (US2.1), no marker text in the database; (c) the largest output and tool (US3.1, US3.2); (d) the link is cut in a turn: nothing
missing or twice (SC-002); (e) (a) to (c) read in Chromium. Smoke: the real CLI against `micold-fake-model`, whose answers get chosen usage figures; `micold-daemon token-use-check` must give their sums, find the role prompt, a CLAUDE.md, a loaded tool and a subagent.
This one fails when a new CLI version changes its files.

### M2 Coordinators, projects, measurements (US4 but its suggestions, US5, US6)

| Step | Content | Done when |
|---|---|---|
| 1 | sizes of real sessions (SC-004); views of a project and a coordinator, periods, rows, `beside`, removed ones; SC-005 | store and ws tests |
| 2 | `measures` in core and view | US6 as core tests |
| 3 | page: period, list with sorting, measurements, coordinator's parts with turns; ways in; docs | Jest, Playwright, `ui-review` |
| 4 | e2e | below |

E2e: a coordinator gets a user's message, hands out a task, takes a question, a failed check and a report, has a session replaced; after a restart its total, each part with its turns, its sources and its tool outputs are right (US4.1 to US4.4), its tasks stand beside it (US4.7); a project equals the sums of its rows (US5).

### M3 Suggestions, before and after (US7, US8, US4.6)

| Step | Content | Done when |
|---|---|---|
| 1 | `suggest.rs`, `compare.rs` | SC-006 as core tests |
| 2 | marks: table is there since M1; request, roles, view | ws tests |
| 3 | page: cards, dialog, done and not useful, comparison; docs | Jest, Playwright, `ui-review` |
| 4 | e2e | below |

E2e: a session with a 30,000-token output that 20 requests carry has one suggestion with tool, owner and saving, one with short outputs none (US7.1, US7.2), the same for a coordinator (US4.6); marked done, with tasks on both sides, it shows the medians after a restart (US8.1).

## Documentation

`docs/user-guide/token-use.md` (NEW, in `docs/SUMMARY.md`): each figure, what is an estimate and how it is made, what cannot be measured, what is kept; links from `web-client.md` and `coordinators.md`. `docs/development/token-use.md` (NEW): the files of the CLI that are read, what to do when the smoke check fails.
`docs/development/ui-design-rules.md`: `ShareBar`. The MIT notice of context-scope stands at the constants taken from it.

## Risks

| Risk | Answer |
|---|---|
| A new CLI version changes its files | the smoke check in the image job; unknown records are skipped, totals need only `message.usage` |
| Probed without a signed-in CLI: other records could be written there | M2 begins with the sizes of real conversations of pods, read by `token-use-check --sizes` (quickstart B4), and sets the constants from them (SC-004); until then missing records only make *not explained* larger, and no total changes |
| The definition of a foreign MCP tool has no known size | its growth is measured when it is loaded; at most mixed with what came in the same step |
| A fork read on another daemon than its original | totals and parts are right by the request ids; an entry of the copied past is refused by its `request_id` |
| Whole transcripts are read after a daemon's start | on a blocking thread, one file after the other; 100 MB take seconds |
| Migration number taken by another branch | the next free one at the merge |
| `WorkerPods` is changed by #2968 M2 as well | one call before the delete, no change of its states |

## Complexity Tracking

No violation.
