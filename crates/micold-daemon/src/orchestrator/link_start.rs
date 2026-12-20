//! [`StartOps`] over the daemon link (#2778 M2, FR-012, FR-016): the worktree of a repository is
//! made on the daemon's project that holds it (found by the repository URL's identity), and the
//! session is started in the worktree's location. The start flow is synchronous, so each call
//! drives the directory's future on the runtime `handle`; run [`start_unit`] on a blocking
//! thread.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use micold_core::client_api::messages::{BranchSource, NewSessionKind, Project};
use micold_core::orchestrator::placement::PlacedRepository;
use micold_core::project_identity::ProjectIdentity;
use tokio::runtime::Handle;

use super::directory::{CreateOptions, LinkDirectory};
use super::start_flow::StartOps;

/// The project of `repository` on `daemon`, from the directory's projects: the one whose identity
/// is the repository URL's, so a repository with no URL is found by its id.
pub fn project_holding<'a>(
    projects: &'a [Project],
    daemon: &str,
    repository: &PlacedRepository,
) -> Option<&'a Project> {
    let identity = repository
        .url
        .as_deref()
        .and_then(ProjectIdentity::from_remote_url);
    projects.iter().find(|p| {
        p.daemon_id == daemon
            && p.coordinator.is_none()
            && match &identity {
                Some(identity) => p.identity == identity.as_str(),
                None => p.identity == repository.id,
            }
    })
}

/// The link side of a start.
pub struct LinkStartOps {
    directory: Arc<dyn LinkDirectory>,
    handle: Handle,
    projects: Vec<Project>,
    provider: String,
    prompt: Option<String>,
    /// Location id to its project id, for the locations this start made.
    made: Mutex<BTreeMap<String, String>>,
}

impl LinkStartOps {
    /// `projects` is the directory's snapshot taken for this start.
    pub fn new(
        directory: Arc<dyn LinkDirectory>,
        handle: Handle,
        projects: Vec<Project>,
        provider: impl Into<String>,
        prompt: Option<String>,
    ) -> Self {
        Self {
            directory,
            handle,
            projects,
            provider: provider.into(),
            prompt,
            made: Mutex::new(BTreeMap::new()),
        }
    }
}

impl StartOps for LinkStartOps {
    fn create_worktree(
        &self,
        daemon: &str,
        repository: &PlacedRepository,
        branch: &str,
    ) -> Result<String, String> {
        let project = project_holding(&self.projects, daemon, repository)
            .ok_or_else(|| format!("repository {} is not on this host", repository.label))?;
        let location = self
            .handle
            .block_on(self.directory.create_worktree(
                daemon,
                &project.id,
                branch,
                &BranchSource::New,
            ))
            .map_err(|e| e.message)?;
        self.made
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(location.clone(), project.id.clone());
        Ok(location)
    }

    fn remove_worktree(&self, daemon: &str, path: &str) {
        let project = self
            .made
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(path);
        let Some(project) = project else { return };
        if let Err(error) = self
            .handle
            .block_on(self.directory.remove_worktree(daemon, &project, path))
        {
            tracing::warn!(%daemon, location = %path, error = %error.message, "worktree of a failed start not removed");
        }
    }

    fn start_session(&self, daemon: &str, worktrees: &[String]) -> Result<String, String> {
        let [location] = worktrees else {
            return Err("a session over several worktrees needs a workspace root".to_owned());
        };
        let project = self
            .made
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(location)
            .cloned()
            .ok_or_else(|| "worktree unknown to this start".to_owned())?;
        let kind = NewSessionKind::Provider(self.provider.clone());
        let options = CreateOptions {
            prompt: self.prompt.as_deref(),
            ..CreateOptions::default()
        };
        self.handle
            .block_on(
                self.directory
                    .create_session(daemon, &project, location, &kind, options),
            )
            .map_err(|e| e.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(daemon: &str, identity: &str) -> Project {
        Project {
            id: format!("{daemon}:{identity}"),
            daemon_id: daemon.to_owned(),
            name: "p".to_owned(),
            clone: None,
            identity: identity.to_owned(),
            coordinator: None,
        }
    }

    fn repository(url: Option<&str>) -> PlacedRepository {
        PlacedRepository {
            id: "remote:github.com/o/api".to_owned(),
            label: "api".to_owned(),
            url: url.map(str::to_owned),
        }
    }

    #[test]
    fn a_repository_is_found_by_the_identity_of_its_url_on_that_daemon_only() {
        let projects = vec![
            project("a", "remote:github.com/o/api"),
            project("b", "remote:github.com/o/api"),
        ];
        let repo = repository(Some("https://github.com/o/api.git"));
        assert_eq!(
            project_holding(&projects, "b", &repo).unwrap().daemon_id,
            "b"
        );
        assert!(project_holding(&projects, "c", &repo).is_none());
    }

    #[test]
    fn a_repository_without_a_url_is_found_by_its_id() {
        let projects = vec![project("a", "remote:github.com/o/api")];
        assert!(project_holding(&projects, "a", &repository(None)).is_some());
    }
}
