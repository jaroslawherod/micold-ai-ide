# Research: Autopilot becomes a preset

Read in the code at `f2160fe67`.

## R1. Several flows in one preset (concern 1)

**Decision**: default entries with conditions, in one list for each action. **Why**: `Entry.when` and `_does_not_apply` exist for a project's entries; only `lower_layers` drops them for a preset. Card, settings and the rule for reports read the same bundle.

**Rejected**: *one preset for each flow* (`spec-kit-bug`, …): the preset is fixed before the flow is chosen. *One text for each action that says "when the flow is …"*: the card and SC-002 could not tell what ran. *A list `flow` in format 1*: an
old runner compares it as a text, finds that no review applies and lets the report through.

## R2. How an old daemon is kept from half a flow

**Decision**: format 2 of the bundle. **Why**: `TaskFlow::read` and `_document` refuse a newer format already, and `start_task` has the answer `flow_refused`. **Rejected**: *a new capability of the link*: a second way to say the same. *Format 2 for
all*: SC-006, and every old daemon would refuse `light` too.

## R3. A flow without a pull request (concern 2)

**Decision**: when the task did not come back and flow and labels leave out every default step of `open-pr`, the program asks for `report_done`. **Why**: `board.rs`, `MoveCause::DoneWithoutPr`: a success without a pull request ends the task and its hand-off follows. **Rejected**: *a key `pull_request = false` of a flow*: the steps
say it already, and `plan:file` would need the opposite. *No step of `open-pr` applied in this visit*: true after every return too, since `_stage` gives `on-red`, `check` and `review` alone, so a repaired bug would end as done with its pull request open.

The board does not check that the reviews of such a task passed, as it has no commit to check them for. The program gives the report only after them, and `epic issues` refuses a plan that is not sealed.

## R4. Changing the flow (concern 3)

**Decision**: `choose` inside Plan. **Rejected**: *`at todo`*: gives `ready` again, whose *no* the board refuses once a plan was recorded. *Free use of `flow`*: a wrong call would change which reviews count in Implement.

## R5. Models and agents (concern 4)

**Decision**: writing in the conversation, reviews as fresh agents given out by the program, no model stated. **Why**: a fresh agent may not start another (`EDITING` has `Agent`), so a planning agent could not have its document reviewed; the Spec Kit skills use questions, hooks and
forks, which work in the conversation. **Rejected**: *planning steps with a strong model as agents*: their reviews would have to be steps anyway, each agent reads the repository anew, and a project without that model could not start one (edge case of the spec).
*A setting for a preset's models*: new, and nobody asked; copying a step does it.

## R6. Skills in the conversation

**Decision**: key `needs`. **Why**: a step of kind `skill` cannot say *put the folder under the issue's number* or *ask the rest at once*, and `harness.skills` makes a step an agent. **Rejected**: *naming the branch's skill in the text*: not frozen (#3060 FR-016), and a missing one shows in the
middle of a task.

## R7. Work that is already there (FR-013)

**Decision**: a trailer in the branch with a digest of the documents. **Why**: the journal is on one daemon's volume and a new visit clears its marks; the branch is what survives. It is written by the worker, as every verdict is. **Rejected**: *the journal only*: lost with the pod's files. *A status file in the feature's
folder*: ends up on the default branch, and two tasks of a feature change it. *A line in the text "skip what is done"*: the model judges, and reviews are written again.

## R8. How the coordinator learns the next milestone (concern 8)

**Decision**: the text of the hand-off's report, which `issue_left_open` carries today, and `given_up` of the preset for the other case. **Why**: `hand_offs.rs`, `left_open`: sent whenever the issue is open after the report, with the whole text. The coordinator has tools for issues and none for files, and its instructions
say it has no access to GitHub: so after a hand-off that was given up it queues *the first milestone of the task list that is not merged*, and the worker reads which that is. That fulfils FR-007: name and brief come from the list, not from memory.

**Rejected**: *a rule in `coordinator.md`*: known to all projects for the sake of one preset. *A tool or a field for follow-up tasks*: a new part of the board; the spec asks for none. *`after`*: spec, D9.

The two cases that a list cannot tell are answered by its ticks: a milestone that failed is not ticked and is next again; one that is on the board is excluded by the coordinator, which sees the board.

## R9. Helpers as code

**Decision**: `epic`, `milestones` and `rerun` in the program. **Why**: *never twice*, *counted for each commit* and *only this line changes* are not kept by a text; today they are scripts too. Only `gh api`, so that a stand-in is small. **Rejected**: *scripts in step
folders*: five steps would need copies, and the boardless skill a path into them. *The orchestrator does it*: the board would learn epics (out of scope).

**Claim by a comment**: GitHub has no lock and no conditional edit of an issue; comment ids are in one order for all readers. A label or the status line is written by both and tells neither who was first.

**The seal**: in the issue there is no commit to hold a verdict, so a text changed after its review would be used. A digest in the epic closes that, when it is the digest of what the reviewer read: one taken at the time of the seal would bless a text changed between the two. So the reviewer names it, and sealing is a prompt step, as a command step has a
fixed call and cannot be told the digest. **Rejected**: *the reviewer seals*: a review writes nothing.

**Stops between two writes**: GitHub has no transaction, so each write has a marker or a state that tells it is there, and the claim ends last. **Rejected**: *the claim alone*: after the rest was filed the total has risen, and a second run would neither find its claim nor
file, comment or count the same.

## R10. Reading moved files in a boardless run (concern 6)

**Decision**: relative links in the old places for the rubrics; the scripts and texts for an epic stay, as a listed exception. **Why**: the skill, prompts already written and running threads name old paths; one copy stays. A checkout has skill and links from the same commit. **Rejected**: *new paths in the skill*: a run under way read the old
text. *A file that says where the new one is*: one more read in every review, and a subagent that gets it as rubric reviews by nothing. *Copies with a check of equality*: the issue forbids them. *`plan-tasks.sh` and `issue.sh` as calls of `micold-flow epic`*: other input (YAML), a dry run, Jira with
exit 3, no seal, and one call that closes issue and epic where the framework has two with a judgement between them. All of it would have to go into the framework, or the skill's plan flow be rewritten for its last weeks. The spec allows
the exception where a boardless run needs another text (FR-018), and the issue where cloud threads need it.

`Checkout` in `files.py` refuses links below a skill or step that a flow uses. No flow uses `speckit-autopilot`, and `flow/` itself gets no link.

Windows checkouts without links would see a path as text; no run of the skill is on Windows (Constitution VI).

## R11. Review rounds (concern 7)

**Decision**: a count in the journal, carried by the view, added over journals and starts by `record_steps`. **Rejected**: *`attempts`*: this visit only, by design. *`log`*: does not leave the pod (FR-004 of #3061). *Counting in the orchestrator from pushes*: two verdicts within a second are one push.

**Tokens** need nothing new: `GetTokenUse` has the four kinds for each task and keeps them after its end. What was missing is a place that the comparison can cite: the line on the issue.

## R12. What the preset requires, drops, or leaves to the board (FR-006)

| Today | In the preset |
|---|---|
| failing test first; evidence for each acceptance line; reviews A and B of a milestone; rubrics spec, plan, tasks, bug, conformance, epic-plan; three rounds; test audit and converge at the end; bug record; limits of size | required: the steps of the contract |
| Reviews bound to a commit; no merge without them (`record-verdict.sh`, `verdict-guard.sh`, `premerge-check.sh`) | board: a required step must have passed for the reported commit (#3061) |
| Waiting for CI, merging, holding, closing the unit (`wait-merge.sh`, `hold.sh`, …) | board |
| Ledger, handover at 150k, resume, checkpoints, token rows | board and `of`: the journal, committed phases, #3141 |
| Rounds after the first read only the correction | dropped: a fresh reviewer reads the change as it is. The agent has no earlier findings, and the program has no snapshot. It costs tokens, which the comparison shows |
| Strong model for planning, cheaper one for building | dropped: R5 |
| `plan-drift.sh` | replaced by a point of `review-milestone`: files changed that no task names, and the reverse |
| Gate list of each task | dropped: the steps and their results are the list |
| Rubric points that name this repository (eight principles, kind stack, crates, geometry gates) | the constitution of the project, which each rubric reads; this repository's own steps |
| UI review | own step |
| An open marker becomes a clarify question (rubric of the specification) | the step `clarify`; `rubrics/micold.md` for boardless runs |
| Design, milestones and a close as pull requests of one run | tasks of one issue; the close goes into the closing milestone |
| `effort:*` as a level | dropped but beside `bug` and `chore` (spec, FR-003) |
| Review of a plan before building in `bug` and `chore` | added: `review-plan` (FR-005) |

## R13. Browser tests in CI

**Decision**: a job for three files of `client-e2e-real`, in Chromium. **Why**: the owner wants each milestone to have an end-to-end test that would have caught its faults; those tests run by hand only (`#[ignore]`). **Rejected**: *the kind suite `workers`*: no web client in it, and its model is scripted for one walk. *All of
`client-e2e-real`*: other features, longer.

## R14. Pull requests (concern 9)

**Decision**: after the design's own pull request, two of code, and one of documents after the owner's runs. **Rejected**: *one*: FR-020. *The preset in several*: each is a full CI run; a preset without `design` sends features nowhere; rubrics may not exist twice. *The rows in PR 2*: the runs need it merged.

The switch needs no code that waits: a fixture with the same files is tested from M4, and M5 moves it to `.micold/flow/`.
