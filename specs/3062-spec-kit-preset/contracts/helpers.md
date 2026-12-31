# Contract: helpers on GitHub

`micold-flow milestones|epic|rerun`. They need no journal and no task: they run in a checkout, with `gh` signed in, and take the repository from `--repo <owner>/<name>` or `origin`. They call `gh api` and
nothing else of `gh`. Exit: 0 done; 1 what was asked for does not hold, with the reasons; 2 misuse, or GitHub did not answer: nothing is known, call it again. In a command step of a flow of format 2 the
program stands in `$MICOLD_FLOW_TOOLS`.

## `milestones <issue> [--ref <ref>] [--json]`

Reads `specs/<issue>-*/tasks.md` at the ref (default: the fetched default branch), section `## Milestones` in the form of today's `milestone-format.md`. One line each: id, name, `merged`, `open` or
`part` (some tasks ticked), goal, path. Then `next: <id>` or `next: none`, and `closing: <id>` when one is left. A milestone is *merged* when all its tasks are ticked. Exit 1: no such file, or a
milestone whose tasks do not exist.

## `epic`

The plan is the text between `<!-- plan:start -->` and `<!-- plan:end -->` of the epic, or the same section of `specs/<epic>-*/plan.md` at the ref, in the form that `schema.sh render plan` writes today: headings of the parts,
the table `ID | Milestone | Flow, effort | Depends on | Task`, and `#### <ID> <title>` with goal, **Acceptance** and **Tests**.

| Call | Does |
|---|---|
| `epic check <n>` | names every fault: a part is missing, more than 12 milestones, a milestone without goal, acceptance or tests, an unknown flow or `plan`, a dependency that is no earlier milestone, an id twice, table and sections that differ |
| `epic seal <n>` | `check`, then writes `<!-- plan:reviewed <sha256> -->` behind the section. A plan in a file: `check` alone, since its review is bound to the commit and it counts once merged |
| `epic issues <n>` | refuses a plan without a seal for its present text (a file: one that is not on the default branch). Creates what is missing in order: title, body from the milestone, `<!-- plan-task:<n>:<id> -->`, labels, parent, blocked-by; then the list between `<!-- plan:tasks:start -->` and `<!-- plan:tasks:end -->`, and `plan: done, milestones: 0/<total>` (the count that holds when it runs again). Prints today's lines `TASK …`, `PLAN_TASKS …`, `PLAN_TASKS_LIST …` |
| `epic progress <issue> [--pr <n>]…` | finds the epic (parent of the issue, else `Parent: #<n>` in its text). No epic, or no `plan: done` in it: says so, exit 0. Counts, writes the status line only. All closed: claims, then prints the acceptance lines and what to do; `epic close` or `epic left` follow |
| `epic close <n> --result <file>` | only with the claim: comments the result with all merged pull requests, closes |
| `epic left <n> --title <t> --body <file>` | only with the claim: files the rest as an issue of the epic, adds it to the list, writes the status line, ends the claim |

- **Found again**: by its marker in the epic's sub-issues and in all issues made since the epic, page by page. Never by GitHub's search.
- **The issue's text**: only the parts between markers and the status line change; read just before it is written, and read back after. Another text there: once more, at most 3 times.
- **Claim**: a comment `<!-- epic-closing:<n>:<total>:<issue> -->`. All comments are read back; the one with the lowest id for this total holds it. The same issue finds its own again, so a hand-off
  that runs again goes on. The others print `another hand-off closes this epic` and end with 0. A filed rest raises the total, so the next last issue claims anew. A plan task changed later adds its issues the same way.
- **Merged pull requests**: from the timelines of the epic's issues.

## `rerun <pr> --check <name> --class ci|flaky --evidence <line> [--go-on]`

1. Reads the pull request's head and the check's latest run for it. Not failed: says so, exit 1.
2. Counts its own comments `<!-- micold-rerun:<check>:<commit>:<class> -->`. More than 1 for `flaky`, or 2 for `ci` since the last `<!-- micold-rerun:go-on -->`: exit 1, `the repeats are used up: treat it as code` or `… ask your coordinator`. `--go-on`, after the owner
   let the task go on, writes that mark once.
3. `flaky` needs `--issue <number>` of an open issue, or a line of the project's record in the evidence.
4. Writes the comment (class, evidence, which repeat it is), asks for the failed job again, waits up to 2 minutes until GitHub lists a newer run of the check. Prints `report the pull request again`. Not listed: the same, with the hint that the report
   may be refused once and no other repeat is to be asked for.

A check that is no job of GitHub Actions cannot be repeated: exit 1, `ask your coordinator`. The comment comes first, so a repeat that was cut off counts.
