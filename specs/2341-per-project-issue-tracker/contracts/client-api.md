# Contract: client API for the project issue tracker

Over the orchestrator's WebSocket API (`crates/micold-core/src/client_api/messages.rs`), types
generated into `packages/protocol/src/generated/client-api.ts`; wrappers in
`packages/protocol/src/api.ts`. Writes need the Owner role (`orchestrator/authz.rs`
`may_write_settings`, the gate `UpdateProject` already passes, FR-016); any signed-in user reads.

## Reading

`ListProjects` → each `RegistryProject` carries:

```json
{
  "tracker": { "kind": "jira", "github": { "repository": null },
               "origin": "user", "notice": null, "noticeDismissed": false },
  "jira": { "connection": { "site": "acme.atlassian.net", "projectKey": "APP",
            "email": "dev@acme.test" }, "baseUrl": null },
  "jiraTokenSaved": true,
  "trackerLagging": ["daemon-b"]
}
```

`tracker: null` = not migrated yet (fallback: the serving daemon's switches). Never a token value.

## Saving the group

`update_project { project, patch: { tracker, jira } }`: the tracker and the Jira connection are
written whole in one transaction (a patch of `jira` or `repository_url` alone is checked against
the stored tracker, and refused as below when it would break it); `origin` is stored as `user` and `notice` cleared whatever the
client sends. Refusals (nothing stored, FR-007):

| Code | When | Message names |
|---|---|---|
| `invalid_input` + `missing_jira_field:<site\|projectKey\|email>` | *Jira* with a blank field | the field |
| `invalid_input` + `bad_repository` | repository not `owner/name`, URL or `.git` form | the entry |
| `invalid_input` + `other_host` | repository on another host than the remote | the host |
| `forbidden` | not Owner | |

## The Jira credential

`set_project_jira_token { project, token: string | null }` → `jira_token { saved: bool }`. `null`
or blank clears; an unknown project is refused `unknown_project`, a non-Owner `forbidden`. A saved
token keeps the project in the registry until it is deleted, where it is named `Jira API token`.
The value is never returned; the client clears the field after save (FR-006, `SecretInput`).

## The notice

`dismiss_tracker_notice { project }` → `ok`. Idempotent; nothing to do when no notice is pending.

## Reads that follow the setting (FR-009, FR-010, FR-011)

`ListIssues` and `ListTickets` (today's calls from `IssuePicker`/`TicketPicker`) answer by the
project's tracker:

| Tracker | `ListIssues` | `ListTickets` |
|---|---|---|
| *GitHub issues* | repository override or remote, project token | `tracker_other` |
| *Jira* | `tracker_other` | orchestrator reads Jira with the project's token; with no token: relays to an old daemon (no `issue-tracker/1`), else `no_token` naming the *Issue tracker* group |
| *None* | `tracker_none` | `tracker_none` |
| not set | today's path (daemon switch) | today's path |

Refusal codes added: `tracker_none`, `tracker_other`, `no_github_repository`,
`github_repository_forbidden`; `not_connected` and `no_token` reworded to name the *Issue tracker*
group. `ReviewStatus`'s issue rows are read only for *GitHub issues* (pull request rows unchanged).
