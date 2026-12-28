//! [`StartOps`] over the daemon link (#2778 M2, FR-012, FR-016): the worktree of a repository is
//! made on the daemon's project that holds it (found by the repository URL's identity), and the
//! session is started in the worktree's location. The start flow is synchronous, so each call
//! drives the directory's future on the runtime `handle`; run [`start_unit`] on a blocking
//! thread.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use micold_core::coordination::coordinator::{SessionPicks, WorkerSession};
use micold_core::coordination::placement::PlacedRepository;
use micold_core::coordination::work_order::WorkspaceAccess;
use micold_core::platform::client_api::messages::{NewSessionKind, Project};
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult, TaskFlowRef};
use micold_core::workspaces::multi_repository::WorkspacePlan;
use micold_core::workspaces::project_identity::ProjectIdentity;
use tokio::runtime::Handle;

use super::directory::{ApiError, CreateOptions};
use crate::coordination::daemons::StartHost;
use crate::coordination::start_flow::StartOps;
use crate::coordination::task_flows_store::HandedFlow;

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

/// A `WorkspaceProvision` request to a daemon (#2778 M2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceAsk {
    /// The project whose access the session gets; that of the directory when it is `None`.
    pub project: Option<String>,
    /// The unit's key, the root's directory name on the daemon (sanitised by [`Self::new`]).
    pub unit: String,
    /// The root project's display name.
    pub name: String,
    /// The AI CLI of the session.
    pub provider: micold_core::sessions::session::AiCli,
    /// The session's first prompt.
    pub first_prompt: String,
    /// Each worktree's label and location: its id in the client API, or its path once
    /// [`super::directory`] sends it.
    pub worktrees: Vec<(String, String)>,
    /// The harness repository's label.
    pub harness: String,
    /// What the session starts on (#2811).
    pub picks: SessionPicks,
    /// The flow the session runs by (#3060).
    pub flow: Option<TaskFlowRef>,
    /// Whether it replaces a session that the root has; only for a daemon that runs flows.
    pub replaces: bool,
}

impl WorkspaceAsk {
    /// The link message carrying this request as `req`, and the session's `access` (#2816).
    pub fn into_message(self, req: u64, access: Option<WorkspaceAccess>) -> ClientMsg {
        ClientMsg::WorkspaceProvision {
            req,
            unit: self.unit,
            name: self.name,
            provider: self.provider,
            first_prompt: self.first_prompt,
            worktrees: self.worktrees,
            harness: self.harness,
            access,
            model: self.picks.model,
            effort: self.picks.effort,
            flow: self.flow,
            allow_additional_session: self.replaces,
        }
    }
}

/// The key of the unit on `branch` of project `identity`.
pub fn unit_key(identity: &str, branch: &str) -> String {
    format!("{identity} / {branch}")
}

/// The directory name of a unit key (`project / branch`): ASCII letters, digits, `-` and `_`.
pub fn root_name(unit_key: &str) -> String {
    let name: String = unit_key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(48)
        .collect();
    // Two keys that differ only in punctuation must not share a root.
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in unit_key.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{name}-{:08x}", hash & 0xffff_ffff)
}

/// The workspace a start over several repositories lays out.
#[derive(Default)]
struct PendingWorkspace {
    unit: String,
    labels: Vec<String>,
    harness: Option<String>,
    plan: Option<WorkspacePlan>,
}

/// The link side of a start.
pub struct LinkStartOps {
    workspace: Mutex<PendingWorkspace>,
    directory: Arc<dyn StartHost>,
    handle: Handle,
    projects: Vec<Project>,
    provider: String,
    prompt: Option<String>,
    session: Mutex<WorkerSession>,
    /// The flow of its task.
    flow: Option<HandedFlow>,
    /// Location id to its project id, for the locations this start made.
    made: Mutex<BTreeMap<String, String>>,
}

impl LinkStartOps {
    /// `projects` is the directory's snapshot taken for this start.
    pub fn new(
        directory: Arc<dyn StartHost>,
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
            session: Mutex::default(),
            flow: None,
            made: Mutex::new(BTreeMap::new()),
            workspace: Mutex::new(PendingWorkspace::default()),
        }
    }
}

impl LinkStartOps {
    /// The start of a worker that runs by `flow` (#3060); `None` for one that has no task, or whose
    /// task got no flow.
    #[must_use]
    pub fn with_flow(self, flow: Option<HandedFlow>) -> Self {
        Self { flow, ..self }
    }

    /// What its session names its flow by.
    fn flow(&self) -> Option<&TaskFlowRef> {
        self.flow.as_ref().map(|handed| &handed.flow)
    }

    /// How the session of this start starts.
    fn session(&self) -> WorkerSession {
        self.session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The session over several worktrees: the daemon lays the root out and starts it there.
    fn start_workspace_session(
        &self,
        daemon: &str,
        worktrees: &[String],
    ) -> Result<String, String> {
        let mut pending = self
            .workspace
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let harness = pending
            .harness
            .clone()
            .ok_or_else(|| "a workspace needs a harness repository".to_owned())?;
        if pending.labels.len() != worktrees.len() {
            return Err("a session over several worktrees needs a workspace root".to_owned());
        }
        let ask = WorkspaceAsk {
            project: None,
            unit: root_name(&pending.unit),
            name: pending.unit.clone(),
            // The coordinator runtime starts Claude Code sessions only (the start flow's provider
            // is "claude").
            provider: micold_core::sessions::session::AiCli::ClaudeCode,
            first_prompt: self.prompt.clone().unwrap_or_default(),
            worktrees: pending
                .labels
                .iter()
                .cloned()
                .zip(worktrees.iter().cloned())
                .collect(),
            harness,
            // It is always structured; one that asked for another has no picks.
            picks: self.session().picks,
            flow: self.flow().cloned(),
            replaces: false,
        };
        let answered = self
            .handle
            .block_on(self.directory.provision_workspace(daemon, ask))
            .map_err(|e| e.message)?;
        let OperationResult::WorkspaceProvisioned { session, plan } = answered else {
            return Err("the daemon gave no workspace session".to_owned());
        };
        pending.plan = Some(plan);
        Ok(session.to_string())
    }
}

impl StartOps for LinkStartOps {
    fn hand_flow(&self, daemon: &str) -> Result<(), ApiError> {
        let Some(flow) = &self.flow else {
            return Ok(());
        };
        self.handle
            .block_on(self.directory.put_task_flow(daemon, flow))
    }

    fn prepare_session(&self, session: &WorkerSession) {
        *self
            .session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = session.clone();
    }

    fn prepare_workspace(&self, unit: &str, labels: &[String], harness: Option<&str>) {
        let mut pending = self
            .workspace
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *pending = PendingWorkspace {
            unit: unit.to_owned(),
            labels: labels.to_vec(),
            harness: harness.map(str::to_owned),
            plan: None,
        };
    }

    fn take_workspace_plan(&self) -> Option<WorkspacePlan> {
        self.workspace
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .plan
            .take()
    }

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
            .block_on(self.directory.create_worktree(daemon, &project.id, branch))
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

    fn stop_session(&self, daemon: &str, session: &str) {
        if let Err(error) = self
            .handle
            .block_on(self.directory.end_session(daemon, session))
        {
            tracing::warn!(%daemon, %session, error = %error.message, "session of a failed start not stopped");
        }
    }

    fn start_session(&self, daemon: &str, worktrees: &[String]) -> Result<String, String> {
        let [location] = worktrees else {
            return self.start_workspace_session(daemon, worktrees);
        };
        let project = self
            .made
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(location)
            .cloned()
            .ok_or_else(|| "worktree unknown to this start".to_owned())?;
        let kind = NewSessionKind::Provider(self.provider.clone());
        let session = self.session();
        let options = CreateOptions {
            structured: session.terminal.then_some(false),
            picks: Some(&session.picks),
            prompt: self.prompt.as_deref(),
            flow: self.flow(),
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
    fn a_root_name_is_a_directory_name_and_differs_for_keys_that_differ_only_in_punctuation() {
        let (a, b) = (root_name("p / feat/x"), root_name("p / feat-x"));
        assert_ne!(a, b);
        for name in [&a, &b, &root_name(&"é".repeat(100))] {
            assert!(name.len() <= 64, "{name}");
            assert!(name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        }
    }

    #[test]
    fn a_repository_without_a_url_is_found_by_its_id() {
        let projects = vec![project("a", "remote:github.com/o/api")];
        assert!(project_holding(&projects, "a", &repository(None)).is_some());
    }
}
