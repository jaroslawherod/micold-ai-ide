# Contract: from a transcript to use records

Pure code in `crates/micold-core/src/sessions/token_use/`: `analyze(state, input) -> Output`. No clock, no file access. The same inputs in the same order always give the same output, however the lines are cut into `Lines`; a property test feeds random cuts.

A *context* is one file: the conversation, or one subagent. Contexts are independent of each other but for the turn a subagent belongs to.

**State and inputs.** `State` is that of one conversation with its subagents. Beside the note it is given a `Setup`, held in memory only: the home, the secret mask and the text of each `.micold/flow/**/instructions.md` of the repository (the analysis reads no file). It is made from the conversation's note of its excess (none, or an empty one, §5) and the request ids of the older conversations of this daemon (*copied*, §1); `/clear` is `Idle` for the old conversation and a new `State` for the new one.

```rust
pub enum Input<'a> {
  Launch(&'a LaunchNote),                               // has its `at`
  Subagent { agent: &'a str, meta: SubagentMeta },      // its .meta.json when first seen: agent_type, tool_use
  SubagentEnd { agent: &'a str },                       // its .meta.json says `finished: true`, or its process is gone
  Lines { context: Context<'a>, lines: &'a [&'a str] }, // Main | Subagent(agent); whole lines, in the file's order
  Reading { at: i64, usage: BTreeMap<String, Kinds> },  // modelUsage of a `result`; at: when its line arrived, Unix ms
  Idle { at: i64 },                                     // terminal session: the turn ended
  ProcessGone { at: i64 },
}
pub struct Output { pub requests: Vec<UseRecord>, pub entries: Vec<(EntryKind, Entry)>, pub steps: Vec<Step> /* §8 */,
                    pub excess: Excess, pub at_least: bool, pub unreadable: bool }
```

A `cost-state` is no input of its own: it is a line, and `analyze` takes a reading from it (§5).

*Order.* One look of the daemon gives what is new in this order, made by the pure `in_order`: the files are merged by time, each file staying in its own order. A line without a time has that of the line before it, a `cost-state` that of the next line with a time; without one it stands behind all lines. `Launch`, `Reading`, `Idle` and `ProcessGone` stand before the
first line that is later than their `at`, but the first `Launch` of a conversation before all its lines (those of a fork are older than its launch). `ProcessGone` and `Launch` never stand between a `cost-state` and the Main line right before it when that line is not later than their `at`: they come behind the `cost-state`, which the ending process wrote, so an end and a resume found in one look note no `restart`. A `Subagent` always stands before the first line of its file, also when it is already finished; its `SubagentEnd` stands behind the last. So what began after a `result`, but is in the files already when they are read, comes behind its `Reading`.

## 1. Requests

- Records `type: "assistant"` are grouped by `message.id` (else `requestId`); the figures are those of the record with the most `output_tokens`. Skipped: `model: "<synthetic>"`, `isApiErrorMessage`, and a record whose `input_tokens`, `output_tokens`, `cache_read_input_tokens` and `cache_creation_input_tokens` are all 0 (also with write kinds left under `cache_creation`).
- `cache_creation.ephemeral_5m_input_tokens` and `…_1h_…` give the two write kinds; what `cache_creation_input_tokens` holds above them is `write_5m`: all of it without them, or when both are 0 (the CLI writes them so when the API names only the sum).
- A request is *complete* when the next request of its context began, or its context ended. Only then is it fitted (§3) and may it be sent (§5): its largest `output_tokens`, the tools it was sent with and the `is_error` of its calls come in records after its first one, also behind a tool result.
- A context *ended*: the conversation's when its turn is closed (§5); a subagent's when its `.meta.json` has `finished: true`, when the parent has the result of its foreground `Agent` call or its `<task-notification>`, or when the session has no process. The daemon looks every 10 s, so FR-002's 30 s hold. A subagent that goes on after that adds new requests; those before stay as they are.
- *Made at*: the time of the last `user` or `attachment` record before its first record; without one its own.
- Copied: an id that an older conversation on this daemon has (a fork). It builds the context but gives no record and no entry. Conversations are read in the order in which their files were made.
- A line that is not JSON, or an assistant record without usable figures, marks the session *incomplete* (`unreadable`); reading goes on. Unknown `type`s are skipped without a mark.

## 2. Texts and their owners

Each record between two requests gives *blocks* `{owner, estimate}`; an owner is `source/part/name` and the *thing* it is (below). `estimate = ceil(bytes / 2.26)`, or `/ 2.12` when the text is code (starts with `{` or `[`, or over 3% of its first 4,000 characters are `{}();=<>[]/\|`), plus 30 for a message or tool result; an image is 1,500. The constants stand in
one place and are set by the recorded sizes test (SC-004).

| Record | Owner |
|---|---|
| launch note piece (system prompt), **only in a main conversation** | as noted: `Micold/RolePrompt`, `Harness/PromptExtension`, `Harness/AddedInstructions` |
| `prompt_snapshot.systemPrompt` of a main conversation, all its bytes less those of the pieces, at least 0 | `ClaudeCode/OwnInstructions` |
| `prompt_snapshot.systemPrompt` of a subagent, all its bytes | the agent's owner when `agentType` is an agent of the launch note, else `ClaudeCode/OwnInstructions` |
| `prompt_snapshot.tools[]`, each | `ClaudeCode/Tool/<name>` |
| `instructions.files[]` | type `User` or outside the repository: `ClaudeCode/UserConfiguration/<name>`; else `Harness/Instructions/<path>` |
| `skill_listing`, `agent_listing_delta`, each line | the skill's or agent's owner (below), `Skill` or `Agent` |
| `deferred_tools_delta`, each name | the tool's owner |
| tool result `tool_reference` | the tool's owner; estimate = its size in the launch note, else 400 |
| `isMeta` user record with `sourceToolUseID` of a `Skill` call; `invoked_skills` | the skill's owner |
| `hook_*` attachments with a text | `Hook/<hookName>`, owner by the launch note, else `Harness` |
| tool result of a file or program of the flow, or of a harness file | see *Files* |
| any other tool result | `Conversation/ToolOutputs/<tool>` |
| user text | each occurrence of a runtime text (`pointer_text` and `RUNTIME_TEXTS`, the fixed sentences of `briefing.rs`; a returned task reaches its worker through `read_inbox`, so it is a tool output) is `Micold/RuntimeMessages`, the rest `Conversation/Messages` |
| the answer of the request before | `Conversation/Answers`, estimate = its `output_tokens` |
| anything else with a text | `ClaudeCode/OwnInstructions` |

*Skills and agents*: a name with `micold-flow:` is Micold's (`FlowInstructions`), with `project-additions:` the project's; else by where the launch note found it: under the repository (`.claude/skills`, `.claude/agents`) the project's, in the user's directory `UserConfiguration`, else Claude Code's. The note also holds what a task's flow passes: the skills of its frozen folder (files of the project's repository, so the project's) and the agents of `--agents`, Micold's unless a step that they run is the project's own.
*Servers*: `micold` is Micold's (`Tool/<name>`); `micold-<upstream>`, those of `.mcp.json` and of the additions are the project's (`McpServer/<server>`); those of the user's own file `UserConfiguration`.
*Files*: a `Read` of a file that is an owner's (an instruction file, a skill, `.micold/`) has that owner. A shell call of `micold-flow`: for each file `.micold/flow/**/instructions.md` whose trimmed text the output contains, that many bytes are `Harness/FlowStep/<step>`, the rest `Micold/FlowStep`.
In a coordinator's session `Harness` is its state area; the client names it so.

*Thing*: `Tool`, `Server`, `Skill`, `Agent`, `Hook`, `File` (instruction files, files read), `Command` (keys of §4), `Step` or `Other`: what the name names, whatever the part. So a skill of Micold's flow is `Micold/FlowInstructions` and a `Skill`; the user's own server is `ClaudeCode/UserConfiguration` and a `Server`.
Tool sizes and owners of the launch note apply to subagents too; its prompt pieces do not.

**Startup texts have an identity.** These are the texts of the launch note pieces, `prompt_snapshot`, `instructions`, `skill_listing`, `agent_listing_delta`, `deferred_tools_delta`, `environment`, `model`, `session_context`, `date` and `remote_session_change`. Identity: the kind of record, with the name, path or line where it has several.
The CLI writes them again, after the first answer and after each compaction. A known identity is therefore never new:

- the same text (SHA-256; for the system prompt the same number of bytes left after the pieces): nothing happens, the block keeps its fitted size;
- another text: the old block goes, the new one is among the *new* blocks;
- `prompt_snapshot.tools` comes first in the snapshot *after* the first answer, though the first request sent them: they belong to the first request, which is not fitted yet. In a later snapshot a tool without a block is skipped: tools loaded later come in by `tool_reference`.

A block that is a tool result is also a *tool output* of its tool, whatever its owner (FR-012, FR-014). The return of an `Agent` call and a `<task-notification>` with its `<result>` are the subagent's *return*. A return is an output of its own, id `<call>:return`: a background subagent's launch result and its return carry one call id.

## 3. Fitting to the reported figures

`T(i) = input + write + read` of request *i*. The context is a list of blocks in the order sent: tools, system prompt, startup texts, messages. Invariant after every step: **the sizes of the blocks sum to T(i)**.

```text
new = new blocks since the last request (first request: also the tools of the next snapshot); replaced startup blocks are gone
boundary = first request | compaction since          # /clear begins a new file, so a first request
if compaction: drop, from the list and from new, the blocks of the records before the compact_boundary,
               except startup blocks and the messages in compactMetadata.preservedMessages.uuids
room = T(i) - sum(kept blocks);  E = sum(estimates of new)
if room <= 0:               give new their estimates, then take the surplus off:
                            first from NotExplained, then from messages, then from startup blocks,
                            within each group in proportion to size
elif E >= room:             split(room, new by estimate)
elif not boundary and room <= 2*E:  split(room, new by estimate)        # the estimate was low
else:                       each new its estimate; room - E is a new block ClaudeCode/NotExplained
```

`split(n, weights)`: floor of each share, then one more to the largest remainders, ties to the earlier. Whole tokens, sum exactly *n*.

Kinds of a block: walk the list and fill `read`, then `write_1h`, then `write_5m`, then `input` with the blocks' tokens in order. A block on a border has two kinds. What the cache holds is a prefix, so old texts are read and new ones written, and after a rebuild all are written.

*Startup blocks* are the blocks with an identity, and the `NotExplained` of the first request.

**Example.** Role prompt 2,000, own instructions 9,000, tools 6,000, CLAUDE.md 1,500, prompt 500 (estimates), `T(1) = 20,000`, all `write_1h`. The tools stand in the snapshot after the first answer; its system prompt is the same as before and adds nothing. E = 19,000, boundary: 1,000 *not explained*. The answer has 300 output and calls `Bash`; its result is estimated at 2,400; `T(2) = 23,000`: `read` 20,000, `write_1h` 3,000.
room = 3,000, E = 2,700 ≤ room ≤ 5,400: answer 333, result 2,667. Over both requests `Micold/RolePrompt` has 2,000 written + 2,000 read = 4,000 tokens, weighted 2,000 × 2 + 2,000 × 0.1 = 4,200.
Then a compaction that keeps no message; the listings, CLAUDE.md and the snapshots are written again, unchanged. Its summary is estimated at 2,300, the next prompt at 100; `T(3) = 22,000`. Kept: 2,000 + 9,000 + 6,000 + 1,500 + 1,000 = 19,500; room 2,500, E = 2,400: summary 2,300, prompt 100, 100 more *not explained*.

**Example, subagent.** Its snapshot has a system prompt of 3,155 bytes; the launch note has a role prompt of 4,520. The subagent's `ClaudeCode/OwnInstructions` is estimated at ceil(3,155 / 2.26) = 1,397, `Micold/RolePrompt` has no block.

## 4. Tool outputs, savings and measurements

For the request in which an output comes in: `added += size`; weighted with that request's write weight (2,000 if it wrote for 1 hour, else 1,250). For each later request that still has it: `carried += size`, `requests += 1`; weighted 100, or the write weight in a *rebuild*. An output that no later request sent was
never added: only the call counts. `calls`, `failed` (`is_error`) count with the request that made the call.

| Rule | When, from the fitted sizes | Tokens | Weighted |
|---|---|---|---|
| `OversizedOutput`, key the tool, or `program subcommand` | an output over 8,000 that is no return and no repeat | (size − 2,000) when added and at each carry | the same × the weight of that request |
| `ReadAgain`, key the path | the third identical read of one context, the repeats before it included then | size of each repeat, and its carries | as above |
| `SubagentReturn`, key the agent's type | a return over 4,000 | (size − 2,000), as the first | as above |
| `CacheRebuilt`, key the cause | each rebuild by `pause` or `changed` | 0 | written again × (write weight − 100) |

`NeverUsed` and `CiFixes` are derived in the orchestrator, as are the bounds on counts (2 rebuilds in a session, 5 sessions, 2 rounds, 1%).

- *Command*: the key `program` or `program subcommand` is a `Command`, any other key of `OversizedOutput` a `Tool`.
- *Identical read*: `Read` with the same path, offset and limit whose result has the same SHA-256 as the last such read in this context since the last compaction. Hashes stay in memory.
- *Rebuild*: not the first of its context, `T ≥ 30,000`, `write > T / 2`. *Written again* = `write − max(room, 0)`; after a boundary `room` counts as 0. Cause, first that fits: `compaction` (one since the last request), `changed` (model or effort), `pause` (time since the last request over 60 minutes if that one wrote for 1 hour, else 5),
  `unknown`. Owner: Micold when the cause is `pause` and the turn was opened by a pointer or a runtime text, else the harness.
- *Peak*: the largest `T`. *Compaction*: `compact_boundary`, before = `T` of the request before, after = `T` of the next one.
- *Used*: a tool by a call, a server by a call of one of its tools, a skill by a `Skill` call or `invoked_skills`, an agent by an `Agent` call.
- *Startup* = blocks of a context's first request but `Conversation/Messages`.

**Example** (US3.4, US7.1). An output of 10,000 comes in with a request that writes for 5 minutes and 20 later requests read it: added 10,000, carried 200,000; weighted 12,500 + 20,000 = 32,500. Saving: 8,000 + 160,000 = 168,000, weighted 10,000 + 16,000 = 26,000.

## 5. Turns

A turn starts at a `user` record that is no tool result, not `isMeta`, no compaction summary and no echo of a local command. Its *opener*:

| Opener | When |
|---|---|
| `Start` | the first turn of the session's first conversation |
| `Inherited` | a `<task-notification>`: the opener of the turn that started that agent or command, else `Unknown` |
| `Pointer` | a structured session and the text is `pointer_text(n)` |
| `Runtime` | a structured session and the text is a whole runtime text |
| `User` | any other text of a structured session |
| `Unknown` | any other of a terminal session |

A turn is *closed* when its `result` came, or the session's activity became idle, or the next one starts, or the process is gone. Requests of the main conversation are sent when their turn is closed; those of a subagent when they are complete (§1), with the opener and turn of the turn that started it.

A *reading* is the `modelUsage` of a `result` or of a `cost-state`, its keys without a trailing `[…]` such as `[1m]` (the requests' `message.model` has none; equal names are summed; `canonicalModel` can drop the date and is not used), `cacheCreationEphemeral5m…` and `…1h…` as the two write kinds; where they are missing, the writes are compared as one sum and their excess is `write_5m`. *Known* at a reading is every request id of the conversation and its subagents that came before it in the order of the inputs, with its largest figures so far, complete (§1) or not. The last turn is that of the last main request before the reading. At each reading the excess is, per model and kind,

`max(0, (reported − start.reported) − (known − start.known) − given since the start)`; without a `start` both are 0.

A request that is open at a `result`, such as a background subagent's, is thus known and never goes out as excess; what it hides of an excess comes out at the next reading. The excess goes

- **to the last turn, when its main requests of that model are not sent yet**: split among them, each kind by their size in that kind, `output` by the size of their answers, equally if all are 0, and added to their figures;
- **else into a record of its own** at the end of the last turn (`at` = that of its last request, with its opener and `turn_at`; `starts_turn` false; `excess = kinds`), id `excess:<conversation>:<model>:<sum of the reading's figures of that model>`. This is so when the last turn has no main request of that model, and when the reading comes after the turn was sent.

In both, `output` goes to `Conversation/Answers`, the rest to `ClaudeCode/NotExplained`. An excess of 0 gives nothing. What was given is noted in the daemon's state before it is sent, so the same records come again after a restart.

*Start*: a reading that becomes the start gives no excess. It is noted as `start = {reported, known}`, `known` without the requests that are not complete yet, nor those with a record later than the reading (both count as after it, so nothing counts twice), and only what later readings add is excess. A reading becomes the start in two cases:

- *No note*: the conversation has no note of its excess (from before the upgrade, a fork, or the state was lost) and its file has a closed turn before this reading. The turn that the reading ends is no such turn. An empty note is made together with the launch note, and at `/clear`, for a conversation id that has no file or no closed turn yet; never for one that has closed turns.
- *Killed*: the process went without a `cost-state` after the conversation's last request. The CLI's counter falls back then, so the next reading is a new start, in place of an earlier one. This is judged when the process is gone, at the latest at the next launch of the conversation, before the process runs, and noted as `restart`.

`at_least` of a session holds when the last closed turn of one of its conversations has a request after the last reading, or one of them has a `start`:

| Case | Requests | Excess | `at_least` |
|---|---|---|---|
| structured, `result` came | sent with the excess split in | – | no |
| structured, process killed in a turn | sent as they are | lost; the next reading is a new start | yes, for good |
| structured, process killed after a `result` | sent with the excess split in | the next reading is a new start | from that reading on, for good |
| terminal, turn ended (idle) | sent as they are | none yet | yes |
| terminal, process ends with `cost-state` | those not sent yet, the excess split in | all others sent: a record of its own | no |
| terminal, process killed | sent as they are | lost; the next reading is a new start | yes, for good |
| no note | sent as they are | only what comes after the first reading | yes, for good |

**Example, killed.** Reading 1: reported 1,000, known 900: 100 given. The next turn's request of 400 is killed: known 1,300, `restart`. After the resume a turn with a request of 200 ends with reported 1,250 (the CLI went on from 1,000; had it begun at 0, all figures from here on were 1,000 less and the result the same): start = {1,250; 1,500}, nothing given. The turn after it: a request of 300, reported 1,600: (1,600 − 1,250) − (1,800 − 1,500) = 50 given.

**Example, late look.** No note; the `result` of the first reading arrives at 10:00:00 with reported 1,000, known until then 900. The next turn's request of 200 begins and ends before the look at 10:00:01. Start = {1,000; 900}, not {1,000; 1,100}. The next `result`: reported 1,250, known 1,100: (1,250 − 1,000) − (1,100 − 900) = 50 given.

**Example.** Known: two requests with 100 and 300 output, reported 1,001 more than known in all: split(1,001; 100, 300) = 250, 751. In a terminal session the same two were sent when the turn ended; at `cost-state` a record of its own with output 1,001 follows, and *at least* goes.

## 6. Labels

Only these leave the analysis: tool, server, skill, agent, hook, model and effort names; a path, relative to the repository or state area, else with the home as `~`; for a web page its origin; for a shell call `program` or `program subcommand`. The program is the base name of the first word after variables, `cd … &&`, `sudo`, `env`, `time`;
it must match `[A-Za-z0-9._+-]{1,40}`, else `other command`. The subcommand only for `git gh cargo npm pnpm yarn mise kubectl helm docker podman go make`, under the same pattern and not starting with `-`. Every label goes through `secret_mask`; `*`, `"`, `\` and control characters become `_`; a path is cut to 96 bytes, any other label to 64, in the middle and at a character's border.

## 7. Fixtures

From the probe, with its order of lines: `tools-subagent-resume`, the conversation with a tool call, a background subagent and a resume (first `tools` after request 1, behind a tool result); `compact`, the one with `/compact` (all startup texts again before the next request, `tools` after it; one preserved message); `fork`, made from `compact` (it begins with two of its requests: the CLI wrote the figures of the first as 0, so it is skipped, and the second is *copied* when `compact` is read first; then it has one of its own; its first reading is the start); `tool-reference`, which loads a deferred tool of Micold's own server (its result is a `tool_reference`: 400 under `Micold` `Tool/tool_3`, and its use); the subagent's file (short system prompt, `tools` and `agent_listing_delta` after request 1).
Asserted for each: no startup text is counted twice, the tools are in the first request and in *startup*, the tool result of request 2 has the growth. By hand: an answer whose record with the larger `output_tokens` stands behind a tool result, a failed call of a subagent, each row of the `at_least` table; a turn that is killed, resumed and ends with a `result`, and one more with an excess (that one is given in full, the total has nothing twice); a `result` while a request of a background subagent is open (its tokens count once); a first turn that ends before the first look (its excess is given); the *late look* of §5, for a first reading that is the start and for one that is not (the request is in neither known, and its tokens count once).

## 8. Steps, and the check of the estimates (SC-004)

The fitting gives one `Step` for each request, sizes only:

```rust
pub struct Step { pub context: u32 /* 0 = the conversation, then its subagents */, pub boundary: bool, pub room: i64 /* §3, the reported growth */, pub blocks: Vec<StepBlock> /* new */ }
pub struct StepBlock { pub kind: StepKind, pub bytes: u64, pub code: bool, pub tokens: Option<u64> }
pub enum StepKind { Text, Message, Result, Image, Answer, Reference }
```

`tokens` is set where the estimate is not made from bytes: `Answer` its `output_tokens`, `Reference` a known size in tokens. The estimate of a block by §2 follows from its `StepBlock` alone: `Text` from bytes and code, `Message` and `Result` the same + 30, `Image` 1,500, `Answer` its tokens, `Reference` its tokens, else from bytes (its size in the launch note), else 400.
`median_difference(steps)`: over the steps with `boundary: false`, `room > 0` and at least one block, the median of `|sum of estimates − room| / room`, in thousandths, rounded down. No such step: none.

`token-use-check` leaves `cost-state` lines out: its totals are those of the requests in the files. `token-use-check --sizes` prints `{"v": 1, "steps": [...]}` with these fields and nothing else; `median_difference` of what it printed is the figure that the command prints without it.
**Example.** The second request of §3: room 3,000, an answer with tokens 300 and a result of 5,356 bytes of prose, ceil(5,356 / 2.26) + 30 = 2,400: 300 / 3,000 = 100 thousandths.
