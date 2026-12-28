# Feature Specification: Token use of tasks and projects, by phase, source and tool, with suggested changes

**Feature Branch**: `claude/project-thread-duu3a2` (spec number = issue number)

**Created**: 2026-12-28

**Status**: Draft

**Input**: Issue #3141 "Token usage dashboard: Micold vs project harness, per task phase, tool outputs, suggested changes", verbatim in
[Input](#input-issue-3141-verbatim). jaro, 2026-12-28: "I would like to have analyze how much tokens is consumed by project harness and how much is
injected by micold; how much tokens was consumed per task by plan, implementation, CI and CI fixes; how much tokens is used to parse tool outputs.
Suggest more to perform more detailed tuning and suggested changes", then "start work on it".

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
- **Carrying cost** of a tool output: its size times the number of later requests that sent it again.

## Clarifications

### Session 2026-12-28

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

### User Story 4 - Which tasks and phases of a project are expensive (Priority: P2)

The user looks at a project over the last 30 days: how much was used, by which phase, source and tool, and which tasks stand out.

**Why this priority**: tuning a harness needs the pattern over many tasks; it is built from what US1 to US3 record.

**Independent Test**: with five recorded tasks and one session without a task in two projects, compare the project's figures with the sums of its own.

**Acceptance Scenarios**:

1. **Given** a project with recorded tasks, **When** its token use is opened, **Then** it shows the total of the period, the same split by phase, source and tool, and the tasks with their totals, sorted by total and sortable
   by date and by each part.
2. **Given** sessions of the project that belong to no task, **When** it is shown, **Then** they are listed as such and count in the total, under no phase.
3. **Given** the periods 7, 30 and 90 days and all, **When** one is chosen, **Then** only requests made in it count, everywhere on the page.
4. **Given** a coordinator, **When** its token use is opened, **Then** its own conversations are shown, which belong to no project and are not in any project's total.
5. **Given** a task or session in the list, **When** it is chosen, **Then** its own token use opens, and Back returns to the same period and sorting.

---

### User Story 5 - Measurements for tuning (Priority: P2)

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

### User Story 6 - Suggested changes with a figure (Priority: P2)

Instead of reading tables the user gets a short list: what to change, where, and how many tokens it would have saved.

**Why this priority**: it turns the figures into action; it needs US2, US3 and US5.

**Independent Test**: run one session with a 30,000-token output that 20 requests carry, and one of short outputs. The first has a suggestion that names the output, the second has none.

**Acceptance Scenarios**:

1. **Given** a session with an oversized tool output, **When** its suggestions are shown, **Then** one names the tool and what it was called on, says what to change, whether
   the change belongs to Micold or to the project, and the tokens it is expected to save.
2. **Given** a session with no finding over the bounds of FR-021, **When** it is shown, **Then** it says that nothing stands out, and gives no suggestion.
3. **Given** the same finding in several tasks of a project, **When** the project is shown, **Then** it is one suggestion with the number of tasks and the sum.
4. **Given** an owner or operator, **When** they mark a suggestion of a project as not useful, **Then** it no longer shows for the project, and they can bring it back.
5. **Given** a viewer, **When** they open the page, **Then** they see all of it and cannot mark anything.

---

### User Story 7 - Did the change help? (Priority: P3)

The user shortened CLAUDE.md last week and wants to see whether tasks became cheaper.

**Why this priority**: closes the loop, but is of use only after changes were made and tasks ran.

**Independent Test**: mark a suggestion as done at a date with four recorded tasks before it and three after it; read both sides.

**Acceptance Scenarios**:

1. **Given** a suggestion that was marked done with a date, **When** at least three tasks started after it, **Then** it shows the median per task of the figure that it is about, and of the total, before and after, and the difference.
2. **Given** fewer than three such tasks on one side, **When** it is opened, **Then** it says how many are missing, and shows no difference.
3. **Given** a done suggestion whose finding still occurs in tasks after its date, **When** the project is shown, **Then** it is listed as still occurring.

---

### Edge Cases

**Empty input**

- A task that never had a worker, and a project with no session in the period: the page says so and shows no zeros or empty charts.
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
  its path; and for a shell command the name of the program and, for well-known programs, of its subcommand. It MUST NOT hold any text of a prompt, an answer, a tool output or a file, nor any argument of a command. The masking of credentials applies to labels too.
- **FR-006**: The record of one session MUST have an upper bound that does not depend on its length (at most 1 MB). Totals and their splits MUST stay exact when it is reached; only lists of single outputs, reads and rebuilds MAY be cut, smallest first, and then MUST say so.

**By phase**

- **FR-007**: Each request of a task's workers MUST count for exactly one part of the task, by the column the task is in and the cause of its last move into **Implement**:

  | Part | Column and cause |
  |---|---|
  | Plan | Plan, also after a plan that proved wrong |
  | Implementation | Implement, entered from Plan, on the fast path or at the start |
  | CI | CI |
  | CI fixes | Implement, entered because checks failed |
  | Review changes | Implement, entered because changes were asked for |
  | Conflict fixes | Implement, entered because of a conflict with the base or being behind it |
  | Review and ship | Review and ship |
  | Other | before the task's first start, and after its end |

- **FR-008**: The parts of a task MUST add up to its total, for the tokens, for each of the four kinds and for the weighted figure.

**By source**

- **FR-009**: Each request's tokens MUST be shared among four sources, each split into named parts:

  | Source | Holds |
  |---|---|
  | Micold | its role prompts; the definitions of its tools; its flow's instructions and steps; the messages that the runtime itself writes into a session |
  | Project harness | the project's instruction files (CLAUDE.md and what it includes); its skills, agents, hooks and MCP servers, by name; and what the project wrote and Micold delivers: prompt extensions, flow steps, added instructions, skills, hooks and servers |
  | Claude Code | its own instructions and tool definitions; the user's own configuration on the daemon's machine; what nobody can explain |
  | Conversation | the user's and the coordinator's messages and the task's brief; the model's output; tool calls and tool outputs, except texts that belong to a source above |

  A text MUST have one source in every request that sends it, also when it reaches the model as a tool output (a skill, a step of the flow). The outputs of Micold's own tools are conversation; US3 lists them under their tool.
- **FR-010**: The four shares of a session, a task and a project MUST add up exactly to the total that Claude Code reported. Where a turn's reported figures are higher than the sum of its known requests, the turn's figures hold: missing output of known requests counts as conversation, everything else as *not explained* under
  Claude Code. A figure is shown as reported only when Claude Code gave it; every other one MUST be marked as an estimate, in words and not by colour alone. Where only a lower bound of the output is known, the total MUST say *at least*.
- **FR-011**: When what Micold injects changes with a version, earlier sessions MUST keep the figures of what they were given.

**Tool outputs**

- **FR-012**: For a session, a task and a project the page MUST show, per tool, the calls, the failed calls, the tokens that its outputs added, their carrying cost and the sum. Requests carry an output until a compaction, a *clear* or the end of its context; an output in a subagent counts in that subagent's context only.
- **FR-013**: It MUST list the 20 largest outputs by the sum of size and carrying cost, and the files that were read again although they had not changed since the last read in the same context, with the number of reads and the tokens of the repeats.
- **FR-014**: This is a second view of the same tokens: it MUST NOT be added to the shares of FR-009, and the page MUST say so, and what US3.5 asks.

**Measurements**

- **FR-015**: For a session and a task the page MUST show, and for a project sum up: cache rebuilds with their cause (a rebuild is a request, not the first of its context, that wrote more than half of a context of at least 30,000 tokens); the startup cost by source and part, with the parts never used; the peak context and the compactions; each
  subagent's tokens against the size of what it returned; failed tool calls; the CI fix rounds and the tokens of each; and the models and efforts of each part of a task.
- **FR-016**: *Not used* MUST be said only of a part whose use can be seen: a tool that was never called, an MCP server with no tool called, a skill never loaded, an agent never started. Instructions are never marked so.

**The page**

- **FR-017**: The token use of a task MUST open from its card on the board and from its worker's session; that of a session from the session; that of a project and of a coordinator from the navigation. Each MUST have its own address that survives a reload. Everybody who may read the task or session
  MUST be able to read its token use.
- **FR-018**: Every view MUST show the total with its four kinds and the weighted figure. A period (7, 30 or 90 days, or all; 30 at first) applies to projects and coordinators, in whole days (UTC).
- **FR-019**: While a session runs, an open view MUST follow it without a reload. Loading, empty, incomplete and failed states MUST each be told apart in words.
- **FR-020**: The page MUST follow the UI design rules, in light and dark, from a phone's width to a wide window. Every text MUST exist in every language of the web client (today English and Polish), numbers in the form of that language.

**Suggested changes**

- **FR-021**: The page MUST suggest changes by exactly these rules, each with the bound under which it stays silent. The saving is what the change would have saved in the work it was found in, never a forecast:

  | Finding | Bound | Suggested change | Expected saving |
  |---|---|---|---|
  | oversized tool output | over 8,000 tokens | limit or filter that output, or read a part | what exceeds 2,000 tokens, and its carrying cost |
  | unchanged file read again | 3 reads in one context | say in the instructions what the file is needed for, or keep it in context | the repeats and their carrying cost |
  | startup part never used | in at least 5 sessions of the period and in none of them used, 1,000 tokens or more | remove or disable the server, skill, agent or tool, or load it on demand | its tokens in all requests |
  | cache rebuilt after a pause or a changed model or effort | 2 in one session | wait outside the session, or change the model only at its start | the tokens written again |
  | subagent returns too much | over 4,000 tokens | ask it for a summary or a file | what exceeds 2,000 tokens, and its carrying cost |
  | repeated CI fixes | 2 rounds in one task | run the failed check before the pull request is reported | the tokens of the CI fixes |

- **FR-022**: Each suggestion MUST name what was found and where, the change, its owner (*Micold* or *project*), the expected saving in tokens and weighted tokens, marked as an estimate, and link to the evidence. The owner is that of the source of the text; for conversation it is the project. A suggestion
  whose saving is under 1% of the total of the view MUST NOT show. The list is ordered by weighted saving; equal findings of a project are one suggestion. The same tokens MUST NOT be saved by two suggestions of one view: the larger one has them.
- **FR-023**: An owner or operator MUST be able to mark a suggestion of a project as *done*, with a date (today at first, not in the future), or as *not useful*, and to take either back. This is kept like the history. Micold MUST NOT change anything by itself.
- **FR-024**: For a suggestion marked done the page MUST compare the tasks that started before and after its date, as US7 says: ended tasks only, at most the 20 nearest on each side, at least 3.

**Proof and documentation**

- **FR-025**: End-to-end tests with a real orchestrator and a real daemon MUST cover: the figures of a task after its worker's release and an orchestrator restart (US1.1); CI fixes apart from the implementation with parts that add up (US1.2); the sources of a session that add up to the reported total, with the estimates marked (US2.1); the largest outputs and most expensive
  tools (US3.1, US3.2); and a suggestion for an oversized output and none without a problem (US6.1, US6.2). The figures MUST be read through the web client in at least one of them.
- **FR-026**: The user guide MUST say what each figure means, which ones are estimates and how they are made, and what cannot be measured.

### Key Entities

- **Usage of a request**: session, subagent if any, time, model, effort, the four kinds, and how they are shared among the sources and parts.
- **Usage of a session**: its project, its task and worker or that it has none, its totals and splits, its startup parts, tools, largest outputs, repeated reads, rebuilds, compactions and subagents, and whether it is incomplete.
- **Part of a task**: a stretch between moves of the task, its name (FR-007), and for CI fixes its round.
- **Suggestion**: the finding, its place, owner and saving, and for a project its state (open, done with a date, not useful) with who set it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 100% of the tested tasks the figures are the same before and after the worker's release and an orchestrator restart, and the parts and the sources each add up to the reported total, with a difference of 0 tokens.
- **SC-002**: With daemons, links and the orchestrator interrupted at any tested point, no request is counted twice, and none is missing once the daemon has linked again.
- **SC-003**: From the board, a user gets to the most expensive part, source and tool of a task in at most 2 steps.
- **SC-004**: On recorded real sessions, the estimated size of what was added between two requests differs from the reported growth by at most 20% in the median.
- **SC-005**: For a project with 500 tasks in the period, the page shows its figures within 2 seconds.
- **SC-006**: Test sessions built with one finding of each rule of FR-021 give exactly that suggestion; test sessions just under each bound give none.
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
