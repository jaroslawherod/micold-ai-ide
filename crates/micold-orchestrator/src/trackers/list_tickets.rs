//! A project's open Jira tickets, or the hits for a search (#2061 M4c3).
//!
//! The orchestrator reads them itself with the Jira token it holds for the project (#2341). With
//! none, they are relayed to the serving daemon's own Jira connection, unless the registry says the
//! project is on Jira and that daemon follows the registry's tracker: then its switch no longer
//! decides, and the missing token is the answer.

use std::future::Future;
use std::path::Path;

use micold_core::coordination::work_order::{CAP_ISSUE_TRACKER, CAP_WORK_ORDER};
use micold_core::platform::client_api::messages::{ErrorCode, JiraTicket};
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};
use micold_core::platform::settings::{JiraBaseUrlChange, JiraChange, JiraConnectionChange};
use micold_core::trackers::jira::{connection_key, JiraBaseUrl, JiraConnection};
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_core::workspaces::project_registry::{ProjectJira, TrackerKind};

use super::host::{effective_tracker, tracker_refusal, EffectiveTracker, Registry};
use crate::fleet::ask::{no_answer, Capabilities, DaemonAsk};
use crate::fleet::directory::{find_project, ApiError, REQ};
use crate::fleet::list::LIST_DEADLINE;

/// The tickets, how many are held, and whether every open ticket is.
pub(crate) type TicketListing = (Vec<JiraTicket>, u64, bool);

/// A daemon's own Jira connection and issue-link base URL of a project.
pub(crate) type DaemonsJira = (Option<JiraConnection>, Option<JiraBaseUrl>);

/// What listing tickets asks beside the daemon and the registry.
pub(crate) trait TicketHost: DaemonAsk + Registry + Capabilities {
    /// Project `identity`'s tickets, read by the orchestrator with the Jira API token it holds
    /// (#2341, FR-005), from its Jira settings `jira`; `None` when it holds no token.
    fn read_jira(
        &self,
        identity: &ProjectIdentity,
        jira: Option<ProjectJira>,
        search: Option<&str>,
    ) -> impl Future<Output = Result<Option<OperationResult>, ApiError>> + Send;

    /// The Jira settings the daemon has for the project `key` names, as the conversation's `Welcome`
    /// carried them; `None` when none was read.
    fn daemons_jira(&self, link: &Self::Link, key: &str) -> Option<DaemonsJira>;
}

/// The open tickets of `project`, or those `search` hits.
pub(crate) async fn run<H: TicketHost>(
    host: &H,
    daemon: &str,
    project: &str,
    search: Option<String>,
) -> Result<TicketListing, ApiError> {
    let (mut link, catalog) = host.open(daemon).await?;
    let found = find_project(&catalog, project)?;
    let (identity, path) = (&found.identity, &found.path);
    let mut on_jira = false;
    let read = match effective_tracker(host, identity).await? {
        EffectiveTracker::Daemon => None,
        EffectiveTracker::Registry { tracker, jira } => match tracker.kind {
            TrackerKind::Jira => {
                on_jira = true;
                host.read_jira(identity, jira, search.as_deref()).await?
            }
            other => return Err(tracker_refusal(other)),
        },
    };
    let read = match read {
        Some(read) => read,
        // Nothing to relay (#2341, FR-010).
        None if on_jira && host.announced(daemon, CAP_ISSUE_TRACKER) => {
            return Err(ApiError::refused(
                "no_token",
                "no Jira API token is saved for this project",
            ))
        }
        None => {
            if host.announced(daemon, CAP_WORK_ORDER) {
                push_jira(host, &mut link, identity, path).await?;
            }
            let list = ClientMsg::TicketList {
                req: REQ,
                project: path.clone(),
                search,
            };
            host.ask_slow(&mut link, &list).await?
        }
    };
    let OperationResult::Tickets {
        tickets,
        total_open,
        complete,
    } = read
    else {
        return Err(no_answer("ticket list"));
    };
    let tickets = tickets
        .into_iter()
        .map(|t| JiraTicket {
            key: t.key,
            number: t.number,
            title: t.title,
            labels: t.labels,
            updated_at: t.updated_at,
            author: t.author,
            type_name: t.type_name,
        })
        .collect();
    Ok((tickets, total_open, complete))
}

/// Give the daemon the Jira settings the registry holds for `identity` (`path` there) before a
/// read that needs them (#2279): they otherwise reach it only with a work order, and a ticket list
/// is asked before any order exists. Each part is sent only when it differs from the `Welcome`'s,
/// as an order does; a project with no (or invalid) registry settings keeps the daemon's own.
async fn push_jira<H: TicketHost>(
    host: &H,
    link: &mut H::Link,
    identity: &ProjectIdentity,
    path: &Path,
) -> Result<(), ApiError> {
    let key = connection_key(path);
    let Some((held_connection, held_base_url)) = host.daemons_jira(link, &key) else {
        return Err(ApiError::new(ErrorCode::Internal, "no Welcome read"));
    };
    let Some(jira) = host.row(identity).await?.and_then(|row| row.jira) else {
        return Ok(());
    };
    // Settings that fail their check are an order's to refuse: a read leaves the daemon's own.
    let Ok((connection, base_url)) = jira.check() else {
        return Ok(());
    };
    let connection_change = (held_connection != connection).then(|| JiraConnectionChange {
        project: key.clone(),
        change: connection.map_or(JiraChange::Remove, JiraChange::Upsert),
    });
    let base_url_change = (held_base_url != base_url).then(|| {
        Box::new(JiraBaseUrlChange {
            project: key,
            url: base_url,
        })
    });
    if connection_change.is_none() && base_url_change.is_none() {
        return Ok(());
    }
    let set = ClientMsg::SettingsSet {
        req: REQ,
        env_include_enabled: None,
        env_include_script_path: None,
        env_include_timeout_secs: None,
        default_prompt_template: None,
        save_terminal_history: None,
        pr_status_enabled: None,
        worktree_guard_enabled: None,
        jira_enabled: None,
        jira_connection: connection_change,
        github_issues_enabled: None,
        jira_base_url: base_url_change,
    };
    host.ask(link, &set, LIST_DEADLINE).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    use crate::fleet::ask::fixtures::PROJECT;
    use crate::fleet::ask::DaemonHost;
    use crate::trackers::host::fixtures::Tracked;
    use crate::workspaces::projects_store::ProjectRow;
    use micold_core::platform::protocol::messages::CatalogSnapshot;

    /// A daemon with `capabilities`, and an orchestrator that holds a Jira token or none.
    struct Host {
        tracked: Tracked,
        capabilities: Vec<&'static str>,
        token: bool,
    }

    fn tickets(total_open: u64) -> OperationResult {
        OperationResult::Tickets {
            tickets: Vec::new(),
            total_open,
            complete: true,
        }
    }

    /// The daemon answers 1 ticket, the orchestrator's own read 2.
    fn host(kind: Option<TrackerKind>, capabilities: &[&'static str], token: bool) -> Host {
        let tracked = Tracked::new(kind, |ask| {
            Ok(match ask {
                ClientMsg::TicketList { .. } => tickets(1),
                _ => OperationResult::Ack,
            })
        });
        Host {
            tracked,
            capabilities: capabilities.to_vec(),
            token,
        }
    }

    impl DaemonHost for Host {
        type Link = ();

        async fn open(&self, daemon: &str) -> Result<((), CatalogSnapshot), ApiError> {
            self.tracked.open(daemon).await
        }
    }

    impl DaemonAsk for Host {
        async fn ask(
            &self,
            link: &mut (),
            request: &ClientMsg,
            within: Duration,
        ) -> Result<OperationResult, ApiError> {
            self.tracked.ask(link, request, within).await
        }

        async fn ask_slow(
            &self,
            link: &mut (),
            request: &ClientMsg,
        ) -> Result<OperationResult, ApiError> {
            self.tracked.ask_slow(link, request).await
        }
    }

    impl Registry for Host {
        async fn row(&self, identity: &ProjectIdentity) -> Result<Option<ProjectRow>, ApiError> {
            self.tracked.row(identity).await
        }
    }

    impl Capabilities for Host {
        fn announced(&self, _: &str, capability: &str) -> bool {
            self.capabilities.contains(&capability)
        }
    }

    impl TicketHost for Host {
        async fn read_jira(
            &self,
            _: &ProjectIdentity,
            _: Option<ProjectJira>,
            _: Option<&str>,
        ) -> Result<Option<OperationResult>, ApiError> {
            Ok(self.token.then(|| tickets(2)))
        }

        fn daemons_jira(&self, _: &(), key: &str) -> Option<DaemonsJira> {
            assert_eq!(key, "/srv/shop");
            Some((None, None))
        }
    }

    async fn total(host: &Host) -> Result<u64, String> {
        run(host, "d", PROJECT, None)
            .await
            .map(|(_, total, _)| total)
            .map_err(|e| e.reason.unwrap())
    }

    #[tokio::test]
    async fn the_orchestrators_token_reads_first_and_a_daemon_that_follows_the_tracker_is_no_relay()
    {
        let jira = Some(TrackerKind::Jira);
        let follows = [CAP_ISSUE_TRACKER];
        assert_eq!(total(&host(jira, &follows, true)).await, Ok(2));
        assert_eq!(
            total(&host(jira, &follows, false)).await,
            Err("no_token".into())
        );
        assert_eq!(total(&host(jira, &[], false)).await, Ok(1), "relayed");
        assert_eq!(total(&host(None, &follows, true)).await, Ok(1), "its own");
        let github = Some(TrackerKind::GithubIssues);
        let other = total(&host(github, &[], true)).await;
        assert_eq!(other, Err("tracker_other".into()));
        let none = total(&host(Some(TrackerKind::None), &[], true)).await;
        assert_eq!(none, Err("tracker_none".into()));
    }

    #[tokio::test]
    async fn a_daemon_that_takes_orders_is_given_the_registrys_jira_settings_that_differ() {
        let with = |base_url: &str, capabilities: &[&'static str]| {
            let mut host = host(None, capabilities, false);
            host.tracked.row = Some(ProjectRow {
                jira: Some(ProjectJira {
                    connection: None,
                    base_url: (!base_url.is_empty()).then(|| base_url.to_owned()),
                }),
                ..ProjectRow::default()
            });
            host
        };
        let site = "https://shop.atlassian.net";
        for (host, pushed) in [
            (with(site, &[CAP_WORK_ORDER]), true),
            (with("", &[CAP_WORK_ORDER]), false),
            (with("not a url", &[CAP_WORK_ORDER]), false),
            (with(site, &[]), false),
        ] {
            assert_eq!(total(&host).await, Ok(1));
            let asked = host.tracked.daemon.asked();
            let sets = asked
                .iter()
                .filter(|ask| matches!(ask, ClientMsg::SettingsSet { .. }))
                .count();
            assert_eq!(sets == 1, pushed, "{asked:?}");
        }
    }
}
