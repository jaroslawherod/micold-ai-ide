# Quickstart: verify the events for main

## A. Automated

```sh
scripts/dev/build-lock.sh cargo test -p micold-core coordination::main_ci
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator main_ci::
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test main_ci
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator pr_monitors::
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator merge_gate::
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator store_migrations::
scripts/dev/build-lock.sh cargo test -p micold-e2e fake_github
```

The third is the end-to-end check: orchestrator, linked daemon and fake GitHub over real sockets.

## B. By hand, on an install with a GitHub project

1. Give the project's token *Actions: Read-only*. Start a coordinator with the project selected.
2. In a test repository, push a workflow with a job that fails to the default branch.
3. Within 60 seconds of the end of the run the coordinator is told of a message; `read_inbox` shows one
   `main_ci_failed` with the run, the commit and the job.
4. Re-run the failed job. It fails again: no further message.
5. Push a fix. When its run passes: one `main_ci_recovered`.
6. Take *Actions* away from the token: no message, and one line in the orchestrator's log that names `no_access`.

There is no screen to look at.
