//! What the coordinator's operations ask of the daemons ([`crate::coordination::daemons`]), answered
//! over this orchestrator's links (#3007).

use std::sync::Arc;

use futures_util::future::{BoxFuture, FutureExt};
use micold_core::platform::client_api::messages::{
    Branch, BranchSource, ContentEntry, DaemonDetail, NewSessionKind, Snapshot,
};
use micold_core::platform::protocol::messages::{
    ClientMsg, HoldAnswer, OperationResult, TaskFlowRef,
};
use micold_core::trackers::github_url::RepoIdentity;
use micold_core::workspaces::unsaved::{UnsavedWork, Why};

use super::{drain_token_use, ApiError, CreateOptions, ErrorCode, InProcess, REQ, STEPS_DEADLINE};
use crate::coordination::coordinator_hooks::AreaRestore;
use crate::coordination::coordinator_runtime::AreaAsk;
use crate::coordination::daemons::{
    Answer, EndSession, HandFlow, LayOutWorkspace, ListDaemons, ListSessions, MakeWorktree,
    OpenSession, PickModel, Provisioning, ReadSession, ReadSteps, RemoveWorktree, RestartSession,
    SendPrompt, StartSession, StateAreas, StepsAnswer, StopSession, WorkerDaemon,
};
use crate::coordination::task_flows_store::HandedFlow;
use crate::fleet::link_start::WorkspaceAsk;
use crate::fleet::provisioning::ProvisioningService;
use crate::sessions::{create_session, end_session, prompt_session, restart_session};
use crate::workspaces::{clone_project, create_worktree, list_branches, remove_worktree};

impl ListSessions for InProcess {
    fn list(&self) -> BoxFuture<'_, Snapshot> {
        self.snapshot().boxed()
    }
}

impl SendPrompt for InProcess {
    fn send_prompt<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        text: &'a str,
    ) -> Answer<'a, ()> {
        prompt_session::run(self, daemon, session, text, Vec::new()).boxed()
    }
}

impl ReadSession for InProcess {
    fn read_session<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        session: &'a str,
    ) -> Answer<'a, Vec<ContentEntry>> {
        self.read(daemon, project, session, false).boxed()
    }
}

impl PickModel for InProcess {
    fn set_model<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        model: Option<&'a str>,
    ) -> Answer<'a, ()> {
        self.model(daemon, session, model).boxed()
    }

    fn set_effort<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        effort: Option<&'a str>,
    ) -> Answer<'a, ()> {
        self.effort(daemon, session, effort).boxed()
    }
}

impl StartSession for InProcess {
    fn start_session<'a>(&'a self, daemon: &'a str, session: &'a str) -> Answer<'a, &'static str> {
        self.start_again(daemon, session).boxed()
    }
}

impl StopSession for InProcess {
    fn stop_session<'a>(&'a self, daemon: &'a str, session: &'a str) -> Answer<'a, ()> {
        InProcess::stop(self, daemon, session).boxed()
    }
}

impl RestartSession for InProcess {
    fn restart_session<'a>(&'a self, daemon: &'a str, session: &'a str) -> Answer<'a, ()> {
        restart_session::run(self, daemon, session).boxed()
    }
}

impl EndSession for InProcess {
    fn end_session<'a>(&'a self, daemon: &'a str, session: &'a str) -> Answer<'a, ()> {
        end_session::run(self, daemon, session).boxed()
    }
}

impl HandFlow for InProcess {
    fn put_task_flow<'a>(&'a self, daemon: &'a str, flow: &'a HandedFlow) -> Answer<'a, ()> {
        self.put_task_flow_on(daemon, flow).boxed()
    }
}

impl ReadSteps for InProcess {
    fn read_steps<'a>(&'a self, daemon: &'a str, flow: &'a TaskFlowRef) -> Answer<'a, StepsAnswer> {
        async move {
            let answer = tokio::time::timeout(STEPS_DEADLINE, self.read_steps_of(daemon, flow));
            answer.await.unwrap_or_else(|_| {
                Err(ApiError::new(
                    ErrorCode::Timeout,
                    "the host did not say in time which steps ran",
                ))
            })
        }
        .boxed()
    }
}

impl OpenSession for InProcess {
    fn create_session<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        kind: &'a NewSessionKind,
        options: CreateOptions<'a>,
    ) -> Answer<'a, String> {
        create_session::run(self, daemon, project, location, kind, options).boxed()
    }
}

impl MakeWorktree for InProcess {
    fn create_worktree<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        branch: &'a str,
    ) -> Answer<'a, String> {
        create_worktree::run(self, daemon, project, branch, &BranchSource::New).boxed()
    }
}

impl RemoveWorktree for InProcess {
    fn remove_worktree<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
    ) -> Answer<'a, ()> {
        remove_worktree::run(self, daemon, project, location).boxed()
    }
}

impl LayOutWorkspace for InProcess {
    fn provision_workspace<'a>(
        &'a self,
        daemon: &'a str,
        ask: WorkspaceAsk,
    ) -> Answer<'a, OperationResult> {
        self.provision_workspace_of(daemon, ask).boxed()
    }
}

impl StateAreas for InProcess {
    fn coordinator_area<'a>(
        &'a self,
        daemon: &'a str,
        ask: AreaAsk,
    ) -> Answer<'a, OperationResult> {
        self.coordinator_area_of(daemon, ask).boxed()
    }

    fn restore_coordinator_area<'a>(
        &'a self,
        daemon: &'a str,
        restore: AreaRestore,
    ) -> Answer<'a, OperationResult> {
        self.restore_area_of(daemon, restore).boxed()
    }
}

impl WorkerDaemon for InProcess {
    fn add_project_url<'a>(
        &'a self,
        daemon: &'a str,
        repo: &'a RepoIdentity,
    ) -> Answer<'a, String> {
        clone_project::run(self, daemon, repo).boxed()
    }

    fn list_branches<'a>(&'a self, daemon: &'a str, project: &'a str) -> Answer<'a, Vec<Branch>> {
        list_branches::run(self, daemon, project).boxed()
    }

    fn check_unsaved_work<'a>(
        &'a self,
        daemon: &'a str,
        repositories: Vec<(String, String)>,
        saved: Vec<String>,
    ) -> BoxFuture<'a, UnsavedWork> {
        let asked = self.check_unsaved_work_of(daemon, repositories, saved);
        async move {
            let answer = tokio::time::timeout(self.unsaved_wait, asked).await;
            answer.unwrap_or_else(|_| UnsavedWork::unknown(Why::TimedOut))
        }
        .boxed()
    }

    fn drain_token_use<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, ()> {
        drain_token_use(&self.shared, daemon).boxed()
    }

    fn hold_worker<'a>(&'a self, daemon: &'a str) -> Answer<'a, Option<HoldAnswer>> {
        async move {
            let answer = self
                .of_hold(daemon, ClientMsg::WorkerHold { req: REQ })
                .await?;
            Ok(answer.and_then(|answer| match answer {
                OperationResult::WorkerHold(answer) => Some(answer),
                _ => None,
            }))
        }
        .boxed()
    }

    fn resume_worker<'a>(&'a self, daemon: &'a str) -> Answer<'a, ()> {
        let go = ClientMsg::WorkerResume { req: REQ, go: true };
        async move { self.of_hold(daemon, go).await.map(|_| ()) }.boxed()
    }
}

impl ListDaemons for InProcess {
    fn list_daemon_details(&self) -> Answer<'_, Vec<DaemonDetail>> {
        self.daemon_details().boxed()
    }
}

impl Provisioning for InProcess {
    fn provisioning(&self) -> Option<Arc<ProvisioningService>> {
        self.shared.provisioning().cloned()
    }
}
