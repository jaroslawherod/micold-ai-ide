//! Create a worktree of a project on a branch (#2061 M4a).
//!
//! The directory is named from the branch, so the new location's id is known before the feed shows
//! it. The setup command kept for the project goes to the daemon first, which runs it there.
//!
//! A daemon that takes work orders gets one built from the registry (#2126 M5a, FR-019, FR-025); an
//! older daemon is driven the old way. An order is idempotent: when the link is cut before the
//! daemon answered and the daemon comes back as a new process, it is sent again once, with a fresh
//! token (#2126 M9, FR-023); any other end of the link is the answer. The daemon's answer ends the
//! order's task; a resend that cannot be prepared returns before that.

use std::future::Future;

use micold_core::coordination::work_order::{OrderRequest, TaskId, WorkOrder, CAP_WORK_ORDER};
use micold_core::platform::client_api::messages::BranchSource;
use micold_core::platform::mcp::peer::WORKTREE_DEADLINE;
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult, ProjectSnapshot};
use micold_core::workspaces::naming::dir_name_from_branch;
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_core::workspaces::worktree::CreateMode;

use super::host::SetupKeeper;
use super::project_setup::send_kept;
use crate::fleet::ask::{no_answer, Capabilities, DaemonAsk};
use crate::fleet::directory::{find_project, link_was_cut, location_id, ApiError, REQ};

/// What creating a worktree asks beside the daemon and the kept setup command: the work orders and
/// the book of their tasks.
pub(crate) trait WorktreeHost: DaemonAsk + SetupKeeper + Capabilities {
    /// The order for `request` on the project `identity`, as `daemon` may read it.
    fn order(
        &self,
        daemon: &str,
        identity: &ProjectIdentity,
        request: OrderRequest,
    ) -> impl Future<Output = Result<WorkOrder, ApiError>> + Send;

    /// Book `task`, which makes the worktree `dir` of `project`, listed as `found`.
    fn begin(&self, daemon: &str, task: &TaskId, project: &str, found: &ProjectSnapshot, dir: &str);

    /// Wait for `daemon` to come back as a new process while `task`'s order was pending, and open a
    /// conversation with it; `None` when it does not.
    fn back_after_restart(
        &self,
        daemon: &str,
        task: &TaskId,
    ) -> impl Future<Output = Option<Self::Link>> + Send;

    /// The order of `task` is over: tell the daemon so, in case it kept the task (a lost answer, a
    /// failure it did not end), and forget the hand-over (FR-009).
    fn end(&self, link: &mut Self::Link, daemon: &str, task: &TaskId);
}

/// Create a worktree of `project` on `branch`; the new location's id.
pub(crate) async fn run<H: WorktreeHost>(
    host: &H,
    daemon: &str,
    project: &str,
    branch: &str,
    from: &BranchSource,
) -> Result<String, ApiError> {
    let branch = branch.trim();
    let dir_name = dir_name_from_branch(branch);
    if branch.is_empty() || dir_name.is_empty() {
        return Err(ApiError::refused(
            "invalid_branch",
            format!("no worktree can be named from the branch {branch:?}"),
        ));
    }
    let (mut link, catalog) = host.open(daemon).await?;
    let found = find_project(&catalog, project)?;
    send_kept(host, &mut link, daemon, project, &found.path).await?;
    let asked = Asked {
        daemon,
        project,
        found,
        branch,
        dir_name: &dir_name,
        mode: match from {
            BranchSource::New => CreateMode::NewBranch,
            BranchSource::Local => CreateMode::ReuseLocal,
            BranchSource::Remote(remote) => CreateMode::TrackRemote {
                remote: remote.clone(),
            },
        },
    };
    let created = if host.announced(daemon, CAP_WORK_ORDER) {
        by_order(host, link, &asked).await?
    } else {
        host.ask(&mut link, &asked.create(), WORKTREE_DEADLINE)
            .await?
    };
    let OperationResult::WorktreeCreated { dir_name, .. } = created else {
        return Err(no_answer("worktree created"));
    };
    Ok(location_id(project, Some(&dir_name)))
}

/// The worktree that is asked for.
struct Asked<'a> {
    daemon: &'a str,
    project: &'a str,
    found: &'a ProjectSnapshot,
    branch: &'a str,
    dir_name: &'a str,
    mode: CreateMode,
}

impl Asked<'_> {
    /// The request of a daemon that takes no orders.
    fn create(&self) -> ClientMsg {
        ClientMsg::WorktreeCreate {
            req: REQ,
            project: self.found.path.clone(),
            branch: self.branch.to_owned(),
            dir_name: self.dir_name.to_owned(),
            mode: self.mode.clone(),
            session: None,
        }
    }

    /// The order of the task `task`, built anew each time so that it carries the token of now.
    async fn order<H: WorktreeHost>(&self, host: &H, task: TaskId) -> Result<WorkOrder, ApiError> {
        let request = OrderRequest {
            task_id: task,
            branch: self.branch.to_owned(),
            mode: self.mode.clone(),
            issue: None,
            session: None,
        };
        host.order(self.daemon, &self.found.identity, request).await
    }

    fn by(&self, order: WorkOrder) -> ClientMsg {
        ClientMsg::WorkOrder {
            req: REQ,
            project: self.found.path.clone(),
            order: Box::new(order),
        }
    }
}

/// Create the worktree by an order, sent a second time when the daemon restarted under it.
async fn by_order<H: WorktreeHost>(
    host: &H,
    mut link: H::Link,
    asked: &Asked<'_>,
) -> Result<OperationResult, ApiError> {
    let daemon = asked.daemon;
    let order = asked.order(host, TaskId::generate()).await?;
    let task = order.task_id.clone();
    host.begin(daemon, &task, asked.project, asked.found, asked.dir_name);
    let mut created = host
        .ask(&mut link, &asked.by(order), WORKTREE_DEADLINE)
        .await;
    if created.as_ref().is_err_and(link_was_cut) {
        if let Some(back) = host.back_after_restart(daemon, &task).await {
            link = back;
            send_kept(host, &mut link, daemon, asked.project, &asked.found.path).await?;
            // The process that came back may be another version.
            let again = if host.announced(daemon, CAP_WORK_ORDER) {
                asked.by(asked.order(host, task.clone()).await?)
            } else {
                asked.create()
            };
            created = host.ask(&mut link, &again, WORKTREE_DEADLINE).await;
        }
    }
    host.end(&mut link, daemon, &task);
    created
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::PROJECT;
    use crate::workspaces::fixtures::{order, Keeping};
    use micold_core::platform::client_api::messages::ErrorCode;
    use std::sync::atomic::{AtomicU32, Ordering};

    impl WorktreeHost for Keeping {
        async fn order(
            &self,
            _: &str,
            _: &ProjectIdentity,
            request: OrderRequest,
        ) -> Result<WorkOrder, ApiError> {
            Ok(WorkOrder {
                task_id: request.task_id,
                ..order(&request.branch)
            })
        }

        fn begin(&self, _: &str, _: &TaskId, _: &str, _: &ProjectSnapshot, dir: &str) {
            self.note(format!("begin {dir}"));
        }

        async fn back_after_restart(&self, _: &str, _: &TaskId) -> Option<()> {
            self.note("wait");
            self.comes_back.then_some(())
        }

        fn end(&self, _: &mut (), _: &str, _: &TaskId) {
            self.note("end");
        }
    }

    fn made() -> Result<OperationResult, ApiError> {
        Ok(OperationResult::WorktreeCreated {
            dir_name: "fix-cart".into(),
            session: None,
        })
    }

    fn cut() -> Result<OperationResult, ApiError> {
        let error = ApiError::new(ErrorCode::DaemonUnreachable, "gone");
        assert!(link_was_cut(&error));
        Err(error)
    }

    async fn create(host: &Keeping, branch: &str) -> Result<String, ApiError> {
        run(host, "d", PROJECT, branch, &BranchSource::New).await
    }

    /// The daemon takes orders, and its link is cut on the first `cuts` of them.
    fn ordered(cuts: u32, comes_back: bool) -> Keeping {
        let sent = AtomicU32::new(0);
        let mut host = Keeping::new(None, move |ask| {
            assert!(matches!(ask, ClientMsg::WorkOrder { .. }), "{ask:?}");
            match sent.fetch_add(1, Ordering::Relaxed) < cuts {
                true => cut(),
                false => made(),
            }
        });
        host.capabilities = vec![CAP_WORK_ORDER];
        host.comes_back = comes_back;
        host
    }

    #[tokio::test]
    async fn an_older_daemon_gets_the_kept_setup_command_and_then_the_worktree() {
        let host = Keeping::new(Some("make"), |ask| match ask {
            ClientMsg::WorktreeCreate { dir_name, .. } => {
                assert_eq!(dir_name, "fix-cart");
                made()
            }
            _ => Ok(OperationResult::Ack),
        });
        let location = create(&host, " fix/cart ").await;
        assert_eq!(location, Ok(format!("{PROJECT}#fix-cart")));
        let asked = host.daemon.asked();
        assert!(matches!(asked[0], ClientMsg::ProjectSetupSet { .. }));
        assert_eq!((asked.len(), host.notes()), (2, vec!["ask".into(); 2]));
        let unnamed = create(&host, " ").await.unwrap_err();
        assert_eq!(unnamed.reason.as_deref(), Some("invalid_branch"));
        assert_eq!(host.daemon.asked().len(), 2);
    }

    #[tokio::test]
    async fn an_order_is_sent_again_once_when_the_daemon_restarted_and_the_task_then_ends() {
        let again = ordered(1, true);
        create(&again, "fix/cart").await.unwrap();
        let begun = "begin fix-cart";
        assert_eq!(again.notes(), [begun, "ask", "wait", "ask", "end"]);
        let twice = ordered(2, true);
        assert!(create(&twice, "fix/cart").await.is_err());
        assert_eq!(twice.notes(), [begun, "ask", "wait", "ask", "end"]);
        let gone = ordered(1, false);
        assert!(create(&gone, "fix/cart").await.is_err());
        assert_eq!(gone.notes(), [begun, "ask", "wait", "end"]);
    }
}
