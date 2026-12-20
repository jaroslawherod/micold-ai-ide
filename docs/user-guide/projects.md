# Projects and their repositories

A project in the orchestrator's registry is a named set of one or more repositories. Tasks and
workers name a project; a worker's workspace holds one worktree of each of the project's
repositories. Settings › **Projects** shows each project as a card; its **Repositories** group lists
them.

## The repository list

Each repository shows its label, its URL and, on one of them, the **Harness** mark. The label is
the URL's last segment without `.git`, in lower case; a clash in the same project gets `-2`, `-3`,
and a label is never renumbered. A project migrated from a release before repositories has one
repository, the one it had; a project that had no URL keeps one repository without a URL, labelled
by the project's identity, reachable only on a daemon that already holds it.

**Add repository** takes a URL. Adding clones nothing: a worker's workspace clones it when it needs
it. Remove a repository with its **Remove repository** button and confirm. Every open window shows a
change within a few seconds, without a reload.

The orchestrator refuses, in words, and changes nothing when:

| case | answer |
|---|---|
| the URL is not a repository URL | `invalid_repository_url` |
| the project already has that repository | `duplicate_repository` |
| another project has that repository | `repository_in_use` |
| the repository is no longer in the project | `unknown_repository` |
| it is the project's last repository | `last_repository` |
| it is the harness; make another one the harness first | `harness_repository` |
| the project is not in the registry | `unknown_project` |
| you are a viewer | `forbidden` |

## The harness repository

One repository of each project is its harness: the first one added, or the one you pick with
**Make … the harness**. Its `.claude/settings.json`, hooks, `.mcp.json`, root `CLAUDE.md` and skills
apply to the whole workspace; the other repositories add their own `CLAUDE.md` and skills, and their
deny rules stay in force under their own folder. The orchestrator's own managed settings come
first. The **Warnings** list under the repositories names skill clashes and files that could not be
read; it stays empty until workers use multi-repository workspaces.

A viewer sees the list and no control that changes it.
