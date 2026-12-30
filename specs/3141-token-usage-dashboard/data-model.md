# Data model: token use (#3141)

## Migration 0049 (`token_use`), both dialects

The next free number is 0049 (main has 0048_more_follows); if another branch takes it, the next free one at the merge. Same text in `migrations/sqlite` and `migrations/postgres`, but for the first comment. They are part of the
database, so of its backup (FR-001).

```sql
ALTER TABLE board_moves ADD COLUMN at_ms BIGINT;            -- null in old rows: at * 1000
CREATE TABLE token_use_sessions (
  tenant_id TEXT NOT NULL, session_id TEXT NOT NULL, daemon_id TEXT NOT NULL,
  project TEXT,                -- registry identity; null for a coordinator
  coordinator_id TEXT,         -- the session IS this coordinator's
  handed_by TEXT,              -- the coordinator that handed out its task
  task_id TEXT, unit_id TEXT,
  terminal BIGINT NOT NULL DEFAULT 0,
  first_at BIGINT NOT NULL, last_at BIGINT NOT NULL,        -- Unix ms, of its requests
  at_least BIGINT NOT NULL DEFAULT 0,                       -- the last batch's; analysis.md §5
  incomplete TEXT, incomplete_at BIGINT,                    -- reason; time of the last collected turn
  PRIMARY KEY (tenant_id, session_id));
CREATE INDEX token_use_by_project ON token_use_sessions (tenant_id, project, last_at);
CREATE INDEX token_use_by_coordinator ON token_use_sessions (tenant_id, coordinator_id);
CREATE INDEX token_use_by_task ON token_use_sessions (tenant_id, task_id);
CREATE INDEX token_use_by_handed ON token_use_sessions (tenant_id, handed_by, last_at);
CREATE TABLE token_use_days (
  tenant_id TEXT NOT NULL, session_id TEXT NOT NULL, day BIGINT NOT NULL,   -- days since 1970-01-01 UTC
  body TEXT NOT NULL, PRIMARY KEY (tenant_id, session_id, day));
CREATE TABLE token_use_requests (
  tenant_id TEXT NOT NULL, request_id TEXT NOT NULL, session_id TEXT NOT NULL,
  PRIMARY KEY (tenant_id, request_id));
CREATE TABLE token_use_marks (
  tenant_id TEXT NOT NULL, subject TEXT NOT NULL,           -- 'project' or 'coordinator'
  subject_id TEXT NOT NULL, rule TEXT NOT NULL, key TEXT NOT NULL,
  state TEXT NOT NULL,                                      -- 'done' or 'not_useful'
  done_on BIGINT,                                           -- day; only for 'done'
  set_by TEXT NOT NULL, set_at BIGINT NOT NULL,
  PRIMARY KEY (tenant_id, subject, subject_id, rule, key));
```

No foreign key: history outlives project, coordinator, daemon and task. Nothing deletes a row of history. *Open* is the absence of a mark: taking a mark back deletes its row.

## Types (`crates/micold-core/src/sessions/token_use/`)

```rust
/// Token counts of requests. All sums are exact integers.
pub struct Kinds { pub input: u64, pub write_5m: u64, pub write_1h: u64, pub read: u64, pub output: u64 }
// total = sum of all five. The page shows four kinds: input, written (5m + 1h), read, output.
// weighted, in THOUSANDTHS of a token, an integer:
//   1000*input + 1250*write_5m + 2000*write_1h + 100*read + 5000*output

pub enum Source { Micold, Harness, ClaudeCode, Conversation }
pub enum PartKind {
  // Micold
  RolePrompt, Tool, FlowInstructions, FlowStep, RuntimeMessages,
  // Harness (FlowStep too)
  Instructions, PromptExtension, AddedInstructions, Skill, Agent, Hook, McpServer,
  // Claude Code (Tool too)
  OwnInstructions, UserConfiguration, NotExplained,
  // Conversation
  Messages, Answers, ToolOutputs }
/// What a name names; *not used* and NeverUsed look at Tool, Server, Skill and Agent only.
pub enum Thing { Tool, Server, Skill, Agent, Hook, File, Command, Step, Other }
pub struct Owner { pub source: Source, pub part: PartKind, pub thing: Thing, pub name: String }   // name: '' when there is one of it

pub enum Part { Plan, Implementation, Ci, CiFixes(u32 /* round, from 1 */), ReviewChanges, ConflictFixes, ReviewAndShip, Other,
                User, WorkerQuestions, WorkerReports, ReturnedWork, OtherEvents, Start, Unknown, None }
pub enum Rule { OversizedOutput, ReadAgain, NeverUsed, CacheRebuilt, SubagentReturn, CiFixes }
```

### `DayUse`: the body of a `token_use_days` row

Serialized with `serde_json`, `"v": 1`, rows as arrays. Each name stands once, in `n`; everything else has its index there. A row of `n` is one string: the kind as a base-36 digit, then the name.

| Field | Row | Limit |
|---|---|---|
| `n` | thing (or model, effort), name | **100 names per `Thing`**, then `*other*`; not for `Step` and `Other` (Micold's own few) |
| `p` parts | `Part`, round, model, effort, `Kinds`, requests | 100, then the smallest go to the model `*other*` of their part; a part is never folded |
| `t` turns | `Part`, turns that started this day | – |
| `sa`, `x` | `Kinds` of all subagents; `Kinds` that R3 gave as excess (said as *estimated split*) | – |
| `s` sources | `Owner`, `Kinds`, startup tokens, contexts with it at the start, uses | by names |
| `o` tools | tool, calls, failed, added, carried, their two weighted sums, added + carried of failed calls | by names |
| `g` savings | `Rule`, key (a name), owner, cases, tokens, weighted, id of the largest case and its size (of its first request; a rebuild, which has no tokens: its weighted) | by names |
| `lo` outputs, `lr` reads, `lb` rebuilds, `lc` compactions, `la` agents | `Entry` | 20 each, the smallest go, and `cut` says so |
| `k` peak | the largest context and its time (a maximum, not a sum) | – |

*Folding*: after each merge, a `Thing` with more than 100 names gives its smallest to `*other*`, in all fields at once, rows of the same owner added up. Smallest: by all tokens of the name in `s`, `o` and `g`; names with uses go last, so that *not used* stays true. `*other*` is a name no label can have. The view shows the 20 largest outputs, so 20 of a day are enough.

*The worst body*, compact JSON, tokens of 10 digits, weighted sums of 13, names of 64 bytes and paths of 96:

| Field | Rows × bytes | Bytes |
|---|---|---|
| `n` | 6 × 101 × 67, 101 × 99, 50 models, efforts and steps × 51 | 53,400 |
| `p` | 100 × 76 | 7,600 |
| `s` | 749 × 78 (6 things × 101, the outputs of 101 tools, 42 others) | 58,400 |
| `o` | 101 × 79 | 8,000 |
| `g` | 412 × 95 (tools, commands, files, agents × 101, 8 causes) | 39,100 |
| lists | 100 × 302 | 30,200 |
| `t`, `sa`, `x`, `k`, keys | | 400 |
| **sum** | | **197,100** of 200,000 |

Commands stand in `n` and `g` only. A test builds this body and asserts the bound.

`Entry` = `[id, request_id, began_at, label, context, tokens, requests, carried, weighted, extra]`; the label stands in it (it need not be in `n`), ids are at most 40 bytes; `extra` by kind: output the tool (its place in `n`; `*other*` when it is not there), rebuild `cause, owner`, compaction `before, after, trigger`, agent `type, own total, returned, model`, read `reads`. Id: the tool call's (a read: that of its first), the request's, the record's or the agent's.
An entry replaces the stored one of its id when its `requests` is not smaller; it is never added.

## What is derived, not stored

| Thing | From |
|---|---|
| A task's use | all days of the sessions with its `task_id` |
| CI fix rounds | cells `CiFixes(n)` |
| *Not used*, *Never used* | startup tokens and uses in `s`, by `Owner`, over the period |
| Task ended, started | `queue_tasks.phase` in `done`, `failed`, `cancelled`; `started_at` |
| Before and after | contracts/client-api.md §4 |

## State of the daemon (may be lost; only costs work)

`<data_dir>/token-use/<session>.json`, written whole and renamed, sizes and ids only:

- `launches`: the launch notes, `{at, conversation, terminal, role, pieces: [{owner, bytes, code}], tools: [{name, bytes}], servers: {name: source}, skills: {name: source}, agents: {name: source}, hooks: {name: source}}`;
- `conversations`: `[{id, cwd, config_dir}]`, also those that `/clear` left;
- `excess`: per conversation `{start: null or {reported: {model: kinds}, known: {model: kinds}, given: index in `given` from which sums count}, restart: bool, killed: [request ids at which *Killed* was judged, so a replay does not judge again], read_to: id of the last request before the last reading, given: [{turn, model, kinds, own_id}]}`, written **before** the records are sent; made empty with the launch note or at `/clear` while the conversation has no closed turn; `restart` when the next reading is a new start (analysis.md §5, *Start*); what was given before the last `start` stays in the list, to send the same records again, but is no longer summed; `own_id` when it became a record of its own;
- `stored`: the ids of the requests the orchestrator has confirmed (a record does not say which subagent's file it is from, so a count per file cannot be kept).

Lost `stored`: everything is sent again, nothing counts twice. Lost `excess`: the next reading is the start (analysis.md §5, *Start*): an excess not sent yet is missing and the session says *at least*, nothing counts twice. Lost `launches`: Micold's prompt counts as Claude Code's own instructions for the days not sent yet.
