# Quickstart: check 3072

## A. Automated

```bash
scripts/dev/build-lock.sh cargo test -p micold-core coordination::board
scripts/dev/build-lock.sh cargo test -p micold-core --test main role_prompt_contract
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator auto_fix
scripts/dev/build-lock.sh cargo test -p micold-daemon --test mcp_binding_spawn
mise run api-types -- --check
```

Expected: all pass. The test names are those of plan.md, *Test strategy*; the tasks phase fixes the exact filters.

## B. By hand

In a running local stack with a coordinator, a project and a test repository:

1. **ON, conflict**: let a task report a pull request; push a conflicting change to its base. Within a poll the task is back in IMPLEMENT and the worker's inbox has one `returned` with `conflict` and the base.
2. **ON, no fix**: `report_pr` again without a commit: `conflict_not_resolved`.
3. **OFF**: turn the switch off in the header. Break a check. The card says "Blocked: waits for your go-ahead", "Needs you" has one question with the check's link, the worker has no message.
4. **Go on**: the card goes to IMPLEMENT, the message has `go_ahead` and `rule`, `bounces` is unchanged.
5. **Leave it**, then set the task to On: it returns.
6. Restart orchestrator and daemon: both values are unchanged, an open question is still open.
7. As a viewer: both controls are visible and disabled; the question has no buttons.

Visual pass, light and dark, 360 px and wide: header with and without waiting questions, card with the choice, question with two pull requests and a long check name, blocked line in both forms.
