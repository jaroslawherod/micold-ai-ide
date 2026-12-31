//! What a user asks of the coordinators and their work through the web client (#3007): each request
//! is one operation, of the same rule a coordinator's tool runs, and what it told is typed.

use std::collections::HashSet;
use std::sync::Arc;

use micold_core::platform::area_files::{AreaFilesAnswer, AreaFilesAsk};
use micold_core::platform::client_api::messages::{
    CoordinatorRuntimeView, RequestBody, ServerBody,
};
use micold_core::platform::protocol::messages::CoordinatorCallError;

use super::coordinator_calls::deliver_or_park;
use super::coordinator_runtime::{self, Removal};
use super::last_size;
use super::merge_gate;
use super::messages::{self, Pointer};
use super::proposal_room;
use super::service::CoordinationService;
use super::worker_loss::{self, Accept};
use crate::fleet::directory::ApiError;
use crate::platform::runtime::Coordinating;

impl Coordinating {
    /// Run the user's operation `call` and type the pointer it is given into its reader's session,
    /// now or with the next tick. **Blocking.**
    pub(crate) fn told<T>(
        &self,
        call: impl FnOnce(&CoordinationService) -> Result<(T, Option<Pointer>), CoordinatorCallError>,
    ) -> Result<T, CoordinatorCallError> {
        let (answer, pointer) = call(&self.coordination)?;
        if let Some(pointer) = pointer {
            deliver_or_park(&self.coordination, &*self.daemons, &self.handle, &[pointer]);
        }
        Ok(answer)
    }

    /// A value of a setting changed, so other tasks may start now (#3247). **Blocking.**
    pub(crate) fn capacity_changed(&self) {
        let (store, daemons) = (&self.coordination, &*self.daemons);
        super::queue::capacity_changed(store, daemons, &self.handle, false, false);
    }

    /// `list_children`: a page of the workers of `coordinator`, those of the sessions `prompting`
    /// marked as waiting on the user. **Blocking.**
    pub(crate) fn children(
        &self,
        coordinator: &str,
        prompting: &HashSet<String>,
        cursor: Option<&str>,
    ) -> Result<ServerBody, CoordinatorCallError> {
        let mut rows = self.coordination.child_views(Some(coordinator))?;
        messages::mark_prompting(&mut rows, |session| prompting.contains(session));
        let (children, next) = messages::child_page(rows, cursor);
        Ok(ServerBody::Children { children, next })
    }

    /// Refuses `request` where it starts, or puts input into, the worker of a task on hold, or
    /// changes a daemon that was made for one worker. One that starts the worker of a finished task is
    /// noted.
    pub(crate) async fn admit(&self, request: &RequestBody) -> Result<(), ApiError> {
        worker_loss::refuse_on_hold(&self.coordination, &*self.daemons, request).await?;
        worker_loss::refuse_on_worker(&self.coordination, &*self.daemons, request).await?;
        worker_loss::person_starts(&self.coordination, &*self.daemons, request).await
    }

    /// The user stopped or deleted `session`.
    pub(crate) async fn ended(self, session: String) {
        if let Err(error) = worker_loss::person_ended(self.coordination, session).await {
            // A later look finds it down.
            tracing::warn!(error = %error.message, "the end of a person's session was not stored");
        }
    }

    /// Tell the coordinators and running workers of `project` its new rules (#3160).
    /// **Blocking.**
    pub(crate) fn tell_rules(&self, project: &str) {
        let pointers = self.coordination.tell_rules_changed(project);
        deliver_or_park(&self.coordination, &*self.daemons, &self.handle, &pointers);
    }

    /// The files of a coordinator's state area (#3160).
    pub(crate) async fn state_files(
        self,
        coordinator: String,
        ask: AreaFilesAsk,
    ) -> Result<AreaFilesAnswer, ApiError> {
        let coordination = Arc::clone(&self.coordination);
        let (answer, pointer) =
            coordinator_runtime::area_files(&*self.daemons, coordination, coordinator, ask).await?;
        if let Some(pointer) = pointer {
            let (coordination, daemons, handle) = (self.coordination, self.daemons, self.handle);
            // Typing it blocks; the answer does not wait for it.
            tokio::task::spawn_blocking(move || {
                deliver_or_park(&coordination, &*daemons, &handle, &[pointer]);
            });
        }
        Ok(answer)
    }

    /// `start_coordinator_session`.
    pub(crate) async fn start_session(
        self,
        actor: String,
        coordinator: String,
        daemon: Option<String>,
    ) -> Result<CoordinatorRuntimeView, ApiError> {
        let (daemons, coordination) = (self.daemons, self.coordination);
        coordinator_runtime::start_session(&*daemons, coordination, actor, coordinator, daemon)
            .await
    }

    /// `start_coordinator`.
    pub(crate) async fn restart(
        self,
        actor: String,
        coordinator: String,
    ) -> Result<CoordinatorRuntimeView, ApiError> {
        coordinator_runtime::restart(self.coordination, actor, coordinator).await
    }

    /// `get_coordinator_runtime`.
    pub(crate) async fn runtime(
        self,
        coordinator: String,
    ) -> Result<CoordinatorRuntimeView, ApiError> {
        coordinator_runtime::get(self.coordination, coordinator).await
    }

    /// `remove_coordinator`; `accept` are the units whose loss the user confirmed, `None` from a
    /// client that cannot ask.
    pub(crate) async fn remove(
        self,
        actor: String,
        coordinator: String,
        accept: Option<Vec<String>>,
    ) -> Result<ServerBody, ApiError> {
        let (daemons, coordination) = (self.daemons, self.coordination);
        let accept = Accept::Shown(accept);
        let removed =
            coordinator_runtime::remove(&*daemons, coordination, actor, coordinator, &accept);
        Ok(match removed.await? {
            Removal::Done(runtime) => ServerBody::CoordinatorRuntime { runtime: *runtime },
            Removal::Losing(workers) => ServerBody::LossConfirmation { workers },
        })
    }

    /// `discard_worker_pod`.
    pub(crate) async fn discard(
        self,
        actor: String,
        unit: String,
        seen: String,
    ) -> Result<ServerBody, ApiError> {
        worker_loss::discard(self.coordination, actor, unit, seen).await
    }

    /// `continue_at_last_size`.
    pub(crate) async fn continue_at_last_size(
        self,
        actor: String,
        unit: String,
    ) -> Result<ServerBody, ApiError> {
        last_size::choose(self.coordination, actor, unit).await
    }

    /// `get_proposal_room`.
    pub(crate) async fn proposal_room(self, proposal: String) -> Result<ServerBody, ApiError> {
        proposal_room::read(self.coordination, proposal).await
    }

    /// `start_worker_session`.
    pub(crate) async fn start_worker(self, unit: String) -> Result<ServerBody, ApiError> {
        worker_loss::start_session(&*self.daemons, self.coordination, unit).await
    }

    /// `answer` to a `remove_provisioned_daemon` of `daemon`, which may have been a worker's.
    pub(crate) async fn removed(self, daemon: &str, answer: ServerBody) -> ServerBody {
        worker_loss::removed_orphan(Some(self.coordination), daemon, answer).await
    }

    /// Carries a decision out now rather than at the next tick; the answer does not wait for
    /// GitHub.
    pub(crate) fn run_merge_gate(self) {
        let coordination: Arc<CoordinationService> = self.coordination;
        tokio::task::spawn_blocking(move || merge_gate::run_tokens(&coordination));
    }
}
