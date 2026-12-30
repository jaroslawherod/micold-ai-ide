# Contract: step results

## Journal

Format 1 of [#3060's runner.md](../../3060-project-flows/contracts/runner.md), *Journal*, gets these keys. A program that does not know them
leaves them as they are.

| Key | Meaning |
|---|---|
| `began` | when this journal was made, Unix milliseconds; for a journal from before this key, when it was added; 0 in the report of a daemon that has no journal |
| `changes` | how often it changed; a call that changes nothing leaves it |
| `planned` | whether a task of the fast path went back to Plan; stays true |
| `results` | by step, the last result; a new visit keeps it |
| `current.heads`, `current.clean` | for a step of `check` or `review`, as in a result |

A result:

| Key | Meaning |
|---|---|
| `result` | `passed`, `failed`, `stopped` or `did not apply` |
| `at` | Unix milliseconds; null for a result from before this key |
| `code`, `value` | the reason in a form to translate, both text, or null |
| `reason` | the reason as text, or null; at most 1,000 characters, then `cut` is true |
| `heads`, `clean` | in `check` and `review`: commit by label, and whether no worktree had uncommitted files; those the step began with for a command, a review that something changed under, and a step that was cut off. `heads` is null and `clean` false when Git could not tell |
| `found` | in `check` and `review`: the last clean result (`result`, `at`, `heads`, `code`, `value`, `reason`, `cut`) for each set of commits, this one's included, the latest 8, the newest last. A result with uncommitted files, or without `heads`, changes nothing here |

| `code` | `value` | When |
|---|---|---|
| `exit` | the code | a command said no |
| `could_not_run` | the code, or the signal with `-` | it could not run |
| `time_limit` | the minutes | over the limit |
| `cut_off` | | ended from outside |
| `changes` | | the reviewer asks for changes |
| `review_changed` | | a commit or a file changed during the review |
| `commit_changed` | | the third attempt was used up by new commits |
| `labels`, `paths`, `flow` | what the condition names | it did not match |
| `replaced` | the id of the step in its place | |
| null | | the worker's own words, in `reason` |

The third failed attempt gives `stopped` with the code of that failure. **No result has the output of a command.** `answered` leaves the
result and clears the count.

A journal from before these keys gets `results` at its first call: the result and the commits of each mark, else the result of the last entry
of the log for the step without a commit; no `code`, no `at`. `flow/tests/steps/` has one journal for each kind of result.

## Link

| Message | Sent | |
|---|---|---|
| `ClientMsg::TaskSteps { task, digest, steps }` | by the daemon, when the verdict lists `task-steps/1`: at a change, at most once a second; after linking and every 60 s for each flow of a session | not answered |
| `ClientMsg::ReadTaskSteps { req, task, digest }` | by the orchestrator, to a daemon that announced `task-steps/1` | `OperationResult::TaskSteps { task, digest, steps }`, `steps` null when the daemon cannot tell them: the journal is from before `results`, is not a journal, or its report is over 4 MiB. An error of the disk is an error, as no answer is; within 3 s |

`steps` is the JSON text of `StepsReport` ([data-model.md](../data-model.md)), as `PutTaskFlow` carries its texts, so `platform` knows no step. At
most 4 MiB. Steps that the daemon cannot tell are not pushed: the card stays as it was told last. At a report null accepts (plan.md, design 4, rule 3)
and an error or no answer does not (rule 6). `PROTOCOL_VERSION` goes up by one;
`MIN_COMPATIBLE_PROTOCOL_VERSION` stays.

`task-steps/1` stands in both lists: what a daemon announces and what `ORCHESTRATOR_CAPABILITIES` has.

## The rule

`missing(view, repository, commit)`:

1. The actions `check` and `review`, all their steps in order.
2. A step is **found** for the commit when an entry of its `found` has this commit for this repository; the newest such entry counts. Its last
   result is not asked: a run beside an uncommitted file takes nothing back that passed for the commit alone.
3. Not missing: found *passed* or *did not apply*.
4. The default step is not missing when a replacing step of its action was found *passed*, and is not named while a replacing step is
   itself missing.
5. Every other step is missing. What is known of it, the first that holds: it is under way; it was found *failed* or *stopped*; it has no
   result: never ran; its last result is *failed* or *stopped*; its last result has this commit and is not clean: uncommitted; else:
   another commit, that of this repository.

`missing` is asked only once the results are known: when a report is accepted or refused without them is plan.md, design 4.

*Failed* and *stopped* carry `code` and `value` beside `reason`, so that a client can say them in its language.

A step that passed for the commit and is under way again for a later one is not missing: what was found for the commit holds.
