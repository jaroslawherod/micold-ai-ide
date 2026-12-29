# Research: token use (#3141)

Checked on main `ff6318c` and with Claude Code 2.1.358, the version both images pin (`packaging/sandbox/Containerfile:101`,
`packaging/orchestrator/Dockerfile:57`). *Probe* means: the real CLI, run here in structured mode against a small stand-in of the messages API that
answered with known usage figures (two turns, a tool call, a background subagent, a skill, a resume, `/compact`, a fork, 30 MCP tools).

## R1 Where the figures come from: the CLI's transcripts, read by the daemon

**Decision**: the daemon reads `<config>/projects/<cwd>/<conversation>.jsonl` and `<conversation>/subagents/agent-*.jsonl` + `.meta.json`. The structured
stream is used for one thing only: the `result` line of a turn (R3).

- `ClaudeProvider::transcript_path` (`crates/micold-core/src/sessions/provider.rs:732`) already names the file; `config_dir` is `CLAUDE_CONFIG_DIR` or `~/.claude`.
- Terminal and structured sessions, workers and coordinators all write it, also while no daemon looks. Nothing in the CLI's launch changes (FR-004).
- Probe: each answer has `message.id`, the model, `effort`, `timestamp` and exact input, cache-write (5 minutes and 1 hour apart) and cache-read figures. The output figure of the
  complete record is exact in 2.1.358 (1,001 of 1,001). In CLIs before it only the last record of an id has it, so the largest of an id counts (context-scope, `docs/format-claude-code.md` §2).
- Probe: a subagent's file names its parent's tool call (`meta.json` `toolUseId`), its type and `finished`.

*Rejected*: the structured stream alone (no terminal sessions, no subagent figures but in partial form, lost while the daemon is down); a proxy before the API (changes what a session does, FR-004);
OpenTelemetry of the CLI (no split by source, a new service, against Principle IV); context-scope itself (Node, single user, out of scope).

## R2 What the transcript says about sources

The issue's assessment said that system prompt, root CLAUDE.md and tool schemas are not in the transcripts. With 2.1.358 that is **no longer so**. Probe, `type: "attachment"` records:

| `attachment.type` | Holds | Used for |
|---|---|---|
| `prompt_snapshot` | `systemPrompt`: list of texts, the last being what `--append-system-prompt` gave; written again right after the first answer, then also with `tools` `[{name, description, schema}]` of the built-in tools, which the first request already sent. A subagent's has a short prompt of its own, not the appended one | Claude Code's own instructions and tools |
| `instructions` | `files: [{path, type: "Project" or "User" or "Local", content}]` | CLAUDE.md files by path |
| `skill_listing`, `agent_listing_delta` | one line per skill or agent | what a skill or agent costs at the start |
| `deferred_tools_delta` | names of tools whose definitions are not sent yet | names of MCP tools |
| `hook_success`, `hook_additional_context` | the hook's name and text | hooks |

MCP tools are **deferred**: at the start only their names are sent. A definition comes in when the model loads it with `ToolSearch`, whose result is then `[{type: "tool_reference", tool_name}]`; the
definition itself is in no record. So Micold's tools cost little at the start and their full size once loaded. The analysis needs their sizes from elsewhere: R4.

After a compaction all of these are written again, unchanged. So a startup text counts by its identity, not by its appearance in the file (contracts/analysis.md §2).

An unknown or missing record never stops the reading. What is not found is *not explained* (FR-009), so an older or newer CLI gives a coarser split, not a wrong total.

## R3 The reported total, and what no request explains

Probe and the recorded fixtures (`crates/micold-core/tests/fixtures/stream-json/`):

- `result.usage` is the sum of the **main** conversation's requests of that turn. It leaves out subagents, the compaction's own request (`/compact`: 0) and side requests of the CLI, such as the title by Haiku.
- `result.modelUsage` is, per model, the sum of **everything** since the conversation began. It goes on over `--resume` (2,003 output before, 3,006 after the next turn) and is copied into a fork. The CLI keeps it in a
  `cost-state` record at the end of the process.

**Decision**: the reported total of a conversation is `modelUsage`, the larger of the last `result` and the last `cost-state`. The excess at the end of a turn is, per model and kind,
`max(0, reported − known − excess given out before)`, all three since the conversation began or its *start*. Known is every request id read so far with its largest figures so far, complete or not; it is read after the `result`, and what has a later time than the `result` is taken as after it, so it is never less than the `result` covers. A process killed before
`cost-state` writes no reading and its counter falls back: the excess of its last turn never comes, and the next reading is a new start. Terminal sessions have no `result`; `cost-state` gives theirs when the process ends, after their requests were sent: the excess then becomes a record of its own. A conversation without a note of what was given (from before the upgrade, a fork, a lost state file) also takes its first reading as the start: rather a little missing, said as
*at least*, than counted twice. Where the excess goes: contracts/analysis.md §5.

*Rejected*: `result.usage` (misses the compaction and side requests); the difference of two `modelUsage` figures (needs the figure before, which a killed process does not leave).

## R4 How Micold's and the project's texts are sized

**Decision**: at each launch the daemon writes a *launch note* (names and sizes, no text) of the exact bytes that it passes: the role prompt in pieces (template, the project's extension, added instructions), the size of each tool
definition that its tool server lists for this session, and which server, skill, agent and hook belongs to whom. Sizes become token estimates by bytes ÷ 2.26 (prose) or 2.12 (code, JSON), context-scope's calibration (MIT, its notice is kept).

The estimates are then fitted to the reported figures. The growth of the input from one request to the next **is** the size of what was added between them, so each step's growth is divided among the texts added in it (contracts/analysis.md §3).
Once fitted, a text keeps its size in that context. Thus the sources of each request sum to the reported figure exactly, with no factor over the whole context to drift.

What stays an estimate: every share of a source or named part, every size of an output, all savings. What is reported: the totals, the four kinds, the parts of FR-007 and models, but for the excess shared by R3, which is marked.

*Rejected*: a tokenizer (Anthropic publishes none for current models); the count-tokens endpoint (sends the text again, needs credentials, FR-004); one factor for each request over all texts (context-scope's `k`: all outputs change their size at each request).

## R5 Where it is analyzed

**Decision**: the daemon analyzes and sends *use records*, one per request, with finished sums by source, tool and rule. The orchestrator adds the record to a day's sums if and only if the request's id is new. It knows the board and the inbox, so it decides the part.

- Only sizes and labels leave the daemon (FR-005): texts are never on the link or in the database.
- Adding needs no order: a record sent twice, late or by another daemon changes nothing.
- *Rejected*: raw transcripts in the orchestrator (texts, 100 MB for a coordinator); finished day sums by the daemon that replace the stored ones (a daemon whose files are gone would erase them; the part needs the board).

## R6 Shipping, and what is lost when

HOME of a worker's and a coordinator's pod is `/var/lib/micold-daemon/home` on the pod's volume claim (`crates/micold-core/src/fleet/provisioning/pod.rs:19,305,349`), as is a local kind daemon's: transcripts outlive the pod and go with the *claim*.

**Decision**: the daemon looks 1 s after a turn ends and otherwise every 10 s, and pushes on the link's low-priority queue, as `CoordinatorAreaBundle` does (`crates/micold-daemon/src/fleet/orchestrator_link/dial.rs:584`), one batch at a time, each answered.

| Event | Lost |
|---|---|
| Pod killed (OOM, eviction, node), claim kept | Nothing: the next pod reads the files. Of the turn it was killed in, the excess over its requests: the session says *at least* |
| Link or orchestrator down | Nothing: sent after it is back, in at most 60 s |
| Release, discard, removal of a daemon or coordinator | Nothing: the orchestrator asks for the rest first and waits up to 30 s (FR-003) |
| Claim lost, or removed while the daemon is unreachable | The turns since the last sent one: *incomplete* |
| CLI's own cleanup of old conversations (30 days without use) | Nothing that was linked in that time |

Deleting a session or worktree in Micold removes no transcript (`mark_archived` writes a marker), but the catalog entry; the collector therefore keeps its own list of conversations.

*Rejected*: on pod shutdown (a killed pod has none; the grace time is short); each request as it is made (the excess of a turn is known at its end, FR-010).

## R7 The time of a move

`board_moves.at` is in seconds; a request and a move can share one. **Decision**: a new column `board_moves.at_ms`, written by the same insert from `wall_ms()` (`crates/micold-orchestrator/src/coordination/board.rs:63`); old rows read as `at * 1000`. A request
is *made* at the time of the last record before its answer (the prompt or tool result), so the request after `report_pr` is made after the move and the one that called it before. Clocks: each batch has the daemon's time; an offset of 2 s or more is taken off.

## R8 What started a coordinator's turn

The runtime types only `N messages, call read_inbox` (`pointer_text`, `crates/micold-core/src/coordination/message.rs:334`). **Decision**: the daemon says *pointer*, *user*, *start* or *unknown*; for *pointer* the orchestrator takes the messages that waited at that time from `messages` and
`message_state` (rows are never deleted). Works for turns of before the upgrade too. *Rejected*: a table of wakes (a write for each pointer, nothing for the past).

## R9 Storage

**Decision**: one row per session and day with a typed JSON body, one per session, one per request id, one per user's mark (data-model.md). Bodies are merged in Rust, the same on SQLite and PostgreSQL, and one size check bounds them (FR-006). 500 tasks are some 1,500 bodies of 10 to 30 KB: read and summed in well under 2 s (SC-005, tested).
*Rejected*: a row for each request (unbounded); eight normalized tables (more SQL twice, no query that needs them).

## R10 Proof without a cluster

The faults here are in reading, adding and showing, not in Kubernetes. **Decision**: e2e tests in `crates/micold-orchestrator/tests/orchestrator/` with a real orchestrator, a real daemon over the real link, the played cluster of `worker_tuning_e2e.rs`, and the stand-in CLI, which gets a directive that writes transcripts.
Those transcripts are recorded from the real CLI. That the *current* CLI still writes them so is checked where the real CLI runs already: the image check beside `scripts/checks/flow-plugin-smoke.sh`, with `micold-fake-model`.

## R11 The page

Tables with a thin bar in each row instead of charts: the rules have no chart, a bar needs no legend, and what it shows is always there as text (FR-020, *Browser differences*). *Rejected*: a chart library (new dependency, colours outside the roles).
