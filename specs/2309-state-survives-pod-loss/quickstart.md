# Quickstart: verify state survives a pod loss (2309)

## A. Unit and in-process (any machine)

1. `mise run test-core` for core changes; for the daemon,
   `scripts/build-lock.sh cargo test -p micold-daemon discover_external restart_task task_book session_records data_lock`.
2. `mise run gate` before pushing.

## B. Kind stack (CI `restart` suite, or locally with `mise run local-stack`)

1. Start the stack with a project, a worktree, a working structured Claude session with earlier
   messages, a project setting and a Claude sign-in; hand a task to a daemon.
2. `kubectl delete pod` the orchestrator pod; wait Ready.
   Expect: project, worktree, setting, sign-in back; the session structured in Auto with its messages;
   a prompt continues the conversation; the task listed running or interrupted.
3. Restart the orchestrator container alone, then one daemon container alone; expect the same.
4. M2 and M3 only: sessions with a non-default model, effort and mode, and one never prompted, are back with
   the same id and settings; a replaced token reaches the task after an orchestrator-only restart.
5. Search the data directories for the test's token values: none (SC-006).

## C. Chart check

`scripts/chart-check.sh`: with persistence on, only the scratch volumes are `emptyDir`.
