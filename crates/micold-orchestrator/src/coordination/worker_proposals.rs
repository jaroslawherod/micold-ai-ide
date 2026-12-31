//! What a coordinator proposes to change of its workers (#2996, FR-006 to FR-016, FR-033): the tools
//! `propose_worker_setting` and `withdraw_worker_proposal`, the user's answer, and what the client
//! sees of a proposal beside its question. Only a user's confirmation writes to the cluster
//! ([`super::worker_settings`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use micold_core::access::audit::NewAuditEntry;
use micold_core::coordination::message::{MessageKind, NewMessage, StoredMessage, RUNTIME_SENDER};
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::coordination::worker_pod::{WorkerRecord, WorkerState};
use micold_core::coordination::worker_resize::restarts_for;
use micold_core::coordination::worker_settings_view::{Setting, CLI_DEFAULT};
use micold_core::coordination::worker_tuning::memory_mib_of;
use micold_core::coordination::worker_tuning::proposal::{
    judge, recheck, setting_of, Ask, Draft, Judged, Known, Proposal, ProposalState, Refused,
    MAX_NOTE_CHARS,
};
use micold_core::fleet::store::StoreError;
use micold_core::platform::client_api::messages::{
    ProposalAffects, ProposalOutcome, QuestionRow, WorkerProposal,
};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::review::text_diff::text_diff;
use serde_json::{json, Value};

use super::coordinator_calls::{
    args_of, authorize, deliver_or_park, display_name, internal, text_arg, CallRefusal, CallerRole,
    ProjectKey,
};
use super::daemons::SendPrompt;
use super::messages::{Pointer, WORKER_SETTING};
use super::placing::row_of;
use super::worker_diagnostics::{blocking, Cluster};
use super::worker_pods::WorkerPods;
use super::worker_proposals_store::{standing, Barred, End, With};
use super::worker_resize::killed_mib;
use super::worker_settings::Stored;
use super::worker_settings_store::{self, Begun, Write};
use crate::coordination::service::CoordinationService;
use crate::workspaces::projects_store::ProjectRow;

/// The tools that this file serves.
pub(super) const TOOLS: &[&str] = &["propose_worker_setting", "withdraw_worker_proposal"];

/// The options of the question; `answer_worker_proposal` takes the answer, not these.
const OPTIONS: [&str; 2] = ["Confirm", "Decline"];

/// How long a proposal waits for a confirmation of the one before it that is being stored.
const SETTLE_LIMIT: Duration = Duration::from_secs(10);
/// How often a confirmation or a revert is judged again when something else was faster.
pub(super) const CONFIRM_TRIES: u32 = 5;
/// How often it looks meanwhile.
const SETTLE_LOOK: Duration = Duration::from_millis(250);

/// Why nothing was written: something else was always faster.
pub(super) const KEEPS_CHANGING: &str = "the values of the project keep changing, try again";
/// Why nothing is written for a project whose old values would take the new one with them.
pub(super) const OF_REMOVED: &str =
    "the project was removed and added again, and its old values are not deleted yet";
/// Why nothing is written on what was not seen.
pub(super) const UNREADABLE: &str = "the template or the values of the workers could not be read";

fn refusal(code: &str, message: impl Into<String>) -> CoordinatorCallError {
    CoordinatorCallError::new(code, message)
}

fn refused(refused: Refused) -> CoordinatorCallError {
    refusal(refused.code, refused.message)
}

/// Serve `tool`, one of [`TOOLS`], for `caller` in `session`; `rows` are the registry's projects.
pub(super) async fn answer(
    coordination: Arc<CoordinationService>,
    directory: Arc<dyn SendPrompt>,
    caller: CallerRole,
    session: String,
    rows: Vec<ProjectRow>,
    tool: &str,
    args: &str,
) -> Result<String, CoordinatorCallError> {
    let CallerRole::Coordinator(id) = &caller else {
        return Err(CallRefusal::Role("worker_queue").into());
    };
    let args = args_of(args)?;
    if tool == "withdraw_worker_proposal" {
        let proposal = text_arg(&args, "proposal")?.to_owned();
        let coordinator = id.as_str().to_owned();
        let withdraw = move |coordination: &CoordinationService| {
            coordination.withdraw(&coordinator, &proposal)
        };
        return Ok(blocking(&coordination, withdraw).await?.to_string());
    }
    let asked = Asked::read(caller, session, &rows, &args)?;
    let (answer, told) = asked.propose(&coordination).await?;
    let handle = tokio::runtime::Handle::current();
    blocking(&coordination.clone(), move |store| {
        store.messages_changed();
        let pointers = store.pointers_to(&told)?;
        deliver_or_park(&coordination, &*directory, &handle, &pointers);
        Ok(answer.to_string())
    })
    .await
}

/// Refuses a proposal whose value lost a secret of the runtime when its arguments, `given`, were
/// masked to `kept`: a user would confirm a script that is not the one that was meant (FR-022).
pub(super) fn is_whole(tool: &str, given: &str, kept: &str) -> Result<(), CoordinatorCallError> {
    if tool != "propose_worker_setting" || given == kept {
        return Ok(());
    }
    let part = |args: &str, name: &str| {
        let args: Option<Value> = serde_json::from_str(args).ok();
        args.and_then(|args| args.get(name).cloned())
    };
    if ["setting", "value"]
        .iter()
        .all(|name| part(given, name) == part(kept, name))
    {
        return Ok(());
    }
    let message =
        "it holds a secret that the runtime knows; what is stored and shown must hold none";
    Err(refusal("secret_refused", message))
}

/// A call of `propose_worker_setting`.
#[derive(Clone)]
struct Asked {
    caller: CallerRole,
    session: String,
    project: ProjectKey,
    setting: String,
    value: Option<String>,
    reason: String,
    evidence: Vec<String>,
    user_asked: bool,
}

/// What one look at the open proposals of a setting came to.
enum Look {
    /// It is answered, with the messages that were stored.
    Done(Value, Vec<StoredMessage>),
    /// Another call or a confirmation was faster, or one is under way.
    Again,
}

impl Asked {
    fn read(
        caller: CallerRole,
        session: String,
        rows: &[ProjectRow],
        args: &Value,
    ) -> Result<Self, CoordinatorCallError> {
        let invalid = |message: &str| refusal("invalid_argument", message);
        let named = text_arg(args, "project")?;
        let project = row_of(rows, named).map_or_else(
            || ProjectKey {
                identity: named.to_owned(),
                name: named.to_owned(),
            },
            |row| ProjectKey {
                identity: row.identity.clone(),
                name: display_name(&row.identity, &row.name),
            },
        );
        let flag = |name: &str| args.get(name).and_then(Value::as_bool).unwrap_or(false);
        let value = args.get("value").and_then(Value::as_str);
        if value.is_some() == flag("remove") {
            return Err(invalid("give either value or remove: true"));
        }
        let evidence = args.get("evidence").cloned().unwrap_or_else(|| json!([]));
        Ok(Self {
            caller,
            session,
            project,
            setting: text_arg(args, "setting")?.trim().to_owned(),
            value: value.map(str::to_owned),
            reason: text_arg(args, "reason")?.trim().to_owned(),
            evidence: serde_json::from_value(evidence)
                .map_err(|_| invalid("evidence must be a list of record ids"))?,
            user_asked: flag("user_asked"),
        })
    }

    /// Judge it by what the store and the cluster say now, and store it. What another call changed
    /// meanwhile is judged again, for [`SETTLE_LIMIT`] at most.
    async fn propose(
        &self,
        coordination: &Arc<CoordinationService>,
    ) -> Result<(Value, Vec<StoredMessage>), CoordinatorCallError> {
        let asked = self.clone();
        let setting = blocking(coordination, move |coordination| {
            let store = &*coordination.coordinators;
            authorize(
                store,
                &asked.caller,
                "propose_worker_setting",
                &asked.project,
            )?;
            if coordination.worker_service().is_none() {
                let message = "the workers of this installation have no pods of their own";
                return Err(refusal("no_worker_pods", message));
            }
            setting_of(&asked.setting).map_err(refused)
        })
        .await?;
        let until = tokio::time::Instant::now() + SETTLE_LIMIT;
        loop {
            let cluster = match coordination.worker_service() {
                Some(pods) => Cluster::read(pods, coordination, &self.project.identity).await,
                None => Cluster::NOTHING,
            };
            let (asked, wanted) = (self.clone(), setting.clone());
            let look = blocking(coordination, move |coordination| {
                asked.look(coordination, &wanted, &cluster)
            });
            if let Look::Done(answer, told) = look.await? {
                return Ok((answer, told));
            }
            if tokio::time::Instant::now() >= until {
                let message = "a confirmation is being stored, try again";
                return Err(refusal("busy", message));
            }
            tokio::time::sleep(SETTLE_LOOK).await;
        }
    }

    fn look(
        &self,
        coordination: &CoordinationService,
        setting: &Setting,
        cluster: &Cluster,
    ) -> Result<Look, CoordinatorCallError> {
        let store = &*coordination.coordinators;
        let tool = "propose_worker_setting";
        let record = authorize(store, &self.caller, tool, &self.project)?;
        let coordinator = record.id.as_str();
        let (project, proposals) = (&self.project.identity, &coordination.worker_proposals);
        let barred = proposals.barred(coordinator, (project, &self.project.name));
        if let Some(barred) = barred.map_err(internal)? {
            return Err(match barred {
                Barred::Unregistered => {
                    refusal("not_found", "the project is not registered any more")
                }
                Barred::NotSelected => {
                    CallRefusal::ProjectNotAssigned(self.project.name.clone()).into()
                }
                Barred::Removed => refusal("removed", "this coordinator is being removed"),
            });
        }
        let all = proposals.of_project(project).map_err(internal)?;
        let (open, declines) = standing(&all, setting);
        if open.is_some_and(|open| open.state == ProposalState::Applying) {
            return Ok(Look::Again);
        }
        let (Some(template), Some(values)) = (&cluster.template, &cluster.values) else {
            return Err(refusal(
                "busy",
                "the template or the values of the workers could not be read, try again",
            ));
        };
        let now = coordination.now();
        let evidence = coordination.worker_evidence.of_project(project, now);
        let evidence = evidence.map_err(internal)?;
        let on_request = all.iter().filter(|p| {
            p.setting == *setting && p.coordinator == coordinator && p.draft.user_asked
        });
        let ask = Ask {
            setting,
            value: self.value.as_deref(),
            reason: &self.reason,
            evidence: &self.evidence,
            user_asked: self.user_asked,
        };
        let known = Known {
            coordinator,
            spec: values.as_ref().map(|view| &view.spec),
            template,
            evidence: &evidence,
            open,
            declines: &declines,
            last_prompt: proposals.last_user_prompt(coordinator).map_err(internal)?,
            last_on_request: on_request.map(|p| p.created_at).max(),
        };
        let draft = match judge(&ask, &known).map_err(refused)? {
            Judged::Same(id) => {
                let same = json!({"proposal": id, "state": "open", "already_open": true});
                return Ok(Look::Done(same, Vec::new()));
            }
            Judged::New(draft) => draft,
        };
        let new = Proposal {
            id: uuid::Uuid::new_v4().to_string(),
            project: project.clone(),
            setting: setting.clone(),
            coordinator: coordinator.to_owned(),
            reason: self.reason.clone(),
            draft,
            replaces: open.map(|open| open.id.clone()),
            state: ProposalState::Open,
            answered_by: None,
            answered_at: None,
            note: None,
            created_at: now,
        };
        let actor = actor_of(coordinator);
        let mut with = With {
            tell: Vec::new(),
            audits: vec![audit(now, &actor, "proposed", &new)?],
            mask: coordination.tokens().files.mask(),
        };
        if let Some(open) = open {
            with.audits.push(audit(now, &actor, "replaced", open)?);
            if open.coordinator != coordinator {
                let by = json!({"outcome": "replaced", "by_proposal": new.id});
                with.tell.push(told(open, &self.project.name, by));
            }
        }
        let question = self.question(&new);
        let Some(told) = proposals
            .propose(&new, &self.project.name, &question, &with)
            .map_err(internal)?
        else {
            return Ok(Look::Again);
        };
        let mut answer = json!({"proposal": new.id, "state": "open"});
        if let Some(limit) = &new.draft.above_limit {
            answer["above_limit"] = json!(limit);
        }
        if let Some(old) = &new.replaces {
            answer["replaced"] = json!(old);
        }
        Ok(Look::Done(answer, told))
    }

    fn question(&self, new: &Proposal) -> NewMessage {
        let Draft {
            old_value,
            new_value,
            ..
        } = &new.draft;
        let value = |value: &Option<String>| new.setting.in_words(value.as_deref());
        let subject = format!(
            "Change {} of the workers of {} from {} to {}?",
            new.setting.as_str(),
            self.project.name,
            value(old_value),
            value(new_value),
        );
        let options = OPTIONS.map(str::to_owned).to_vec();
        NewMessage {
            kind: MessageKind::Question,
            from_session: self.session.clone(),
            options,
            // A question for the user alone, no event of the coordinator's inbox.
            ..super::messages::worker_event(
                &new.coordinator,
                None,
                None,
                &new.id,
                WORKER_SETTING,
                &subject,
                &new.reason,
            )
        }
    }
}

fn actor_of(coordinator: &str) -> String {
    format!("coordinator:{coordinator}")
}

/// That `proposal` was `what`, without its values (FR-033).
fn audit(
    now: i64,
    actor: &str,
    what: &str,
    proposal: &Proposal,
) -> Result<NewAuditEntry, CoordinatorCallError> {
    let above = proposal.draft.above_limit.is_some();
    let detail = format!(
        "setting={} proposal={} coordinator={} above_limit={above}",
        proposal.setting.as_str(),
        proposal.id,
        proposal.coordinator,
    );
    let at = u64::try_from(now).unwrap_or(0);
    let action = format!("worker_setting.{what}");
    NewAuditEntry::new(at, actor, &action, &proposal.project, &detail).map_err(internal)
}

/// The message to the coordinator of `proposal`, which has the outcome `said`.
fn told(proposal: &Proposal, project: &str, said: Value) -> NewMessage {
    let mut body = json!({
        "proposal": proposal.id,
        "project": project,
        "setting": proposal.setting.as_str(),
        // Its coordinator knows the text; the message only says which it was.
        "value": match (&proposal.setting, &proposal.draft.new_value) {
            (setting, Some(text)) if setting.is_long() => Some(setting.in_words(Some(text))),
            (_, value) => value.clone(),
        },
    });
    let outcome = said["outcome"].as_str().unwrap_or_default().to_owned();
    if let (Some(body), Value::Object(said)) = (body.as_object_mut(), said) {
        body.extend(said);
    }
    let subject = format!(
        "your proposal for {} is {outcome}",
        proposal.setting.as_str()
    );
    let message = super::messages::event(
        &proposal.coordinator,
        None,
        &format!(
            "{}:{}",
            CoordinatorEvent::WorkerProposalAnswered.as_str(),
            proposal.id
        ),
        CoordinatorEvent::WorkerProposalAnswered,
        &subject,
        &body.to_string(),
    );
    debug_assert_eq!(message.from_session, RUNTIME_SENDER);
    message
}

impl CoordinationService {
    pub(super) fn pointers_to(
        &self,
        told: &[StoredMessage],
    ) -> Result<Vec<Pointer>, CoordinatorCallError> {
        let env = self.queue_env();
        super::messages::pointers_of(&env.message_env(), told)
    }

    /// Take back the open proposal `id` of `coordinator` (FR-011). **Blocking.**
    fn withdraw(&self, coordinator: &str, id: &str) -> Result<Value, CoordinatorCallError> {
        let found = self.worker_proposals.get(id).map_err(internal)?;
        let own = found.filter(|proposal| proposal.coordinator == coordinator);
        let own = own.ok_or(CallRefusal::NotFound)?;
        if !self.end_withdrawn(&own, &actor_of(coordinator))? {
            let now = self.worker_proposals.get(id).map_err(internal)?;
            let state = now.map_or(own.state, |now| now.state);
            let message = format!("the proposal is {}, not open", state.as_str());
            return Err(refusal("question_closed", message));
        }
        self.messages_changed();
        Ok(json!({"state": ProposalState::Withdrawn}))
    }

    /// Withdraw `own` when its coordinator can propose nothing for the project any more: whether it
    /// did.
    pub(super) fn withdraw_barred(&self, own: &Proposal) -> Result<bool, CoordinatorCallError> {
        let project = (own.project.as_str(), &*self.project_name(&own.project)?);
        let barred = self.worker_proposals.barred(&own.coordinator, project);
        Ok(barred.map_err(internal)?.is_some() && self.end_withdrawn(own, RUNTIME_SENDER)?)
    }

    /// The name of the project `identity` that coordinators and users see.
    fn project_name(&self, identity: &str) -> Result<String, CoordinatorCallError> {
        let rows = self.projects().rows.list().map_err(internal)?;
        let row = rows.iter().find(|row| row.identity == identity);
        Ok(display_name(identity, row.map_or("", |row| &row.name)))
    }

    fn end_withdrawn(&self, own: &Proposal, actor: &str) -> Result<bool, CoordinatorCallError> {
        let now = self.now();
        let with = With {
            tell: Vec::new(),
            audits: vec![audit(now, actor, "withdrawn", own)?],
            mask: self.tokens().files.mask(),
        };
        let ended = self
            .worker_proposals
            .end(&own.id, &End::Withdrawn, &with, now);
        Ok(ended.map_err(internal)?.is_some())
    }

    /// Withdraw what `coordinator` has open for projects that it no longer `selects`: it lost
    /// them, or was removed. A failure is logged. **Blocking.**
    pub(crate) fn withdraw_lost(&self, coordinator: &str, selects: impl Fn(&str) -> bool) {
        let done = || -> Result<bool, CoordinatorCallError> {
            let mut any = false;
            let open = self.worker_proposals.open_of(coordinator);
            for own in open.map_err(internal)? {
                if !selects(&own.project) {
                    any |= self.end_withdrawn(&own, RUNTIME_SENDER)?;
                }
            }
            Ok(any)
        };
        match done() {
            Ok(true) => self.messages_changed(),
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(coordinator, error = %error.message, "its proposals were not withdrawn");
            }
        }
    }

    /// A user's prompt went to `session`: known to its coordinator, when it is one's (FR-014). A
    /// failure is logged. **Blocking.**
    pub fn user_wrote(&self, session: &str) {
        let CallerRole::Coordinator(id) = super::coordinator_calls::role_of(self, session) else {
            return;
        };
        if let Err(error) = self.worker_proposals.user_wrote(id.as_str(), self.now()) {
            tracing::warn!(%error, "the time of a user's prompt was not stored");
        }
    }

    /// The user, an id and a name, declines proposal `id` (FR-008, FR-016): what came of it, its
    /// question as stored now, and the pointer due to its coordinator; wakes the feed. The first
    /// answer wins. **Blocking.**
    pub fn decline_proposal(
        &self,
        (user, name): &(String, String),
        id: &str,
        note: Option<&str>,
    ) -> Result<(ProposalOutcome, QuestionRow, Option<Pointer>), CoordinatorCallError> {
        let note = note.map(str::trim).filter(|note| !note.is_empty());
        if note.is_some_and(|note| note.chars().count() > MAX_NOTE_CHARS) {
            let message = format!("the note has at most {MAX_NOTE_CHARS} characters");
            return Err(refusal("invalid_answer", message));
        }
        // What a user types into it may hold a token too (SC-007).
        let mask = self.tokens().files.mask();
        let note = note.map(|note| mask.apply(note).into_owned());
        let asked = self.proposal(id)?;
        let now = self.now();
        let mut said = json!({"outcome": "declined"});
        if let Some(note) = &note {
            said["note"] = json!(note);
        }
        let project = micold_core::workspaces::repository::identity_label(&asked.project);
        let with = With {
            tell: vec![told(&asked, &project, said)],
            audits: vec![audit(now, user, "declined", &asked)?],
            mask,
        };
        let end = End::Declined {
            by: name.clone(),
            note,
        };
        let ended = self.worker_proposals.end(id, &end, &with, now);
        let came = match ended.map_err(internal)? {
            Some(told) => (ProposalOutcome::Declined, told),
            None => (self.outcome_of(&self.proposal(id)?)?, Vec::new()),
        };
        self.answered(id, came)
    }

    fn proposal(&self, id: &str) -> Result<Proposal, CoordinatorCallError> {
        let found = self.worker_proposals.get(id).map_err(internal)?;
        found.ok_or_else(|| refusal("not_found", "no such proposal"))
    }

    /// What the client is told of an answer to proposal `id` that came to this outcome and stored
    /// these messages: with its question as stored now, and the pointer due to its coordinator; wakes
    /// the feed. **Blocking.**
    pub(crate) fn answered(
        &self,
        id: &str,
        (outcome, told): (ProposalOutcome, Vec<StoredMessage>),
    ) -> Result<(ProposalOutcome, QuestionRow, Option<Pointer>), CoordinatorCallError> {
        let pointer = self.pointers_to(&told)?.pop();
        self.messages_changed();
        let coordinator = self.proposal(id)?.coordinator;
        let mut rows = self.question_views(Some(&coordinator), None)?;
        rows.retain(|row| row.request_id == id);
        let question = rows
            .pop()
            .ok_or_else(|| refusal("not_found", "no such question"))?;
        Ok((outcome, question, pointer))
    }

    /// What is stored with `write`, the confirmation of `proposal`, once it landed.
    pub(super) fn confirmation(
        &self,
        proposal: &Proposal,
        write: &Write,
        now: i64,
    ) -> Result<With, CoordinatorCallError> {
        let project = self.project_name(&proposal.project)?;
        let mut asked = proposal.clone();
        asked.draft.above_limit = write.new.above_limit.clone();
        Ok(With {
            tell: vec![told(proposal, &project, json!({"outcome": "confirmed"}))],
            audits: vec![audit(now, &write.by.0, "confirmed", &asked)?],
            mask: self.tokens().files.mask(),
        })
    }

    /// End `proposal`, which no longer holds because of `why`: `None` when it is not open.
    pub(super) fn end_outdated(
        &self,
        user: &str,
        proposal: &Proposal,
        why: &str,
    ) -> Result<Option<Vec<StoredMessage>>, CoordinatorCallError> {
        let now = self.now();
        let project = self.project_name(&proposal.project)?;
        let said = json!({"outcome": "outdated", "why": why});
        let with = With {
            tell: vec![told(proposal, &project, said)],
            audits: vec![audit(now, user, "outdated", proposal)?],
            mask: self.tokens().files.mask(),
        };
        let end = End::Outdated {
            why: why.to_owned(),
        };
        let ended = self.worker_proposals.end(&proposal.id, &end, &with, now);
        ended.map_err(internal)
    }

    /// What a late answer to `proposal`, which is not open, is told.
    fn outcome_of(&self, proposal: &Proposal) -> Result<ProposalOutcome, CoordinatorCallError> {
        let successor = || self.worker_proposals.successor(&proposal.id);
        Ok(match proposal.state {
            ProposalState::Withdrawn => ProposalOutcome::Withdrawn,
            ProposalState::Applying => ProposalOutcome::Settling,
            ProposalState::Outdated => ProposalOutcome::Outdated {
                why: proposal.note.clone().unwrap_or_default(),
            },
            ProposalState::Replaced => ProposalOutcome::Replaced {
                by_proposal: successor().map_err(internal)?.unwrap_or_default(),
            },
            answer => ProposalOutcome::AlreadyAnswered {
                by: proposal.answered_by.clone().unwrap_or_default(),
                answer,
            },
        })
    }

    /// Give the questions among `rows` that are proposals what they propose. **Blocking.**
    pub(super) fn with_proposals(
        &self,
        rows: &mut [QuestionRow],
    ) -> Result<(), CoordinatorCallError> {
        let mut workers = None;
        let mut known: BTreeMap<String, Proposal> = BTreeMap::new();
        let mut read = BTreeSet::new();
        for row in rows.iter_mut().filter(|row| row.user_only) {
            if read.insert(row.coordinator.clone()) {
                let of_it = self.worker_proposals.of_coordinator(&row.coordinator);
                known.extend(
                    of_it
                        .map_err(internal)?
                        .into_iter()
                        .map(|p| (p.id.clone(), p)),
                );
            }
            // Another question that only a user answers, or one that went with its project.
            let Some(proposal) = known.remove(&row.request_id) else {
                continue;
            };
            let answer = match proposal.state {
                ProposalState::Confirmed => Some(OPTIONS[0]),
                ProposalState::Declined => Some(OPTIONS[1]),
                _ => None,
            };
            if let Some(answer) = answer {
                row.answer = Some(answer.to_owned());
            }
            row.proposal = Some(Box::new(self.shown(proposal, &mut workers)?));
        }
        Ok(())
    }

    /// The open proposals for `project`, the oldest first. **Blocking.**
    pub(super) fn open_proposals(
        &self,
        project: &str,
    ) -> Result<Vec<WorkerProposal>, CoordinatorCallError> {
        let mut workers = None;
        let all = self
            .worker_proposals
            .of_project(project)
            .map_err(internal)?;
        let open = |p: &Proposal| matches!(p.state, ProposalState::Open | ProposalState::Applying);
        let open = all.into_iter().filter(open);
        open.map(|proposal| self.shown(proposal, &mut workers))
            .collect()
    }

    /// `proposal` as the client shows it; `workers` are all there are, once they were read.
    fn shown(
        &self,
        proposal: Proposal,
        workers: &mut Option<Vec<WorkerRecord>>,
    ) -> Result<WorkerProposal, CoordinatorCallError> {
        let mut affects = ProposalAffects::default();
        if proposal.state == ProposalState::Open {
            if workers.is_none() {
                *workers = Some(self.worker_pods.list().map_err(internal)?);
            }
            let workers = workers.as_deref().unwrap_or_default();
            affects = self.affected(&proposal, workers).map_err(internal)?.0;
        }
        let replaced = match &proposal.replaces {
            Some(id) => self.worker_proposals.get(id).map_err(internal)?,
            None => None,
        };
        let memory = (proposal.state == ProposalState::Open)
            .then(|| self.settings_seen.memory_change(&proposal))
            .flatten();
        Ok(WorkerProposal {
            memory,
            ..view(proposal, affects, replaced)
        })
    }

    /// The workers of `all` that `proposal` reaches, and the units of those that start again.
    pub(super) fn affected(
        &self,
        proposal: &Proposal,
        all: &[WorkerRecord],
    ) -> Result<(ProposalAffects, Vec<String>), StoreError> {
        let mut restarting = Vec::new();
        let new = match proposal.setting {
            Setting::Memory => proposal.draft.new_value.as_deref().and_then(memory_mib_of),
            _ => None,
        };
        let mut affects = ProposalAffects::default();
        for row in all {
            let there = row.over.is_none() && row.state != WorkerState::Releasing;
            if row.project != proposal.project || !there {
                continue;
            }
            affects.workers += 1;
            let Some(new) = new else { continue };
            let Some(health) = self.worker_evidence.health(&row.unit)? else {
                continue;
            };
            // One that a choice of the last size spares is not started again (#3079).
            let killed = health
                .failure
                .as_ref()
                .filter(|failure| !row.spares_kill(failure.at, new))
                .and_then(killed_mib);
            let has = health.measurements.memory_limit_mib;
            if killed.is_some_and(|killed| restarts_for(killed, has, new)) {
                affects.restarts += 1;
                restarting.push(row.unit.clone());
            }
        }
        Ok((affects, restarting))
    }
}

/// The user, an id and a name, confirms proposal `id` (FR-007, FR-016): what came of it and the
/// messages that were stored. It counts once the value is in the project's custom resource.
pub(crate) async fn confirm(
    coordination: Arc<CoordinationService>,
    by: (String, String),
    id: String,
    note: Option<&str>,
) -> Result<(ProposalOutcome, Vec<StoredMessage>), CoordinatorCallError> {
    if note.is_some_and(|note| !note.trim().is_empty()) {
        let message = "only a decline takes a note";
        return Err(refusal("invalid_answer", message));
    }
    // A client that goes away does not leave the write in the middle.
    let confirming = tokio::spawn(async move {
        let Some(pods) = coordination.worker_service().cloned() else {
            let why = "the workers of this installation have no pods of their own".to_owned();
            return Ok((ProposalOutcome::NotWritten { why }, Vec::new()));
        };
        let _one = pods.writes.lock().await;
        for _ in 0..CONFIRM_TRIES {
            if let Some(came) = try_confirm(&pods, &coordination, &by, &id).await? {
                return Ok(came);
            }
        }
        let why = KEEPS_CHANGING.to_owned();
        Ok((ProposalOutcome::NotWritten { why }, Vec::new()))
    });
    confirming.await.map_err(internal)?
}

/// One look at the proposal `id` for [`confirm`]; `None` when something else was faster.
async fn try_confirm(
    pods: &WorkerPods,
    coordination: &Arc<CoordinationService>,
    by: &(String, String),
    id: &str,
) -> Result<Option<(ProposalOutcome, Vec<StoredMessage>)>, CoordinatorCallError> {
    let only = |outcome| Ok(Some((outcome, Vec::new())));
    let not_written = |why: &str| {
        let why = why.to_owned();
        only(ProposalOutcome::NotWritten { why })
    };
    let asked = id.to_owned();
    let (proposal, late) = blocking(coordination, move |coordination| {
        let proposal = coordination.proposal(&asked)?;
        let late = proposal.state != ProposalState::Open;
        let late = late
            .then(|| coordination.outcome_of(&proposal))
            .transpose()?;
        Ok((proposal, late))
    })
    .await?;
    if let Some(late) = late {
        return only(late);
    }
    if coordination.projects().rows.gone().holds(&proposal.project) {
        return not_written(OF_REMOVED);
    }
    let cluster = Cluster::read(pods, coordination, &proposal.project).await;
    let (Some(template), Some(seen)) = (cluster.template, cluster.values) else {
        return not_written(UNREADABLE);
    };
    let spec = seen.as_ref().map(|seen| &seen.spec);
    let above_limit = match recheck(&proposal, spec, &template) {
        Ok(above_limit) => above_limit,
        Err(refused) if refused.code == "busy" => return not_written(&refused.message),
        Err(Refused { message: why, .. }) => {
            let (user, because) = (by.0.clone(), why.clone());
            let ended = blocking(coordination, move |coordination| {
                coordination.end_outdated(&user, &proposal, &because)
            });
            return Ok(ended
                .await?
                .map(|told| (ProposalOutcome::Outdated { why }, told)));
        }
    };
    let (setting, new_value) = (proposal.setting.clone(), proposal.draft.new_value.clone());
    let old = spec.and_then(|spec| setting.usable(spec));
    let write = Write {
        change: uuid::Uuid::new_v4().to_string(),
        project: proposal.project.clone(),
        setting,
        proposal: Some(proposal.id.clone()),
        reverts: None,
        by: by.clone(),
        old: old.map_or_else(worker_settings_store::Value::default, |(value, above)| {
            worker_settings_store::Value {
                value: Some(value.to_owned()),
                above_limit: above.map(str::to_owned),
            }
        }),
        new: worker_settings_store::Value {
            value: new_value,
            above_limit,
        },
        at: coordination.now(),
    };
    let new = write.clone();
    let begun = blocking(coordination, move |coordination| {
        let name = coordination.project_name(&new.project)?;
        let changes = &coordination.worker_changes;
        let begun = changes.begin(&new, &proposal.coordinator, &name);
        let begun = begun.map_err(internal)?;
        match begun {
            Begun::Yes => coordination.messages_changed(),
            Begun::Barred(_) => {
                coordination.withdraw_barred(&proposal)?;
            }
            Begun::NotOpen | Begun::Settling => {}
        }
        Ok(begun)
    });
    match begun.await? {
        Begun::Yes => {}
        Begun::Settling => return only(ProposalOutcome::Settling),
        // The next look says what became of it.
        Begun::NotOpen | Begun::Barred(_) => return Ok(None),
    }
    match pods.store_change(coordination, &write, seen.as_ref()).await {
        Stored::Yes(told) => {
            pods.look_at(&write.project).await;
            Ok(Some((ProposalOutcome::Confirmed, told)))
        }
        Stored::No(why) => not_written(&why),
        Stored::Unknown => only(ProposalOutcome::Settling),
        Stored::Changed | Stored::Over => Ok(None),
    }
}

fn view(
    proposal: Proposal,
    affects: ProposalAffects,
    replaced: Option<Proposal>,
) -> WorkerProposal {
    let draft = proposal.draft;
    let replaced = replaced.map(|old| old.draft.new_value);
    let text = |value: &Option<String>| value.clone().unwrap_or_default();
    let is_long = proposal.setting.is_long();
    let diff = is_long.then(|| text_diff(&text(&draft.old_value), &text(&draft.new_value)));
    let replaces_removal = replaced.as_ref().is_some_and(Option::is_none);
    WorkerProposal {
        id: proposal.id,
        project: proposal.project,
        setting: proposal.setting.as_str().to_owned(),
        old_value: draft.old_value,
        new_value: draft.new_value,
        diff,
        reason: proposal.reason,
        evidence: draft.evidence,
        user_asked: draft.user_asked,
        above_limit: draft.above_limit,
        replaces_value: replaced.map(|value| value.unwrap_or_else(|| CLI_DEFAULT.to_owned())),
        replaces_removal,
        memory: None,
        affects,
        coordinator: proposal.coordinator,
        state: proposal.state,
        note: proposal.note,
        created_at: proposal.created_at,
    }
}

/// The open proposals among `all` of a project, for its coordinators: `coordinator` reads which are
/// its own.
pub(super) fn listed(all: &[Proposal], coordinator: &str) -> Vec<Value> {
    let open = |p: &&Proposal| matches!(p.state, ProposalState::Open | ProposalState::Applying);
    let one = |p: &Proposal| {
        let value = |value: &Option<String>| {
            super::worker_diagnostics::text_named(p.setting.as_str(), value.clone())
        };
        json!({
            "proposal": p.id,
            "setting": p.setting.as_str(),
            "old_value": value(&p.draft.old_value),
            "new_value": value(&p.draft.new_value),
            "above_limit": p.draft.above_limit,
            "reason": p.reason,
            "own": p.coordinator == coordinator,
            "created_at": p.created_at,
        })
    };
    all.iter().filter(open).map(one).collect()
}
