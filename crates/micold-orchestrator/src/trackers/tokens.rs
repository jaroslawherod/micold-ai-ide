//! The orchestrator's GitHub token store (#2126, FR-001 to FR-004, FR-016, research D1, D2):
//! rows in the SQL store, values in owner-only files, one `token.*` audit row per change. A value
//! goes in through [`TokenService::add`] and [`TokenService::replace`] and never comes back out of
//! this module: no reply, log line or error text carries it.
//!
//! Every method blocks on the store: call it from `spawn_blocking`.

use std::fmt;
use std::path::Path;
use std::sync::Arc;

use micold_core::access::audit::{AuditStore, NewAuditEntry, MAX_DETAIL_BYTES};
use micold_core::access::scoped_credential::SecretToken;
use micold_core::coordination::coordinator::{
    validate_set, CoordinatorChoices, CoordinatorError, CoordinatorRecord, DefaultModels,
    NewCoordinator, SessionPicks,
};
use micold_core::coordination::coordinator_pod::PodState;
use micold_core::coordination::unit::CoordinatorId;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::{CoordinatorStore, StoreError};
use micold_core::platform::client_api::messages::{
    CoordinatorChoicesWire, CoordinatorRow, DefaultModelRole, DefaultModelsWire, ErrorCode,
    GithubTokenRow, ServerMessage,
};
use micold_core::platform::protocol::messages::SecretText;
use micold_core::sessions::structured::model::{ModelChoice, MODEL_SHORTCUTS};
use micold_core::trackers::github_token_store::{
    self, parse_value, TokenId, TokenName, TokenOwner, TokenRefusal, ValueFiles,
};
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_core::workspaces::project_registry::{
    choose_project_token, ProjectTokenChoice, TokenCandidate,
};

use crate::access::audit_store::SqlAuditStore;
use crate::access::handovers_store::SqlHandoverStore;
use crate::coordination::task_book_store::SqlTaskBookStore;
use crate::fleet::daemon_migrations_store::SqlMigrationStore;
use crate::platform::runtime::Clock;
use crate::platform::store::StoreHandle;
use crate::sessions::env_notices_store::SqlEnvNoticeStore;
use crate::trackers::tokens_store::{Removal, SqlTokenStore, TokenRow};
use crate::workspaces::projects_store::{RowChange, RowUpdate, SqlProjectStore};
use crate::workspaces::setup_store::SqlSetupStore;

/// Audit actions (contracts/client-api.md *Audit*).
pub const ADDED: &str = "token.added";
/// See [`ADDED`].
pub const REPLACED: &str = "token.replaced";
/// See [`ADDED`].
pub const REMOVED: &str = "token.removed";
/// See [`ADDED`].
pub const MAPPED: &str = "token.mapped";

/// Audit actions of the coordinator requests (#2451, FR-007).
pub const COORDINATOR_CREATED: &str = "coordinator.created";
/// See [`COORDINATOR_CREATED`].
pub const COORDINATOR_PROJECTS_SET: &str = "coordinator.projects_set";
/// See [`COORDINATOR_CREATED`].
pub const COORDINATOR_CHOICES_SET: &str = "coordinator.choices_set";
/// The audit action of a changed default model of Settings (#2992 FR-011); its target is the role.
pub const DEFAULT_MODEL_SET: &str = "default_model.set";

/// Why a token request was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenFailure {
    /// The input is not valid.
    Refused(TokenRefusal),
    /// A token of this name exists.
    Duplicate,
    /// No such token.
    UnknownToken,
    /// Not a project identity.
    UnknownProject,
    /// A registry field is not valid; the text says which.
    Invalid(&'static str),
    /// The token is mapped to these projects and the removal was not confirmed.
    ConfirmRequired(Vec<String>),
    /// The store or the value directory failed; the text names no value.
    Store(String),
    /// An environment allowlist name is malformed or reserved (#2175, FR-045).
    EnvName(micold_core::sessions::session_env::NameRefusal),
    /// An upstream credential's input is not valid (#2175 M16).
    Upstream(micold_core::access::upstream_credentials::UpstreamRefusal),
    /// An upstream credential of this name exists.
    UpstreamNameTaken,
    /// No such upstream credential.
    UnknownUpstream,
    /// A project's default prompt is refused (#2277, FR-016, FR-018); nothing was stored.
    Prompt(micold_core::sessions::prompt_template::ProjectPromptRefusal),
    /// A limit or rule of a project's board is out of its range (#2814, FR-012); nothing was
    /// stored.
    Kanban(micold_core::coordination::kanban::InvalidKanban),
    /// No such coordinator (#2451).
    UnknownCoordinator,
    /// A project request refused for `reason` (#2277: `unknown_project`, `still_placed`,
    /// `credentials_changed`); `names` are the credentials it concerns, never a value.
    ProjectRefused {
        /// The refusal's reason code.
        reason: &'static str,
        /// The credential names it carries.
        names: Vec<String>,
    },
}

impl fmt::Display for TokenFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => refusal.fmt(f),
            Self::Duplicate => f.write_str("a GitHub token of this name exists"),
            Self::UnknownToken => f.write_str("no such GitHub token"),
            Self::UnknownProject => f.write_str("not a project identity"),
            Self::UnknownCoordinator => f.write_str("no such coordinator"),
            Self::Invalid(what) => f.write_str(what),
            Self::ConfirmRequired(_) => f.write_str("projects use this token; confirm first"),
            Self::Store(reason) => write!(f, "the token store failed: {reason}"),
            Self::EnvName(refusal) => refusal.fmt(f),
            Self::Upstream(refusal) => refusal.fmt(f),
            Self::UpstreamNameTaken => f.write_str("an upstream credential of this name exists"),
            Self::UnknownUpstream => f.write_str("no such upstream credential"),
            Self::Prompt(refusal) => refusal.fmt(f),
            Self::Kanban(refusal) => refusal.fmt(f),
            Self::ProjectRefused { reason, names } if names.is_empty() => f.write_str(reason),
            Self::ProjectRefused { reason, names } => write!(f, "{reason}: {}", names.join(" ")),
        }
    }
}

impl TokenFailure {
    /// The typed error answering request `id`.
    pub fn to_message(&self, id: u64) -> ServerMessage {
        if let Self::ProjectRefused { reason, .. } = self {
            return ServerMessage::refused(id, *reason, self.to_string());
        }
        if let Self::Prompt(refusal) = self {
            return ServerMessage::refused(id, refusal.reason(), self.to_string());
        }
        if let Self::Kanban(_) = self {
            return ServerMessage::refused(id, "invalid_kanban", self.to_string());
        }
        let code = match self {
            Self::Refused(TokenRefusal::InvalidName) => ErrorCode::InvalidName,
            Self::Refused(TokenRefusal::InvalidOwner) => ErrorCode::InvalidOwner,
            Self::Refused(TokenRefusal::InvalidToken) => ErrorCode::InvalidToken,
            Self::Duplicate => ErrorCode::DuplicateName,
            Self::UnknownToken
            | Self::UnknownProject
            | Self::UnknownUpstream
            | Self::UnknownCoordinator => ErrorCode::NotFound,
            Self::Upstream(refusal) => {
                use micold_core::access::upstream_credentials::UpstreamRefusal as R;
                match refusal {
                    R::InvalidName => ErrorCode::InvalidUpstreamName,
                    R::InvalidUrl => ErrorCode::InvalidUpstreamUrl,
                    R::InvalidAuth => ErrorCode::InvalidUpstreamAuth,
                    R::InvalidValue => ErrorCode::InvalidUpstreamValue,
                }
            }
            Self::UpstreamNameTaken => ErrorCode::UpstreamNameTaken,
            Self::ConfirmRequired(_)
            | Self::Invalid(_)
            | Self::Prompt(_)
            | Self::Kanban(_)
            | Self::ProjectRefused { .. } => ErrorCode::Refused,
            Self::Store(_) => ErrorCode::Internal,
            Self::EnvName(refusal) => match refusal {
                micold_core::sessions::session_env::NameRefusal::Reserved(_) => {
                    ErrorCode::EnvReserved
                }
                micold_core::sessions::session_env::NameRefusal::Invalid(_) => {
                    ErrorCode::EnvNameInvalid
                }
            },
        };
        ServerMessage::error(Some(id), code, self.to_string())
    }
}

impl From<StoreError> for TokenFailure {
    fn from(error: StoreError) -> Self {
        Self::Store(error.to_string())
    }
}

impl From<CoordinatorError> for TokenFailure {
    fn from(error: CoordinatorError) -> Self {
        let refused = |reason| Self::ProjectRefused {
            reason,
            names: Vec::new(),
        };
        match error {
            CoordinatorError::Invalid(reason) => refused(reason),
            CoordinatorError::ReservedName => refused("reserved_name"),
            CoordinatorError::InvalidChoice(field) => Self::ProjectRefused {
                reason: "invalid_choice",
                names: vec![field.to_owned()],
            },
            CoordinatorError::DuplicateName => refused("duplicate_name"),
            CoordinatorError::NotFound => Self::UnknownCoordinator,
            CoordinatorError::Store(error) => Self::Store(error.to_string()),
        }
    }
}

pub(crate) fn io_failure(error: &std::io::Error) -> TokenFailure {
    TokenFailure::Store(format!("the token directory: {}", error.kind()))
}

/// The token a project reads GitHub with, as [`TokenService::choose`] finds it.
pub enum ChosenToken {
    /// Token `name`, whose value is `value`.
    Token {
        /// Its name, for refusals and logs.
        name: String,
        /// Its value; never logged.
        value: SecretToken,
    },
    /// The chosen token `name` has no saved value.
    Unsaved {
        /// Its name.
        name: String,
    },
    /// Two or more tokens declare the repository's owner and none is mapped: their names.
    Ambiguous(Vec<String>),
    /// No mapping and no owner match.
    None,
}

/// The token store of one orchestrator.
pub struct TokenService {
    pub(crate) rows: SqlTokenStore,
    pub(crate) projects: SqlProjectStore,
    /// Each project's setup command (#2061 M6a2b T219), on the same store.
    pub(crate) setups: SqlSetupStore,
    /// Each daemon's migration into the registry (#2126 M6, migration 0008).
    pub(crate) migrations: SqlMigrationStore,
    /// One import at a time: two daemons on one repository read and extend the same placements.
    pub(crate) importing: std::sync::Mutex<()>,
    /// Each daemon's pending upgrade notice (#2175, FR-046), on the same store.
    pub(crate) env_notices: SqlEnvNoticeStore,
    /// The task book and each daemon's last boot id (#2309, migration 0013), on the same store.
    pub(crate) task_book: Arc<SqlTaskBookStore>,
    /// The handover notes of running tasks (#2309, migration 0014), on the same store.
    pub(crate) handover_notes: Arc<SqlHandoverStore>,
    /// The units of started structured sessions (#2450, migration 0017), on the same store.
    pub(crate) units: Arc<crate::coordination::units_store::SqlUnitStore>,
    /// The coordinators and their project selections (#2451, migration 0018), on the same store.
    pub(crate) coordinators: Arc<crate::coordination::coordinators_store::SqlCoordinatorStore>,
    /// The default models of Settings (#2992, migration 0039), on the same store.
    pub(crate) default_models: crate::coordination::default_models_store::SqlDefaultModelsStore,
    /// The coordinators' runtime and state areas (#2460, migration 0019), on the same store.
    pub(crate) coordinator_runtime:
        crate::coordination::coordinator_runtime_store::SqlCoordinatorRuntimeStore,
    /// The coordinators' messages (#2778 M3, migration 0023), on the same store.
    pub(crate) messages: Arc<crate::coordination::messages_store::SqlMessageStore>,
    /// The rows of workers' pods (#2915, migration 0032), on the same store.
    pub(crate) worker_pods: crate::coordination::worker_pods_store::SqlWorkerPodStore,
    /// What they failed of and used (#2996, migration 0040), on the same store.
    pub(crate) worker_evidence: crate::coordination::worker_evidence_store::SqlWorkerEvidenceStore,
    /// What coordinators propose to change of their workers (#2996, migration 0040).
    pub(crate) worker_proposals:
        crate::coordination::worker_proposals_store::SqlWorkerProposalStore,
    /// What users confirmed of it, and the writes to the cluster under way (#2996).
    pub(crate) worker_changes: crate::coordination::worker_settings_store::SqlWorkerSettingsStore,
    /// What the cluster last said of the settings of each project's workers (#2996).
    pub(crate) settings_seen: crate::coordination::worker_settings::SeenSettings,
    /// What makes them, where the backend does.
    worker_service: std::sync::OnceLock<Arc<crate::coordination::worker_pods::WorkerPods>>,
    /// The coordinators' task queues (#2778 M5, migration 0024), on the same store.
    pub(crate) queue: Arc<crate::coordination::queue_store::SqlQueueStore>,
    /// What a board change still has to tell (#2814).
    pub(crate) outbox: crate::coordination::outbox::Outbox,
    /// The sessions of `running` units found lost, as the exit watch last saw it (#2823).
    pub(crate) lost: std::sync::Mutex<std::collections::BTreeSet<String>>,
    /// Held by the run that posts plans (#2814): one at a time in this process.
    pub(crate) posting: std::sync::Mutex<()>,
    /// Held by the run of the merge gate (#2814 M3): one at a time.
    pub(crate) merging: std::sync::Mutex<()>,
    /// What the last look at the workers' sessions saw (#2814 FR-030).
    pub(crate) looks: crate::coordination::board_sessions::Looks,
    /// What the last look at the coordinators' sessions saw (#2995 FR-038).
    pub(crate) wakes: crate::coordination::coordinator_wakes::Wakes,
    /// The PR monitors (#2778 M6, migration 0025), on the same store.
    pub(crate) prs: Arc<crate::coordination::pr_monitors_store::SqlPrStore>,
    /// The approvals and unanswered drafts of the coordinators' issue writes (#2816, migration 0030).
    pub(crate) issue_writes: crate::trackers::issue_writes_store::SqlIssueWriteStore,
    /// Wakes the PR poller: a monitor was registered (#2778 M6).
    pub(crate) prs_wake: Arc<tokio::sync::Notify>,
    pub(crate) files: ValueFiles,
    /// The upstream credentials of the MCP relay (#2175 M16), on the same store.
    pub upstreams: crate::access::upstreams::UpstreamService,
    /// Each project's Jira API token (#2341, research R2), under `<data_dir>/jira-tokens`.
    pub(crate) jira_tokens: super::jira_tokens::JiraTokenStore,
    /// What a created coordinator starts (#2460 M2, research R1); none without provisioning.
    coordinator_hooks:
        std::sync::OnceLock<Arc<dyn crate::coordination::coordinator_hooks::CoordinatorHooks>>,
    audit: SqlAuditStore,
    /// The store the start flow's reservations live in (#2778, migration 0022).
    pub(crate) reservations_db: Arc<StoreHandle>,
    clock: Arc<dyn Clock>,
}

impl TokenService {
    /// The store over `db`, with values under `<data_dir>/github-tokens`. A value file whose row
    /// is gone is deleted (data-model.md); a row whose file is gone is listed not saved.
    pub fn open(
        db: Arc<StoreHandle>,
        data_dir: &Path,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, TokenFailure> {
        let tenant = TenantId::default();
        let service = Self {
            rows: SqlTokenStore::new(Arc::clone(&db), tenant.clone()),
            projects: SqlProjectStore::new(Arc::clone(&db), tenant.clone()).holding({
                let jira_tokens = super::jira_tokens::JiraTokenStore::new(data_dir);
                move |identity| jira_tokens.saved(identity)
            }),
            setups: SqlSetupStore::new(Arc::clone(&db), tenant.clone()),
            migrations: SqlMigrationStore::new(Arc::clone(&db), tenant.clone()),
            importing: std::sync::Mutex::new(()),
            env_notices: SqlEnvNoticeStore::new(Arc::clone(&db), tenant.clone()),
            task_book: Arc::new(SqlTaskBookStore::new(Arc::clone(&db), tenant.clone())),
            handover_notes: Arc::new(SqlHandoverStore::new(Arc::clone(&db), tenant.clone())),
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
            queue: Arc::new(crate::coordination::queue_store::SqlQueueStore::new(
                Arc::clone(&db),
                tenant.clone(),
            )),
            outbox: Default::default(),
            lost: Default::default(),
            posting: Default::default(),
            merging: Default::default(),
            looks: Default::default(),
            wakes: Default::default(),
            prs: Arc::new(crate::coordination::pr_monitors_store::SqlPrStore::new(
                Arc::clone(&db),
                tenant.clone(),
            )),
            issue_writes: crate::trackers::issue_writes_store::SqlIssueWriteStore::new(
                Arc::clone(&db),
                tenant.clone(),
            ),
            prs_wake: Arc::new(tokio::sync::Notify::new()),
            coordinator_runtime:
                crate::coordination::coordinator_runtime_store::SqlCoordinatorRuntimeStore::new(
                    Arc::clone(&db),
                    tenant.clone(),
                ),
            files: ValueFiles::new(github_token_store::dir_in(data_dir)),
            upstreams: crate::access::upstreams::UpstreamService::open(
                Arc::clone(&db),
                data_dir,
                Arc::clone(&clock),
            )?,
            jira_tokens: super::jira_tokens::JiraTokenStore::new(data_dir),
            coordinator_hooks: std::sync::OnceLock::new(),
            audit: SqlAuditStore::new(Arc::clone(&db), tenant),
            reservations_db: db,
            clock,
        };
        service
            .files
            .remove_temporaries()
            .map_err(|e| io_failure(&e))?;
        service
            .reservations_db
            .mask_values_of(service.files.clone());
        // #2277 (FR-004, data-model.md): rows no operation removes (left by a migration, a manual
        // add or a forget before the registry followed the sidebar) go before any daemon links.
        // Placements on revoked daemons and of coordinator state areas, kept by earlier builds.
        match service.projects.drop_stale_placements() {
            Ok(0) => {}
            Ok(gone) => tracing::info!(gone, "stale registry placements removed"),
            Err(error) => tracing::warn!(error = %error, "stale registry placements not swept"),
        }
        match service.projects.prune_empty_unplaced() {
            Ok(0) => {}
            Ok(gone) => tracing::info!(gone, "empty unplaced registry projects removed"),
            Err(error) => {
                tracing::warn!(error = %error, "empty unplaced registry projects not swept")
            }
        }
        // #2778 (data-model.md): a restart releases every placement reservation.
        let reservations = crate::coordination::reservations_store::SqlReservationStore::new(
            Arc::clone(&service.reservations_db),
            TenantId::default(),
        );
        match reservations.clear_all() {
            Ok(0) => {}
            Ok(gone) => tracing::info!(gone, "placement reservations released at start"),
            Err(error) => tracing::warn!(error = %error, "placement reservations not released"),
        }
        let known: Vec<String> = service.rows.list()?.into_iter().map(|r| r.id).collect();
        for id in service.files.ids().map_err(|e| io_failure(&e))? {
            if !known.iter().any(|k| k == id.as_str()) {
                service.files.remove(&id).map_err(|e| io_failure(&e))?;
            }
        }
        Ok(service)
    }

    /// Every token, in name order, with the projects mapped to it; never a value.
    pub fn list(&self) -> Result<Vec<GithubTokenRow>, TokenFailure> {
        let mappings = self.rows.mappings()?;
        Ok(self
            .rows
            .list()?
            .into_iter()
            .map(|row| {
                let saved = TokenId::parse(&row.id).is_some_and(|id| self.files.is_saved(&id));
                let mapped_projects = mappings
                    .iter()
                    .filter(|(_, token)| *token == row.id)
                    .map(|(project, _)| project.clone())
                    .collect();
                GithubTokenRow {
                    id: row.id,
                    name: row.name,
                    owner: row.owner,
                    saved,
                    mapped_projects,
                }
            })
            .collect())
    }

    /// Store a new token named `name` for `owner`.
    pub fn add(
        &self,
        actor: &str,
        name: &str,
        value: &SecretText,
        owner: Option<&str>,
    ) -> Result<Vec<GithubTokenRow>, TokenFailure> {
        let name = TokenName::parse(name).map_err(TokenFailure::Refused)?;
        let owner = TokenOwner::parse(owner).map_err(TokenFailure::Refused)?;
        let value = parse_value(value.expose()).map_err(TokenFailure::Refused)?;
        let id = TokenId::generate();
        // The file first: a row is never listed saved before its value is on disk.
        self.files.save(&id, &value).map_err(|e| io_failure(&e))?;
        let row = TokenRow {
            id: id.to_string(),
            name: name.as_str().to_owned(),
            owner: owner.as_ref().map(|o| o.as_str().to_owned()),
        };
        match self.rows.insert(&row, self.clock.wall_secs()) {
            Ok(true) => {}
            Ok(false) => {
                let _ = self.files.remove(&id);
                return Err(TokenFailure::Duplicate);
            }
            Err(error) => {
                let _ = self.files.remove(&id);
                return Err(error.into());
            }
        }
        self.audit(actor, ADDED, &row.name, "");
        self.list()
    }

    /// Replace token `id`'s value and owner; its id and name stay.
    pub fn replace(
        &self,
        actor: &str,
        id: &str,
        value: &SecretText,
        owner: Option<&str>,
    ) -> Result<Vec<GithubTokenRow>, TokenFailure> {
        let owner = TokenOwner::parse(owner).map_err(TokenFailure::Refused)?;
        let value = parse_value(value.expose()).map_err(TokenFailure::Refused)?;
        let (id, name) = self.known(id)?;
        self.files.save(&id, &value).map_err(|e| io_failure(&e))?;
        if !self
            .rows
            .set_owner(id.as_str(), owner.as_ref().map(TokenOwner::as_str))?
        {
            // A remove raced this replace: its row is gone, so the value just written must go.
            let _ = self.files.remove(&id);
            return Err(TokenFailure::UnknownToken);
        }
        self.audit(actor, REPLACED, &name, "");
        self.list()
    }

    /// Remove token `id`; without `confirm`, refused naming the projects mapped to it.
    pub fn remove(
        &self,
        actor: &str,
        id: &str,
        confirm: bool,
    ) -> Result<Vec<GithubTokenRow>, TokenFailure> {
        let (id, name) = self.known(id)?;
        match self.rows.remove(id.as_str(), confirm)? {
            Removal::Unknown => return Err(TokenFailure::UnknownToken),
            Removal::NeedsConfirm(projects) => return Err(TokenFailure::ConfirmRequired(projects)),
            Removal::Removed(projects) => {
                // The row and mappings are gone: audit that first (FR-016). A value file that
                // cannot be deleted now is an orphan the start-up repair deletes.
                self.audit(actor, REMOVED, &name, &projects.join(" "));
                if let Err(error) = self.files.remove(&id) {
                    tracing::warn!(token = %name, error = %error, "token value file not deleted");
                }
            }
        }
        self.list()
    }

    /// Map `project` (an identity) to token `token`, or clear its mapping for `None`.
    pub fn map(
        &self,
        actor: &str,
        project: &str,
        token: Option<&str>,
    ) -> Result<Vec<GithubTokenRow>, TokenFailure> {
        self.map_changed(actor, project, token)
            .map(|(rows, _)| rows)
    }

    /// [`Self::map`], also saying whether the project's mapping changed.
    pub fn map_changed(
        &self,
        actor: &str,
        project: &str,
        token: Option<&str>,
    ) -> Result<(Vec<GithubTokenRow>, bool), TokenFailure> {
        let project = ProjectIdentity::new(project.trim().to_owned())
            .map_err(|_| TokenFailure::UnknownProject)?;
        let name = match token {
            Some(token) => Some(self.known(token)?),
            None => None,
        };
        let change = RowChange {
            token: Some(name.as_ref().map(|(id, _)| id.as_str().to_owned())),
            ..RowChange::default()
        };
        let new_id = name.as_ref().map(|(id, _)| id.as_str());
        let moved = mapping_changed(self.projects.update(project.as_str(), &change)?, new_id)?;
        if moved {
            let target = name.map_or_else(String::new, |(_, name)| name);
            self.audit(actor, MAPPED, &target, project.as_str());
        }
        Ok((self.list()?, moved))
    }

    /// The token project `identity`, whose repository `repo_owner` owns, reads GitHub with
    /// (#2126, FR-006, FR-018): its mapping, else the one token declared for that owner.
    pub fn choose(&self, identity: &str, repo_owner: &str) -> Result<ChosenToken, TokenFailure> {
        let rows = self.rows.list()?;
        let parsed: Vec<(TokenId, Option<TokenOwner>, &str)> = rows
            .iter()
            .filter_map(|row| {
                let id = TokenId::parse(&row.id)?;
                let owner = TokenOwner::parse(row.owner.as_deref()).ok().flatten();
                Some((id, owner, row.name.as_str()))
            })
            .collect();
        let mapped = self
            .rows
            .mappings()?
            .into_iter()
            .find(|(project, _)| project == identity)
            .and_then(|(_, token)| TokenId::parse(&token));
        let candidates: Vec<TokenCandidate<'_>> = parsed
            .iter()
            .map(|(id, owner, _)| TokenCandidate {
                id,
                owner: owner.as_ref(),
            })
            .collect();
        let name_of = |id: &TokenId| {
            parsed
                .iter()
                .find(|(known, _, _)| known == id)
                .map_or_else(String::new, |(_, _, name)| (*name).to_owned())
        };
        let id = match choose_project_token(mapped.as_ref(), Some(repo_owner), &candidates) {
            ProjectTokenChoice::Mapped(id) | ProjectTokenChoice::ByOwner(id) => id,
            ProjectTokenChoice::Ambiguous(ids) => {
                return Ok(ChosenToken::Ambiguous(ids.iter().map(name_of).collect()))
            }
            ProjectTokenChoice::None => return Ok(ChosenToken::None),
        };
        let name = name_of(&id);
        match self.files.read(&id).map_err(|e| io_failure(&e))? {
            Some(value) => Ok(ChosenToken::Token { name, value }),
            None => Ok(ChosenToken::Unsaved { name }),
        }
    }

    /// The token repository `repository_url` of project `identity` is reached with (#2778,
    /// FR-082): the project's mapping, else the one token declared for the repository's owner.
    /// A repository without a URL, or one that is not a GitHub repository, resolves none.
    pub fn resolve_for_repository(
        &self,
        identity: &str,
        repository_url: Option<&str>,
    ) -> Result<ChosenToken, TokenFailure> {
        let Some(repo) =
            repository_url.and_then(micold_core::trackers::github::GithubRepo::from_remote_url)
        else {
            return Ok(ChosenToken::None);
        };
        self.choose(identity, repo.owner())
    }

    /// The id and name of token `id`, when it exists.
    pub(crate) fn known(&self, id: &str) -> Result<(TokenId, String), TokenFailure> {
        let parsed = TokenId::parse(id).ok_or(TokenFailure::UnknownToken)?;
        self.rows
            .list()?
            .into_iter()
            .find(|row| row.id == parsed.as_str())
            .map(|row| (parsed, row.name))
            .ok_or(TokenFailure::UnknownToken)
    }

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
        Ok(record.into())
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
    pub fn set_coordinator_projects(
        &self,
        actor: &str,
        coordinator: &str,
        projects: Vec<String>,
    ) -> Result<CoordinatorRow, TokenFailure> {
        let id = CoordinatorId::new(coordinator);
        let projects = validate_set(&id, projects)?;
        self.require_registered(&projects)?;
        let change = self.coordinators.set_projects(&id, projects)?;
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
        self.coordinator_row(&id)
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
    fn coordinator_row(&self, id: &CoordinatorId) -> Result<CoordinatorRow, TokenFailure> {
        let record = self.coordinators.get(id)?;
        Ok(record.ok_or(CoordinatorError::NotFound)?.into())
    }

    /// Every coordinator but `implicit` and the removed ones, by name, with its runtime and no daemon
    /// (#2778, FR-001, FR-007).
    pub fn coordinator_views(
        &self,
    ) -> Result<Vec<micold_core::platform::client_api::messages::CoordinatorView>, TokenFailure>
    {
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
            out.push(
                micold_core::platform::client_api::messages::CoordinatorView {
                    id: record.id.to_string(),
                    name: record.name.clone(),
                    projects: record.projects.clone(),
                    choices: (&record.choices).into(),
                    runtime: micold_core::platform::client_api::messages::CoordinatorRuntime::of(
                        &crate::coordination::coordinator_runtime::view(&record, row.as_ref()),
                    ),
                },
            );
        }
        out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        Ok(out)
    }

    /// Every id in `projects` is in the tenant's project registry (FR-005), else the whole request
    /// is refused `unknown_project` naming the ids not found.
    fn require_registered(&self, projects: &[String]) -> Result<(), TokenFailure> {
        let known: std::collections::BTreeSet<String> = self
            .projects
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

    /// The service clock's wall time, unix seconds.
    pub(crate) fn now(&self) -> i64 {
        i64::try_from(self.clock.wall_secs()).unwrap_or(i64::MAX)
    }

    /// One audit row naming the token and project, never a value (FR-016). A failed append is
    /// logged and does not undo the change.
    pub(crate) fn audit(&self, actor: &str, action: &str, target: &str, detail: &str) {
        let appended = NewAuditEntry::new(self.clock.wall_secs(), actor, action, target, detail)
            .and_then(|entry| self.audit.append(&entry));
        if let Err(error) = appended {
            tracing::warn!(action, target, error = %error, "audit row not written");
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

/// Whether a stored update moved the mapping to `new` (`UnknownToken` when the token vanished
/// before the write transaction ran).
pub(crate) fn mapping_changed(outcome: RowUpdate, new: Option<&str>) -> Result<bool, TokenFailure> {
    match outcome {
        RowUpdate::UnknownToken => Err(TokenFailure::UnknownToken),
        RowUpdate::Done { old_token } => Ok(old_token.as_deref() != new),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::Mutex;

    use super::*;

    struct Wall;

    impl Clock for Wall {
        fn now(&self) -> std::time::Instant {
            std::time::Instant::now()
        }

        fn wall_secs(&self) -> u64 {
            1_700_000_000
        }
    }

    /// Every log line, at every level.
    #[derive(Clone, Default)]
    struct Captured(Arc<Mutex<Vec<u8>>>);

    impl Write for Captured {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn no_log_line_carries_a_value() {
        let captured = Captured::default();
        let sink = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || sink.clone())
            .finish();
        let tmp = tempfile::tempdir().unwrap();
        let values = ["github_pat_LOGA", "github_pat_LOGB", "github_pat_LOGC"];
        tracing::subscriber::with_default(subscriber, || {
            let db = StoreHandle::open_sqlite(tmp.path()).unwrap();
            let service = TokenService::open(db, tmp.path(), Arc::new(Wall)).unwrap();
            let rows = service
                .add("t", "a", &SecretText::new(values[0]), Some("acme"))
                .unwrap();
            let id = rows[0].id.clone();
            let failed = service.add("t", "a", &SecretText::new(values[1]), None);
            assert_eq!(failed.unwrap_err(), TokenFailure::Duplicate);
            let bad = service.add("t", "b", &SecretText::new("x y"), None);
            assert_eq!(
                bad.unwrap_err(),
                TokenFailure::Refused(TokenRefusal::InvalidToken)
            );
            service
                .replace("t", &id, &SecretText::new(values[2]), None)
                .unwrap();
            service
                .map("t", "remote:github.com/a/b", Some(&id))
                .unwrap();
            service.remove("t", &id, true).unwrap();
        });
        let text = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        for value in values {
            assert!(!text.contains(value), "a log line holds a value");
        }
    }

    #[test]
    fn a_mapping_is_audited_only_when_it_changes_and_other_fields_by_name() {
        use micold_core::platform::client_api::messages::ProjectPatch;
        let tmp = tempfile::tempdir().unwrap();
        let db = StoreHandle::open_sqlite(tmp.path()).unwrap();
        let service = TokenService::open(Arc::clone(&db), tmp.path(), Arc::new(Wall)).unwrap();
        let project = "remote:github.com/a/b";
        let clear = ProjectPatch {
            token: Some(None),
            ..ProjectPatch::default()
        };
        service.update_project("t", project, &clear).unwrap();
        let url = ProjectPatch {
            repository_url: Some("https://github.com/a/b.git".into()),
            ..ProjectPatch::default()
        };
        service.update_project("t", project, &url).unwrap();
        let trail = SqlAuditStore::new(db, TenantId::default())
            .recent(10, None)
            .unwrap();
        assert!(!trail.iter().any(|e| e.action == MAPPED), "{trail:?}");
        let updated: Vec<_> = trail
            .iter()
            .filter(|e| e.action == crate::workspaces::projects::PROJECT_UPDATED)
            .collect();
        assert_eq!(updated.len(), 1, "{trail:?}");
        assert_eq!(updated[0].target, project);
        assert_eq!(updated[0].detail, "repository_url");
    }

    /// #2126 M5b (T043, FR-008, FR-011, FR-016): a clone order carries the token the URL's owner
    /// chooses, its hand-over is audited by token and project without the value, a project no
    /// token serves gets none, and two tokens for one owner build no order.
    #[test]
    fn a_clone_order_hands_over_the_owners_token_and_is_audited_without_the_value() {
        use micold_core::coordination::work_order::{TaskId, WorkOrderKind};
        let tmp = tempfile::tempdir().unwrap();
        let db = StoreHandle::open_sqlite(tmp.path()).unwrap();
        let service = TokenService::open(Arc::clone(&db), tmp.path(), Arc::new(Wall)).unwrap();
        let url = "https://github.com/max-speed/max-speed.git";
        let identity = ProjectIdentity::new("remote:github.com/max-speed/max-speed").unwrap();
        let none = service
            .clone_order("t", &identity, TaskId::new("t0"), url)
            .unwrap()
            .unwrap();
        assert!(
            none.order.token.is_none() && none.token.is_none(),
            "no token serves it"
        );

        service
            .add(
                "t",
                "org",
                &SecretText::new("github_pat_ORGVALUE"),
                Some("max-speed"),
            )
            .unwrap();
        let handed = service
            .clone_order("t", &identity, TaskId::new("t1"), url)
            .unwrap()
            .unwrap();
        assert_eq!(handed.order.kind, WorkOrderKind::Clone);
        let token = handed.order.token.as_ref().expect("the owner's token");
        assert_eq!(
            (token.name.as_str(), token.value.expose()),
            ("org", "github_pat_ORGVALUE")
        );
        assert_eq!(
            token.lease_secs,
            micold_core::coordination::work_order::LEASE_SECS
        );
        assert_eq!(
            handed.token.as_ref().map(|(_, name)| name.as_str()),
            Some("org")
        );

        let trail = SqlAuditStore::new(Arc::clone(&db), TenantId::default())
            .recent(10, None)
            .unwrap();
        let rows: Vec<_> = trail
            .iter()
            .filter(|e| e.action == crate::workspaces::projects::HANDED)
            .collect();
        assert_eq!(rows.len(), 1, "{trail:?}");
        assert_eq!(
            (rows[0].target.as_str(), rows[0].detail.as_str()),
            ("org", identity.as_str())
        );
        assert!(
            !format!("{trail:?}").contains("ORGVALUE"),
            "the audit trail holds no value"
        );

        service
            .add(
                "t",
                "org2",
                &SecretText::new("github_pat_OTHER"),
                Some("max-speed"),
            )
            .unwrap();
        let refused = service
            .clone_order("t", &identity, TaskId::new("t2"), url)
            .unwrap();
        assert_eq!(
            refused.err().map(|r| r.code()),
            Some("github_token_ambiguous")
        );
    }

    #[test]
    fn a_value_file_without_its_row_is_deleted_at_open() {
        let tmp = tempfile::tempdir().unwrap();
        let files = ValueFiles::new(github_token_store::dir_in(tmp.path()));
        let stray = TokenId::generate();
        files
            .save(
                &stray,
                &micold_core::access::scoped_credential::SecretToken::new("v"),
            )
            .unwrap();
        let db = StoreHandle::open_sqlite(tmp.path()).unwrap();
        TokenService::open(db, tmp.path(), Arc::new(Wall)).unwrap();
        assert!(!files.is_saved(&stray));
    }

    #[test]
    fn a_removal_is_audited_even_when_its_value_file_cannot_be_deleted() {
        let tmp = tempfile::tempdir().unwrap();
        let db = StoreHandle::open_sqlite(tmp.path()).unwrap();
        let service = TokenService::open(Arc::clone(&db), tmp.path(), Arc::new(Wall)).unwrap();
        let rows = service
            .add("t", "a", &SecretText::new("github_pat_A"), None)
            .unwrap();
        // A directory where the value file was: deleting it as a file fails.
        let path = github_token_store::dir_in(tmp.path()).join(&rows[0].id);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(service.remove("t", &rows[0].id, true).unwrap().is_empty());
        let trail = SqlAuditStore::new(db, TenantId::default())
            .recent(10, None)
            .unwrap();
        assert!(trail.iter().any(|e| e.action == REMOVED && e.target == "a"));
    }

    #[test]
    fn a_temporary_left_by_an_interrupted_save_is_deleted_at_open() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = github_token_store::dir_in(tmp.path());
        std::fs::create_dir_all(&dir).unwrap();
        let temporary = dir.join(format!(".{}.tmp", TokenId::generate()));
        std::fs::write(&temporary, "github_pat_HALF").unwrap();
        let db = StoreHandle::open_sqlite(tmp.path()).unwrap();
        TokenService::open(db, tmp.path(), Arc::new(Wall)).unwrap();
        assert!(!temporary.exists());
    }

    const A: &str = "remote:github.com/acme/a";
    const B: &str = "remote:github.com/acme/b";
    const C: &str = "remote:github.com/acme/c";

    /// A service with `registered` projects in its registry, and the audit trail it appends to.
    fn coordinator_service(
        tmp: &Path,
        registered: &[&str],
    ) -> (Arc<StoreHandle>, TokenService, SqlAuditStore) {
        use micold_core::platform::client_api::messages::ProjectPatch;
        let db = StoreHandle::open_sqlite(tmp).unwrap();
        let service = TokenService::open(Arc::clone(&db), tmp, Arc::new(Wall)).unwrap();
        for project in registered {
            service
                .update_project("t", project, &ProjectPatch::default())
                .unwrap();
        }
        let trail = SqlAuditStore::new(Arc::clone(&db), TenantId::default());
        (db, service, trail)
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
        let (_db, service, trail) = coordinator_service(tmp.path(), &[A, B]);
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
        let (_db, service, trail) = coordinator_service(tmp.path(), &[A]);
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
        let (_db, service, trail) = coordinator_service(tmp.path(), &[A, B, C]);
        let made = service
            .create_coordinator("client:owner", "api", strings(&[A]), &Default::default())
            .unwrap();
        service
            .set_coordinator_projects("client:operator", &made.id, strings(&[B, A]))
            .unwrap();
        service
            .set_coordinator_projects("client:operator", &made.id, strings(&[A, B]))
            .unwrap();
        let swapped = service
            .set_coordinator_projects("client:operator", &made.id, strings(&[C]))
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
                .set_coordinator_projects("client:owner", "ghost", vec![])
                .unwrap_err(),
            TokenFailure::UnknownCoordinator
        );
        assert!(matches!(
            service.set_coordinator_projects(
                "client:owner",
                &made.id,
                strings(&["remote:github.com/acme/zz"])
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
        let (_db, service, trail) = coordinator_service(tmp.path(), &[A]);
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
        let (db, service, _trail) = coordinator_service(tmp.path(), &[A]);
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
        let (db, service, trail) = coordinator_service(tmp.path(), &[A]);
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
        let failed = service.set_coordinator_projects("client:owner", &made.id, vec![]);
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
        let (_db, service, trail) = coordinator_service(tmp.path(), &[]);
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
        let (db, service, trail) = coordinator_service(tmp.path(), &[]);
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
