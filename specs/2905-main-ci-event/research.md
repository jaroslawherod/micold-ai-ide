# Research: The coordinator is told when CI on main fails

The answers of GitHub below were read on 2026-12-28 from this repository with the project's fine-grained token.

## R1: REST, not GraphQL

- **Decision**: `GET /repos/{o}/{r}/actions/runs`, `/actions/runs/{id}` and `/actions/runs/{id}/jobs`, sent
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
  2. `runs?branch={main}&status=in_progress&per_page=100&exclude_pull_requests=true`.
- **Rationale**: runs are listed by creation, and a re-run keeps its creation time, so the first list
  alone never shows a re-run of an older run. This is not rare: a `release` run created on 2026-09-13
  has attempt 4 waiting, started on 2026-12-23. The second list shows every such run while it
  runs, and is nearly empty (1 run at the time of reading). A run seen unfinished before (`live`) and in
  neither list as unfinished now has ended: when the first list does not show its result, it is read by its
  id, once. When that answer says that it only waits, it is forgotten; it is in the second list
  as soon as it runs.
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

## R4: The first read, and old failures

- **Decision**: at the first read `since` is 24 hours before, and the first list is read back to it. When
  no run in it has a result, three requests (`event=push`, `schedule`, `workflow_dispatch`, each with
  `status=completed`, 30 runs) find the newest one with a result. After that a run counts when it was
  created at or after `since`, was taken before, or holds a broken job.
- Each cycle also looks by its id at one run that holds a broken job and is on no list, the one looked
  at longest ago; after a start of the process and after an outage at all of them. This finds a re-run that began
  and ended between two cycles or during an outage.
- **Rationale**: FR-008, read as it stands: the newest run with a result is one run of the repository, not one for each workflow.
- **Limit**: with several old failed runs, a re-run of one that took under 40 seconds is told up to 40 seconds later for each other one.

## R5: Which jobs are read

- **Decision**: `runs/{id}/jobs?filter=latest&per_page=100`, further pages by `total_count`. The jobs of
  every failed run are read. The jobs of a passed run are read at once only when it is newer than a
  run that holds a broken job of its workflow; the others are read in later cycles, while under 60 of
  the 100 requests are used.
- **Rationale**: a passed run says nothing about a job that it skipped, so its jobs must be known, but only a
  broken job makes them urgent. A first read here has 10 failed runs and some 30 passed ones in 24 hours.
- `filter=latest` also gives the jobs that a re-run of the failed ones did not run again: a run with 33 jobs
  answered 33 for its attempt 2 and 66 with `filter=all`.
- In a failed run `failure`, `timed_out` and `cancelled` are failed, `success` is passed, all else is no
  result. In a passed run all but `skipped` have passed. (Spec, *Job result*.)
- **Alternative**: *read the jobs of every run at once*: simpler, but a first read of a busy repository would not be done in 60 seconds.

## R6: One document for each repository

- **Decision**: one row for each repository with the state as JSON; what each coordinator was told is in it.
- **Rationale**: the whole state is read and written together by one writer, nothing queries into it,
  and one row and the messages fit one transaction. That makes "stored and told" one step, so FR-007
  needs no replay keys. `messages_store::insert_in` is there and `go_ahead_store.rs` uses it the same way.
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
  `messages::clipped`, which cuts between characters. The body stays under `MAX_BODY_BYTES` (16 KiB) as valid JSON.
