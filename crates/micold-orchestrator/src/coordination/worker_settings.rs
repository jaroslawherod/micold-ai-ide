//! A change that a user confirmed, on its way into the cluster (#2996, FR-016, research R8): the
//! value is in `WorkerSettings`, the proposal and the list of changes are in the store. A write whose
//! end is not known is settled by what the cluster has, at the start and again and again.

use std::sync::Arc;

use micold_core::coordination::message::StoredMessage;
use micold_core::coordination::worker_tuning::proposal::{applied, Proposal};
use micold_core::fleet::daemon_instance::WorkerSettingsSpec;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use super::coordinator_calls::{deliver_or_park, internal};
use super::worker_diagnostics::blocking;
use super::worker_pods::WorkerPods;
use super::worker_settings_store::Write;
use crate::fleet::provisioning::worker_settings::{
    settle_change, write_change, NotStored, SettingsView,
};
use crate::trackers::tokens::TokenService;

/// A pass over the writes that are under way comes after so many looks: every 30 seconds.
pub(super) const SETTLE_LOOKS: u32 = 15;

/// What came of a change whose write is under way.
pub(super) enum Stored {
    /// It is in force and listed; the messages that were stored with it.
    Yes(Vec<StoredMessage>),
    /// The project's values are no longer as they were seen: nothing changed.
    Changed,
    /// Nothing changed, and why.
    No(String),
    /// It is not known yet: it stays under way until a pass settles it.
    Unknown,
    /// Something else ended it: another orchestrator, or the deletion of the project.
    Over,
}

impl WorkerPods {
    /// Bring `write`, which is under way, into the project's values, which were seen as `seen`.
    /// [`Self::writes`] is held by the caller.
    pub(super) async fn store_change(
        &self,
        tokens: &Arc<TokenService>,
        write: &Write,
        seen: Option<&SettingsView>,
    ) -> Stored {
        let api = &*self.hands.template.settings;
        let name = tokens.worker_pods.settings_name(&write.project);
        let spec = applied(
            seen.map(|seen| &seen.spec),
            write.setting,
            write.new.value.as_deref(),
            write.new.above_limit.as_deref(),
            &write.change,
        );
        let spec = WorkerSettingsSpec {
            project: write.project.clone(),
            ..spec
        };
        match write_change(api, &name, seen, write.setting, &spec).await {
            Ok(()) => finished(tokens, write).await,
            Err(NotStored::Changed) => self.settled(tokens, write, Stored::Changed).await,
            Err(NotStored::Refused(why)) => {
                tracing::warn!(
                    project = write.project,
                    why,
                    "worker settings: a write was refused"
                );
                let why = format!("the cluster refused it: {why}");
                given_up(tokens, write, Stored::No(why)).await
            }
            Err(NotStored::Unclear(why)) => {
                tracing::warn!(
                    project = write.project,
                    why,
                    "worker settings: a write is unclear"
                );
                self.settled(tokens, write, not_taken()).await
            }
        }
    }

    /// End `write`, of which it is not known whether it landed: when it did not, what came of it is
    /// `otherwise`.
    async fn settled(
        &self,
        tokens: &Arc<TokenService>,
        write: &Write,
        otherwise: Stored,
    ) -> Stored {
        let api = &*self.hands.template.settings;
        let name = tokens.worker_pods.settings_name(&write.project);
        let object = (name.as_str(), write.project.as_str());
        match settle_change(api, object, write.setting, &write.change).await {
            Ok(true) => finished(tokens, write).await,
            Ok(false) => given_up(tokens, write, otherwise).await,
            Err(error) => {
                tracing::warn!(
                    project = write.project,
                    error,
                    "worker settings: not settled yet"
                );
                Stored::Unknown
            }
        }
    }

    /// Settle every write that is under way: those of an orchestrator that stopped in the middle, and
    /// those that the cluster or the store left open.
    pub(super) async fn settle_writes(&self) -> Result<(), String> {
        let _one = self.writes.lock().await;
        let writes = self
            .db(|tokens| tokens.worker_changes.under_way().map_err(|e| e.to_string()))
            .await?;
        for write in writes {
            let tokens = self.hands.tokens()?;
            let told = match self.settled(&tokens, &write, not_taken()).await {
                Stored::Unknown => continue,
                Stored::Yes(told) => told,
                _ => Vec::new(),
            };
            let directory = self.hands.directory()?;
            let handle = tokio::runtime::Handle::current();
            self.db(move |tokens| {
                tokens.messages_changed();
                let pointers = tokens.pointers_to(&told).map_err(|error| error.message)?;
                deliver_or_park(tokens, &*directory, &handle, &pointers);
                Ok(())
            })
            .await?;
        }
        Ok(())
    }
}

fn not_taken() -> Stored {
    Stored::No("the cluster did not take it".to_owned())
}

/// `write` landed: it is a change.
async fn finished(tokens: &Arc<TokenService>, write: &Write) -> Stored {
    let of = write.clone();
    let done = blocking(tokens, move |tokens| tokens.finish_write(&of)).await;
    match done {
        Ok(Some(told)) => Stored::Yes(told),
        Ok(None) => Stored::Over,
        Err(error) => unknown(write, &error),
    }
}

/// `write` did not land and cannot any more: what came of it is `otherwise`.
async fn given_up(tokens: &Arc<TokenService>, write: &Write, otherwise: Stored) -> Stored {
    let of = write.clone();
    let done = blocking(tokens, move |tokens| tokens.give_up_write(&of)).await;
    match done {
        Ok(true) => otherwise,
        Ok(false) => Stored::Over,
        Err(error) => unknown(write, &error),
    }
}

fn unknown(write: &Write, error: &CoordinatorCallError) -> Stored {
    let (project, error) = (&write.project, &error.message);
    tracing::warn!(
        project,
        error,
        "worker settings: the end of a write was not stored"
    );
    Stored::Unknown
}

impl TokenService {
    /// The proposal that `write` confirms, if it does and is still there.
    fn confirmed_by(&self, write: &Write) -> Result<Option<Proposal>, CoordinatorCallError> {
        let id = write.proposal.as_deref();
        let found = id.map(|id| self.worker_proposals.get(id));
        Ok(found.transpose().map_err(internal)?.flatten())
    }

    /// Store `write`, which landed, as a change; `None` when it is not under way any more.
    fn finish_write(
        &self,
        write: &Write,
    ) -> Result<Option<Vec<StoredMessage>>, CoordinatorCallError> {
        let now = self.now();
        let proposal = self.confirmed_by(write)?;
        let with = match &proposal {
            Some(proposal) => self.confirmation(proposal, write, now)?,
            None => super::worker_proposals_store::With::default(),
        };
        let of = proposal.as_ref().map_or(("", None), |proposal| {
            (
                proposal.reason.as_str(),
                Some(proposal.coordinator.as_str()),
            )
        });
        let told = self.worker_changes.finish(&write.change, of, &with, now);
        let told = told.map_err(internal)?;
        if told.is_none() {
            self.drop_orphan(write)?;
        }
        Ok(told)
    }

    /// `write` ended after its project was deleted, and its values with it: the object that it may
    /// have made has to go again, unless a user confirmed a value for a project that was added
    /// since.
    fn drop_orphan(&self, write: &Write) -> Result<(), CoordinatorCallError> {
        let changes = self.worker_evidence.last_changes(&write.project);
        if changes.map_err(internal)?.is_empty() {
            self.projects.gone().add(vec![write.project.clone()]);
        }
        Ok(())
    }

    /// Open the proposal of `write` again; whether it was under way. A coordinator that lost the
    /// project meanwhile has it withdrawn, as it would have been then.
    fn give_up_write(&self, write: &Write) -> Result<bool, CoordinatorCallError> {
        let given_up = self.worker_changes.give_up(&write.change);
        if !given_up.map_err(internal)? {
            self.drop_orphan(write)?;
            return Ok(false);
        }
        if let Some(proposal) = self.confirmed_by(write)? {
            self.withdraw_barred(&proposal)?;
        }
        Ok(true)
    }
}
