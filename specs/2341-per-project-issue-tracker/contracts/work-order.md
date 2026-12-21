# Contract: the tracker in work orders (capability `issue-tracker/1`)

Extends `specs/2126-orchestrator-github-tokens/contracts/work-order.md`.

- A daemon of this feature announces `issue-tracker/1` in `LinkAnnouncement.capabilities`.
- The orchestrator sets `WorkOrder.tracker = Some(OrderTracker { kind, github_repository })` on
  every order (worktree, session, location) of a project whose registry `tracker` is set, and only
  to a daemon that announced the capability. Otherwise the field is absent.
- The daemon holds the tracker with the task in memory and drops it with the task (`EndTask`). It
  never writes it to disk.
- Readers on the daemon, for a project with a held tracker:
  - MCP `create_worktree` with `github_issue` (`crates/micold-daemon/src/mcp/tools.rs`): refused
    unless `kind = GithubIssues`, with `OpError::invalid_input("this project's issue tracker is
    <Jira|None> (its Issue tracker settings). Give a branch, or type, ticket and name instead.")`;
    reads the `github_repository` when set, else the remote.
  - `ops.rs::prompt_facts`: reads issue facts only when `kind = GithubIssues`.
- With no tracker held (old orchestrator, project not migrated, local mode) the daemon follows its
  own `github_issues_enabled` / `jira_enabled` as today (FR-013, D2).
- An old daemon (no capability) gets no `tracker` and keeps its switches; the orchestrator lists it
  in `RegistryProject.trackerLagging`.
