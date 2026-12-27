# Data model: #2816

## Core types (`crates/micold-core/src/orchestrator/access.rs`, new)

| Type | Fields or values | Rule |
|---|---|---|
| `ItemState` | `Present`, `Missing`, `NotVerified` | what `start_capacity` reports |
| `TokenGap` | `reason` (`None`, `Unsaved`, `Ambiguous`, `Rejected`, `CannotPush`), `names` | names only, never a value; `names` is empty for `None` |
| `RepositoryAccess` | `label`, `token: ItemState`, `gap: Option<TokenGap>` | not on github.com: `Present`, no gap |
| `AuthorAccess` | `Project`, `Daemon`, `Missing`, `NoneEligible`, `Unknown` | `NoneEligible` and `Unknown` (an eligible daemon has not reported yet) are reported as not verified; the start then finds no room (`no_capacity`) |
| `ProjectAccess` | `project`, `repositories`, `author` | one snapshot per decision |
| `AccessRefusal` | `project`, `missing: Vec<MissingItem>` | never empty; every gap in one refusal |
| `MissingItem` | `Token { repository, reason, names }`, `Author` | names no daemon |

`decide(&ProjectAccess) -> Result<(), AccessRefusal>` refuses on any `Missing`, never on `NotVerified`. Refusal order in a start: selection and queue rules, `access_missing`, then placement (`no_capacity`). An author needs a non-empty name and email.

## Changed types

| Type | Change |
|---|---|
| `DaemonFacts`, `StructuralKey` (`orchestrator/facts.rs`) | `git_author: bool`, default false |
| `Candidate` (`orchestrator/placement.rs`) | `git_author: Option<bool>`; none until the daemon reports |
| `CoordinatorCallError` | optional `access: AccessRefusal`, beside today's code and message |
| `TaskRow` (`client_api/messages.rs`) | optional `start_refusal: AccessRefusal` |
| `ClientMsg::WorkspaceProvision` | optional `access: WorkspaceAccess` |
| `ClientMsg::WorkspaceHold` (new) | `req`, `unit`, `session`, `worktrees`, `harness`, `access` |
| `ConfirmTarget` (`mcp/confirm.rs`) and its client message | `Issue { repository, title, body }`, `IssueComment { repository, number, title, body }` |

`WorkspaceAccess` (`work_order.rs`): `task_id`, `git_identity`, `grants: Vec<RepositoryGrant>`. `RepositoryGrant`: `repository` (`host/owner/name`), `token: Option<HandedToken>`. `Debug` stays redacted through `SecretToken`.

These change the link and client protocols, so each milestone that touches them raises `PROTOCOL_VERSION`. A daemon on another version is not eligible for placement today, so it never gets a new message. A re-hold also requires the new capability `workspace-access/1`.

## Stored state (orchestrator)

Migration `0029_start_refusal.sql`, for `migrations/sqlite` and `migrations/postgres`: `queue_tasks.start_refusal`, nullable JSON of `AccessRefusal`.

- Set when a start of the task is refused with `access_missing`; the task stays in TODO and takes no place.
- Cleared when the task starts, is cancelled, or a later start is refused for another reason.
- It is a record of the last attempt. A saved setting does not clear it; the next `start_task` does.

No token or author is stored anywhere new. The access project of a session is derived from the units table (research R5).

Migration `0030_issue_writes.sql`, for both dialects, two tables keyed by coordinator and its session (`coordinator_runtime.session_id`):

| Table | Row | Written | Removed |
|---|---|---|---|
| `issue_approvals` | coordinator, session, repository (`owner/name`, lower case) | when an allowed write reaches the orchestrator | with the session: rows of another session of the coordinator are never read, and go at its next approval; those of a removed coordinator are never read |
| `issue_unknowns` | coordinator, session, SHA-256 of the draft (tool, repository, number, title, body) | before the draft is shown to the user or sent to GitHub | when the daemon says that it has the answer that it was made, or when GitHub refused it |

A row of `issue_unknowns` makes the same draft ask the user again. One that is left by an orchestrator or a daemon that stopped in the middle of a write reads as an unknown outcome, which it is; one of a draft the user declined, or did not answer, keeps it from being sent on an allow given to another. Neither table holds a text or a token.

## Memory only (daemon; may be lost)

| State | Rebuilt from |
|---|---|
| Grants of a task | the orchestrator's order, or `WorkspaceHold` after a restart |
| Session roots and registered git children | each spawn |
| Files to scrub for a session (its conversations and reported subagent transcripts) | the hooks; after a restart, the session's conversation and the directory beside it |
| Values to mask | each hand-over; a restarted daemon scrubs a transcript with the values handed again |

A value replaced before a restart is unknown afterwards, which is why the files are scrubbed after every turn and not only at the end. A daemon that stops in the middle of a turn, with the token replaced before the resume, leaves the old value in them (research R10).

## Audit entries

| Action | Actor | Names |
|---|---|---|
| `token.handed` (exists) | `coordinator:<id>` for a start, `orchestrator` for a re-hold | token, access project |
| `issue.created` (new) | `coordinator:<id>` | token, project, repository and number |
| `issue.commented` (new) | `coordinator:<id>` | token, project, repository and number |
| `issue.unknown` (new) | `coordinator:<id>` | token, project, repository; for a comment the issue's number |
