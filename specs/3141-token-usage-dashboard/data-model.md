# Data model: token use (#3141)

## Migration 0047 (`token_use`), both dialects

The next free number is 0047 (0046 is the last on main); if another branch takes it, the next free one at the merge. Same text in `migrations/sqlite` and `migrations/postgres`, but for the first comment. They are part of the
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

No foreign key: history outlives project, coordinator, daemon and task. Nothing deletes a row. *Open* is the absence of a mark.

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
pub struct Owner { pub source: Source, pub part: PartKind, pub name: String }   // name: '' when there is one of it

pub enum Part { Plan, Implementation, Ci, CiFixes(u32 /* round, from 1 */), ReviewChanges, ConflictFixes, ReviewAndShip, Other,
                User, WorkerQuestions, WorkerReports, ReturnedWork, OtherEvents, Start, Unknown, None }
pub enum Rule { OversizedOutput, ReadAgain, NeverUsed, CacheRebuilt, SubagentReturn, CiFixes }
```

### `DayUse`: the body of a `token_use_days` row

Serialized with `serde_json`, `"v": 1`; short field names as given in brackets.

| Field | Key | Value (added up) | Limit |
|---|---|---|---|
| `parts` (`p`) | `Part`, model, effort | `Kinds`, requests | 200 cells, then the smallest go to the model `*other*` of their part |
| `turns` (`t`) | `Part` | turns that started this day | – |
| `subagents_total` (`sa`) | – | `Kinds` | – |
| `excess` (`x`) | – | `Kinds` that R3 shared out: said as *estimated split* | – |
| `sources` (`s`) | `Owner` | `Kinds` | 100 names per `PartKind`, then *other names* |
| `tools` (`o`) | tool | calls, failed, added, carried, their weighted sums | 100 names |
| `failed_outputs` (`f`) | tool | added + carried of failed calls | with `tools` |
| `used` (`u`) | `PartKind`, name | uses | 100 names per kind |
| `startup` (`b`) | `Owner` | tokens in the first request of a context, contexts | with `sources` |
| `savings` (`g`) | `Rule`, key, owner | cases, tokens, weighted, largest case (id, label) | 100 keys per rule |
| `outputs` (`lo`) | tool call id | `Entry` | 40, then `cut` |
| `reads` (`lr`) | context, file | `Entry` | 40 |
| `rebuilds` (`lb`) | request id | `Entry` | 40 |
| `compactions` (`lc`) | record id | `Entry` | 40 |
| `agents` (`la`) | agent id | `Entry` | 60 |
| `peak` (`k`) | – | the largest context, with its time (max, not a sum) | – |

A limit of names is applied after each merge: at more than 120 names of a kind the smallest go into the name `*other*` until 100 are left. `*other*` is a name no label can have (labels never hold `*`). A key of `savings` folds the same way. Lists drop their
smallest. A test builds the worst body (all limits, labels of the longest allowed 160 bytes) and asserts ≤ 200 KB.

`Entry` = `{ id, request_id, began_at, label, context, tokens, requests, carried, weighted, extra }`; `extra` by kind: rebuild `{cause, owner}`, compaction `{before, after, trigger}`, agent `{agent_type, own: Kinds, returned, model}`, read `{reads}`.
An entry replaces the stored one of its id when its `requests` is not smaller; it is never added.

## What is derived, not stored

| Thing | From |
|---|---|
| A task's use | all days of the sessions with its `task_id` |
| CI fix rounds | cells `CiFixes(n)` |
| *Never used* | `startup` and `used` over the period |
| Task ended, started | `queue_tasks.phase` in `done`, `failed`, `cancelled`; `started_at` |
| Before and after | contracts/client-api.md §4 |

## State of the daemon (may be lost; only costs work)

`<data_dir>/token-use/<session>.json`, written whole and renamed, sizes and ids only:

- `launches`: the launch notes, `{at, conversation, terminal, role, pieces: [{owner, bytes, code}], tools: [{name, bytes}], servers: {name: source}, skills: {name: source}, agents: {name: source}, hooks: {name: source}}`;
- `conversations`: `[{id, cwd, config_dir}]`, also those that `/clear` left;
- `excess`: what each turn was given, `[{turn, model, kinds}]`, written **before** the turn is sent;
- `stored`: per context file, how many of its requests the orchestrator has confirmed.

Lost `stored`: everything is sent again, nothing counts twice. Lost `launches`: Micold's prompt counts as Claude Code's own instructions for the days not sent yet.
