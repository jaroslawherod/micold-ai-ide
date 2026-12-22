# Contract: coordinator tools

## Refusal `access_missing`

A new row in `crates/micold-core/src/mcp/errors.rs`. Returned by `start_task` and a coordinator's `create_worktree` before anything is created.

```json
{
  "code": "access_missing",
  "message": "project app cannot start work: repository app has no GitHub token (project settings, GitHub token); no git author (project settings, Git author, or [git] config_file in the daemon configuration: <guide URL>)",
  "access": {
    "project": "app",
    "missing": [
      {"item": "token", "repository": "app", "reason": "none"},
      {"item": "author"}
    ]
  }
}
```

`reason`: `none`, `unsaved`, `ambiguous`, `rejected`, `cannot_push`; all but `none` carry the token `names`. The message names no daemon and no value.

## Refusal `several_repositories` (M1 only)

From M1 until M2 merges, `start_task` and a coordinator's `create_worktree` refuse a project with several repositories, before the access check and before anything is created: "project app has several repositories; workers over several repositories cannot get GitHub access yet". `start_capacity` with that project answers `admit: false` with the same reason. The task stays queued. It is not stored on the task and the board shows nothing for it. M2 removes the code and its row.

## `start_capacity`

New optional argument `project`. Without it, the answer is today's, from the daemon. With it, a coordinator's call goes to the orchestrator; a project outside the selection is `project_not_assigned`, and a worker is refused.

```json
{"admit": false, "reason": "access_missing", "access": {
  "repositories": [{"repository": "app", "token": "missing", "reason": "none"}],
  "author": "present"}}
```

States: `present`, `missing`, `not_verified`. `admit` is the verdict of the decision `start_task` takes. With no eligible daemon the author is `not_verified` and `reason` is the placement's.

## `get_issue` (read only)

Arguments: `project`, `number`, `repository` (required when the project has several). Answer: `repository`, `number`, `title`, `body`, `state`, `labels`, `url`. A pull request's number is `not_found`.

## `create_issue`

Arguments: `project`, `title`, `body`, `repository` as above, and `confirmation_id` for a follow-up. `create_issue` joins `CONFIRMING_TOOLS` in `crates/micold-core/src/mcp/tools.rs`, which adds that argument.

| Outcome | Answer |
|---|---|
| Allowed and filed | `repository`, `number`, `url` |
| Declined | the existing declined error; nothing sent |
| No answer in 60 s | the existing pending answer with its id; answerable 10 more minutes |
| Withdrawn unanswered | the existing expired error, distinct from declined |
| GitHub gave no answer | `issue_unknown`: it may or may not exist; ask the user before trying again |

## Refusals of both issue tools

| Code | When |
|---|---|
| `project_not_assigned` | the project is not selected |
| `invalid_argument` | several repositories and none named, the code `report_pr` gives; the message lists them |
| `unknown_repository` | not one of the project's; the message lists them |
| `access_missing` | no usable token |
| `github_unavailable` | a read got no answer, or GitHub limited the rate |

`invalid_argument` and `unknown_repository` come from `repository_of` in `pr_watch.rs`, whose messages gain the list. New rows in `crates/micold-core/src/mcp/errors.rs`: `access_missing` (M1), `several_repositories` (M1 only, below), `github_unavailable` and `issue_unknown` (M3).

All but `github_unavailable` come before any request for the issue reaches GitHub, and before any prompt. A worker is refused both tools; it has `gh`.
