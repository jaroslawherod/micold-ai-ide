//! What the tests of the workspace use cases share: a scripted daemon beside the part of the
//! orchestrator each kind of use case asks for.

use std::sync::Mutex;
use std::time::Duration;

use micold_core::coordination::work_order::{TaskId, WorkOrder, WorkOrderKind};
use micold_core::platform::client_api::messages::ErrorCode;
use micold_core::platform::protocol::messages::{
    CatalogSnapshot, ClientMsg, OperationResult, ProjectSnapshot,
};

use super::host::{Placements, SetupKeeper, SetupLock, WorkInHand};
use crate::fleet::ask::fixtures::Scripted;
use crate::fleet::ask::{Capabilities, DaemonAsk, DaemonHost};
use crate::fleet::directory::ApiError;

/// An order for `branch`.
pub(crate) fn order(branch: &str) -> WorkOrder {
    serde_json::from_value(serde_json::json!({
        "task_id": TaskId::generate(),
        "kind": WorkOrderKind::Worktree,
        "project_identity": "remote:github.com/o/shop",
        "branch": branch,
    }))
    .unwrap()
}

/// A daemon, and a registry that counts what is placed.
pub(crate) struct Placing {
    pub(crate) daemon: Scripted,
    placed: Mutex<usize>,
}

impl Placing {
    pub(crate) fn new(
        answer: impl Fn(&ClientMsg) -> Result<OperationResult, ApiError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            daemon: Scripted::new(answer),
            placed: Mutex::default(),
        }
    }

    /// How many projects of the daemon's catalog were placed.
    pub(crate) fn placed(&self) -> usize {
        *self.placed.lock().unwrap()
    }
}

impl Placements for Placing {
    async fn place_added(
        &self,
        daemon: &str,
        which: impl Fn(&ProjectSnapshot) -> bool + Send + Sync,
    ) {
        let (_, catalog) = self.daemon.open(daemon).await.unwrap();
        *self.placed.lock().unwrap() += catalog.projects.iter().filter(|p| which(p)).count();
    }
}

/// A daemon, and the setup command kept for its project.
pub(crate) struct Keeping {
    pub(crate) daemon: Scripted,
    /// What the daemon announced.
    pub(crate) capabilities: Vec<&'static str>,
    /// Whether the daemon comes back after its link was cut.
    pub(crate) comes_back: bool,
    /// Whether the store of the commands fails.
    pub(crate) fails: bool,
    kept: Mutex<Option<String>>,
    notes: Mutex<Vec<String>>,
}

impl Keeping {
    pub(crate) fn new(
        kept: Option<&str>,
        answer: impl Fn(&ClientMsg) -> Result<OperationResult, ApiError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            daemon: Scripted::new(answer),
            capabilities: Vec::new(),
            comes_back: false,
            fails: false,
            kept: Mutex::new(kept.map(str::to_owned)),
            notes: Mutex::default(),
        }
    }

    pub(crate) fn note(&self, note: impl Into<String>) {
        self.notes.lock().unwrap().push(note.into());
    }

    /// What was asked of the daemon (`ask`) and of the orchestrator, in order.
    pub(crate) fn notes(&self) -> Vec<String> {
        self.notes.lock().unwrap().clone()
    }

    fn stored(&self) -> Result<(), ApiError> {
        match self.fails {
            true => Err(ApiError::new(ErrorCode::Internal, "the store failed")),
            false => Ok(()),
        }
    }
}

impl DaemonHost for Keeping {
    type Link = ();

    async fn open(&self, daemon: &str) -> Result<((), CatalogSnapshot), ApiError> {
        self.daemon.open(daemon).await
    }
}

impl DaemonAsk for Keeping {
    async fn ask(
        &self,
        link: &mut (),
        request: &ClientMsg,
        within: Duration,
    ) -> Result<OperationResult, ApiError> {
        self.note("ask");
        self.daemon.ask(link, request, within).await
    }

    async fn ask_slow(
        &self,
        link: &mut (),
        request: &ClientMsg,
    ) -> Result<OperationResult, ApiError> {
        self.note("ask");
        self.daemon.ask_slow(link, request).await
    }
}

impl DaemonHost for Placing {
    type Link = ();

    async fn open(&self, daemon: &str) -> Result<((), CatalogSnapshot), ApiError> {
        self.daemon.open(daemon).await
    }
}

impl DaemonAsk for Placing {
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

impl Capabilities for Keeping {
    fn announced(&self, _: &str, capability: &str) -> bool {
        self.capabilities.contains(&capability)
    }
}

impl SetupKeeper for Keeping {
    fn setup_lock(&self, _: &str, _: &str) -> SetupLock {
        SetupLock::default()
    }

    async fn held_setup(&self, _: &str, _: &str) -> Result<Option<String>, ApiError> {
        self.stored()?;
        Ok(self.kept.lock().unwrap().clone())
    }

    async fn keep_setup(&self, _: &str, _: &str, command: Option<&str>) -> Result<(), ApiError> {
        self.note(format!("keep {}", command.unwrap_or("-")));
        self.stored()?;
        *self.kept.lock().unwrap() = command.map(str::to_owned);
        Ok(())
    }
}

/// The projects whose work in hand was handed their token again.
#[derive(Default)]
pub(crate) struct Work(Mutex<Vec<String>>);

impl Work {
    pub(crate) fn told(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

impl WorkInHand for Work {
    async fn hand_over_again(&self, identity: &str) {
        self.0.lock().unwrap().push(identity.to_owned());
    }
}
