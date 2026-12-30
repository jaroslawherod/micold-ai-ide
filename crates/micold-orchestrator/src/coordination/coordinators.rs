//! The coordinators and the default models their workers start on (#2451, #2811, #2992).

use std::sync::Arc;

use micold_core::access::audit::MAX_DETAIL_BYTES;
use micold_core::coordination::coordinator::{
    validate_set, CoordinatorChoices, CoordinatorError, CoordinatorRecord, DefaultModels,
    NewCoordinator, SessionPicks,
};
use micold_core::coordination::coordinator_pod::PodState;
use micold_core::coordination::settings::approval::{
    preview, ApprovalChange, ApprovalPreview, CoordinatorValues,
};
use micold_core::coordination::settings::Approval;
use micold_core::coordination::unit::CoordinatorId;
use micold_core::fleet::store::CoordinatorStore;
use micold_core::platform::client_api::messages::{
    ApprovalConfirmation, CoordinatorChoicesWire, CoordinatorRow, DefaultModelRole,
    DefaultModelsWire,
};
use micold_core::sessions::structured::model::{ModelChoice, MODEL_SHORTCUTS};

use crate::coordination::coordinator_runtime_store::RuntimeRow;
use crate::coordination::service::CoordinationService;
use crate::coordination::settings::{confirms, settings_row};
use crate::trackers::tokens::TokenFailure;

/// Audit actions of the coordinator requests (#2451, FR-007).
pub const COORDINATOR_CREATED: &str = "coordinator.created";
/// See [`COORDINATOR_CREATED`].
pub const COORDINATOR_PROJECTS_SET: &str = "coordinator.projects_set";
/// See [`COORDINATOR_CREATED`].
pub const COORDINATOR_CHOICES_SET: &str = "coordinator.choices_set";
/// The audit action of a changed default model of Settings (#2992 FR-011); its target is the role.
pub const DEFAULT_MODEL_SET: &str = "default_model.set";

/// What a user brings to a change that can let merges go without approval (#3247).
#[derive(Debug, Clone, Default)]
pub struct ApprovalConsent {
    /// Whether the user may approve.
    pub owner: bool,
    /// What the user confirmed.
    pub confirm: Option<ApprovalConfirmation>,
}

/// Why a selection was not written.
enum Refusal {
    OwnerOnly,
    Outdated(ApprovalPreview),
}

impl CoordinationService {
    /// Create a coordinator named `name` selecting `projects` (#2451, FR-003, FR-005): the input
    /// is validated, every project must be in the registry, the store writes both in one step and
    /// one audit entry follows the commit (FR-007).
    pub fn create_coordinator(
        &self,
        actor: &str,
        name: &str,
        projects: Vec<String>,
        choices: &CoordinatorChoicesWire,
    ) -> Result<CoordinatorRow, TokenFailure> {
        let choices = CoordinatorChoices::parse(choices)?;
        let new = NewCoordinator::new(name, projects)?.with_choices(choices);
        self.require_registered(new.projects())?;
        let record = self.coordinators.create(new, actor)?;
        self.coordinator_runtime.changes().notify_waiters();
        self.audit(
            actor,
            COORDINATOR_CREATED,
            record.id.as_str(),
            &created_detail(&record),
        );
        // Its dedicated pod starts after the commit, in the background (#2460, FR-001).
        if let Some(hooks) = self.coordinator_hooks.get() {
            hooks.created(record.id.as_str());
        }
        let id = record.id.clone();
        // It is stored: a failed read of its settings does not turn the creation down.
        Ok(self.coordinator_row(&id).unwrap_or_else(|_| record.into()))
    }

    /// Install what a created coordinator starts (#2460 M2); set once, at wiring.
    pub fn set_coordinator_hooks(
        &self,
        hooks: Arc<dyn crate::coordination::coordinator_hooks::CoordinatorHooks>,
    ) {
        let _ = self.coordinator_hooks.set(hooks);
    }

    /// Install what makes workers' pods (#2915); set once, at wiring.
    pub(crate) fn set_worker_service(
        &self,
        pods: Arc<crate::coordination::worker_pods::WorkerPods>,
    ) {
        let _ = self.worker_service.set(pods);
    }

    /// What makes a pod for each worker; `None` where workers go to the daemons there are
    /// (plan *Design* 1: the one switch, FR-006).
    pub(crate) fn worker_service(
        &self,
    ) -> Option<&Arc<crate::coordination::worker_pods::WorkerPods>> {
        self.worker_service.get()
    }

    /// What a created coordinator starts, when provisioning makes dedicated pods.
    pub(crate) fn coordinator_hooks(
        &self,
    ) -> Option<&Arc<dyn crate::coordination::coordinator_hooks::CoordinatorHooks>> {
        self.coordinator_hooks.get()
    }

    /// Replace coordinator `coordinator`'s selection with `projects` (#2451, FR-004, FR-005). A
    /// changed set appends one audit entry after the commit; the same set appends none.
    /// Replace the projects coordinator `coordinator` may use. Where it merges without approval
    /// and a project is added (#3247, FR-012), `consent` has to be an owner's that names the added
    /// projects: refused `owner_only` for another user, else the inner error is what the change
    /// reaches. **Blocking.**
    pub fn set_coordinator_projects(
        &self,
        actor: &str,
        coordinator: &str,
        projects: Vec<String>,
        consent: ApprovalConsent,
    ) -> Result<Result<CoordinatorRow, ApprovalPreview>, TokenFailure> {
        let id = CoordinatorId::new(coordinator);
        let projects = validate_set(&id, projects)?;
        self.require_registered(&projects)?;
        let mut values = self.loaded_values()?.approval;
        let change = ApprovalChange::Projects {
            coordinator: coordinator.to_owned(),
            projects: projects.clone(),
        };
        // Judged against the row as it is read under the lock that the write holds.
        let allow = |approval: Option<Approval>, before: &[String]| {
            let own = CoordinatorValues {
                approval,
                projects: before.iter().cloned().collect(),
            };
            values.coordinators.insert(coordinator.to_owned(), own);
            let shown = preview(&change, &[], &values);
            if !shown.needs_confirm {
                Ok(())
            } else if !consent.owner {
                Err(Refusal::OwnerOnly)
            } else if confirms(consent.confirm.as_ref(), &shown) {
                Ok(())
            } else {
                Err(Refusal::Outdated(shown))
            }
        };
        let change = match self.coordinators.set_projects_if(&id, projects, allow)? {
            Ok(change) => change,
            Err(Refusal::Outdated(shown)) => return Ok(Err(shown)),
            Err(Refusal::OwnerOnly) => {
                return Err(TokenFailure::ProjectRefused {
                    reason: "owner_only",
                    names: Vec::new(),
                })
            }
        };
        if change.changed() {
            self.audit(
                actor,
                COORDINATOR_PROJECTS_SET,
                id.as_str(),
                &change_detail(&change.added(), &change.removed()),
            );
            self.withdraw_lost(id.as_str(), |project| {
                let mut all = change.after.iter();
                all.any(|entry| {
                    crate::coordination::coordinator_calls::names_project(project, "", entry)
                })
            });
            self.coordinator_runtime.changes().notify_waiters();
        }
        self.coordinator_row(&id).map(Ok)
    }

    /// Replace what coordinator `coordinator`'s own session and its workers start on (#2811, FR-005,
    /// FR-010): stored for the starts after it, no running session is touched. Changed values append
    /// one audit entry after the commit; the same values append none.
    pub fn set_coordinator_choices(
        &self,
        actor: &str,
        coordinator: &str,
        choices: &CoordinatorChoicesWire,
    ) -> Result<CoordinatorRow, TokenFailure> {
        let id = CoordinatorId::new(coordinator);
        if id == CoordinatorId::implicit() {
            return Err(CoordinatorError::ReservedName.into());
        }
        let choices = CoordinatorChoices::parse(choices)?;
        let change = self.coordinators.set_choices(&id, choices)?;
        if change.changed() {
            let detail = format!(
                "before={} after={}",
                choices_detail(&change.before),
                choices_detail(&change.after)
            );
            self.audit(actor, COORDINATOR_CHOICES_SET, id.as_str(), &detail);
            self.coordinator_runtime.changes().notify_waiters();
        }
        self.coordinator_row(&id)
    }

    /// The default models of Settings (#2992 FR-001).
    pub fn default_models(&self) -> Result<DefaultModels, TokenFailure> {
        Ok(self.default_models.read()?)
    }

    /// [`Self::default_models`] for a start: a failed read counts as "Default" and never stops the
    /// start (#2992 FR-009). Blocks on the store.
    pub(crate) fn default_models_for_start(&self) -> DefaultModels {
        self.default_models.read().unwrap_or_else(|error| {
            tracing::warn!(%error, "the default models were not read; a start goes on without them");
            DefaultModels::default()
        })
    }

    /// The model a new worker of `coordinator` takes when nothing names one: the coordinator's own
    /// choice for its workers, else Settings' (#2992 FR-005). Blocks on the store.
    pub(crate) fn worker_model(&self, coordinator: &str) -> ModelChoice {
        let record = self.coordinators.get(&CoordinatorId::new(coordinator));
        if let Err(error) = &record {
            tracing::warn!(%error, "a coordinator's choices were not read; its worker starts without them");
        }
        let workers = record.ok().flatten().map(|r| r.choices.workers);
        let default = self.default_models_for_start().worker;
        workers.unwrap_or_default().or_model(&default).model
    }

    /// Change the default model of `role` to `model`: `default`, or a name the pickers offer (#2992
    /// FR-002, FR-003). It holds for the starts after it, no running session is touched. A changed
    /// value appends one audit entry after the commit (FR-011) and wakes the feed (FR-012); the same
    /// value does neither. Answers the pair as stored.
    pub fn set_default_model(
        &self,
        actor: &str,
        role: DefaultModelRole,
        model: &str,
    ) -> Result<DefaultModelsWire, TokenFailure> {
        let named = Some(model).filter(|name| *name != ModelChoice::Default.cli_value());
        if named.is_some_and(|name| !MODEL_SHORTCUTS.contains(&name)) {
            return Err(CoordinatorError::InvalidChoice("model").into());
        }
        let choice = SessionPicks::stored(named.map(str::to_owned), None).model;
        let (before, after) = self.default_models.set(role, choice)?;
        if before != after {
            let detail = format!("before={} after={}", before.cli_value(), after.cli_value());
            self.audit(actor, DEFAULT_MODEL_SET, role.as_str(), &detail);
            self.coordinator_runtime.changes().notify_waiters();
        }
        Ok((&self.default_models()?).into())
    }

    /// The row of coordinator `id` as it is stored now.
    pub(super) fn coordinator_row(
        &self,
        id: &CoordinatorId,
    ) -> Result<CoordinatorRow, TokenFailure> {
        let record = self.coordinators.get(id)?;
        let record = record.ok_or(CoordinatorError::NotFound)?;
        let loaded = self.loaded_values()?;
        let settings = settings_row(id.as_str(), &record.projects, &loaded);
        let mut row = CoordinatorRow::from(record);
        row.settings = Some(settings);
        Ok(row)
    }

    /// Every coordinator but `implicit` and the removed ones, by name, with its runtime and no daemon
    /// (#2778, FR-001, FR-007).
    pub fn coordinator_views(
        &self,
    ) -> Result<Vec<micold_core::platform::client_api::messages::CoordinatorView>, TokenFailure>
    {
        let loaded = self.loaded_values()?;
        let mut out = Vec::new();
        for (record, row) in self.live_coordinators()? {
            let settings = settings_row(record.id.as_str(), &record.projects, &loaded);
            out.push(
                micold_core::platform::client_api::messages::CoordinatorView {
                    id: record.id.to_string(),
                    name: record.name.clone(),
                    projects: record.projects.clone(),
                    choices: (&record.choices).into(),
                    auto_fix: record.auto_fix,
                    settings: Some(settings),
                    runtime: micold_core::platform::client_api::messages::CoordinatorRuntime::of(
                        &crate::coordination::coordinator_runtime::view(&record, row.as_ref()),
                    ),
                },
            );
        }
        Ok(out)
    }

    /// The records of [`Self::coordinator_views`], by name, each with its stored runtime.
    pub(super) fn live_coordinators(
        &self,
    ) -> Result<Vec<(CoordinatorRecord, Option<RuntimeRow>)>, TokenFailure> {
        let implicit = CoordinatorId::implicit();
        let mut out = Vec::new();
        for record in self.coordinators.list()? {
            if record.id == implicit {
                continue;
            }
            let row = self
                .coordinator_runtime
                .get(record.id.as_str())
                .map_err(|e| TokenFailure::Store(e.to_string()))?;
            // Its record stays for the units' foreign key; to a client it is gone.
            if row.as_ref().is_some_and(|r| r.state == PodState::Removed) {
                continue;
            }
            out.push((record, row));
        }
        out.sort_by(|(a, _), (b, _)| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        Ok(out)
    }

    /// Every id in `projects` is in the tenant's project registry (FR-005), else the whole request
    /// is refused `unknown_project` naming the ids not found.
    fn require_registered(&self, projects: &[String]) -> Result<(), TokenFailure> {
        let known: std::collections::BTreeSet<String> = self
            .projects()
            .rows
            .list()?
            .into_iter()
            .map(|row| row.identity)
            .collect();
        let unknown: Vec<String> = projects
            .iter()
            .filter(|p| !known.contains(*p))
            .cloned()
            .collect();
        if unknown.is_empty() {
            Ok(())
        } else {
            Err(TokenFailure::ProjectRefused {
                reason: "unknown_project",
                names: unknown,
            })
        }
    }
}

/// The audit detail of a new coordinator: its selection, and its choices when it has any (#2811).
fn created_detail(record: &CoordinatorRecord) -> String {
    if record.choices == CoordinatorChoices::default() {
        return change_detail(&record.projects, &[]);
    }
    let choices = choices_detail(&record.choices);
    let projects = change_detail(&record.projects, &[]);
    format!("choices={choices} {projects}")
}

/// The four values as an audit detail names them.
fn choices_detail(choices: &CoordinatorChoices) -> String {
    let wire = CoordinatorChoicesWire::from(choices);
    [
        ("model", wire.model),
        ("effort", wire.effort),
        ("worker_model", wire.worker_model),
        ("worker_effort", wire.worker_effort),
    ]
    .map(|(name, value)| format!("{name}:{}", value.as_deref().unwrap_or("default")))
    .join(",")
}

/// The audit detail of a selection change: `added=[…] removed=[…]`, each list cut to half of
/// [`MAX_DETAIL_BYTES`] so neither is lost (FR-007).
fn change_detail(added: &[String], removed: &[String]) -> String {
    const FRAME: &str = "added=[] removed=[]";
    let half = (MAX_DETAIL_BYTES - FRAME.len()) / 2;
    format!(
        "added=[{}] removed=[{}]",
        bounded_list(added, half),
        bounded_list(removed, half)
    )
}

/// `ids` space separated within `budget` bytes; a longer list keeps its leading ids and ends with
/// `… +N`, N the ids dropped. Cut on a char boundary.
fn bounded_list(ids: &[String], budget: usize) -> String {
    let full = ids.join(" ");
    if full.len() <= budget {
        return full;
    }
    // Room for ` … +N` with N up to 99999.
    let room = budget.saturating_sub(" … +99999".len());
    let mut kept = String::new();
    let mut shown = 0;
    for id in ids {
        let sep = usize::from(!kept.is_empty());
        if kept.len() + sep + id.len() > room {
            break;
        }
        if sep == 1 {
            kept.push(' ');
        }
        kept.push_str(id);
        shown += 1;
    }
    if shown == 0 {
        let mut end = room.min(ids[0].len());
        while !ids[0].is_char_boundary(end) {
            end -= 1;
        }
        kept.push_str(&ids[0][..end]);
        shown = 1;
    }
    format!("{kept} … +{}", ids.len() - shown)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use micold_core::access::audit::{AuditStore, NewAuditEntry};
    use micold_core::fleet::record::TenantId;

    use super::*;
    use crate::access::audit_log::AuditLog;
    use crate::access::audit_store::SqlAuditStore;
    use crate::platform::runtime::{Clock, Services};
    use crate::platform::store::StoreHandle;

    struct Wall;

    impl Clock for Wall {
        fn now(&self) -> std::time::Instant {
            std::time::Instant::now()
        }

        fn wall_secs(&self) -> u64 {
            1_700_000_000
        }
    }

    const A: &str = "remote:github.com/acme/a";
    const B: &str = "remote:github.com/acme/b";
    const C: &str = "remote:github.com/acme/c";

    /// The services with `registered` projects in the registry, and the audit trail they append
    /// to.
    fn coordinator_service(
        tmp: &Path,
        registered: &[&str],
    ) -> (Arc<StoreHandle>, Arc<Services>, SqlAuditStore) {
        use micold_core::platform::client_api::messages::ProjectPatch;
        let db = StoreHandle::open_sqlite(tmp).unwrap();
        let services = Services::open(Arc::clone(&db), tmp, Arc::new(Wall)).unwrap();
        for project in registered {
            services
                .update_project("t", project, &ProjectPatch::default())
                .unwrap();
        }
        let trail = SqlAuditStore::new(Arc::clone(&db), TenantId::default());
        (db, Arc::new(services), trail)
    }

    /// Coordination alone, for the rules that read no project and no token.
    fn coordination_alone(
        tmp: &Path,
    ) -> (Arc<StoreHandle>, Arc<CoordinationService>, SqlAuditStore) {
        let db = StoreHandle::open_sqlite(tmp).unwrap();
        let log = Arc::new(AuditLog::open(Arc::clone(&db), Arc::new(Wall)));
        let service = CoordinationService::open(Arc::clone(&db), log).unwrap();
        let trail = SqlAuditStore::new(Arc::clone(&db), TenantId::default());
        (db, Arc::new(service), trail)
    }

    fn actions(trail: &SqlAuditStore) -> Vec<(String, String, String)> {
        let mut entries = trail.recent(50, None).unwrap();
        entries.retain(|e| e.action.starts_with("coordinator."));
        entries.reverse();
        entries
            .into_iter()
            .map(|e| (e.action, e.target, e.detail))
            .collect()
    }

    fn exec(db: &StoreHandle, sql: &'static str) {
        db.run(async { sqlx::query(sql).execute(db.pool()).await.map(|_| ()) })
            .unwrap();
    }

    fn strings(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    /// #2451 (FR-005, FR-007): a creation stores the coordinator and appends one audit entry, an
    /// unknown project is refused with nothing stored and no entry.
    #[test]
    fn a_creation_is_audited_once_and_an_unknown_project_stores_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let (_db, services, trail) = coordinator_service(tmp.path(), &[A, B]);
        let service = &services.coordination;
        let row = service
            .create_coordinator("client:owner", "api", strings(&[B, A]), &Default::default())
            .unwrap();
        assert_eq!(
            (row.name.as_str(), row.projects.clone()),
            ("api", strings(&[A, B]))
        );
        assert_eq!(
            actions(&trail),
            vec![(
                COORDINATOR_CREATED.to_owned(),
                row.id.clone(),
                format!("added=[{A} {B}] removed=[]")
            )]
        );
        let refused = service.create_coordinator(
            "client:owner",
            "other",
            strings(&[A, "remote:github.com/acme/unknown"]),
            &Default::default(),
        );
        assert_eq!(
            refused.unwrap_err(),
            TokenFailure::ProjectRefused {
                reason: "unknown_project",
                names: strings(&["remote:github.com/acme/unknown"])
            }
        );
        assert_eq!(
            service.coordinators.list().unwrap().len(),
            1,
            "only api is stored"
        );
        assert_eq!(actions(&trail).len(), 1, "a refusal appends no entry");
    }

    #[test]
    fn a_refused_creation_maps_each_store_rule_to_its_reason() {
        let tmp = tempfile::tempdir().unwrap();
        let (_db, services, trail) = coordinator_service(tmp.path(), &[A]);
        let service = &services.coordination;
        service
            .create_coordinator("client:owner", "api", vec![], &Default::default())
            .unwrap();
        let reason = |name: &str, projects: Vec<String>| match service
            .create_coordinator("client:owner", name, projects, &Default::default())
            .unwrap_err()
        {
            TokenFailure::ProjectRefused { reason, .. } => reason,
            other => panic!("{other:?}"),
        };
        assert_eq!(reason("api", vec![]), "duplicate_name");
        assert_eq!(reason("implicit", vec![]), "reserved_name");
        assert_eq!(reason(" ", vec![]), "invalid_name");
        assert_eq!(reason("x", vec![String::new()]), "invalid_project");
        let many: Vec<String> = (0..257).map(|i| format!("p{i}")).collect();
        assert_eq!(reason("x", many), "too_many_projects");
        assert_eq!(actions(&trail).len(), 1);
    }

    /// #2451 (US3, SC-003): a changed selection appends one entry with the ids added and removed,
    /// an unchanged one none, an unknown coordinator or project refuses and changes nothing.
    #[test]
    fn a_changed_selection_is_audited_once_and_an_unchanged_one_not_at_all() {
        let tmp = tempfile::tempdir().unwrap();
        let (_db, services, trail) = coordinator_service(tmp.path(), &[A, B, C]);
        let service = &services.coordination;
        let made = service
            .create_coordinator("client:owner", "api", strings(&[A]), &Default::default())
            .unwrap();
        service
            .set_coordinator_projects(
                "client:operator",
                &made.id,
                strings(&[B, A]),
                Default::default(),
            )
            .unwrap()
            .unwrap();
        service
            .set_coordinator_projects(
                "client:operator",
                &made.id,
                strings(&[A, B]),
                Default::default(),
            )
            .unwrap()
            .unwrap();
        let swapped = service
            .set_coordinator_projects(
                "client:operator",
                &made.id,
                strings(&[C]),
                Default::default(),
            )
            .unwrap()
            .unwrap();
        assert_eq!(swapped.projects, strings(&[C]));
        let trail_rows = actions(&trail);
        assert_eq!(
            trail_rows[1..],
            [
                (
                    COORDINATOR_PROJECTS_SET.to_owned(),
                    made.id.clone(),
                    format!("added=[{B}] removed=[]")
                ),
                (
                    COORDINATOR_PROJECTS_SET.to_owned(),
                    made.id.clone(),
                    format!("added=[{C}] removed=[{A} {B}]")
                ),
            ]
        );
        assert_eq!(
            service
                .set_coordinator_projects("client:owner", "ghost", vec![], Default::default())
                .unwrap_err(),
            TokenFailure::UnknownCoordinator
        );
        assert!(matches!(
            service.set_coordinator_projects(
                "client:owner",
                &made.id,
                strings(&["remote:github.com/acme/zz"]),
                Default::default()
            ),
            Err(TokenFailure::ProjectRefused {
                reason: "unknown_project",
                ..
            })
        ));
        assert_eq!(
            service
                .coordinators
                .get(&CoordinatorId::new(made.id))
                .unwrap()
                .unwrap()
                .projects,
            [C]
        );
        assert_eq!(actions(&trail).len(), 3);
    }

    /// #2811 FR-005, FR-010: changed choices are stored and audited once; the same values and a
    /// refused value append nothing.
    #[test]
    fn changed_choices_are_stored_and_audited_once() {
        let tmp = tempfile::tempdir().unwrap();
        let (_db, services, trail) = coordinator_service(tmp.path(), &[A]);
        let service = &services.coordination;
        let made = service
            .create_coordinator("client:owner", "api", strings(&[A]), &Default::default())
            .unwrap();
        let wire = micold_core::platform::client_api::messages::CoordinatorChoicesWire {
            model: Some("opus".to_owned()),
            worker_effort: Some("low".to_owned()),
            ..Default::default()
        };
        let set = |wire| service.set_coordinator_choices("client:owner", &made.id, wire);
        assert_eq!(set(&wire).unwrap().choices, wire);
        assert_eq!(actions(&trail).len(), 2);
        assert_eq!(set(&wire).unwrap().choices, wire);
        let mut refused = wire.clone();
        refused.effort = Some("most".to_owned());
        assert!(set(&refused).is_err());
        assert_eq!(actions(&trail).len(), 2);
        assert_eq!(service.coordinator_views().unwrap()[0].choices, wire);
    }

    /// #2992 FR-005, FR-009: a coordinator's choice for its workers wins over Settings' default, and
    /// what cannot be read counts as "Default".
    #[test]
    fn default_models_of_a_new_worker_follow_its_coordinator_then_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let (db, services, _trail) = coordinator_service(tmp.path(), &[A]);
        let service = &services.coordination;
        let wire = micold_core::platform::client_api::messages::CoordinatorChoicesWire {
            worker_model: Some("opus".to_owned()),
            ..Default::default()
        };
        let make = |name: &str, choices| {
            let made = service.create_coordinator("client:owner", name, strings(&[A]), choices);
            made.unwrap().id
        };
        let (own, none) = (make("own", &wire), make("none", &Default::default()));
        let of = |id: &str| service.worker_model(id).cli_value().to_owned();
        assert_eq!([of(&own), of(&none)], ["opus", "default"]);
        let role = micold_core::platform::client_api::messages::DefaultModelRole::Worker;
        service
            .set_default_model("client:owner", role, "haiku")
            .unwrap();
        assert_eq!(
            [of(&own), of(&none), of("gone")],
            ["opus", "haiku", "haiku"]
        );
        exec(&db, "ALTER TABLE coordinators RENAME TO coordinators_gone");
        assert_eq!(of(&own), "haiku");
        exec(
            &db,
            "ALTER TABLE default_models RENAME TO default_models_gone",
        );
        assert_eq!(of(&own), "default");
    }

    /// FR-007: a failed audit append does not fail the request; a failing store gives the
    /// store-failure variant and appends no entry.
    #[test]
    fn a_failed_audit_append_keeps_the_request_and_a_failing_store_audits_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let (db, services, trail) = coordinator_service(tmp.path(), &[A]);
        let service = &services.coordination;
        exec(&db, "ALTER TABLE audit_log RENAME TO audit_log_gone");
        let made = service
            .create_coordinator("client:owner", "api", strings(&[A]), &Default::default())
            .expect("the audit failure does not fail the request");
        assert_eq!(service.coordinators.list().unwrap().len(), 1);
        exec(&db, "ALTER TABLE audit_log_gone RENAME TO audit_log");
        exec(
            &db,
            "ALTER TABLE coordinator_projects RENAME TO coordinator_projects_gone",
        );
        let failed =
            service.set_coordinator_projects("client:owner", &made.id, vec![], Default::default());
        assert!(matches!(failed, Err(TokenFailure::Store(_))), "{failed:?}");
        let created =
            service.create_coordinator("client:owner", "two", strings(&[A]), &Default::default());
        assert!(
            matches!(created, Err(TokenFailure::Store(_))),
            "{created:?}"
        );
        assert!(actions(&trail).is_empty(), "{:?}", actions(&trail));
    }

    /// FR-007: 256 long ids in one change keep `added` and `removed` within the 2048-byte detail,
    /// each with a `… +N` tail, cut on a char boundary.
    #[test]
    fn the_audit_detail_of_a_large_change_stays_within_its_budget() {
        let long = |prefix: &str, n: usize| -> Vec<String> {
            (0..n)
                .map(|i| format!("{prefix}{i:03}-é{}", "x".repeat(60)))
                .collect()
        };
        let (added, removed) = (long("a", 256), long("r", 256));
        let detail = change_detail(&added, &removed);
        assert!(
            detail.len() <= micold_core::access::audit::MAX_DETAIL_BYTES,
            "{}",
            detail.len()
        );
        let (first, second) = detail.split_once("] removed=[").unwrap();
        assert!(first.starts_with("added=[a000-é"), "{first}");
        assert!(
            first.contains(" … +") && second.contains(" … +"),
            "{detail}"
        );
        NewAuditEntry::new(0, "client:owner", COORDINATOR_PROJECTS_SET, "c", &detail).unwrap();
        let few = change_detail(&strings(&["x", "y"]), &[]);
        assert_eq!(few, "added=[x y] removed=[]");
        // One id longer than the budget is cut on a char boundary.
        let huge = vec!["é".repeat(2000)];
        let cut = bounded_list(&huge, 1000);
        assert!(cut.len() <= 1000 && cut.ends_with(" … +0"), "{}", cut.len());
    }

    /// #2992 FR-003, FR-011 (SC-006): a changed default is audited once with both values, an
    /// unchanged one is not; a name the pickers do not offer is refused and nothing is stored.
    #[test]
    fn default_models_are_audited_once_per_change_and_only_offered_names_are_stored() {
        use micold_core::platform::client_api::messages::DefaultModelRole::{Coordinator, Worker};
        let tmp = tempfile::tempdir().unwrap();
        let (_db, service, trail) = coordination_alone(tmp.path());
        let audited = || {
            let mut entries = trail.recent(50, None).unwrap();
            entries.retain(|e| e.action == DEFAULT_MODEL_SET);
            entries.reverse();
            let kept = entries.into_iter().map(|e| (e.actor, e.target, e.detail));
            kept.collect::<Vec<_>>()
        };
        let set = |role, model: &str| service.set_default_model("client:owner", role, model);
        for name in MODEL_SHORTCUTS {
            let stored = set(Coordinator, name).unwrap();
            assert_eq!(stored.coordinator.as_deref(), Some(name));
        }
        let last = *MODEL_SHORTCUTS.last().unwrap();
        assert_eq!(audited().len(), MODEL_SHORTCUTS.len());
        assert_eq!(set(Coordinator, last).unwrap().worker, None);
        assert_eq!(audited().len(), MODEL_SHORTCUTS.len(), "unchanged");
        for bad in ["gpt-5", "", "a b", "Opus", "DEFAULT"] {
            let refused = set(Worker, bad);
            assert!(
                matches!(&refused, Err(TokenFailure::ProjectRefused { reason, .. }) if *reason == "invalid_choice"),
                "{bad}: {refused:?}"
            );
        }
        assert_eq!(
            service.default_models().unwrap().worker,
            ModelChoice::Default
        );
        set(Coordinator, "default").unwrap();
        let entries = audited();
        assert_eq!(entries.len(), MODEL_SHORTCUTS.len() + 1);
        let want = (
            "client:owner".to_owned(),
            "coordinator".to_owned(),
            format!("before={last} after=default"),
        );
        assert_eq!(entries.last(), Some(&want));
    }

    /// #2992 FR-012: only a changed value wakes the feed; a store that does not take it is a store
    /// failure, audited nowhere.
    #[test]
    fn default_models_wake_the_feed_only_when_changed_and_a_failing_store_audits_nothing() {
        use futures_util::FutureExt as _;
        use micold_core::platform::client_api::messages::DefaultModelRole::Worker;
        let tmp = tempfile::tempdir().unwrap();
        let (db, service, trail) = coordination_alone(tmp.path());
        let woken = |model: &str| {
            let changes = service.coordinator_runtime.changes();
            let mut waiting = std::pin::pin!(changes.notified());
            waiting.as_mut().enable();
            let _ = service.set_default_model("client:owner", Worker, model);
            waiting.now_or_never().is_some()
        };
        assert!(woken("haiku"));
        assert!(!woken("haiku"));
        assert!(!woken("gpt-5"));
        exec(
            &db,
            "ALTER TABLE default_models RENAME TO default_models_gone",
        );
        assert!(!woken("opus"));
        let failed = service.set_default_model("client:owner", Worker, "opus");
        assert!(matches!(failed, Err(TokenFailure::Store(_))), "{failed:?}");
        let entries = trail.recent(50, None).unwrap();
        let ours = entries.iter().filter(|e| e.action == DEFAULT_MODEL_SET);
        assert_eq!(ours.count(), 1);
    }
}
