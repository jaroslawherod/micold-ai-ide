//! What the session use cases share: the one port every one of them needs, a conversation with the
//! daemon that hosts the session and the catalog it greets with.

use std::future::Future;

use micold_core::platform::client_api::messages::ErrorCode;
use micold_core::platform::protocol::messages::{CatalogSnapshot, ProjectSnapshot, SessionSummary};

use crate::fleet::directory::ApiError;

/// Reaches the daemon a session use case acts on.
pub(crate) trait SessionHost: Sync {
    /// An open conversation with one daemon.
    type Link: Send;

    /// Open a conversation with `daemon`, with its catalog as of now.
    fn open(
        &self,
        daemon: &str,
    ) -> impl Future<Output = Result<(Self::Link, CatalogSnapshot), ApiError>> + Send;
}

/// The summary of session `session` in `catalog`, with its project.
pub(crate) fn find_session<'c>(
    catalog: &'c CatalogSnapshot,
    session: &str,
) -> Option<(&'c ProjectSnapshot, &'c SessionSummary)> {
    catalog.projects.iter().find_map(|p| {
        p.sessions
            .iter()
            .find(|s| s.id.to_string() == session)
            .map(|s| (p, s))
    })
}

/// The refusal of a session the daemon does not have.
pub(crate) fn no_session(session: &str) -> ApiError {
    ApiError::new(ErrorCode::NotFound, format!("no session {session}"))
}

#[cfg(test)]
pub(crate) mod fixtures {
    //! Catalogs for the use cases' tests.

    use micold_core::platform::protocol::messages::{
        ActivitySignal, CatalogSnapshot, ProjectSnapshot, SessionSummary, WireLifecycle,
    };
    use micold_core::sessions::session::{AiCli, SessionId, SessionKind, SessionLabel};
    use micold_core::workspaces::project_identity::ProjectIdentity;

    pub(crate) fn id(n: u128) -> SessionId {
        SessionId(uuid::Uuid::from_u128(n))
    }

    /// Session `n` of kind `kind` in worktree `dir` (`None` is the project root).
    pub(crate) fn session(
        n: u128,
        dir: Option<&str>,
        kind: SessionKind,
        lifecycle: WireLifecycle,
    ) -> SessionSummary {
        SessionSummary {
            daemon: Default::default(),
            id: id(n),
            worktree_dir: dir.map(str::to_owned),
            title: SessionLabel::Pending,
            lifecycle,
            activity: ActivitySignal::Unknown,
            provider: AiCli::ClaudeCode,
            kind,
            permission_mode: Default::default(),
            model: Default::default(),
            effort: Default::default(),
            env_received: Vec::new(),
            binding_notice: None,
            lost_to_oom: false,
            context_tokens: None,
            last_activity_at: None,
            compactions: 0,
            reported_model: None,
            input_serial: 0,
            live_shells: Vec::new(),
            attention_seq: 0,
            unread: false,
            origin: None,
            agents: Vec::new(),
            main: false,
            paused_on_user: false,
            hook_activity: None,
            interrupted_at: None,
            state_since: None,
            auto_unavailable: false,
        }
    }

    /// A catalog with one project that has `sessions`.
    pub(crate) fn catalog(sessions: Vec<SessionSummary>) -> CatalogSnapshot {
        CatalogSnapshot {
            projects: vec![ProjectSnapshot {
                daemon: Default::default(),
                identity: ProjectIdentity::new("remote:github.com/o/shop").expect("identity"),
                path: "/srv/shop".into(),
                display_name: "shop".into(),
                is_git_repo: true,
                available: true,
                worktrees: Vec::new(),
                sessions,
                github_repo: None,
                clone: None,
                area: None,
            }],
            ..CatalogSnapshot::default()
        }
    }
}
