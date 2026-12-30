# Token use

The page **Token use** shows how many tokens a task, a session, a project or a coordinator used, on
what and because of whose text. The orchestrator records it for every Claude Code session that Micold runs, with its
subagents, and keeps it after the worker, its pod and its files are gone. Other AI CLIs are not
recorded.

Every user may read it, a viewer too. It also suggests [changes that would have saved
tokens](#suggested-changes).

## Opening it

| From | Control |
|---|---|
| A board card | **Token use** in the card's menu |
| A worker's row on the desk | **Token use** in the row's menu |
| A session, a worker's too | **Token use** in the session's menu |
| A coordinator's desk | **Token use** in the desk's menu |
| A project | **Token use of …** on its card in **Settings** › **Projects** |
| A task's page | The coordinator named under *Handed out by*, also one that was removed |

A task's page covers all sessions that worked on it and lists them; a row opens that session's page.
The page has its own address, so a reload keeps it and the browser's **Back** leaves it. The figures
follow the work while the page is open, at most every 5 seconds, and reach it within 30 seconds of
a turn's end.

## A project's and a coordinator's page

Both have a **period** beside the title: the last 7, 30 or 90 days, or all; 30 days at first. A period
is today and the days before it, in UTC. Every figure on the page counts only the requests made in it.
An entry in the lists of single outputs, reads, rebuilds, compactions and subagents belongs to the day
it began, and its figures are whole, also where they go on after the period. The period and the sorting
are part of the address, so **Back** from a row returns to the same list.

A **project's** total holds its tasks and its sessions without a task, which the list marks as such and
which count under no part. The tokens of its coordinators are not in the total: they stand beside it,
with a link to each.

A **coordinator's** total holds its own sessions, however often one replaced another. Its parts are not
the parts of a task but what started each turn: *The user*, *Worker questions*, *Worker reports*,
*Returned work*, *Other events*, *Start* and *Unknown*, each with the number of its turns. Among its
sources, the project harness is called **Harness**: it is the coordinator's own. The tasks it handed
out are listed apart from its sessions, and their total stands beside its own, not part of it.

In **Tasks and sessions** (a coordinator's: **Sessions**) every row shows when it started, its total
and its tokens by part. Choose a column's head to sort by it, or **Sort by** on a narrow screen; the
largest or latest stands first. A row opens its page.

## Suggested changes

**Suggested changes** names what would have saved tokens in the work the page shows. Each suggestion
says what was found, what to change, who can make the change, what it would have saved and, under
**Show the evidence**, where its largest case stands on the page. The savings are estimates about the
past, not a forecast. They can overlap, so the page shows no sum of them. The page shows 5, then
**Show all**; with nothing to suggest it says *Nothing stands out*.

| Found | Suggested only from | Change | Owner |
|---|---|---|---|
| A tool output over 8,000 tokens | one output | Limit or filter it, or read a part | Micold for its own tools, else the project |
| A file read again unchanged | 3 reads in one context | Say in the instructions what the file is for, or keep it in context | Project |
| A tool, MCP server, skill or agent never used | 1,000 tokens, in 5 sessions of the period and used in none; a coordinator: on 5 days | Remove or disable it, or load it on demand | Micold for its own, else the project |
| The cache written again after a pause, or after a changed model or effort | 2 times in one session | Wait outside the session or compact first; change the model only at the start | Micold where its own message ended the pause, else the project |
| A subagent that returns over 4,000 tokens | one return | Ask it for a summary or a file | Project |
| Repeated CI fixes (not for a coordinator) | 2 rounds in one task | Run the failed check before the pull request is reported | Project |

For a coordinator, *Coordinator* (its own state area) stands where the table says *project*. Your own
Claude Code configuration is marked *not used* under **Measurements** but never suggested. A
suggestion worth under 1% of the page's weighted total is left out. A cache rebuild saves weighted
tokens only: the plain count stays the same.

### Marking a suggestion

On a project's or a coordinator's page, an owner or operator can open a suggestion's menu and choose
**Mark as done…**, with the day of the change (today or earlier, in UTC), or **Not useful**. It leaves
the open suggestions for the folded list **Done** or **Not useful**, and stays there until
**Open again** in its menu. A viewer sees both lists and cannot change them. A mark is kept like the
rest of the record; Micold changes nothing by itself. On a task's or a session's page nothing can be
marked.

### Before and after

A suggestion under **Done** compares the medians before and after its day: of the saving it names, of
the total tokens and of the weighted tokens, and their difference.

- A **project** compares its ended tasks, by the day they started: the 20 nearest before the day, and
  the 20 nearest from that day on. Values are per task.
- A **coordinator** compares the days it had turns on, without the day itself. Values are per turn.

Each side needs at least 3; until then the page says how many are missing. A task or day without the
finding counts as zero. One where it is recorded only among *other names* is left out, and the page
says how many. *Still occurs* means the finding began again after the day.

## Measurements

The card **Measurements** shows why a session costs what it does:

- **At the start**: what a context began with, by named part and source. A tool, MCP server, skill or
  agent that no session of the page used is marked *not used*. Instructions are never marked so.
- **Context**: the largest context, and each compaction with its size before and after.
- **Cache rebuilds**: each time the cache was written again, with the tokens and the cause: a pause
  longer than the cache lives, a changed model or effort, a compaction or *clear*, or unknown.
- **Subagents**: each run with its type, model, own tokens and the size of what it returned.
- **Failed calls**: by tool, with what their outputs added and cost to carry.
- **CI fix rounds** (not for a coordinator): the tokens of each round.

The sizes of named parts, of what a subagent returned and of failed calls' outputs are estimates.

## What the figures mean

**Total** is every request's tokens, of four kinds that are also written out:

- *New input*: sent to the model and not in its cache.
- *Written to the cache* and *read from the cache*.
- *Output*: what the model wrote.

*Weighted tokens* count each kind by its price, so that they compare cost. *Of these, subagents*
says what subagents used of the total. A number of a million or more is shortened; hover it, or read
it with a screen reader, for the whole number.

**By part** shares a task's or project's total among the parts of the work: *Plan*, *Implementation*, *CI*,
*CI fixes* (with a row for each round), *Review changes*, *Conflict fixes*, *Review and ship* and
*Other*. A request counts in the column the task was in when it was made. Each part also shows the
models and efforts used. The parts add up to the total.

**By source** shares the total among whose text filled the context:

- *Micold*: its role prompts, the definitions of its tools, its flow's instructions and steps, and
  its own messages to the session.
- *Project harness*: the project's instruction files, skills, agents, hooks, MCP servers, and what
  the project wrote and Micold delivers, such as added instructions and flow steps of the project.
- *Claude Code*: its own instructions and tools, and your own Claude Code configuration.
- *Conversation*: messages, answers and tool outputs.

Open **Named parts** for the single texts of a source. The outputs of Micold's tools count as
*Conversation* and are named under *Micold*. The four sources add up to the total.

**Tool outputs** is a second view of the same tokens: do not add it to the sources. For each tool it
shows the calls, those that failed, what their outputs added to the context and what later requests
carried of them. It lists the 20 largest outputs, with what the tool was run on, and the files that
were read again with no change in between.

## Estimates

Claude Code reports the tokens of a request, not of a single text. The totals, their four kinds, and
the parts are reported figures. The figures of the sources and of the tool outputs are estimates:
Micold takes the size of each text in bytes (about 2.3 bytes to a token, 2.1 for code, 1,500 tokens
for an image), then fits those sizes to the growth that the CLI reports from one request to the
next. What the known texts do not explain is named *Not explained* under *Claude Code*. The word
*estimate* stands at these figures.

## What cannot be measured

The model's own reasoning about a tool's output is not reported apart: the page shows only what the
output added and what it cost to carry.

## What is kept

Only sizes, counts, times and labels: names of models, tools, servers, skills, agents and hooks,
file paths, the origin of a web page without its path, and for a shell command the program and, for
well-known ones, its subcommand. No text of a prompt, an answer, an output or a file is kept, nor a
command's arguments; credentials are masked. The record is kept without a limit in time, is bounded
for each session and day, and is part of the orchestrator's backup
([Orchestrator storage](orchestrator-storage.md)). Where a long list was cut, the page says that
only the largest are listed.

## Notes on a page

- **At least**: some tokens could not be counted, for example because a process was killed before it
  reported them. The figures are what was counted.
- **Incomplete**: some records of a session could not be read or were lost, or it ran another AI
  CLI. The note names the session.
- **Removed**: the task, session or coordinator is gone; only its record is left.

A page with nothing to show says why: no turn has ended yet, the worker was gone before recording
began, the session is not Claude Code, or its daemon is older than the orchestrator.
