# Data model: The coordinator is told when CI on main fails

## Table `main_ci` (new, migration `0051_main_ci.sql`)

| Column | Type | |
|---|---|---|
| `tenant_id` | TEXT NOT NULL | |
| `repository` | TEXT NOT NULL | `owner/name` on GitHub, lower case |
| `state` | TEXT | `RepoState` as JSON; none before the default branch was read |
| `requests` | TEXT NOT NULL | `Budget` as JSON |

Primary key (`tenant_id`, `repository`). One writer, the watcher. A state that cannot be read is logged
and stops the watching of that repository; it is not replaced, as that would tell everything again.

## `RepoState`

| Field | |
|---|---|
| `branch` | the default branch it is about |
| `since` | runs created before it do not count, but for the exceptions of R4 |
| `read_to` | creation time of the newest run at the last complete list; none before the first |
| `listed_at` | when the last complete list began, by our clock; set only when a list was read to its end, so an outage shows as a gap (R2) |
| `ci` | workflow id to whether it runs on pushes |
| `live` | id of each counting run last seen unfinished, its workflow, and whether it was running or waiting |
| `seen` | run id to the attempt that was taken and the creation time; kept for runs of the last 24 hours, on the last list, in `unread` or holding a broken job |
| `unread` | ended runs whose jobs are not read yet: `Run` and its `Outcome`, `passed`, `failed` or `cancelled` |
| `workflows` | workflow id to its name and, for each job name, `JobResult { run: Run, failed: bool }` |
| `told` | coordinator id to workflow id to the set of told jobs; no entry: not told as failing |

`Run`: `id`, `attempt`, `workflow`, `number`, `commit`, `url`, `created_at`. The job without a name is `""`.

In memory only: the last look at each run, the last logged reason.

## `Budget`

`cycle`, `branch`, `look`: when the last cycle began, the default branch was last read and a run was last looked
at. `other`: the times of all other requests of the last 60 minutes. A time is saved before its request is sent,
for `other` together with the state as learned so far. So the distances and the count hold over a restart.

## Transitions

**An ended run is taken** when it counts, ended as `success`, `failure`, `timed_out`, `startup_failure` or
`cancelled`, and its attempt is higher than the one in `seen`. It goes to `unread`, in the place of an earlier attempt;
a cancelled one goes beside it, as it may turn out to have no result. Any other run changes no job result.

**Its jobs are read**: a cancelled run counts as failed when a job in it is `failure` or `timed_out`; else it only leaves
`unread` and changes no job result. For each job with a result (R5), the entry is replaced when the run's
(`number`, `attempt`) is not lower than the entry's. In a failed run with no failed job, `""` is failed.
In a passed run, `""` is passed. The jobs are those of the attempt in `unread`, also when the run was started
again since. The order in which runs are read does not change the entries at the end.

**Broken**: the entry of the job is failed. **Settled**: the list of this cycle was complete, and
`unread` holds no failed or cancelled run of the workflow and none that is newer than the entry's run of a job of it that is
broken or told to any coordinator. So neither an event nor the run it names can be overtaken by an unread run.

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

**Storing**: each event gets a new UUID as `request_id`, because `messages` keeps one message for each
`request_id` and `insert_in` answers `None` for a second. If it answers `None`, the whole transaction is rolled
back, and the next cycle tells it again. Nothing is told without its message.

**Another default branch**: a new `RepoState`; what was told is gone with the old one.

**A restart, an outage, a stopped coordinator, a project no longer selected**: the state stays as it is.
