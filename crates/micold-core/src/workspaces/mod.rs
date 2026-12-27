//! Workspaces: projects, their repositories and worktrees, and their setup.

pub mod attach;
pub mod clone_failure;
pub mod depth;
pub mod env_include;
pub mod fs_scan;
pub mod git;
pub mod multi_repository;
pub mod naming;
pub mod project;
pub mod project_identity;
pub mod project_registry;
pub mod repository;
pub mod setup;
pub mod store;
pub mod unsaved;
pub mod workspace;
pub mod worktree;
pub mod worktree_guard;
pub mod worktree_parent;
