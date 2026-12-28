//! A change that a user confirmed, on its way into the cluster (#2996, FR-016, research R8): the
//! value is in `WorkerSettings`, the proposal and the list of changes are in the store. A write whose
//! end is not known is settled by what the cluster has, at the start and again and again.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use micold_core::access::audit::NewAuditEntry;
use micold_core::coordination::message::{StoredMessage, RUNTIME_SENDER};
use micold_core::coordination::worker_settings_view::{stands, Setting, NONE};
use micold_core::coordination::worker_tuning::proposal::{
    applied, memory_change, recheck, PodMemoryChange, Proposal, ProposalState,
};
use micold_core::fleet::daemon_instance::{DaemonTemplateSpec, WorkerSettingsSpec};
use micold_core::platform::client_api::messages::{
    RevertOutcome, WorkerChangeRow, WorkerSettingsMark, WorkerSettingsView, WORKER_CHANGES_PAGE,
};
use micold_core::platform::protocol::hashing::sha256_hex;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use super::coordinator_calls::{deliver_or_park, internal};
use super::worker_diagnostics::{blocking, project_settings, Cluster};
use super::worker_evidence::value_hash;
use super::worker_pods::WorkerPods;
use super::worker_proposals::{CONFIRM_TRIES, KEEPS_CHANGING, OF_REMOVED, UNREADABLE};
use super::worker_proposals_store::With;
use super::worker_settings_store::{Begun, Change, Write};
use crate::coordination::service::CoordinationService;
use crate::fleet::provisioning::worker_settings::{
    settle_change, write_change, NotStored, SettingsView,
};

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

/// What the cluster last said of each project.
#[derive(Default)]
pub(crate) struct SeenSettings(Mutex<BTreeMap<String, SeenOf>>);

/// What the cluster last said of one project.
#[derive(Default)]
struct SeenOf {
    /// A word for its values and what they are held to. A window that shows a project's settings
    /// asks for them again when it is another one.
    word: String,
    /// Its values and the template of its workers, once they were read: for what the feed says of an
    /// open proposal, which waits for no cluster (#3110, research R7).
    read: Option<(Option<WorkerSettingsSpec>, DaemonTemplateSpec)>,
}

impl SeenSettings {
    fn all(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, SeenOf>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The workers of `project` have the `values` and this `template`: whether that is news.
    pub(super) fn note(
        &self,
        project: &str,
        values: Option<&WorkerSettingsSpec>,
        template: &DaemonTemplateSpec,
    ) -> bool {
        let of = serde_json::json!([values, template.limits(), template.roles.worker]);
        let mut word = sha256_hex(of.to_string().as_bytes());
        word.truncate(16);
        let read = Some((values.cloned(), template.clone()));
        let now = SeenOf {
            word: word.clone(),
            read,
        };
        let before = self.all().insert(project.to_owned(), now);
        before.is_none_or(|before| before.word != word)
    }

    fn words(&self) -> BTreeMap<String, String> {
        let all = self.all();
        let words = all.iter().map(|(of, seen)| (of.clone(), seen.word.clone()));
        words.collect()
    }

    /// The memory of the next pods without `proposal` and with it; `None` before its project was
    /// read.
    pub(super) fn memory_change(&self, proposal: &Proposal) -> Option<PodMemoryChange> {
        let all = self.all();
        let (values, template) = all.get(&proposal.project)?.read.as_ref()?;
        memory_change(proposal, values.as_ref(), template)
    }
}

impl SeenSettings {
    /// A worker of `project` said something of its settings: a window asks for them again.
    pub(super) fn reported(&self, project: &str) {
        let word = uuid::Uuid::new_v4().simple().to_string();
        self.all().entry(project.to_owned()).or_default().word = word;
    }
}

impl WorkerPods {
    /// End the open proposals for `project` that no longer hold by what the cluster has now
    /// (FR-016), and tell their coordinators; whether the cluster could be read. A store that fails
    /// is the log's: the next look tries again.
    pub(super) async fn look_at(&self, project: &str) -> bool {
        let done = async {
            let of = project.to_owned();
            // They are listed before the cluster is read: one that is made later was judged by what
            // is read here or by something newer.
            let open = self.db(move |coordination| {
                // What a removed project had is not what one that was added again has.
                if coordination.projects().rows.gone().holds(&of) {
                    return Ok(None);
                }
                let mut all = coordination.worker_proposals.of_project(&of);
                if let Ok(all) = &mut all {
                    all.retain(|proposal| proposal.state == ProposalState::Open);
                }
                all.map(Some).map_err(|error| error.to_string())
            });
            let Some(open) = open.await? else {
                return Ok(true);
            };
            let coordination = self.hands.coordination()?;
            let cluster = Cluster::read(self, &coordination, project).await;
            let (Some(template), Some(seen)) = (cluster.template, cluster.values) else {
                return Ok(false);
            };
            let of = project.to_owned();
            let pointers = self.db(move |coordination| {
                let script = seen.as_ref().map(|seen| &seen.spec);
                let script = value_hash(&Setting::StartupScript, script);
                let known = coordination
                    .worker_evidence
                    .script_is(&of, script.as_deref());
                known.map_err(|error| error.to_string())?;
                let mut told = Vec::new();
                for proposal in &open {
                    let spec = seen.as_ref().map(|seen| &seen.spec);
                    let Err(refused) = recheck(proposal, spec, &template) else {
                        continue;
                    };
                    if refused.code == "busy" {
                        continue;
                    }
                    let ended =
                        coordination.end_outdated(RUNTIME_SENDER, proposal, &refused.message);
                    told.extend(ended.map_err(|error| error.message)?.unwrap_or_default());
                }
                let pointers = coordination
                    .pointers_to(&told)
                    .map_err(|error| error.message)?;
                Ok((!told.is_empty()).then_some(pointers))
            });
            if let Some(pointers) = pointers.await? {
                self.tell(pointers).await;
            }
            Ok::<_, String>(true)
        };
        done.await.unwrap_or_else(|error| {
            tracing::warn!(
                project,
                error,
                "worker settings: the proposals were not looked at"
            );
            true
        })
    }

    /// [`Self::look_at`] every project that has an open proposal or a change, or that somebody looked
    /// at: a limit, a template and an edit in the cluster say nothing by themselves. What was seen of
    /// a project that is not registered any more is forgotten.
    pub(super) async fn look_at_all(&self) -> Result<(), String> {
        let projects = self
            .db(|coordination| {
                let text = |error: micold_core::fleet::store::StoreError| error.to_string();
                let rows = coordination.projects().rows.list().map_err(text)?;
                let registered = |project: &String| rows.iter().any(|row| row.identity == *project);
                let mut all: BTreeSet<String> = {
                    let mut seen = coordination.settings_seen.all();
                    seen.retain(|project, _| registered(project));
                    seen.keys().cloned().collect()
                };
                all.extend(
                    coordination
                        .worker_changes
                        .counts()
                        .map_err(text)?
                        .into_keys(),
                );
                all.extend(
                    coordination
                        .worker_proposals
                        .open_projects()
                        .map_err(text)?,
                );
                all.retain(registered);
                Ok(all)
            })
            .await?;
        for project in projects {
            if !self.look_at(&project).await {
                // It does not answer for the others either.
                break;
            }
        }
        Ok(())
    }

    /// Bring `write`, which is under way, into the project's values, which were seen as `seen`.
    /// [`Self::writes`] is held by the caller.
    pub(super) async fn store_change(
        &self,
        coordination: &Arc<CoordinationService>,
        write: &Write,
        seen: Option<&SettingsView>,
    ) -> Stored {
        let api = &*self.hands.template.settings;
        let name = coordination.worker_pods.settings_name(&write.project);
        let spec = applied(
            seen.map(|seen| &seen.spec),
            &write.setting,
            write.new.value.as_deref(),
            write.new.above_limit.as_deref(),
            &write.change,
        );
        let spec = WorkerSettingsSpec {
            project: write.project.clone(),
            ..spec
        };
        match write_change(api, &name, seen, &write.setting, &spec).await {
            Ok(()) => finished(coordination, write).await,
            Err(NotStored::Changed) => self.settled(coordination, write, Stored::Changed).await,
            Err(NotStored::Refused(why)) => {
                tracing::warn!(
                    project = write.project,
                    why,
                    "worker settings: a write was refused"
                );
                let why = format!("the cluster refused it: {why}");
                given_up(coordination, write, Stored::No(why)).await
            }
            Err(NotStored::Unclear(why)) => {
                tracing::warn!(
                    project = write.project,
                    why,
                    "worker settings: a write is unclear"
                );
                self.settled(coordination, write, not_taken()).await
            }
        }
    }

    /// End `write`, of which it is not known whether it landed: when it did not, what came of it is
    /// `otherwise`.
    async fn settled(
        &self,
        coordination: &Arc<CoordinationService>,
        write: &Write,
        otherwise: Stored,
    ) -> Stored {
        let api = &*self.hands.template.settings;
        let name = coordination.worker_pods.settings_name(&write.project);
        let object = (name.as_str(), write.project.as_str());
        match settle_change(api, object, &write.setting, &write.change).await {
            Ok(true) => finished(coordination, write).await,
            Ok(false) => given_up(coordination, write, otherwise).await,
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
            .db(|coordination| {
                coordination
                    .worker_changes
                    .under_way()
                    .map_err(|e| e.to_string())
            })
            .await?;
        for write in writes {
            let coordination = self.hands.coordination()?;
            let told = match self.settled(&coordination, &write, not_taken()).await {
                Stored::Unknown => continue,
                Stored::Yes(told) => told,
                _ => Vec::new(),
            };
            let directory = self.hands.directory()?;
            let handle = tokio::runtime::Handle::current();
            self.db(move |coordination| {
                coordination.messages_changed();
                let pointers = coordination
                    .pointers_to(&told)
                    .map_err(|error| error.message)?;
                deliver_or_park(coordination, &*directory, &handle, &pointers);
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
async fn finished(coordination: &Arc<CoordinationService>, write: &Write) -> Stored {
    let of = write.clone();
    let done = blocking(coordination, move |coordination| {
        coordination.finish_write(&of)
    })
    .await;
    match done {
        Ok(Some(told)) => Stored::Yes(told),
        Ok(None) => Stored::Over,
        Err(error) => unknown(write, &error),
    }
}

/// `write` did not land and cannot any more: what came of it is `otherwise`.
async fn given_up(
    coordination: &Arc<CoordinationService>,
    write: &Write,
    otherwise: Stored,
) -> Stored {
    let of = write.clone();
    let done = blocking(coordination, move |coordination| {
        coordination.give_up_write(&of)
    })
    .await;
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

/// Why a revert was made, for the list of changes.
fn taken_back(write: &Write) -> String {
    let named = |value: &Option<String>| match (value, &write.setting) {
        (None, setting) if setting.is_text() => NONE.to_owned(),
        (None, _) => "the default".to_owned(),
        (value, setting) => setting.in_words(value.as_deref()),
    };
    let (from, to) = (named(&write.new.value), named(&write.old.value));
    format!("Takes back the change from {from} to {to}.")
}

/// That a user reverted a change, without its values (FR-033).
fn reverted(write: &Write, now: i64) -> Result<NewAuditEntry, CoordinatorCallError> {
    let detail = format!(
        "setting={} change={} reverts={} above_limit={}",
        write.setting.as_str(),
        write.change,
        write.reverts.as_deref().unwrap_or_default(),
        write.new.above_limit.is_some(),
    );
    let (at, by) = (u64::try_from(now).unwrap_or(0), &write.by.0);
    let action = "worker_setting.reverted";
    NewAuditEntry::new(at, by, action, &write.project, &detail).map_err(internal)
}

fn no_such(what: &str) -> CoordinatorCallError {
    CoordinatorCallError::new("not_found", format!("no such {what}"))
}

/// `change` as it is listed; the `cluster` says whether it is in force.
fn row_of_change(change: Change, cluster: &Cluster) -> WorkerChangeRow {
    let in_force = is_in_force(&change, cluster.spec());
    WorkerChangeRow {
        in_force,
        id: change.id,
        setting: change.setting.as_str().to_owned(),
        old_value: change.old.value,
        old_above_limit: change.old.above_limit,
        new_value: change.new.value,
        new_above_limit: change.new.above_limit,
        coordinator: change.coordinator,
        reverts: change.reverts,
        by: change.by,
        reason: change.reason,
        at: change.at,
    }
}

fn is_in_force(change: &Change, spec: Option<&WorkerSettingsSpec>) -> bool {
    let wrote = change.new.value.as_deref();
    let wrote = wrote.map(|value| (value, change.new.above_limit.as_deref()));
    stands(&change.setting, spec, &change.id, wrote)
}

/// A page of the changes of a project, those before the change `before`, and whether there are
/// older ones.
pub(super) fn page(
    coordination: &CoordinationService,
    project: &str,
    before: Option<&str>,
) -> Result<(Vec<Change>, bool), CoordinatorCallError> {
    let page = coordination
        .worker_changes
        .changes(project, before, WORKER_CHANGES_PAGE);
    page.map_err(internal)
}

pub(super) fn listed(changes: Vec<Change>, cluster: &Cluster) -> Vec<WorkerChangeRow> {
    let rows = changes.into_iter();
    rows.map(|change| row_of_change(change, cluster)).collect()
}

/// How the workers of `project` run, for a user (FR-031), with the changes before `before`.
pub(crate) async fn view(
    coordination: &Arc<CoordinationService>,
    project: String,
    before: Option<String>,
) -> Result<WorkerSettingsView, CoordinatorCallError> {
    let of = project.clone();
    let ((last, reports), (changes, more_changes), proposals) =
        blocking(coordination, move |coordination| {
            let rows = coordination.projects().rows.list().map_err(internal)?;
            if rows.iter().all(|row| row.identity != of) {
                return Err(no_such("project"));
            }
            let last = coordination
                .worker_evidence
                .last_changes(&of)
                .map_err(internal)?;
            let page = page(coordination, &of, before.as_deref())?;
            let reports = coordination
                .worker_evidence
                .reports(&of)
                .map_err(internal)?;
            Ok(((last, reports), page, coordination.open_proposals(&of)?))
        })
        .await?;
    let (cluster, settings) = project_settings(coordination, &project, &last, &reports).await;
    Ok(WorkerSettingsView {
        project,
        settings: settings.into_iter().map(Into::into).collect(),
        proposals,
        changes: listed(changes, &cluster),
        more_changes,
    })
}

/// The user, an id and a name, takes the change `id` back (FR-032): what came of it. The value
/// before it applies from the next pod on, held to the limits of then like any other.
pub(crate) async fn revert(
    coordination: Arc<CoordinationService>,
    by: (String, String),
    id: String,
) -> Result<RevertOutcome, CoordinatorCallError> {
    // A client that goes away does not leave the write in the middle.
    let reverting = tokio::spawn(async move {
        let found = blocking(&coordination, move |coordination| {
            coordination.worker_changes.change(&id).map_err(internal)
        });
        let change = found.await?.ok_or_else(|| no_such("change"))?;
        let not_written = |why: &str| RevertOutcome::NotWritten {
            why: why.to_owned(),
        };
        let Some(pods) = coordination.worker_service().cloned() else {
            let why = "the workers of this installation have no pods of their own";
            return Ok(not_written(why));
        };
        let _one = pods.writes.lock().await;
        for _ in 0..CONFIRM_TRIES {
            if let Some(came) = try_revert(&pods, &coordination, &by, &change).await? {
                return Ok(came);
            }
        }
        Ok(not_written(KEEPS_CHANGING))
    });
    reverting.await.map_err(internal)?
}

/// One look at `change` for [`revert`]; `None` when something else was faster.
async fn try_revert(
    pods: &WorkerPods,
    coordination: &Arc<CoordinationService>,
    by: &(String, String),
    change: &Change,
) -> Result<Option<RevertOutcome>, CoordinatorCallError> {
    let not_written = |why: String| Ok(Some(RevertOutcome::NotWritten { why }));
    if coordination.projects().rows.gone().holds(&change.project) {
        return not_written(OF_REMOVED.to_owned());
    }
    let Some(seen) = Cluster::read(pods, coordination, &change.project)
        .await
        .values
    else {
        return not_written(UNREADABLE.to_owned());
    };
    if !is_in_force(change, seen.as_ref().map(|seen| &seen.spec)) {
        return Ok(Some(RevertOutcome::NotInForce));
    }
    let write = Write {
        change: uuid::Uuid::new_v4().to_string(),
        project: change.project.clone(),
        setting: change.setting.clone(),
        proposal: None,
        reverts: Some(change.id.clone()),
        by: by.clone(),
        old: change.new.clone(),
        new: change.old.clone(),
        at: coordination.now(),
    };
    let new = write.clone();
    let begun = blocking(coordination, move |coordination| {
        coordination
            .worker_changes
            .begin_revert(&new)
            .map_err(internal)
    });
    match begun.await? {
        Begun::Yes => {}
        Begun::Settling | Begun::NotOpen => return Ok(Some(RevertOutcome::Settling)),
        Begun::Barred(_) => return Err(no_such("change")),
    }
    match pods.store_change(coordination, &write, seen.as_ref()).await {
        Stored::Yes(_) => {
            pods.look_at(&change.project).await;
            Ok(Some(RevertOutcome::Reverted))
        }
        Stored::No(why) => not_written(why),
        Stored::Unknown => Ok(Some(RevertOutcome::Settling)),
        Stored::Changed | Stored::Over => Ok(None),
    }
}

/// The confirmed values of `project` for a start of a worker there. They decide what it starts on, so
/// nothing starts while they cannot be read: the refusal is that of a start without room, which is
/// tried again. Without a `project`, one that is registered, nothing is read: what a call names may be
/// any text.
pub(super) async fn for_start(
    coordination: &CoordinationService,
    project: Option<&str>,
) -> Result<Option<WorkerSettingsSpec>, CoordinatorCallError> {
    let (Some(pods), Some(project)) = (coordination.worker_service(), project) else {
        return Ok(None);
    };
    if coordination.projects().rows.gone().holds(project) {
        return Ok(None);
    }
    let values = Cluster::read(pods, coordination, project).await.values;
    let values = values.ok_or_else(|| {
        let message = "what a user confirmed for the workers of the project could not be read: \
                       try again later";
        CoordinatorCallError::new("no_capacity", message)
    })?;
    Ok(values.map(|view| view.spec))
}

impl CoordinationService {
    /// A word for each project whose workers' settings were changed or looked at, for the feed
    /// (contracts/client-api.md). **Blocking.**
    pub fn settings_marks(&self) -> Result<Vec<WorkerSettingsMark>, CoordinatorCallError> {
        let counts = self.worker_changes.counts().map_err(internal)?;
        let seen = self.settings_seen.words();
        let rows = self.projects().rows.list().map_err(internal)?.into_iter();
        let mark = |row: crate::workspaces::projects_store::ProjectRow| {
            let count = counts.get(&row.identity);
            let seen = seen.get(&row.identity);
            (count.is_some() || seen.is_some()).then(|| WorkerSettingsMark {
                revision: format!(
                    "{}.{}",
                    count.copied().unwrap_or(0),
                    seen.map_or("", String::as_str)
                ),
                project: row.identity,
            })
        };
        Ok(rows.filter_map(mark).collect())
    }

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
            None => With {
                tell: Vec::new(),
                audits: vec![reverted(write, now)?],
                mask: self.tokens().files.mask(),
            },
        };
        let back = taken_back(write);
        let of = proposal.as_ref().map_or((&*back, None), |proposal| {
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
            self.projects().rows.gone().add(vec![write.project.clone()]);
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
