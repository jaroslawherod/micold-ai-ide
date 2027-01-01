//! What the coordination domain owns: coordinators, their units, queue, messages, pull request
//! monitors and workers, over the orchestrator's one database.

use std::sync::Arc;

use micold_core::fleet::record::TenantId;

use crate::access::audit_log::AuditLog;
use crate::coordination::task_book_store::SqlTaskBookStore;
use crate::platform::store::StoreHandle;
use crate::trackers::tokens::{TokenFailure, TokenService};
use crate::workspaces::service::ProjectService;

/// The coordination of one orchestrator. It reads projects and token values through the services
/// that own them, which [`Self::read_from`] hands it.
pub struct CoordinationService {
    /// The services of the other domains it reads; set once, at wiring.
    others: std::sync::OnceLock<(Arc<ProjectService>, Arc<TokenService>)>,
    /// The task book and each daemon's last boot id (#2309, migration 0013).
    pub(crate) task_book: Arc<SqlTaskBookStore>,
    /// The units of started structured sessions (#2450, migration 0017).
    pub(crate) units: Arc<crate::coordination::units_store::SqlUnitStore>,
    /// The coordinators and their project selections (#2451, migration 0018).
    pub(crate) coordinators: Arc<crate::coordination::coordinators_store::SqlCoordinatorStore>,
    /// The default models of Settings (#2992, migration 0039).
    pub(crate) default_models: crate::coordination::default_models_store::SqlDefaultModelsStore,
    /// The projects' implementation rules (#3160, migration 0052).
    pub(crate) rules: crate::coordination::rules_store::SqlRulesStore,
    /// The coordinators' runtime and state areas (#2460, migration 0019).
    pub(crate) coordinator_runtime:
        crate::coordination::coordinator_runtime_store::SqlCoordinatorRuntimeStore,
    /// The coordinators' messages (#2778 M3, migration 0023).
    pub(crate) messages: Arc<crate::coordination::messages_store::SqlMessageStore>,
    /// The rows of workers' pods (#2915, migration 0032).
    pub(crate) worker_pods: crate::coordination::worker_pods_store::SqlWorkerPodStore,
    /// What they failed of and used (#2996, migration 0040).
    pub(crate) worker_evidence: crate::coordination::worker_evidence_store::SqlWorkerEvidenceStore,
    /// What coordinators propose to change of their workers (#2996, migration 0040).
    pub(crate) worker_proposals:
        crate::coordination::worker_proposals_store::SqlWorkerProposalStore,
    /// What users confirmed of it, and the writes to the cluster under way (#2996).
    pub(crate) worker_changes: crate::coordination::worker_settings_store::SqlWorkerSettingsStore,
    /// What the cluster last said of the settings of each project's workers (#2996).
    pub(crate) settings_seen: crate::coordination::worker_settings::SeenSettings,
    /// What makes them, where the backend does.
    pub(super) worker_service:
        std::sync::OnceLock<Arc<crate::coordination::worker_pods::WorkerPods>>,
    /// Where a start reads the project on GitHub, when that is not the one of the environment.
    github_api: std::sync::OnceLock<String>,
    /// The trees and files of flows that starts have read (#3228).
    pub(crate) flow_objects: crate::coordination::flow_source::KeptObjects,
    /// The turns of the readings of projects' flows for their settings (#3061).
    pub(crate) flow_readings: Arc<tokio::sync::Semaphore>,
    /// The coordinators' task queues (#2778 M5, migration 0024).
    pub(crate) queue: Arc<crate::coordination::queue_store::SqlQueueStore>,
    /// The coordinators' starts in flight, which auto-start does not overtake (#3273).
    pub(crate) coordinator_starts:
        Arc<crate::coordination::operations::start_task::CoordinatorStarts>,
    /// The flow each task got at its start (#3060, migration 0047).
    pub(crate) flows: crate::coordination::task_flows_store::SqlTaskFlowsStore,
    /// Which steps of those flows ran (#3061, migration 0053).
    pub(crate) steps: crate::coordination::task_steps_store::SqlTaskStepsStore,
    /// The hand-off of each finished task (#3060, migration 0047).
    pub(crate) hand_offs: crate::coordination::hand_offs_store::SqlHandOffsStore,
    /// What a board change still has to tell (#2814).
    pub(crate) outbox: crate::coordination::outbox::Outbox,
    /// The sessions of `running` units found lost, as the exit watch last saw it (#2823).
    pub(crate) lost: std::sync::Mutex<std::collections::BTreeSet<String>>,
    /// The daemons as the exit watch last saw them (#2904); none before its first look.
    pub(crate) daemon_looks:
        std::sync::Mutex<Option<crate::coordination::board_store::DaemonLooks>>,
    /// Held by the run that posts plans (#2814): one at a time in this process.
    pub(crate) posting: std::sync::Mutex<()>,
    /// Held by the run of the merge gate (#2814 M3): one at a time.
    pub(crate) merging: std::sync::Mutex<()>,
    /// What the last look at the workers' sessions saw (#2814 FR-030).
    pub(crate) looks: crate::coordination::board_sessions::Looks,
    /// What the last look at the hand-offs saw (#3060).
    pub(crate) hand_off_looks: crate::coordination::hand_offs::HandOffLooks,
    /// What the last look at the coordinators' sessions saw (#2995 FR-038).
    pub(crate) wakes: crate::coordination::coordinator_wakes::Wakes,
    /// What the looks at the unread go-on events remember (#2903).
    pub(crate) go_ons: crate::coordination::go_on::GoOns,
    /// The PR monitors (#2778 M6, migration 0025).
    pub(crate) prs: Arc<crate::coordination::pr_monitors_store::SqlPrStore>,
    /// The offers of room that still count (#3230, migration 0054).
    pub(crate) offers: crate::coordination::capacity_offers_store::SqlOfferStore,
    /// CI on the default branches of the coordinators' repositories (#2905, migration 0052).
    pub(crate) main_ci: crate::coordination::main_ci_store::SqlMainCiStore,
    /// The approvals and unanswered drafts of the coordinators' issue writes (#2816, migration 0030).
    pub(crate) issue_writes: crate::trackers::issue_writes_store::SqlIssueWriteStore,
    /// Wakes the PR poller: a monitor was registered (#2778 M6).
    pub(crate) prs_wake: Arc<tokio::sync::Notify>,
    /// What a created coordinator starts (#2460 M2, research R1); none without provisioning.
    pub(super) coordinator_hooks:
        std::sync::OnceLock<Arc<dyn crate::coordination::coordinator_hooks::CoordinatorHooks>>,
    log: Arc<AuditLog>,
    /// The store the start flow's reservations live in (#2778, migration 0022).
    pub(crate) reservations_db: Arc<StoreHandle>,
}

impl CoordinationService {
    /// The coordination over `db`. A restart releases every placement reservation (#2778,
    /// data-model.md).
    pub(crate) fn open(db: Arc<StoreHandle>, log: Arc<AuditLog>) -> Result<Self, TokenFailure> {
        let tenant = TenantId::default();
        let reservations = crate::coordination::reservations_store::SqlReservationStore::new(
            Arc::clone(&db),
            tenant.clone(),
        );
        match reservations.clear_all() {
            Ok(0) => {}
            Ok(gone) => tracing::info!(gone, "placement reservations released at start"),
            Err(error) => tracing::warn!(error = %error, "placement reservations not released"),
        }
        Ok(Self {
            others: std::sync::OnceLock::new(),
            task_book: Arc::new(SqlTaskBookStore::new(Arc::clone(&db), tenant.clone())),
            units: Arc::new(crate::coordination::units_store::SqlUnitStore::new(
                Arc::clone(&db),
                tenant.clone(),
            )),
            coordinators: Arc::new(
                crate::coordination::coordinators_store::SqlCoordinatorStore::new(
                    Arc::clone(&db),
                    tenant.clone(),
                ),
            ),
            default_models: crate::coordination::default_models_store::SqlDefaultModelsStore::new(
                Arc::clone(&db),
                tenant.clone(),
            ),
            rules: crate::coordination::rules_store::SqlRulesStore::new(
                Arc::clone(&db),
                tenant.clone(),
            ),
            coordinator_runtime:
                crate::coordination::coordinator_runtime_store::SqlCoordinatorRuntimeStore::new(
                    Arc::clone(&db),
                    tenant.clone(),
                ),
            messages: Arc::new(crate::coordination::messages_store::SqlMessageStore::new(
                Arc::clone(&db),
                tenant.clone(),
            )),
            worker_pods: crate::coordination::worker_pods_store::SqlWorkerPodStore::new(
                Arc::clone(&db),
                tenant.clone(),
            ),
            worker_evidence:
                crate::coordination::worker_evidence_store::SqlWorkerEvidenceStore::new(
                    Arc::clone(&db),
                    tenant.clone(),
                ),
            worker_proposals:
                crate::coordination::worker_proposals_store::SqlWorkerProposalStore::new(
                    Arc::clone(&db),
                    tenant.clone(),
                ),
            worker_changes: crate::coordination::worker_settings_store::SqlWorkerSettingsStore::new(
                Arc::clone(&db),
                tenant.clone(),
            ),
            settings_seen: Default::default(),
            worker_service: std::sync::OnceLock::new(),
            github_api: std::sync::OnceLock::new(),
            flow_objects: Default::default(),
            flow_readings: Arc::new(tokio::sync::Semaphore::new(
                crate::coordination::operations::read_project_flow::AT_ONCE,
            )),
            queue: Arc::new(crate::coordination::queue_store::SqlQueueStore::new(
                Arc::clone(&db),
                tenant.clone(),
            )),
            coordinator_starts: Default::default(),
            flows: crate::coordination::task_flows_store::SqlTaskFlowsStore::new(
                Arc::clone(&db),
                tenant.clone(),
            ),
            steps: crate::coordination::task_steps_store::SqlTaskStepsStore::new(
                Arc::clone(&db),
                tenant.clone(),
            ),
            hand_offs: crate::coordination::hand_offs_store::SqlHandOffsStore::new(
                Arc::clone(&db),
                tenant.clone(),
            ),
            outbox: Default::default(),
            lost: Default::default(),
            daemon_looks: Default::default(),
            posting: Default::default(),
            merging: Default::default(),
            looks: Default::default(),
            hand_off_looks: Default::default(),
            wakes: Default::default(),
            go_ons: Default::default(),
            prs: Arc::new(crate::coordination::pr_monitors_store::SqlPrStore::new(
                Arc::clone(&db),
                tenant.clone(),
            )),
            offers: crate::coordination::capacity_offers_store::SqlOfferStore::new(
                Arc::clone(&db),
                tenant.clone(),
            ),
            main_ci: crate::coordination::main_ci_store::SqlMainCiStore::new(
                Arc::clone(&db),
                tenant.clone(),
            ),
            issue_writes: crate::trackers::issue_writes_store::SqlIssueWriteStore::new(
                Arc::clone(&db),
                tenant,
            ),
            prs_wake: Arc::new(tokio::sync::Notify::new()),
            coordinator_hooks: std::sync::OnceLock::new(),
            log,
            reservations_db: db,
        })
    }

    /// Hand it the services of the other domains it reads; set once, at wiring.
    pub(crate) fn read_from(&self, projects: Arc<ProjectService>, tokens: Arc<TokenService>) {
        let _ = self.others.set((projects, tokens));
    }

    /// Read GitHub at `base`; set once, at wiring.
    pub(crate) fn read_github_at(&self, base: String) {
        let _ = self.github_api.set(base);
    }

    /// Where the coordination reads GitHub.
    pub(crate) fn github_api(&self) -> String {
        let of_environment = micold_daemon::trackers::github_http::base_url;
        self.github_api
            .get()
            .cloned()
            .unwrap_or_else(of_environment)
    }

    /// The registry of the projects the coordinators work on.
    pub(crate) fn projects(&self) -> &Arc<ProjectService> {
        &self.others().0
    }

    /// The GitHub tokens, whose values are masked out of what workers leave behind.
    pub(crate) fn tokens(&self) -> &Arc<TokenService> {
        &self.others().1
    }

    fn others(&self) -> &(Arc<ProjectService>, Arc<TokenService>) {
        // Only a test opens it unwired, to run a rule of coordination's own data.
        self.others.get().expect("`read_from` ran at wiring")
    }

    /// The service clock's wall time, unix seconds.
    pub(crate) fn now(&self) -> i64 {
        self.log.now()
    }

    /// Append one audit row ([`AuditLog::record`]).
    pub(crate) fn audit(&self, actor: &str, action: &str, target: &str, detail: &str) {
        self.log.record(actor, action, target, detail);
    }
}

/// Coordination alone over a new SQLite store in `dir`, its clock at Unix second 1000, for the
/// rules of its own data. An operation that reads projects or tokens panics on it.
#[cfg(test)]
pub(crate) fn alone(dir: &std::path::Path) -> Arc<CoordinationService> {
    struct Fixed;

    impl crate::platform::runtime::Clock for Fixed {
        fn now(&self) -> std::time::Instant {
            std::time::Instant::now()
        }

        fn wall_secs(&self) -> u64 {
            1_000
        }
    }

    let db = StoreHandle::open_sqlite(dir).unwrap();
    let log = Arc::new(AuditLog::open(Arc::clone(&db), Arc::new(Fixed)));
    Arc::new(CoordinationService::open(db, log).unwrap())
}
