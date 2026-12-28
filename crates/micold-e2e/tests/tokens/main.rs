//! The `tokens` suite (#2126 M3, US7, FR-021, SC-003, SC-008): sub-epic A end to end on kind. An
//! orchestrator with the token store (postgres), provisioned daemons and a fake GitHub
//! (`micold-fake-github`) which the orchestrator reads and the daemon clones from. The suite speaks
//! `/api/ws` as the web client does: it adds tokens, maps a project to one, reads issues and review
//! status through the orchestrator (the daemon image has no say: the orchestrator sends the requests
//! itself), and proves from the fake's log which token each request used and, from the pods' logs,
//! argv and environment, that no token value leaked. Skips unless run by scripts/e2e/e2e-kind.sh with
//! `deploy/environments/e2e/tokens.yaml` installed. `relay` (#2175 M17) adds a real Claude Code session, the fake upstream MCP
//! server and the daemon's probe variable.
//! `registry_sync` (#2277 M1) proves the registry follows add, forget and a daemon restart.
//! `project_prompt` (#2277 M3) proves a project's default prompt is its next session's prefill.
//! `issue_tracker` (#2341 M1) proves a project's tracker and Jira token are saved, hidden from the log and removed with it.
//! `mcp_depth` (#2286 M1) proves `create_worktree` past `session.max_depth` is refused and leaves no branch.
//! `change` (#2614) proves a running session uses the token its project maps after the settings change.
//! `resume` (#2614) proves a session the restarted daemon resumes has its project's token.
//! `stateless::child_worktree` (#2626, in `mcp_resume.rs`) proves a session an agent started in a child worktree has its project's token after a daemon restart.
//! `restart_refresh` (#2630) proves an upstream mapped while a session runs reaches it after restart_session.
//! `settings` (#2126 M8) edits a project's Jira settings and proves the next work order applies them.
//! `web_requests` (#3008) makes the review, setup and settings requests no other test here makes.

mod b_flow;
mod change;
mod flow;
mod git_author;
mod issue_tracker;
mod mcp_depth;
mod mcp_structured;
mod migration;
mod pairs;
mod project_mcp;
mod project_prompt;
mod registry_sync;
mod relay;
mod restart_refresh;
mod resume;
mod settings;
mod stateless;
mod support;
mod web_requests;
