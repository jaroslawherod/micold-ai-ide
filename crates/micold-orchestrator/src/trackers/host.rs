//! What the tracker use cases share: the ports for GitHub reads and for the registry's row of a
//! project, and the tracker a read of a project follows.

use std::future::Future;

use micold_core::access::scoped_credential::SecretToken;
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_core::workspaces::project_registry::{ProjectJira, ProjectTracker, TrackerKind};

use super::github_api::Issues;
use crate::fleet::ask::DaemonHost;
use crate::fleet::directory::ApiError;
use crate::workspaces::projects_store::ProjectRow;

/// Answers the web client's GitHub reads.
pub(crate) trait GithubReads: DaemonHost {
    /// One of the GitHub reads (#2126, FR-018), with its issues from `issues` (#2341). With the
    /// token store the orchestrator answers it itself from GitHub, with the project's token and the
    /// catalog and settings of the conversation's `Welcome`; the daemon is not asked, whatever its
    /// version. Without the store (a JSON-registry orchestrator) the daemon answers it with its own
    /// `gh`, as before.
    fn github_read(
        &self,
        link: &mut Self::Link,
        ask: &ClientMsg,
        issues: Issues,
    ) -> impl Future<Output = Result<OperationResult, ApiError>> + Send;
}

/// Reads the project registry.
pub(crate) trait Registry: Sync {
    /// The registry's row of `identity`; `None` with no store or no row.
    fn row(
        &self,
        identity: &ProjectIdentity,
    ) -> impl Future<Output = Result<Option<ProjectRow>, ApiError>> + Send;
}

/// Knows which daemons are handed the orchestrator's GitHub tokens.
pub(crate) trait TokenHandover: Sync {
    /// Whether this orchestrator hands `daemon` its tokens per task (#2126 M6, FR-013): it has the
    /// token store and the daemon takes work orders and holds task tokens. Only then is the
    /// daemon's own token retired and migrated.
    fn hands_tokens_to(&self, daemon: &str) -> bool;
}

/// Reaches the work in hand that holds a GitHub token of the orchestrator.
pub(crate) trait TokenHolders: Sync {
    /// Tell each daemon that holds `token` for work in hand that it changed (#2126 M5b, FR-010):
    /// `Some(value)` replaced it, `None` removed it.
    fn tell_holders(
        &self,
        token: &str,
        value: Option<SecretToken>,
    ) -> impl Future<Output = ()> + Send;
}

/// The tracker a read of a project follows (#2341).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum EffectiveTracker {
    /// None set in the registry (or no registry): the serving daemon's switches, as before.
    Daemon,
    /// The registry's setting, with the project's Jira settings.
    Registry {
        tracker: ProjectTracker,
        jira: Option<ProjectJira>,
    },
}

/// The tracker a read of project `identity` follows (#2341, FR-010): the registry's, read once per
/// request, else the serving daemon's switches.
pub(crate) async fn effective_tracker<H: Registry>(
    host: &H,
    identity: &ProjectIdentity,
) -> Result<EffectiveTracker, ApiError> {
    Ok(match host.row(identity).await? {
        Some(ProjectRow {
            tracker: Some(tracker),
            jira,
            ..
        }) => EffectiveTracker::Registry { tracker, jira },
        _ => EffectiveTracker::Daemon,
    })
}

/// The refusal of a read the project's tracker `kind` does not serve (contracts/client-api.md):
/// `tracker_none` for *None*, else `tracker_other`.
pub(crate) fn tracker_refusal(kind: TrackerKind) -> ApiError {
    match kind {
        TrackerKind::None => {
            ApiError::refused("tracker_none", "the project's Issue tracker is set to None")
        }
        _ => ApiError::refused(
            "tracker_other",
            "the project's Issue tracker is another tracker",
        ),
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    //! A daemon and a registry for the tests of what follows the project's tracker.

    use std::sync::Mutex;
    use std::time::Duration;

    use micold_core::platform::protocol::messages::{CatalogSnapshot, PrSend};
    use micold_core::review::pull_request::BranchPrState;
    use micold_core::workspaces::project_registry::{GithubIssuesLink, TrackerOrigin};

    use super::*;
    use crate::fleet::ask::fixtures::Scripted;
    use crate::fleet::ask::{Capabilities, DaemonAsk};

    /// A scripted daemon whose project has the tracker `kind` in the registry (`None`: no row).
    pub(crate) struct Tracked {
        pub(crate) daemon: Scripted,
        pub(crate) row: Option<ProjectRow>,
        read_from: Mutex<Vec<Issues>>,
    }

    impl Tracked {
        pub(crate) fn new(
            kind: Option<TrackerKind>,
            answer: impl Fn(&ClientMsg) -> Result<OperationResult, ApiError> + Send + Sync + 'static,
        ) -> Self {
            let row = kind.map(|kind| ProjectRow {
                tracker: Some(ProjectTracker {
                    kind,
                    github: GithubIssuesLink::default(),
                    origin: TrackerOrigin::User,
                    notice: None,
                    notice_dismissed: false,
                }),
                ..ProjectRow::default()
            });
            Self {
                daemon: Scripted::new(answer),
                row,
                read_from: Mutex::default(),
            }
        }

        /// Where the issues of each GitHub read came from.
        pub(crate) fn read_from(&self) -> Vec<Issues> {
            self.read_from.lock().unwrap().clone()
        }
    }

    /// Pull request `number` as a daemon or GitHub answers it.
    pub(crate) fn pr_send(number: u64) -> PrSend {
        PrSend {
            number,
            title: "Shop".into(),
            head_branch: "feat".into(),
            state: BranchPrState::Open,
            current_head: "a".repeat(40),
        }
    }

    impl DaemonHost for Tracked {
        type Link = ();

        async fn open(&self, daemon: &str) -> Result<((), CatalogSnapshot), ApiError> {
            self.daemon.open(daemon).await
        }
    }

    impl DaemonAsk for Tracked {
        async fn ask(
            &self,
            link: &mut (),
            request: &ClientMsg,
            within: Duration,
        ) -> Result<OperationResult, ApiError> {
            self.daemon.ask(link, request, within).await
        }

        async fn ask_slow(
            &self,
            link: &mut (),
            request: &ClientMsg,
        ) -> Result<OperationResult, ApiError> {
            self.daemon.ask_slow(link, request).await
        }
    }

    impl GithubReads for Tracked {
        async fn github_read(
            &self,
            _: &mut (),
            ask: &ClientMsg,
            issues: Issues,
        ) -> Result<OperationResult, ApiError> {
            self.read_from.lock().unwrap().push(issues);
            self.daemon.answer(ask)
        }
    }

    impl Registry for Tracked {
        async fn row(&self, _: &ProjectIdentity) -> Result<Option<ProjectRow>, ApiError> {
            Ok(self.row.clone())
        }
    }

    /// A scripted daemon with some capabilities, which is handed the orchestrator's tokens or not.
    pub(crate) struct Handing {
        pub(crate) daemon: Scripted,
        capabilities: Vec<&'static str>,
        hands: bool,
    }

    impl Handing {
        pub(crate) fn new(
            hands: bool,
            capabilities: &[&'static str],
            answer: impl Fn(&ClientMsg) -> Result<OperationResult, ApiError> + Send + Sync + 'static,
        ) -> Self {
            Self {
                daemon: Scripted::new(answer),
                capabilities: capabilities.to_vec(),
                hands,
            }
        }
    }

    impl DaemonHost for Handing {
        type Link = ();

        async fn open(&self, daemon: &str) -> Result<((), CatalogSnapshot), ApiError> {
            self.daemon.open(daemon).await
        }
    }

    impl DaemonAsk for Handing {
        async fn ask(
            &self,
            link: &mut (),
            request: &ClientMsg,
            within: Duration,
        ) -> Result<OperationResult, ApiError> {
            self.daemon.ask(link, request, within).await
        }

        async fn ask_slow(
            &self,
            link: &mut (),
            request: &ClientMsg,
        ) -> Result<OperationResult, ApiError> {
            self.daemon.ask_slow(link, request).await
        }
    }

    impl Capabilities for Handing {
        fn announced(&self, _: &str, capability: &str) -> bool {
            self.capabilities.contains(&capability)
        }
    }

    impl TokenHandover for Handing {
        fn hands_tokens_to(&self, _: &str) -> bool {
            self.hands
        }
    }
}
