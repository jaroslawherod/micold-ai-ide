# Contract: helpers on GitHub

`micold-flow milestones|epic|rerun`. They need no journal and no task: they run in a checkout, with `gh` signed in, and take the repository from `--repo <owner>/<name>` or `origin`. They call `gh api` and
nothing else of `gh`. Exit: 0 done; 1 what was asked for does not hold, with the reasons; 2 misuse, or GitHub did not answer: nothing is known, call it again. A step's text calls
them as `"$MICOLD_FLOW_PROGRAM" epic …`.

## `milestones <issue> [--ref <ref>] [--json]`

Reads `specs/<issue>-*/tasks.md` at the ref (default: the fetched default branch), section `## Milestones` in the form of today's `milestone-format.md`. One line each: id, name, `merged`, `open` or
`part` (some tasks ticked), goal, path. Then `next: <id>` or `next: none`, and `closing: <id>` when one is left. A milestone is *merged* when all its tasks are ticked; a task
marked `[-]` is withdrawn: known, not counted. A range of tasks includes the lettered ones between its ends. Exit 1: no such file, or a
milestone whose tasks do not exist.

## `epic`

The plan is the text between `<!-- plan:start -->` and `<!-- plan:end -->` of the epic, or the same section of `specs/<epic>-*/plan.md` at the ref, in the form that `schema.sh render plan` writes today: headings of the parts,
the table `ID | Milestone | Flow, effort | Depends on | Task`, and `#### <ID> <title>` with goal, **Acceptance** and **Tests**.

| Call | Does |
|---|---|
| `epic check <n>` | names every fault: a part is missing, more than 12 milestones, a milestone without goal, acceptance or tests, an unknown flow or `plan`, a dependency that is no earlier milestone, an id twice, table and sections that differ |
| `epic read <n>` | for the reviewer: `digest: <sha256>` and below it the plan, both of one reading. A plan in a file: the file's path in place of digest and plan |
| `epic seal <n> --reviewed <digest>` | `check`, then compares the digest of the text of now with the one given. Another one: exit 1, `the plan changed after it was reviewed: review it again`, nothing is written. The same: writes `<!-- plan:reviewed <digest> -->` behind the section, with the digest given, in place of an earlier one. There already: exit 0. A plan in a file: `check` alone, since its review is bound to the commit and it counts once merged; `seal-epic` then calls `epic seal <n>` without `--reviewed`, and `epic read` names the file |
| `epic issues <n>` | refuses a plan without a seal for its present text (a file: one that is not on the default branch). Creates what is missing in order: title, body from the milestone, `<!-- plan-task:<n>:<id> -->`, labels, parent, blocked-by; then the list between `<!-- plan:tasks:start -->` and `<!-- plan:tasks:end -->`, and `plan: done, milestones: 0/<total>` (the count that holds when it runs again). Prints today's lines `TASK …`, `PLAN_TASKS …`, `PLAN_TASKS_LIST …` |
| `epic progress <issue> [--pr <n>]…` | finds the epic (parent of the issue, else `Parent: #<n>` in its text). No epic, no `plan: done` in it, or a closed one: says so, exit 0 (closed with an open claim of this issue: ends the claim). A claim of this issue that has not ended: prints what was begun (`close`, `left` or nothing yet) and to call that again, whatever the count is now. Else counts, writes the status line only. All closed: claims, then prints the acceptance lines and what to do; `epic close` or `epic left` follow |
| `epic close <n> --issue <issue> --result <file>` | only with the open claim of that issue: comments the result with all merged pull requests, closes the epic, ends the claim |
| `epic left <n> --issue <issue> --result <file> --title <t> --body <file>` | only with the open claim of that issue: files the rest as an issue of the epic (parent link too), adds it to the list, comments the result with what does not hold and the merged pull requests, writes the status line, ends the claim |

- **Digest**: SHA-256 of the text between the plan's two markers with line ends as LF, without spaces at the ends of lines, and without the cells of the column `Task`: a boardless run writes the issue numbers there after the
  review. `epic issues` leaves that column alone; the numbers stand in the list. Every other change is another text.
- **Found again**: by its marker in the epic's sub-issues and in all issues made since the epic, page by page. Never by GitHub's search.
- **The issue's text**: only the parts between markers and the status line change; read just before it is written, and read back after. Another text there: once more, at most 3 times.
- **Claim**: a comment `<!-- epic-closing:<n>:<total>:<issue> -->`. All comments are read back; the one with the lowest id for this total holds it. The same issue finds its own again, so a hand-off
  that runs again goes on, also when the total has risen since. It ends by an edit of the same comment, to `<!-- epic-closing:<n>:<total>:<issue>:ended -->`. The others print `another hand-off closes this epic`, end their own claim and end with 0. An ended claim goes on holding its total, so a late hand-off finds it; on an epic that was reopened (`state_reason`) it holds nothing, and a result comment older than the claim counts nothing. A filed rest raises the total, so the next last issue claims anew. A plan task changed later adds its issues the same way.
- **Safe to run again** (FR-027): `close` and `left` do their writes in the order of the table and look for each before they make it. `<total>` is that of the claim, not of the list.

  | Write | Looked for as |
  |---|---|
  | issue for the rest | `<!-- epic-left:<n>:<total> -->` in its text, found like a milestone's issue. The first text stays |
  | parent link, entry in the list, status line | the sub-issues; the issue's number in the list; the line as it would be written |
  | comment with the result | `<!-- epic-result:<n>:<total>:close -->` or `:left` in a comment of the epic |
  | closing the epic | its state |
  | end of the claim | `:ended` in the claim, always last |

  The outcome that was begun stays: `close` with a rest or a result `left` there is refused (exit 1, `go on with epic left`), and `left` with a result `close` the same way.
- **Merged pull requests**: from the timelines of the epic's issues.

## `rerun <pr> --check <name> --class ci|flaky --evidence <line> [--issue <number>] [--go-on]`

1. Reads the pull request's head and the check's latest run for it. Not failed: says so, exit 1.
2. Counts the comments `<!-- micold-rerun:<check>:<commit>:<class> -->` of the token's user and of an `OWNER`, `MEMBER` or `COLLABORATOR` (for an app's token, which has no user: of apps). Anyone else's comment counts nothing, `go-on` too. 1 or more for `flaky` are there already: exit 1, `the repeats are used up: treat it as code`. 2 or more for `ci` since the last `<!-- micold-rerun:go-on -->` are there already: exit 1, `the repeats are used up: ask your coordinator`. So a known flaky check is run again once, CI trouble twice. `--go-on`, after the owner
   let the task go on, writes that mark once.
3. `flaky` needs `--issue <number>` of an open issue, or a line of the project's record in the evidence, written `<file>:<line>`: a file of the checkout that has that line.
4. Writes the comment (class, evidence, which repeat it is), asks for the failed job again, waits up to 2 minutes until GitHub lists a newer run of the check. Prints `report the pull request again`. Not listed: the same, with the hint that the report
   may be refused once and no other repeat is to be asked for.

A check that is no job of GitHub Actions cannot be repeated: exit 1, `ask your coordinator`. So does a token that may not run a job again (403); the comment of step 4 is then removed, so nothing is counted. The comment comes first, so a repeat that was cut off counts.
