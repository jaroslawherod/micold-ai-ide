# Research: The coordinator is told when CI on main fails

The answers of GitHub below were read on 2026-12-28 from this repository with the project's fine-grained token.

## R1: REST, not GraphQL

- **Decision**: `GET /repos/{o}/{r}/actions/runs`, `/actions/runs/{id}` and `/actions/runs/{id}/attempts/{n}/jobs`, sent
  through `GhRunner` and `HttpGh` with `--include`.
- **Rationale**: they give the event, branch, attempt, number and result of a run and the result of each job.
  They need one permission that a fine-grained token can have: the answer's
  `X-Accepted-Github-Permissions` header says `actions=read`.
- **Alternatives**: *GraphQL check suites* of the newest commits would need fewer requests, but go through
  the permission for checks, which GitHub does not offer for fine-grained tokens. *The check state of
  the newest commit*: refused in the spec (ledger D1). *Webhooks*: the orchestrator would have to be
  reachable from GitHub.

## R2: What is read in every cycle

- **Decision**: two lists every 40 seconds.
  1. `runs?branch={main}&per_page=30&exclude_pull_requests=true`, newest first. Further pages only while
     the page does not reach `read_to`, the creation time of the newest run at the last complete list.
     At the first read and after a **gap** (`listed_at`, when the last complete list began, is more than one and a half
     cycles ago: a start, an outage, no running coordinator) with `per_page=100`, back to the earlier of `read_to` and 24 hours ago.
  2. `runs?branch={main}&status=in_progress&per_page=100&exclude_pull_requests=true`.
- **Rationale**: runs are listed by creation, and a re-run keeps its creation time, so the first list
  alone never shows a re-run of an older run. This is not rare: a `release` run created on 2026-09-13
  has attempt 4 waiting, started on 2026-12-23. The second list shows every such run while it
  runs, and is nearly empty (1 run at the time of reading). A run last seen running (`live`) and in
  neither list as unfinished now has ended: when the first list does not show its result, it is read by its
  id. When that answer says that it only waits, it stays in `live` as waiting, and R4 looks at it.
- After a gap the longer list finds the runs of the last 24 hours that were started again and ended meanwhile.
- 30 runs are about 480 KB (100 were 1.6 MB; `HttpGh` asks for no compression) and about 10 hours here.
- 40 seconds leave 20 seconds for the requests of the cycle and the store.
- **Alternatives**: *every unfinished run by its id in every cycle*: costs requests for as long as a run
  waits, and finds no re-run of an old run. *One list with 100 runs*: three times the data, same gap.
  *Conditional requests*: they count as requests, and `HttpGh` sends no such header.

## R3: Which runs count

- **Decision**: `event` is `push`, `schedule` or `workflow_dispatch`, and `head_branch` is the default
  branch. A workflow is a CI workflow when a run of it with `event=push` on main was seen, or, for one
  seen only by schedule or by hand, when
  `actions/workflows/{id}/runs?branch={main}&event=push&per_page=1` has a `total_count` above 0, asked once and kept.
- **Rationale**: the list of main also holds runs of `dynamic` (dependency updates, 8 of 100 here), and
  of pull requests from forks whose branch is called as main is. The past pushes answer what the
  definition in the spec asks without reading and understanding the workflow file.
- **Alternative**: *parse the workflow files*: more requests, and the rules for `on:` in our code.
- **Limit**: a tag with the name of the default branch cannot be told from the branch.
- The default branch itself is read every 5 minutes. The answers of runs do not name it (their
  `repository` has no `default_branch`). *Reading it before every event* was refused: one more request in the way
  of each event, for a change that hardly ever happens; the delay is a limit in the spec.

## R4: The first read, and old failures

- **Decision**: at the first read `since` is 24 hours before, and the first list is read back to it. When
  no run in it passed or failed without being cancelled, three requests (`event=push`, `schedule`, `workflow_dispatch`, each with
  `status=completed`, 30 runs) find the newest one that did, and the cancelled ones after it, whose jobs then tell (R5). After that a run counts when it was
  created at or after `since`, was taken before, or holds a broken job.
- **Looks**: every second cycle reads one run by its id, the one looked at longest ago of those that are on no
  list and hold a broken job or were last seen waiting. After a gap all of them are read at once. This
  finds a re-run that began and ended between two cycles or during an outage.
- **Rationale**: FR-008, read as it stands: the newest run with a result is one run of the repository, not one for each workflow.
- **Limit** (in the spec): the first read finds a run older than 24 hours, cancelled or not, only among the newest 30 ended runs of its kind.
- **Limit** (in the spec): with *n* such runs, a re-run of one that took under 40 seconds is told up to 80 seconds times *n* late.
  A re-run under 40 seconds of an old run that holds no broken job and did not wait is not seen.
- **Alternative**: *a look in every cycle*: 45 requests an hour more, which the reading of jobs needs.

## R5: Which jobs are read

- **Decision**: `runs/{id}/attempts/{n}/jobs?per_page=100` of the attempt whose result was taken, further pages by
  `total_count`. The jobs of every failed run are read, the newest run first. Then come, the newest run first, the jobs of every
  cancelled run, which counts as failed when a job in it is `failure` or `timed_out`, and those of a passed run, only while it is newer than the entry of a job of its workflow that is broken or told to a
  coordinator; the others are read in later cycles, while under 35 of the 55 requests are used.
- **Rationale**: a passed run says nothing about a job that it skipped, so its jobs must be known, but only a
  broken job, or a told one whose recovery must name the newest run, makes them urgent. A first read here has 10 failed runs and some 30 passed ones in 24 hours.
- **Cancelled runs** (decided by the user, ledger D6): GitHub ends a job at its `timeout-minutes`, and so the run, as `cancelled`.
  Of the 60 newest cancelled CI runs here, 7 ran jobs, each with `ci complete` = `failure`; the other 53 were replaced
  while they waited and answer `{"total_count":0,"jobs":[]}`. The list does not tell the two apart, so each costs one request, once
  for each attempt: some 20 a day here. One that is not read yet holds the events of its workflow back, since it can break a job
  that an event would call well. *The annotations of the cancelled jobs* would tell a time limit from a stop by hand, but cost one
  request more for each and depend on the wording of GitHub's message.
- An attempt also gives the jobs that a re-run of the failed ones did not run again: run 52206040249 answers 33
  jobs for its attempt 1 (1 failure, 1 cancelled) and 33 for its attempt 2 (all passed or skipped).
- In a failed run `failure`, `timed_out` and `cancelled` are failed, `success` is passed, all else is no
  result. In a passed run all but `skipped` have passed. (Spec, *Job result*.)
- **Alternatives**: *`runs/{id}/jobs?filter=latest`*: answers for the newest attempt, so a run that was started again
  before its jobs were read would look like a failed run without a failed job. *Read the jobs of every run at once*: simpler, but a first read of a busy repository would not be done in 60 seconds.

## R6: One document for each repository

- **Decision**: one row for each repository with the state as JSON; what each coordinator was told is in it.
- **Rationale**: the whole state is read and written together by one writer, nothing queries into it,
  and one row and the messages fit one transaction. That makes "stored and told" one step, so FR-007
  needs no replay keys: `request_id` is a new UUID for each event, as two events can be about one run.
  `messages_store::insert_in` is there and `go_ahead_store.rs` uses it the same way.
- **Alternatives**: *tables for workflows, jobs and told jobs*: three tables and joins that nobody asks
  for. *Store the event first and note it later*, as the PR monitors do: after a stop in between, a
  main that recovered meanwhile would never be told as recovered.
- Told entries of coordinators that no longer exist are dropped at a save. A passed job result older
  than 30 days that is no told job is dropped, so that jobs with ever new names do not pile up.

## R7: Newer run, times

- **Decision**: of two runs of one workflow the one with the higher `run_number` is newer; the attempt
  decides within a run. Times are compared as text: GitHub writes UTC to the second with `Z`, as
  `local_time::rfc3339_utc` does.
- **Rationale**: `run_number` counts the runs of one workflow in the order of their creation, and a re-run keeps it.

## R8: Size of an event

- **Decision**: 20 jobs, the new ones first; each name and the workflow's name cut to 200 bytes with
  `clipped` (moved from the orchestrator's `messages` into the core), which cuts between characters. The body stays under `MAX_BODY_BYTES` (16 KiB) as valid JSON.

## R9: The request budget over a restart

- **Decision**: the times of the requests are stored beside the state and saved before a request is sent.
- **Rationale**: FR-013 has no exception for a restart, and a count that began anew could spend the share of an hour twice.
- **Alternatives**: *a count in memory with some requests to spare*: does not hold for a restart after a large
  first read. *GitHub's own `X-RateLimit-Remaining`*: counts what others do with the token too.
