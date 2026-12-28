# Data model: The coordinator is told when CI on main fails

## Table `main_ci` (new, migration `0047_main_ci.sql`)

| Column | Type | |
|---|---|---|
| `tenant_id` | TEXT NOT NULL | |
| `repository` | TEXT NOT NULL | `owner/name` on GitHub, lower case |
| `state` | TEXT NOT NULL | `RepoState` as JSON |

Primary key (`tenant_id`, `repository`). One writer, the watcher. A state that cannot be read is logged
and stops the watching of that repository; it is not replaced, as that would tell everything again.

## `RepoState`

| Field | |
|---|---|
| `branch` | the default branch it is about |
| `since` | runs created before it do not count, but for the exceptions of R4 |
| `read_to` | creation time of the newest run at the last complete list; none before the first |
| `ci` | workflow id to whether it runs on pushes |
| `live` | ids of the counting runs last seen unfinished |
| `seen` | run id to the attempt whose result was taken; kept for runs on the last list, in `unread` or holding a broken job |
| `unread` | runs with a result whose jobs are not read yet: `Run` and whether it failed |
| `workflows` | workflow id to its name and, for each job name, `JobResult { run: Run, failed: bool }` |
| `told` | coordinator id to workflow id to the set of told jobs; no entry: not told as failing |

`Run`: `id`, `attempt`, `workflow`, `number`, `commit`, `url`, `created_at`. The job without a name is `""`.

In memory only: the budget, the time of the last read of the default branch, the last look at each old
failed run, the last logged reason.

## Transitions

**A run with a result is taken** when it counts and its attempt is higher than the one in `seen`. It goes
to `unread`, in the place of an earlier attempt. A run without a result (unfinished, or ended as
anything but `success`, `failure`, `timed_out`, `startup_failure`) changes no job result.

**Its jobs are read**: for each job with a result (R5), the entry is replaced when the run's
(`number`, `attempt`) is not lower than the entry's. In a failed run with no failed job, `""` is failed.
In a passed run, `""` is passed. The order in which runs are read does not matter.

**Broken**: the entry of the job is failed. **Settled**: the list of this cycle was complete, and
`unread` holds no failed run of the workflow and none that is newer than the run of a broken job of it.

**Telling** coordinator *c* of a settled workflow *w*, with *B* the broken jobs and *T* the told jobs:

| *T* | *B* | Event | *T* after |
|---|---|---|---|
| none | empty | none | none |
| none | not empty | `main_ci_failed`, all jobs new | *B* |
| some | a part of *T* | none | *T* |
| some | not a part of *T* | `main_ci_failed`, new: *B* without *T* | *T* and *B* |
| some | empty | `main_ci_recovered` | none |

The failure event names the newest run among the entries of the new jobs. The recovery event names the
newest run among the entries of the jobs in *T*.

**Another default branch**: a new `RepoState`; what was told is gone with the old one.

**A restart, an outage, a stopped coordinator, a project no longer selected**: the state stays as it is.
