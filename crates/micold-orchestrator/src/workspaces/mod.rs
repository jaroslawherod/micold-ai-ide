//! Workspaces: projects, their repositories and worktrees, and their setup.

pub(crate) mod add_project;
pub(crate) mod clone_project;
pub(crate) mod create_worktree;
#[cfg(test)]
pub(crate) mod fixtures;
pub(crate) mod follow_setup;
pub(crate) mod forget_project;
pub(crate) mod host;
pub(crate) mod list_branches;
pub(crate) mod map_project_token;
pub(crate) mod project_setup;
pub mod projects;
pub mod projects_store;
pub(crate) mod remove_worktree;
pub(crate) mod requests;
pub(crate) mod run_setup;
pub mod service;
pub mod setup;
pub mod setup_store;
pub(crate) mod update_project;
pub mod workspace_warnings;
