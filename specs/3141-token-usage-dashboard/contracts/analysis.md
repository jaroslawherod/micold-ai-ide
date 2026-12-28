# Contract: from a transcript to use records

Pure code in `crates/micold-core/src/sessions/token_use/`: `analyze(state, lines) -> records`. No clock, no file access. The same lines always give the same records, in one read or line by line; a property test feeds random splits.

A *context* is one file: the conversation, or one subagent. Contexts are independent of each other but for the turn a subagent belongs to.

## 1. Requests

- Records `type: "assistant"` are grouped by `message.id` (else `requestId`); the figures are those of the record with the most `output_tokens`. Skipped: `model: "<synthetic>"`, `isApiErrorMessage`, all figures 0.
- `cache_creation.ephemeral_5m_input_tokens` and `…_1h_…` give the two write kinds; without them all of `cache_creation_input_tokens` is `write_5m`.
- A request is *complete* when a record of its id has a `stop_reason`, or another record follows it.
- *Made at*: the time of the last `user` or `attachment` record before its first record; without one its own.
- Copied: an id that an older conversation on this daemon has (a fork). It builds the context but gives no record and no entry. Conversations are read in the order in which their files were made.
- A line that is not JSON, or an assistant record without usable figures, marks the session *incomplete* (`unreadable`); reading goes on. Unknown `type`s are skipped without a mark.

## 2. Texts and their owners

Each record between two requests gives *blocks* `{owner, estimate}`. `estimate = ceil(bytes / 2.26)`, or `/ 2.12` when the text is code (starts with `{` or `[`, or over 3% of its first 4,000 characters are `{}();=<>[]/\|`), plus 30 for a message or tool result; an image is 1,500. The constants stand in
one place and are set by the recorded sizes test (SC-004).

| Record | Owner |
|---|---|
| launch note piece (system prompt) | as noted: `Micold/RolePrompt`, `Harness/PromptExtension`, `Harness/AddedInstructions` |
| `prompt_snapshot.systemPrompt`, all its bytes less those of the pieces | `ClaudeCode/OwnInstructions` |
| `prompt_snapshot.tools[]`, each | `ClaudeCode/Tool/<name>` |
| `instructions.files[]` | type `User` or outside the repository: `ClaudeCode/UserConfiguration/<name>`; else `Harness/Instructions/<path>` |
| `skill_listing`, `agent_listing_delta`, each line | the skill's or agent's owner (below), `Skill` or `Agent` |
| `deferred_tools_delta`, each name | the tool's owner |
| tool result `tool_reference` | the tool's owner; estimate = its size in the launch note, else 400 |
| `isMeta` user record with `sourceToolUseID` of a `Skill` call; `invoked_skills` | the skill's owner |
| `hook_*` attachments with a text | `Hook/<hookName>`, owner by the launch note, else `Harness` |
| tool result of a file or program of the flow, or of a harness file | see *Files* |
| any other tool result | `Conversation/ToolOutputs/<tool>` |
| user text | each occurrence of a runtime text (`RUNTIME_TEXTS`: `pointer_text`, the fixed sentences of `briefing.rs` and of a returned task) is `Micold/RuntimeMessages`, the rest `Conversation/Messages` |
| the answer of the request before | `Conversation/Answers`, estimate = its `output_tokens` |
| anything else with a text | `ClaudeCode/OwnInstructions` |

*Skills and agents*: a name with `micold-flow:` is Micold's (`FlowInstructions`), with `project-additions:` the project's; else by where the launch note found it: under the repository (`.claude/skills`, `.claude/agents`) the project's, in the user's directory `UserConfiguration`, else Claude Code's.
*Servers*: `micold` is Micold's (`Tool/<name>`); `micold-<upstream>`, those of `.mcp.json` and of the additions are the project's (`McpServer/<server>`); those of the user's own file `UserConfiguration`.
*Files*: a `Read` of a file that is an owner's (an instruction file, a skill, `.micold/`) has that owner. A shell call of `micold-flow`: for each file `.micold/flow/**/instructions.md` whose trimmed text the output contains, that many bytes are `Harness/FlowStep/<step>`, the rest `Micold/FlowStep`.
In a coordinator's session `Harness` is its state area; the client names it so.

A block that is a tool result is also a *tool output* of its tool, whatever its owner (FR-012, FR-014). The return of an `Agent` call and a `<task-notification>` with its `<result>` are the subagent's *return*.

## 3. Fitting to the reported figures

`T(i) = input + write + read` of request *i*. The context is a list of blocks in the order sent: tools, system prompt, startup texts, messages. Invariant after every step: **the sizes of the blocks sum to T(i)**.

```text
new = blocks since the last request
boundary = first request | compaction or clear since | a new launch note with other pieces
if boundary: drop all blocks that are not startup blocks (first request: all); replace those of the launch note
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

**Example.** Role prompt 2,000, own instructions 9,000, tools 6,000, CLAUDE.md 1,500, prompt 500 (estimates), `T(1) = 20,000`, all `write_1h`. E = 19,000, boundary: 1,000 *not explained*. The answer has 300 output and calls `Bash`; its result is estimated at 2,400; `T(2) = 23,000`: `read` 20,000, `write_1h` 3,000.
room = 3,000, E = 2,700 ≤ room ≤ 5,400: answer 333, result 2,667. Over both requests `Micold/RolePrompt` has 2,000 written + 2,000 read = 4,000 tokens, weighted 2,000 × 2 + 2,000 × 0.1 = 4,200.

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

A turn is *closed* when its `result` came, or the session's activity became idle, or the next one starts, or the process is gone. Requests of the main conversation are sent when their turn is closed; those of a subagent as soon as they are complete, with the opener and turn of the turn that started it.

At the close, per model, the excess (research R3) is split among the turn's known main requests of that model, each kind by their size in that kind, `output` by the size of their answers, equally if all are 0. It is added to their figures: `output` to `Answers`, the rest to `NotExplained`. With no such request it becomes a record of its
own at the turn's end, id `excess:<conversation>:<turn>:<model>`. In a fork the first reading of `modelUsage` gives the start value and no excess.

**Example.** Known: two requests with 100 and 300 output, reported 1,001 more than known in all: split(1,001; 100, 300) = 250, 751.

## 6. Labels

Only these leave the analysis: tool, server, skill, agent, hook, model and effort names; a path, relative to the repository or state area, else with the home as `~`; for a web page its origin; for a shell call `program` or `program subcommand`. The program is the base name of the first word after variables, `cd … &&`, `sudo`, `env`, `time`;
it must match `[A-Za-z0-9._+-]{1,40}`, else `other command`. The subcommand only for `git gh cargo npm pnpm yarn mise kubectl helm docker podman go make`, under the same pattern and not starting with `-`. Every label goes through `secret_mask` and is cut to 160 bytes in the middle; `*` becomes `_`.
