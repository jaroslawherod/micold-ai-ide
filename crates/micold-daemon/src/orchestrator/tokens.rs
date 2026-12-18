//! The orchestrator's GitHub token store (#2126, FR-001 to FR-004, FR-016, research D1, D2):
//! rows in the SQL store, values in owner-only files, one `token.*` audit row per change. A value
//! goes in through [`TokenService::add`] and [`TokenService::replace`] and never comes back out of
//! this module: no reply, log line or error text carries it.
//!
//! Every method blocks on the store: call it from `spawn_blocking`.

use std::fmt;
use std::path::Path;
use std::sync::Arc;

use micold_core::client_api::messages::{ErrorCode, GithubTokenRow, ServerMessage};
use micold_core::github_token_store::{
    self, parse_value, TokenId, TokenName, TokenOwner, TokenRefusal, ValueFiles,
};
use micold_core::orchestrator::{AuditStore, NewAuditEntry, StoreError, TenantId};
use micold_core::project_identity::ProjectIdentity;
use micold_core::project_registry::{choose_project_token, ProjectTokenChoice, TokenCandidate};
use micold_core::protocol::messages::SecretText;
use micold_core::scoped_credential::SecretToken;

use super::db::daemon_migrations::SqlMigrationStore;
use super::db::env_notices::SqlEnvNoticeStore;
use super::db::handovers::SqlHandoverStore;
use super::db::projects::{RowChange, RowUpdate, SqlProjectStore};
use super::db::setup::SqlSetupStore;
use super::db::task_book::SqlTaskBookStore;
use super::db::tokens::{Removal, SqlTokenStore, TokenRow};
use super::db::{SqlAuditStore, StoreHandle};
use super::Clock;

/// Audit actions (contracts/client-api.md *Audit*).
pub const ADDED: &str = "token.added";
/// See [`ADDED`].
pub const REPLACED: &str = "token.replaced";
/// See [`ADDED`].
pub const REMOVED: &str = "token.removed";
/// See [`ADDED`].
pub const MAPPED: &str = "token.mapped";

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
    EnvName(micold_core::session_env::NameRefusal),
    /// An upstream credential's input is not valid (#2175 M16).
    Upstream(micold_core::upstream_credentials::UpstreamRefusal),
    /// An upstream credential of this name exists.
    UpstreamNameTaken,
    /// No such upstream credential.
    UnknownUpstream,
    /// A project's default prompt is refused (#2277, FR-016, FR-018); nothing was stored.
    Prompt(micold_core::prompt_template::ProjectPromptRefusal),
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
            Self::Invalid(what) => f.write_str(what),
            Self::ConfirmRequired(_) => f.write_str("projects use this token; confirm first"),
            Self::Store(reason) => write!(f, "the token store failed: {reason}"),
            Self::EnvName(refusal) => refusal.fmt(f),
            Self::Upstream(refusal) => refusal.fmt(f),
            Self::UpstreamNameTaken => f.write_str("an upstream credential of this name exists"),
            Self::UnknownUpstream => f.write_str("no such upstream credential"),
            Self::Prompt(refusal) => refusal.fmt(f),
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
        let code = match self {
            Self::Refused(TokenRefusal::InvalidName) => ErrorCode::InvalidName,
            Self::Refused(TokenRefusal::InvalidOwner) => ErrorCode::InvalidOwner,
            Self::Refused(TokenRefusal::InvalidToken) => ErrorCode::InvalidToken,
            Self::Duplicate => ErrorCode::DuplicateName,
            Self::UnknownToken | Self::UnknownProject | Self::UnknownUpstream => {
                ErrorCode::NotFound
            }
            Self::Upstream(refusal) => {
                use micold_core::upstream_credentials::UpstreamRefusal as R;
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
            | Self::ProjectRefused { .. } => ErrorCode::Refused,
            Self::Store(_) => ErrorCode::Internal,
            Self::EnvName(refusal) => match refusal {
                micold_core::session_env::NameRefusal::Reserved(_) => ErrorCode::EnvReserved,
                micold_core::session_env::NameRefusal::Invalid(_) => ErrorCode::EnvNameInvalid,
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

pub(super) fn io_failure(error: &std::io::Error) -> TokenFailure {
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
    pub(super) rows: SqlTokenStore,
    pub(super) projects: SqlProjectStore,
    /// Each project's setup command (#2061 M6a2b T219), on the same store.
    pub(super) setups: SqlSetupStore,
    /// Each daemon's migration into the registry (#2126 M6, migration 0008).
    pub(super) migrations: SqlMigrationStore,
    /// One import at a time: two daemons on one repository read and extend the same placements.
    pub(super) importing: std::sync::Mutex<()>,
    /// Each daemon's pending upgrade notice (#2175, FR-046), on the same store.
    pub(super) env_notices: SqlEnvNoticeStore,
    /// The task book and each daemon's last boot id (#2309, migration 0013), on the same store.
    pub(super) task_book: Arc<SqlTaskBookStore>,
    /// The handover notes of running tasks (#2309, migration 0014), on the same store.
    pub(super) handover_notes: Arc<SqlHandoverStore>,
    /// The units of started structured sessions (#2450, migration 0017), on the same store.
    pub(super) units: Arc<super::db::units::SqlUnitStore>,
    pub(super) files: ValueFiles,
    /// The upstream credentials of the MCP relay (#2175 M16), on the same store.
    pub upstreams: super::upstreams::UpstreamService,
    /// Each project's Jira API token (#2341, research R2), under `<data_dir>/jira-tokens`.
    pub(super) jira_tokens: super::jira_tokens::JiraTokenStore,
    audit: SqlAuditStore,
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
            units: Arc::new(super::db::units::SqlUnitStore::new(
                Arc::clone(&db),
                tenant.clone(),
            )),
            files: ValueFiles::new(github_token_store::dir_in(data_dir)),
            upstreams: super::upstreams::UpstreamService::open(
                Arc::clone(&db),
                data_dir,
                Arc::clone(&clock),
            )?,
            jira_tokens: super::jira_tokens::JiraTokenStore::new(data_dir),
            audit: SqlAuditStore::new(db, tenant),
            clock,
        };
        service
            .files
            .remove_temporaries()
            .map_err(|e| io_failure(&e))?;
        // #2277 (FR-004, data-model.md): rows no operation removes (left by a migration, a manual
        // add or a forget before the registry followed the sidebar) go before any daemon links.
        match service.projects.prune_empty_unplaced() {
            Ok(0) => {}
            Ok(gone) => tracing::info!(gone, "empty unplaced registry projects removed"),
            Err(error) => {
                tracing::warn!(error = %error, "empty unplaced registry projects not swept")
            }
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

    /// The id and name of token `id`, when it exists.
    pub(super) fn known(&self, id: &str) -> Result<(TokenId, String), TokenFailure> {
        let parsed = TokenId::parse(id).ok_or(TokenFailure::UnknownToken)?;
        self.rows
            .list()?
            .into_iter()
            .find(|row| row.id == parsed.as_str())
            .map(|row| (parsed, row.name))
            .ok_or(TokenFailure::UnknownToken)
    }

    /// One audit row naming the token and project, never a value (FR-016). A failed append is
    /// logged and does not undo the change.
    pub(super) fn audit(&self, actor: &str, action: &str, token: &str, detail: &str) {
        let appended = NewAuditEntry::new(self.clock.wall_secs(), actor, action, token, detail)
            .and_then(|entry| self.audit.append(&entry));
        if let Err(error) = appended {
            tracing::warn!(action, token, error = %error, "token audit row not written");
        }
    }
}

/// Whether a stored update moved the mapping to `new` (`UnknownToken` when the token vanished
/// before the write transaction ran).
pub(super) fn mapping_changed(outcome: RowUpdate, new: Option<&str>) -> Result<bool, TokenFailure> {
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
        use micold_core::client_api::messages::ProjectPatch;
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
            .filter(|e| e.action == super::super::projects::PROJECT_UPDATED)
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
        use micold_core::work_order::{TaskId, WorkOrderKind};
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
        assert_eq!(token.lease_secs, micold_core::work_order::LEASE_SECS);
        assert_eq!(
            handed.token.as_ref().map(|(_, name)| name.as_str()),
            Some("org")
        );

        let trail = SqlAuditStore::new(Arc::clone(&db), TenantId::default())
            .recent(10, None)
            .unwrap();
        let rows: Vec<_> = trail
            .iter()
            .filter(|e| e.action == super::super::projects::HANDED)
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
                &micold_core::scoped_credential::SecretToken::new("v"),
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
}
