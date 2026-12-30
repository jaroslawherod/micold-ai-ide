# Quickstart: 3247

## A. Automated

`mise run test-core`, then `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator settings`, then the client's unit tests and `apps/client/e2e/coordinator-settings.spec.ts`. The end-to-end tests of each milestone are in the target `hold_and_first`.

## B. By hand (local kind stack)

1. **M1**: two coordinators in one project that requires approval. Set one to "not required": the confirmation names the project. Its green pull request merges, the other's waits.
2. Set one of its queued tasks to "required", let the coordinator cancel it and queue the same issue again: the new task shows "required" with the first task as the source. Choose "default" there: a confirmation, then both follow the coordinator.
3. As an operator: the approval controls are off with a reason; adding a project to the first coordinator is refused.
4. **M2**: auto-start on for one coordinator: only its queued tasks start. Set one task to 1 failed attempt and let its checks fail: the question comes at once.
5. **M3**: a confirmed model for the project, another for the coordinator, a third for a task: two workers start on the coordinator's and the task's.
6. Give a task more memory and start it: `kubectl get pod` shows its limit; the next task's pod has the project's. Enter more than the largest: refused with the range.
7. Each view at 390 px, in light and dark, with the keyboard alone.
