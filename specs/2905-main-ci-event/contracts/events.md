# Contract: the events `main_ci_failed` and `main_ci_recovered`

Messages of kind `event` from the runtime to a coordinator, read with `read_inbox` in `events`. `type` is
the name of the event, `body` a JSON text. No other tool or API changes.

## `main_ci_failed`

Subject: `main_ci_failed <repository> <workflow> #<run number>`

```json
{
  "type": "main_ci_failed",
  "project": "remote:github.com/octo/repo",
  "repository": "repo",
  "workflow": "CI",
  "branch": "main",
  "run": { "number": 2283, "url": "https://github.com/octo/repo/actions/runs/52386642518" },
  "commit": "6adbbde4f60485fbf89766868cccf5185c9a7dec",
  "already_failing": true,
  "failed_jobs": [ { "name": "e2e", "new": true }, { "name": "lint", "new": false } ],
  "more_failed_jobs": 0,
  "meaning": "..."
}
```

- `repository` is the label of the repository in the project, as in `ci_failed`.
- `run` is the newest run in which a job marked `new` failed, also one that GitHub shows as cancelled, as after a job hit its time limit. A job that is not new can have failed in an earlier run.
- `already_failing`: the coordinator was told before that this workflow fails, and not yet that it recovered.
- `failed_jobs`: at most 20, the new ones first, then by name. `more_failed_jobs` counts the others. The
  job without a name is an entry like the others, with `"name": null`, and comes first among the new or the known ones.
- `meaning`, one text that says: this workflow fails on the default branch; which jobs are new; when there is an entry
  without a name, that a run failed without a failed job, as one that could not start, and whether that is new; that the runtime starts
  no fix; that the same failure is not told again; and that `main_ci_recovered` follows when all jobs pass.

## `main_ci_recovered`

Subject: `main_ci_recovered <repository> <workflow> #<run number>`. The same fields without
`already_failing`, `failed_jobs` and `more_failed_jobs`. `run` and `commit` are the newest run in which a job
passed that was failing. `meaning` says that no job of the workflow is known to fail on the default branch any
more, and that the runtime starts nothing by itself.

## GitHub requests

All `GET` under `/repos/{owner}/{name}`, with the project's token (*Actions: Read-only* and *Metadata*):
the repository itself; `actions/runs`; `actions/runs/{id}`; `actions/runs/{id}/attempts/{n}/jobs`; `actions/workflows/{id}/runs`.
The branch is percent-encoded in the query.

## The fake GitHub (tests)

`POST /__main_ci` with `{"repo": "octo/repo", "runs": [{"id", "attempt", "workflow_id", "name", "number",
"event", "branch", "status", "conclusion", "sha", "created_at", "jobs": [{"name", "conclusion"}]}]}` replaces
the runs of a repository; a run that comes again with a higher attempt keeps the jobs of its earlier ones. The five requests above answer from it, with the filters `branch`, `event`, `status`, `page` and `per_page`.
