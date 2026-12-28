# Feature Specification: Token use of tasks, projects and coordinators, by phase, source and tool, with suggested changes

**Feature Branch**: `claude/project-thread-duu3a2` (spec number = issue number)

**Created**: 2026-12-28

**Status**: Draft

**Input**: Issue #3141 "Token usage dashboard: Micold vs project harness, per task phase, tool outputs, suggested changes", verbatim in
[Input](#input-issue-3141-verbatim). jaro, 2026-12-28: "I would like to have analyze how much tokens is consumed by project harness and how much is
injected by micold; how much tokens was consumed per task by plan, implementation, CI and CI fixes; how much tokens is used to parse tool outputs.
Suggest more to perform more detailed tuning and suggested changes", then "start work on it". The same day: "it should also analyze the coordinator", "not only workers".

**Builds on**: #944 (usage in a structured session), #2814 (the board and its phases), #2894 (role prompts), #2915 and #2968 (worker pods that come and go),
#2996 (model, effort and additions of a project's workers). All are on main; #2968 has a second milestone to come, which this does not wait for.

## Terms

*Task*, *phase*, *worker*, *return* and *report* mean what they mean in #2814; *session* and *subagent* what they mean in #944.

- **Request**: one call of a session or of one of its subagents to the model. It sends the whole context again.
- **Tokens**: the sum, over the requests, of the four kinds that Claude Code reports: new input, input written to the cache, input read from the cache,
  and output. A text of 1,000 tokens that is sent in 50 requests therefore counts 50,000.
- **Weighted tokens**: the same requests with each kind weighted by its price relative to new input: a cache read 0.1, a cache write 1.25 (5 minutes)
  or 2 (1 hour), output 5. It says what the tokens cost in comparison, for one model.
- **Reported** figure: one that Claude Code gave. **Estimate**: one that Micold derived from the size of a text.
- **Source**: whose text it is: *Micold*, *project harness*, *Claude Code*, *conversation* (FR-009).
- **Startup cost**: the context of the first request of a session or subagent, without the task or prompt it was given.
- **Carrying cost** of a tool output: its size times the number of later requests that sent it again. Weighted, each of these times counts 0.1, or the cache-write weight in a request that rebuilt the cache;
  the size itself, when the output is added, counts with the cache-write weight.
- **Coordinator view**: the token use of a coordinator, over all its sessions together. **Harness of a coordinator**: the instruction files, prompt extension, skills, agents, hooks and servers of its state area.

## Clarifications

### Session 2026-12-28

- Q: Are only workers analyzed, or the coordinator too? → A: The coordinator too, with everything a task or a worker's session has: totals, sources, tool outputs, measurements and suggestions. _(decided by user: "it should also
  analyze the coordinator", "not only workers")_
- Q: Which model does which work of this feature? → A: Opus writes the spec and the plan, Sonnet does the implementation tasks. _(decided by user; process only, no requirement)_
- Q: A coordinator's tokens belong to no phase of a task. How are they split instead? → A: By what started the turn: the user, a worker, returned work, another event of the runtime, the start of the session, or unknown. _(agent-resolved:
  crates/micold-core/src/coordination/message.rs#MessageKind; the coordinator only gets a pointer to its inbox, so a turn has one start)_
- Q: Whose is the harness of a coordinator, which may have several projects or none? → A: Its own: what its state area holds. A project's files that it reads are tool outputs. _(agent-resolved: docs/user-guide/coordinators.md#the-state-area)_
- Q: What does a coordinator's before and after compare, when it has no tasks? → A: Its days, by tokens per turn, so that a busy day is not taken for an expensive one. _(agent-resolved: FR-024)_
- Q: Where does the part of a turn's reported tokens go that no single request explains, when the turn crosses a move of the task or midnight? → A: It is shared among the known requests of the turn by their sizes, and counts where they count. _(agent-resolved: FR-010;
  a worker reports its pull request within a turn, so putting all of it on one side would be wrong)_
- Q: May the savings of several suggestions be added up? → A: No. They can overlap (a CI fix round also carries an oversized output); the page says so and shows no sum. _(agent-resolved: taking the overlap out needs a record of every request)_
- Q: Where does the user see it? → A: On a page **Token use** for a project or a coordinator, and in the same form for one task and one session, opened from
  there. It is not called *Tokens*: that is the page of access tokens in Settings. _(agent-resolved: docs/user-guide/web-client.md#tokens)_
- Q: Which number is "tokens"? → A: The sum of the four kinds Claude Code reports, with the kinds shown apart and the weighted figure beside it: nearly all tokens of a
  long session are cache reads at a tenth of the price, so the plain sum alone would point at the wrong thing. _(agent-resolved: scripts/autopilot/autopilot-tokens.py cost_eq)_
- Q: The issue names five parts of a task. Where do tokens outside them go? → A: Into three more parts: fixes of merge conflicts, review and ship, and other. Without them
  the parts would not add up to the total. _(agent-resolved: crates/micold-core/src/coordination/board.rs#MoveCause)_
- Q: Is the user's own Claude Code configuration on a daemon's machine part of the project harness? → A: No, the project does not own it. It counts as Claude Code, with a line
  of its own. _(agent-resolved: the issue names CLAUDE.md, skills, agents, hooks and MCP servers of the project)_
- Q: Whose is a text that the project wrote and Micold delivers (its role prompt extension, its flow steps, its added instructions, skills, hooks and servers)? → A: The
  project's. _(agent-resolved: docs/user-guide/coordinators.md#additions-to-the-harness)_
- Q: Can "tokens used to parse tool outputs" be measured? → A: As what the outputs add to the context and what carrying them costs. How much of the model's own output is about
  a tool output is not reported by anybody; the page says so. _(agent-resolved: issue #3141, scope)_
- Q: How long is the history kept? → A: Without a limit in time, with a bound on what one session may take (FR-006). _(agent-resolved: state of the orchestrator must never be lost)_
- Q: What of sessions from before the upgrade? → A: One whose files are still there when its daemon links is collected whole; for others the page says that nothing was recorded.
  _(agent-resolved: the daemon still holds what is needed, and nobody else does)_
- Q: What does "before and after can be compared" mean? → A: The user marks a suggestion as done, with a date; the page then compares the tasks before and after it. _(agent-resolved:
  FR-024; nothing applies a suggestion by itself, so only the user knows the date)_
- Q: Where is the token use of a coordinator or project that was removed? → A: It is kept and stays readable at its address; a task still leads to the coordinator that handed it out. It is in no list. _(agent-resolved: FR-001, FR-017)_
- Q: What happens to a suggestion in the list once it is done or not useful? → A: It leaves the open suggestions for a list of its own state, and does not open again by itself; a done one that still occurs says so there. _(agent-resolved: US8.4; a decision of the
  user is not undone by the page)_
- Q: What of a session on a daemon that is older than this feature, or of another AI CLI? → A: The old daemon's sessions are collected after its upgrade, like those from before. Another AI CLI's session says that its token use is not recorded. _(agent-resolved: issue #3141, scope: other AI CLIs
  are out)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Where a task's tokens went, also after its worker is gone (Priority: P1)

A task is merged and its worker's pod is removed. The user wonders why it was expensive, opens it and sees its total and how much went into the plan, the
first implementation, waiting for CI, fixing failed checks and changes asked for in the review.

**Why this priority**: today the figures vanish with the worker. Without a lasting record nothing else here can exist, and the split by phase is
useful by itself.

**Independent Test**: let a task run through plan, implementation, a failed check, a fix and its merge; release its worker, restart the orchestrator, and read its
figures.

**Acceptance Scenarios**:

1. **Given** a task whose worker was released with its pod and files, **When** the orchestrator has restarted and the user opens the task's token use, **Then** its
   total and its parts are the same as before the release.
2. **Given** a task that came back once from failed checks, **When** its token use is shown, **Then** *CI fixes* has the tokens from that return to the next
   report, *Implementation* those before the first report, and all parts add up to the total exactly.
3. **Given** a task that came back because a reviewer asked for changes, **When** it is shown, **Then** those tokens are under *Review changes*, not under *CI fixes*.
4. **Given** a worker that used subagents, **When** its task is shown, **Then** their tokens are in the total and in the part during which they ran, and are listed apart.
5. **Given** a running worker, **When** a turn of it ends, **Then** the task's figures include that turn within 30 seconds, without a reload.
6. **Given** a task that two workers in turn worked on, **When** it is shown, **Then** both sessions count and each is listed with its own total.
7. **Given** a task from before this feature whose worker is gone, **When** it is opened, **Then** it says that no token use was recorded, and shows no zero.

---

### User Story 2 - What Micold adds and what the project's harness adds (Priority: P1)

The user tunes prompts and skills and wants to know whose text fills the context: Micold's role prompt and tools, the project's CLAUDE.md, skills and MCP servers,
Claude Code's own instructions, or the conversation.

**Why this priority**: the user's first question. It says on which side a change pays off.

**Independent Test**: run a session in a project with a CLAUDE.md, a skill and an MCP server, and compare the four shares with the total that Claude Code reported.

**Acceptance Scenarios**:

1. **Given** a finished session, **When** its sources are shown, **Then** *Micold*, *Project harness*, *Claude Code* and *Conversation* add up exactly to the total
   that Claude Code reported, and every estimated figure is marked as an estimate.
2. **Given** a worker with Micold's role prompt, tools and flow, **When** *Micold* is opened, **Then** role prompt, tool definitions, flow steps and
   runtime messages are listed with their tokens.
3. **Given** a project with a CLAUDE.md, a skill that was used, an agent, a hook that added text and an MCP server, **When** *Project harness* is opened, **Then** each
   is listed by its name with its tokens.
4. **Given** a project that extends the worker's role prompt and adds a flow step, **When** the sources are shown, **Then** those texts count as *Project harness*, and
   Micold's own part of the prompt and the flow as *Micold*.
5. **Given** two sessions that differ only in 2,000 more tokens of CLAUDE.md, **When** they are compared, **Then** the difference shows under *Project harness*.

---

### User Story 3 - What tool outputs cost (Priority: P1)

The user sees that a session is large and wants to know which tool filled it, and which single outputs were the worst.

**Why this priority**: the user asked for it, and tool outputs are what a harness can shrink most directly.

**Independent Test**: run a session that prints one very long output early, reads one file three times, and goes on for some requests; check the figures of that output, file and tool.

**Acceptance Scenarios**:

1. **Given** a task whose session used several tools, **When** its tool outputs are shown, **Then** each tool has its number of calls, the tokens its outputs added
   and their carrying cost, and the tools are ordered by the sum of both.
2. **Given** the same task, **When** the largest outputs are shown, **Then** up to 20 are listed with the tool, what it was called on, the size, the number of requests that carried it, and
   the carrying cost.
3. **Given** a file that was read three times with no change in between, **When** repeated reads are shown, **Then** the file is listed with the number of reads and the tokens of the repeats.
4. **Given** an output of 10,000 tokens that 20 later requests carried before a compaction, **When** it is shown, **Then** its carrying cost is 200,000 tokens; requests after the compaction do not count.
5. **Given** any of these views, **When** the user opens its help, **Then** it says that the model's own reasoning about an output is not included and cannot be separated.

---

### User Story 4 - What a coordinator uses, and for what (Priority: P1)

A coordinator runs for weeks, wakes for every report and carries a long context. The user wants to know what it costs next to the workers it directs, what wakes it, whose text fills it, and what to change.

**Why this priority**: the user asked for it in these words. A coordinator is the longest session there is, and its cost shows under no task.

**Independent Test**: let a coordinator answer a user's message, hand out a task, take a worker's question, a failed check and a report, and read a 30,000-token file early on. Restart the orchestrator, open its token use, and compare the parts and sources with the total
that Claude Code reported.

**Acceptance Scenarios**:

1. **Given** a coordinator with one session replaced by another, **When** the orchestrator has restarted and its token use is opened, **Then** it has one total over both sessions, with the four kinds and the weighted figure, and each session is listed with its own.
2. **Given** turns started by a user's message, a worker's question, a worker's report and a failed check, **When** the coordinator's parts are shown, **Then** each part of FR-007 has the tokens and the number of its turns, and the parts add up to the total exactly.
3. **Given** a coordinator with Micold's role prompt and tools and an instruction file in its state area, **When** its sources are shown, **Then** role prompt, tool definitions and runtime messages are listed under *Micold*, the file under *Harness*, and the four sources add up
   exactly to the total.
4. **Given** a coordinator that read its inbox and a long file, **When** its tool outputs are shown, **Then** each tool, Micold's own included, has its calls, size and carrying cost, and the largest outputs are listed as in US3.
5. **Given** a coordinator that paused longer than its cache lives and was compacted, **When** its measurements are shown, **Then** the rebuild, the startup parts never used, the peak context, the compaction, the subagents and the failed tool calls are there as in US6.
6. **Given** the 30,000-token output, carried by 20 requests, **When** the coordinator's suggestions are shown, **Then** one names it, with owner and expected saving; a coordinator with short outputs only has none.
7. **Given** a coordinator whose tasks ran in the period, **When** its token use is shown, **Then** the total of the tasks it handed out stands beside its own, named as not part of it.

---

### User Story 5 - Which tasks and phases of a project are expensive (Priority: P2)

The user looks at a project over the last 30 days: how much was used, by which phase, source and tool, and which tasks stand out.

**Why this priority**: tuning a harness needs the pattern over many tasks; it is built from what US1 to US3 record. The page is the one of US4, for a project.

**Independent Test**: with five recorded tasks and one session without a task in two projects, compare the project's figures with the sums of its own.

**Acceptance Scenarios**:

1. **Given** a project with recorded tasks, **When** its token use is opened, **Then** it shows the total of the period, the same split by phase, source and tool, and the tasks with their totals, sorted by total and sortable
   by date and by each part.
2. **Given** sessions of the project that belong to no task, **When** it is shown, **Then** they are listed as such and count in the total, under no phase.
3. **Given** the periods 7, 30 and 90 days and all, **When** one is chosen, **Then** only requests made in it count, everywhere on the page.
4. **Given** a project whose tasks a coordinator handed out, **When** its token use is shown, **Then** the coordinator's own tokens are not in the total, and the page says so with a link to them.
5. **Given** a task or session in the list, **When** it is chosen, **Then** its own token use opens, and Back returns to the same period and sorting.

---

### User Story 6 - Measurements for tuning (Priority: P2)

The user wants to know why a session is expensive: a start full of tools that are never used, a cache that was rebuilt after a pause, a context that ran full, a subagent that
returns a book.

**Why this priority**: the user asked for more than the totals. Each of these has a known remedy.

**Independent Test**: run a session that pauses longer than its cache lives, changes its model, is compacted, starts a subagent and has a failed tool call, and find each of them.

**Acceptance Scenarios**:

1. **Given** a session whose cache was rebuilt, **When** its measurements are shown, **Then** each rebuild has its time, the tokens written again and its cause: a pause, a changed model or
   effort, a compaction or *clear*, or unknown.
2. **Given** a session, **When** its startup cost is shown, **Then** it is split by source and named part, and each tool definition, MCP server, skill and agent that the session never used is marked *not used*.
3. **Given** a session, **When** its context is shown, **Then** the peak size is there, and each compaction with the size before and after it.
4. **Given** a session with subagents, **When** they are shown, **Then** each has its type, its own tokens, and the size of what it returned.
5. **Given** failed tool calls, **When** they are shown, **Then** they are counted by tool, with the tokens that their outputs added and cost to carry.
6. **Given** a task, **When** it is shown, **Then** the number of its CI fix rounds is there with the tokens of each, and each part of the task names the models and efforts that worked in it, with their tokens.

---

### User Story 7 - Suggested changes with a figure (Priority: P2)

Instead of reading tables the user gets a short list: what to change, where, and how many tokens it would have saved.

**Why this priority**: it turns the figures into action; it needs US2, US3 and US6.

**Independent Test**: run one session with a 30,000-token output that 20 requests carry, and one of short outputs. The first has a suggestion that names the output, the second has none.

**Acceptance Scenarios**:

1. **Given** a session with an oversized tool output, **When** its suggestions are shown, **Then** one names the tool and what it was called on, says what to change, whether
   the change belongs to Micold or to the project, and the tokens it is expected to save.
2. **Given** a session with no finding over the bounds of FR-021, **When** it is shown, **Then** it says that nothing stands out, and gives no suggestion.
3. **Given** findings with the same key (FR-021) in several tasks of a project, **When** the project is shown, **Then** they are one suggestion with the number of tasks and the sum of their savings.
4. **Given** an owner or operator, **When** they mark a suggestion of a project or coordinator as not useful, **Then** it no longer shows there, and they can bring it back.
5. **Given** a viewer, **When** they open the page, **Then** they see all of it and cannot mark anything.

---

### User Story 8 - Did the change help? (Priority: P3)

The user limited a chatty command last week and wants to see whether tasks became cheaper.

**Why this priority**: closes the loop, but is of use only after changes were made and tasks ran.

**Independent Test**: mark a suggestion as done at a date with four recorded tasks before it and three after it; read both sides.

**Acceptance Scenarios**:

1. **Given** a suggestion that was marked done with a date, **When** at least three tasks started after it, **Then** it shows, before and after, the median per task of the finding's expected saving and of the total, and the difference.
2. **Given** fewer than three such tasks on one side, **When** it is opened, **Then** it says how many are missing, and shows no difference.
3. **Given** a done suggestion of a coordinator, **When** it had turns on at least three days on each side of the date, **Then** the same is shown with the median over days of the tokens per turn.
4. **Given** a done suggestion whose finding still occurs in work that started after its date, **When** the project or coordinator is shown, **Then** it is listed as still occurring.

---

### Edge Cases

**Empty input**

- A task that never had a worker, and a project or coordinator with no request in the period: the page says so and shows no zeros or empty charts.
- A session of another AI CLI, or of a daemon that is not upgraded yet: it says that nothing is recorded, and why; its task's total is marked *incomplete*.
- A turn that ended before any answer, or an answer that the CLI made itself with no model: it counts nothing.
- A session with one request: it has a startup cost and no carrying cost.
- A part of a task with no tokens (a fast-path task has no plan) is left out.

**Failure**

- A worker's pod or daemon is lost before its last turn was collected: what was collected stays, and the session and its task are marked *incomplete* with the time of the last collected turn.
- The daemon is offline, or the orchestrator restarts in the middle of a turn: what is missing is collected after the link is back, and nothing counts twice.
- The orchestrator cannot store what was collected: the session goes on, and it is tried again as long as the daemon has it.
- Claude Code reports no figures for a request, or its files have a line or a format that is not known: the rest counts, and the session is marked *incomplete*.
- The estimates of the known texts are larger than what was reported: they are scaled down to it, so that no share is negative.
- Claude Code reports tokens that no known request explains: FR-010.

**Concurrency (Principle II: multi-session)**

- Several workers, or a session and its parallel subagents, run at the same time: each request counts once, for its own session and task.
- A session is resumed, forked, moved to another daemon or continued in a new pod: requests that its history repeats count once, for the session that made them.
- A task moves while a request runs: the request counts for the part the task was in when the request was made, also when the clocks of the machines differ.
- A subagent goes on in the background after its session's turn, or after the task has moved: each of its requests counts by its own time.
- Two users mark the same suggestion: the last one counts, and both see it.
- A project is removed and added again: its history was kept and shows again.
- A message reaches a coordinator while a turn of it runs: the turn keeps the part it started with. Several messages wait when a turn starts: FR-007.
- A task is put back into **To do** while its worker still runs (rejected, held, no room): what the worker still uses is *Other* until the task is started again; then the table of FR-007 holds as for a first start.
- A task comes back for two causes at once, or a second cause appears while it is already being fixed: the cause of the move counts until the next report.

**Browser differences (Principle VI)**

- The figures can be read without a mouse, on touch and with a screen reader: what a chart shows on hover is also there as text.

## Requirements *(mandatory)*

### Functional Requirements

**Recording**

- **FR-001**: The token use of every Claude Code session that Micold runs (of workers, coordinators and users, structured or in a terminal), with its subagents at any depth, MUST be recorded by the orchestrator and
  MUST outlive the session, its worker, its pod and files, its daemon and coordinator, and restarts and upgrades of the orchestrator. It is part of the orchestrator's backup.
- **FR-002**: Within 30 seconds after a turn ended, and after a subagent that outlives its turn ended, its requests MUST be recorded, as long as the daemon is linked; otherwise within 60 seconds after it has linked again. Each request MUST count exactly once, however often it is
  collected.
- **FR-003**: Before a session's files are removed by Micold (a worker is released, a session or worktree is deleted, a discard), what is not yet recorded MUST be collected. This MAY delay the removal by at most 30 seconds. After that the removal goes on and
  the session is marked *incomplete*.
- **FR-004**: Recording MUST NOT change what a session sends to the model, nor its result, and MUST NOT delay or fail a turn.
- **FR-005**: The record MUST hold only sizes, counts, times and labels. Labels are: names of models, efforts, tools, MCP servers, skills, agents and hooks; file paths; the origin of a web page without
  its path; opaque ids (of sessions, subagents, requests, tasks, users); and for a shell command the name of the program and, for well-known programs, of its subcommand. It MUST NOT hold any text of a prompt, an answer, a tool output or a file, nor any argument of a command. The masking of credentials applies to labels too.
- **FR-006**: The record MUST be bounded by the days on which a session worked, not by its requests: at most 200 KB per session and day (UTC), besides the ids needed to count each request once. Per day these MUST stay exact, whatever the length: the totals, the parts of FR-007, the turns per part,
  the sources and named parts of FR-009, the figures per tool of FR-012, and the figures per key of FR-021. Per day each kind of name (tool, server, skill, agent, file, hook, shell command) MAY be limited to the 100 with the most tokens; the others are then summed as *other names*. Lists of single outputs, reads, rebuilds,
  compactions and subagents MAY be cut, smallest first, and then MUST say so.

**By part**

- **FR-007**: Each request of a task's workers MUST count for exactly one part of the task, by the column the task is in when the request is made and the cause of its last move into **Implement**:

  | Part | Column and cause |
  |---|---|
  | Plan | Plan, also after a plan that proved wrong |
  | Implementation | Implement, entered in any way not named below: from Plan, on the fast path, at a start or a new start |
  | CI | CI |
  | CI fixes | Implement, entered because checks failed |
  | Review changes | Implement, entered because changes were asked for |
  | Conflict fixes | Implement, entered because of a conflict with the base or being behind it |
  | Review and ship | Review and ship |
  | Other | To do, at any time, and after the task's end |

  Each request of a coordinator MUST count for exactly one part of *Coordination*, by what started its turn; a subagent's requests count with the turn that started it:

  | Part | The turn was started by |
  |---|---|
  | User | a message that the user wrote |
  | Worker questions | a question of a worker |
  | Worker reports | a worker's report that it is done |
  | Returned work | failed checks, a conflict, or changes asked for |
  | Other events | any other message of the runtime |
  | Start | the first message of a new session, whatever that message is |
  | Unknown | what cannot be told, for example a turn in a terminal session |

  The first turn of a session is *Start*, whatever else fits it. For every other turn, when the runtime tells the coordinator of several waiting messages at once, the first of these rows that fits one of them has the turn. A turn counts on the day (UTC) and in the part in which it started, also when its requests cross midnight, and each part MUST show its number of turns. Coordination is no part of any task. A session with neither task nor coordinator has no parts.

- **FR-008**: The parts of a task, and those of a coordinator, MUST add up to its total, in every period, for the tokens, for each of the four kinds and for the weighted figure.

**By source**

- **FR-009**: Each request's tokens MUST be shared among four sources, each split into named parts:

  | Source | Holds |
  |---|---|
  | Micold | its role prompts (coordinator and worker); the definitions of its tools; its flow's instructions and steps; the messages that the runtime itself writes into a session, without the text of others in them |
  | Project harness | the project's instruction files (CLAUDE.md and what it includes); its skills, agents, hooks and MCP servers, by name; and what the project wrote and Micold delivers: prompt extensions, flow steps, added instructions, skills, hooks and servers. For a coordinator, called *Harness*: the same of its state area |
  | Claude Code | its own instructions and tool definitions; the user's own configuration on the daemon's machine; what nobody can explain |
  | Conversation | the user's and the coordinator's messages and the task's brief; the model's output; tool calls and tool outputs, except texts that belong to a source above |

  A text MUST have one source in every request that sends it, also when it reaches the model as a tool output (a skill, a step of the flow). The outputs of Micold's own tools, what a coordinator reads from its inbox included, are conversation; the view of *Micold* MUST name their size beside its own parts, as not included, and US3 lists them under their tool.
- **FR-010**: The four shares of a session, a task, a project and a coordinator MUST add up exactly to the total that Claude Code reported. Where a turn's reported figures are higher than the sum of the known requests that they cover, the turn's figures hold: missing output counts as conversation, everything else as *not explained* under
  Claude Code. Each kind of this excess MUST be shared among those requests in proportion to their size in that kind (for output: the size of their answers; equally when all are zero), in whole tokens, and counts for the part, day and model of each. A turn with no known request counts as one request at its end; so does an excess that Claude Code reports only after the turn's requests were recorded (a terminal session reports when it ends). Where the figures are lower, the known requests hold. A figure is shown as reported only when Claude Code gave it; every other one MUST be marked as an estimate, in words and not by colour alone. Where only a lower bound of the output is known, the total MUST say *at least*.
- **FR-011**: When what Micold injects changes with a version, earlier sessions MUST keep the figures of what they were given.

**Tool outputs**

- **FR-012**: For a session, a task, a project and a coordinator the page MUST show, per tool, the calls, the failed calls, the tokens that its outputs added, their carrying cost and the sum. Requests carry an output until a compaction, a *clear* or the end of its context; an output in a subagent counts in that subagent's context only.
- **FR-013**: It MUST list the 20 largest outputs by the sum of size and carrying cost, and the files that were read again although they had not changed since the last read in the same context, with the number of reads and the tokens of the repeats.
- **FR-014**: This is a second view of the same tokens: it MUST NOT be added to the shares of FR-009, and the page MUST say so, and what US3.5 asks.

**Measurements**

- **FR-015**: For a session, a task and a coordinator the page MUST show, and for a project sum up: cache rebuilds with their cause (a rebuild is a request, not the first of its context, that wrote more than half of a context of at least 30,000 tokens; *written again* is what it wrote less what was added since the request before); the startup cost by source and part, with the parts never used; the peak context and the compactions; each
  subagent's tokens against the size of what it returned; failed tool calls; the CI fix rounds and the tokens of each (tasks only); and the models and efforts of each part of a task or coordinator.
- **FR-016**: *Not used* MUST be said only of a part whose use can be seen: a tool that was never called, an MCP server with no tool called, a skill never loaded, an agent never started. Instructions are never marked so.

**The page**

- **FR-017**: The token use of a task MUST open from its card on the board and from its worker's session; that of a session from the session; that of a project and of a coordinator from its own page. Each MUST have its own address that survives a reload. Everybody who may read the task, session, project or coordinator
  MUST be able to read its token use. After a project or coordinator was removed, its token use MUST stay readable at its address, and that of a coordinator from the tasks that it handed out.
- **FR-018**: Every view MUST show the total with its four kinds and the weighted figure. A period (7, 30 or 90 days, or all; 30 at first) applies to projects and coordinators, in whole days (UTC). A coordinator's view MUST show beside its total that of the requests, in the same period, of the tasks it handed out, named as not part of it.
  A request counts on the day it was made, so the carrying cost of an output is spread over the days of its requests. An entry of a list (an output, a repeated read, a rebuild, a compaction, a subagent) and the finding on it belong to the day they began and show whole figures; the page says so.
- **FR-019**: While a session runs, an open view MUST follow it without a reload. Loading, empty, incomplete and failed states MUST each be told apart in words.
- **FR-020**: The page MUST follow the UI design rules, in light and dark, from a phone's width to a wide window. Every text MUST exist in every language of the web client (today English and Polish), numbers in the form of that language.

**Suggested changes**

- **FR-021**: For a session, a task, a project and a coordinator the page MUST suggest changes by exactly these rules, each with the bound under which it stays silent. Findings with the same key are one suggestion per view. The saving is what the change would have saved in the work it was found in, never a forecast:

  | Finding | Key | Bound | Suggested change | Expected saving |
  |---|---|---|---|---|
  | oversized tool output | the tool; for a shell command its program and subcommand | an output over 8,000 tokens | limit or filter that output, or read a part | what exceeds 2,000 tokens of each, and its carrying cost |
  | unchanged file read again | the file, by its path in the repository or state area | 3 reads in one context | say in the instructions what the file is needed for, or keep it in context | the repeats and their carrying cost |
  | startup part never used | the part: tool, server, skill or agent | 1,000 tokens or more, in at least 5 sessions of the project in the period and used in none; for a coordinator: on at least 5 days with requests | remove or disable it, or load it on demand | its tokens in all requests |
  | cache rebuilt after a pause, or after a changed model or effort | the cause | 2 in one session | pause: wait outside the session, or compact before a long wait; change: only at a session's start | the tokens written again, times the cache-write weight less 0.1. This is weighted only: the plain count stays the same, and the page says so |
  | subagent returns too much | the type of the agent | a return over 4,000 tokens | ask it for a summary or a file | what exceeds 2,000 tokens of each, and its carrying cost |
  | repeated CI fixes (tasks and projects) | the rule itself | 2 rounds in one task | run the failed check before the pull request is reported | the tokens of the CI fixes of these tasks |

  An output counts for one of these rules only: a subagent's return and a repeated read are no oversized output. In a session or task view *never used* is only the mark of US6.2: one session is no proof. *Other names* (FR-006) give no suggestion.
- **FR-022**: Each suggestion MUST name what was found and where (its largest case first), the change, its owner, the expected saving in tokens and weighted tokens, marked as an estimate, and link to the evidence. The owner is by rule:

  | Finding | Owner |
  |---|---|
  | oversized output, startup part never used | *Micold* for its own tools, skills and agents; *project* for every other, also for Claude Code's built-in tools, whose use the project's instructions and settings decide. The user's own configuration on the machine is marked *not used*, but gets no suggestion |
  | cache rebuilt | *Micold* where a message of the runtime ended the pause; otherwise *project*. A key with both goes to the one with the larger saving |
  | file read again, subagent, CI fixes | *project* |

  For a coordinator, *coordinator* (its state area) stands in place of *project*. A suggestion whose weighted saving is under 1% of the weighted total of the view MUST NOT show. The list is ordered by weighted saving. Savings can overlap: the page MUST say so and MUST NOT show a sum of them.
- **FR-023**: An owner or operator MUST be able to mark a suggestion of a project or coordinator (a rule and its key) as *done*, with a date (today at first, not in the future), or as *not useful*, and to take either back. Either leaves the open suggestions for a list of its state and MUST NOT open again by itself. This is kept like the history. Micold MUST NOT change anything by itself.
- **FR-024**: For a suggestion marked done the page MUST compare before and after its date, at least 3 and at most the 20 nearest on each side. For a project: ended tasks, by when they started. For a coordinator: days with requests, without the date itself, each by its tokens per turn: the tokens of the requests made on that day, divided by the turns that started on it; a day with requests on which no turn started is left out. Compared are the medians
  of the finding's expected saving (weighted, by its rule and key, without the 1% bound and without a bound on the number of sessions) and of the total (tokens and weighted). A task or day without the finding counts as zero; one whose record has the key only within *other names* is left out and counted as such.

**Proof and documentation**

- **FR-025**: End-to-end tests with a real orchestrator and a real daemon MUST cover: the figures of a task after its worker's release and an orchestrator restart (US1.1); CI fixes apart from the implementation with parts that add up (US1.2); the sources of a session that add up to the reported total, with the estimates marked (US2.1); the largest outputs and most expensive
  tools (US3.1, US3.2); a coordinator's total after a restart, its parts, sources, tool outputs and a suggestion (US4.1 to US4.4, US4.6); and a suggestion for an oversized output and none without a problem (US7.1, US7.2). The figures MUST be read through the web client in at least one of them.
- **FR-026**: The user guide MUST say what each figure means, which ones are estimates and how they are made, and what cannot be measured.

### Key Entities

- **Usage of a request**: its id, session, subagent if any, turn and what started it, time, model, effort, the four kinds, and how they are shared among the sources and parts.
- **Usage of a session**: its project or coordinator, its task and worker or that it has none, its totals and splits, its startup parts, tools, largest outputs, repeated reads, rebuilds, compactions and subagents, and whether it is incomplete.
- **Part of a task**: a stretch between moves of the task, its name (FR-007), and for CI fixes its round.
- **Suggestion**: its rule and key, its cases, owner and saving, and for a project or coordinator its state (open, done with a date, not useful) with who set it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 100% of the tested tasks and coordinators the figures are the same before and after an orchestrator restart (and a task's worker's release), and the parts and the sources each add up to the reported total, with a difference of 0 tokens.
- **SC-002**: With daemons, links and the orchestrator interrupted at any tested point, no request is counted twice, and none is missing once the daemon has linked again.
- **SC-003**: From the board, a user gets to the most expensive part, source and tool of a task in at most 2 steps; from a coordinator's page to its own as well.
- **SC-004**: On recorded real sessions, the estimated size of what was added between two requests differs from the reported growth by at most 20% in the median.
- **SC-005**: For a project with 500 tasks in the period, and for a coordinator with 90 days and 50,000 requests, the page shows its figures within 2 seconds.
- **SC-006**: Test sessions of workers and of a coordinator, built with one finding of each rule of FR-021 that applies to them, give exactly that suggestion; test sessions just under each bound give none.
- **SC-007**: A search of the record for texts placed in prompts, files, tool outputs and command arguments of the test sessions finds 0 of them.

## Assumptions

- Claude Code's own files of a session give new input and cache figures of each request exactly, with times; its turn results give the output exactly. Terminal sessions have no turn results, so their output may be a lower bound (FR-010).
- What Micold and the project inject at the start is known to Micold as text, so its size can be estimated; Claude Code's own instructions are what remains of the first request.
- A session of a CLI that a worker's command starts by itself is not one that Micold runs, and is not recorded.
- The bounds of FR-021 follow the published defaults of context-scope where it has them (8,000 for an output, 3 repeats, 4,000 for a subagent's return). They are fixed; making them settings waits for a need.
- The price weights are those that this repository's own token report uses; they compare work on one model, not models with each other. No amounts of money are shown on the page: sessions run on a plan.
- Medians of few tasks are no proof; the page shows the numbers of tasks and claims nothing more.

## Out of scope

- Sessions outside Micold (cloud threads), other AI CLIs, and embedding context-scope itself.
- Applying a suggestion automatically; filing an issue from it.
- Storing prompt text, tool output or file contents.
- A tool for agents to read the token use, budgets, limits and alerts.
- An export, and a comparison of two freely chosen tasks or sessions.
- Changing what Micold injects: that is what the figures are for, and is separate work.

## Input (issue #3141, verbatim)

````markdown
## Goal

jaro cannot see where the tokens of agent sessions go, so tuning prompts, skills and phases is guesswork. Token counts show in a session while it lives and are gone once its worker is released. The web client should show where tokens went, per task and across a project, and name concrete changes that would save some.


## Scope

- Usage history: token use of every Claude Code session run by Micold (subagents included) is kept by the orchestrator, and outlives the worker and its pod
- Per task: tokens split by plan, implementation, CI, CI fixes (returns for failed checks), and review changes
- By source: what Micold injects (role prompts, tool definitions, flow steps), the project's own harness (CLAUDE.md, skills, agents, hooks, MCP servers), and Claude Code itself, with estimated figures marked as estimates
- Tool outputs: per tool, what outputs add to the context and what carrying them through later requests costs, with the largest outputs and repeated reads
- Tuning measurements: cache rebuilds, fixed startup cost including parts never used, peak context and compactions, subagent cost against what it returns, failed tool calls, CI fix rounds, model and effort per phase
- Suggested changes: each names what to change, whether it belongs to Micold or the project, and the tokens it is expected to save; before and after can be compared
- Out: sessions run outside Micold (cloud threads), other AI CLIs, embedding context-scope itself, applying a suggestion automatically
- Out: storing prompt text, tool output or file contents in the usage history; only sizes, counts and labels


## Acceptance

- After a task's worker is released and after an orchestrator restart, the task still shows its token use
- A task that went through a failed check shows CI-fix tokens apart from first implementation, and its phases add up to the task's total
- A session's Micold, project harness, Claude Code and conversation shares add up to the total Claude Code reported, and estimates are marked
- The largest tool outputs of a task and the tools that cost most are listed with token figures
- At least one suggested change with a token figure appears for a session with an oversized tool output, and none for one without a problem
- The screens work in English and Polish, light and dark, wide and narrow
- End-to-end tests cover each of the lines above except the visual one


## Labels

- enhancement
- flow:feature


**Title**: Token usage dashboard: Micold vs project harness, per task phase, tool outputs, suggested changes
**Flow**: feature
**Effort**: default

## Context

- Suggestion, not a requirement: https://github.com/open-mercato/context-scope (MIT) reconciles per-block estimates to the vendor totals; its method can be borrowed.

🤖 Opened by autopilot for this run (jaro, 2026-12-28: "start work on it").
````
