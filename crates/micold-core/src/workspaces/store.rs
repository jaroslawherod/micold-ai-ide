//! Persistence boundary for the known-projects catalog and per-project state.
//!
//! Fronted as a trait so workspace logic is testable without touching the real user data
//! directory (Constitution Principle I). The production `JsonFileStore` (added with User
//! Story 2) uses `serde_json` + `directories`; a missing or corrupt file degrades to an
//! empty catalog rather than crashing (Principle IV; research R8). On-disk format is the
//! durable contract in `specs/002-project-workspace-management/contracts/storage-schema.md`.
//!
//! **Bugfix BUG-001 (2026-07-21)**: the catalog (`projects.json`) and each project's own state
//! (sessions, worktree display-name overrides, terminal mode) now live in **separate files** —
//! a small catalog plus one state file per project, named by [`project_id`]. A fault reading or
//! writing one project's state file is isolated to that project; it can no longer take every
//! other project's sessions down with it (FR-012a). A pre-split `projects.json` — with
//! `sessions`/`worktree_display_names` still embedded on a `StoredProject` entry — is read as a
//! one-time migration seed (`StoredProject`'s own fields, kept `#[serde(default)]` for
//! deserialization but `skip_serializing` so new saves never re-embed them) whenever a project's
//! new-style state file does not exist yet; the next `save` writes that data out to the
//! project's own state file and stops carrying it in the catalog.

use crate::coordination::runs::store::RunsFile;
use crate::fleet::daemons::DaemonId;
use crate::review::store::ReviewFile;
use crate::sessions::pane_layout::PaneLayout;
use crate::sessions::session::{
    AiCli, PermissionMode, Session, SessionId, SessionKind, SessionLabel, SessionLocation,
    TerminalMode,
};
use crate::sessions::structured::effort::EffortChoice;
use crate::sessions::structured::model::ModelChoice;
use crate::workspaces::depth::{Depth, Role, Standing};
use crate::workspaces::project::{Availability, Project};
use crate::workspaces::workspace::Workspace;
use crate::workspaces::worktree::{ParentLink, WorktreeId};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The current on-disk schema version (see the storage-schema contract). Shared by the catalog
/// and the per-project state file — both are additive-only so far and have never needed to
/// diverge.
const SCHEMA_VERSION: u32 = 1;

/// How a load resolved. Always yields a usable [`Workspace`]; `status` distinguishes a
/// clean first run from a recovery so the app can optionally note it — neither aborts
/// startup.
///
/// Reflects the **catalog's** load outcome only (bugfix BUG-001): a fault loading one project's
/// separate state file is isolated to that project (FR-012a) and never changes this status — see
/// `contracts/storage-schema.md` "Bugfix: per-project storage split".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadOutcome {
    /// The loaded catalog (empty on a missing or recovered store).
    pub workspace: Workspace,
    /// What happened during the load.
    pub status: LoadStatus,
    /// Where **this** load moved an unreadable catalog, when it moved one (002 BUG-007, FR-012d).
    ///
    /// Set only by the rename that just succeeded, never inferred from a `.bak` being on disk: an
    /// older recovery's copy is not the file this load could not read, and naming it would send the
    /// user to the wrong list. `None` for `Loaded`/`Missing`, and for a recovery whose rename failed.
    pub preserved: Option<PathBuf>,
}

/// The disposition of a [`ProjectStore::load`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadStatus {
    /// A store file was present and parsed successfully.
    Loaded,
    /// No store file existed yet — treated as an empty catalog (first run).
    Missing,
    /// A store file existed but was unparseable — recovered to an empty catalog.
    Recovered,
}

/// Load and save the known-projects catalog on the local filesystem (local-first).
pub trait ProjectStore {
    /// Load the catalog. Never fails: a missing or corrupt store yields an empty catalog
    /// with the corresponding [`LoadStatus`] (research R8).
    fn load(&self) -> LoadOutcome;

    /// Persist the catalog. Writes atomically (temp file + rename) so a crash mid-save
    /// cannot truncate the list (research R8).
    fn save(&self, workspace: &Workspace) -> io::Result<()>;

    /// [`Self::save`], with the bytes and the rename on disk before it returns (#2383): for the one
    /// write a power loss must not undo. Every other write stays without the fsync, which costs
    /// milliseconds on a busy disk. A store that does not persist has nothing to sync.
    fn save_durable(&self, workspace: &Workspace) -> io::Result<()> {
        self.save(workspace)
    }

    /// Delete a project's per-project persisted state when the project is forgotten (feature 014,
    /// FR-005). The default is a no-op — for stores that don't split state per project, or that
    /// don't persist at all — so only the file-backed store needs to implement it. Idempotent: an
    /// already-absent file is success.
    fn remove_project_state(&self, _project_path: &Path) -> io::Result<()> {
        Ok(())
    }

    /// Bind a location of a project to a daemon (feature 491, FR-006): `key` is a worktree
    /// `dir_name`, or `""` for the Default location.
    ///
    /// Bindings are app-owned and written by the client through this method alone: a read-modify-
    /// write of the one `bindings` map in the project's state file, so nothing else the daemon
    /// keeps there is touched. [`Self::save`] in turn keeps what is on disk, so the daemon's
    /// in-memory snapshot never overwrites a binding written since it loaded. The default, for
    /// stores that persist nothing, succeeds without writing.
    fn save_binding(&self, _project_path: &Path, _key: &str, _daemon: DaemonId) -> io::Result<()> {
        Ok(())
    }

    /// Remember which issue source the add-worktree dialog last used in a project (feature 533,
    /// FR-016): a read-modify-write of the one `issue_source` field of the project's state file,
    /// written by the client alone and kept by [`Self::save`], like a binding. A missing or
    /// unreadable file is refused for the reason [`Self::save_binding`] gives. The default, for
    /// stores that persist nothing, succeeds without writing.
    fn save_issue_source(
        &self,
        _project_path: &Path,
        _source: crate::trackers::jira::IssueProvider,
    ) -> io::Result<()> {
        Ok(())
    }

    /// Drop the binding of `key` from the project's state file (feature 491): the location it
    /// named was deleted, so a later worktree reusing the name does not inherit it. Idempotent; a
    /// missing or unreadable file has no binding to drop and is success. The default, for stores
    /// that persist nothing, succeeds without writing.
    fn remove_binding(&self, _project_path: &Path, _key: &str) -> io::Result<()> {
        Ok(())
    }

    /// Whether the catalog file is absent right now (002 BUG-007). The daemon asks this when a
    /// client connects: a launch that met a damaged file has just moved it aside, and a daemon
    /// that is already running holds the list in memory and would otherwise not write it back
    /// until something changed. The default — for stores with no file — is `false`.
    fn is_missing(&self) -> bool {
        false
    }

    /// A project's review comments (feature 482, FR-020). The default, for stores that persist
    /// nothing, is an empty review.
    fn load_reviews(&self, _project_path: &Path) -> ReviewFile {
        ReviewFile::default()
    }

    /// Persist a project's review comments. The default, for stores that persist nothing, keeps
    /// nothing and succeeds.
    fn save_reviews(&self, _project_path: &Path, _file: &ReviewFile) -> io::Result<()> {
        Ok(())
    }

    /// Delete a project's review comments when the project is forgotten (feature 482, W11). The
    /// default, for stores that persist nothing, has nothing to delete and succeeds.
    fn remove_reviews(&self, _project_path: &Path) -> io::Result<()> {
        Ok(())
    }

    /// A project's run groups (feature 483, FR-008). The default, for stores that persist
    /// nothing, is no groups.
    fn load_runs(&self, _project_path: &Path) -> RunsFile {
        RunsFile::default()
    }

    /// Persist a project's run groups. The default, for stores that persist nothing, keeps
    /// nothing and succeeds.
    fn save_runs(&self, _project_path: &Path, _file: &RunsFile) -> io::Result<()> {
        Ok(())
    }

    /// Delete a project's run groups when the project is forgotten (feature 483, W5). The
    /// default, for stores that persist nothing, has nothing to delete and succeeds.
    fn remove_runs(&self, _project_path: &Path) -> io::Result<()> {
        Ok(())
    }

    /// Delete a project's sidebar layout file, left by the retired desktop app (#1959), when the
    /// project is forgotten. A missing file is not an error. The default, for stores that persist
    /// nothing, succeeds.
    fn remove_layout(&self, _project_path: &Path) -> io::Result<()> {
        Ok(())
    }

    /// The files setup records, logs and the run id counter are kept in (feature 1289,
    /// data-model §settings and store). `None`, the default, for stores that persist nothing: the
    /// daemon then keeps setup in memory only.
    fn setup_files(&self) -> Option<&JsonFileStore> {
        None
    }
}

/// The on-disk shape of the catalog. Unknown fields are ignored on read (serde default),
/// and every field a document omits takes its default, `schema_version` included — only a
/// project's identity (`path`, `display_name`) is required (FR-012c). Both give forward
/// compatibility (storage-schema contract). `availability` is intentionally **not** persisted; it
/// is recomputed from the filesystem on load (FR-022).
#[derive(Debug, Serialize, Deserialize)]
struct StoredCatalog {
    /// Missing → `0`, the version number no build has ever written (002 BUG-006, FR-012c).
    ///
    /// Nothing reads this field: no migration and no gate consumes it, and `into_workspace`
    /// drops it. Without a default it was nonetheless the one field a catalog had to carry, so a
    /// `projects.json` that omitted it was classed as corrupt, moved to `projects.json.bak`, and
    /// replaced by an empty project list with nothing said.
    ///
    /// `0` rather than [`SCHEMA_VERSION`] because it is the honest answer: the document named no
    /// version, and saying so is better than recording a claim that this build wrote it. Saves
    /// still write [`SCHEMA_VERSION`].
    ///
    /// The hazard in that choice belongs to whoever writes the first migration gate: `0` means
    /// *unknown*, not *older than v1*. The obvious gate, `if schema_version < SCHEMA_VERSION
    /// { migrate }`, would run every migration ever written over a document already in the
    /// current shape. A gate must treat `0` as "no version stated" and leave the document alone.
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    last_active: Option<PathBuf>,
    #[serde(default)]
    projects: Vec<StoredProject>,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredProject {
    path: PathBuf,
    display_name: String,
    #[serde(default)]
    is_git_repo: bool,
    // Bugfix BUG-001 (2026-07-21): sessions and worktree-name overrides no longer live here —
    // they live in this project's own state file (see `StoredProjectState` /
    // `JsonFileStore::project_state_path`). `#[serde(default)]` lets an old (pre-split)
    // `projects.json` — which still has them embedded — deserialize normally. No
    // `schema_version` bump (an old reader already tolerates unknown/missing fields; a new
    // reader tolerates these being present or absent).
    //
    // On write, `save()` populates these fully in memory (mirroring the pre-split shape) but
    // clears them back to empty for every project whose own state-file write just succeeded —
    // `skip_serializing_if` then omits them, so the catalog stays slim in the normal case.
    // Bugfix (2026-07-23, found by code review): a project whose state-file write just FAILED
    // keeps its fields populated here as a save-time fallback. Without this, a project migrating
    // for the first time (its only copy of this data was these very fields) would lose it for
    // good the moment the catalog rename below completed and the per-project write then failed —
    // there would be nothing left on disk anywhere. Once its state-file write eventually
    // succeeds, the next save clears these again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sessions: Vec<StoredSession>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    worktree_display_names: BTreeMap<String, String>,
    /// The coordinator whose state area this is (#2460 M1); absent for any other project, so an
    /// older catalog reads unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    area: Option<crate::workspaces::project::CoordinatorAreaTag>,
}

/// The persisted shape of a session (FR-020): identity, location, last-known title. Lifecycle
/// and terminal buffers are never persisted (FR-021). `worktree_dir` widened to
/// `Option<String>` in feature 010 (contracts/010-root-dir-session/storage-schema.md):
/// `Some(dir)` -> [`SessionLocation::Worktree`], `None`/absent -> [`SessionLocation::Default`].
/// Every session persisted before feature 010 has `worktree_dir` as a plain JSON string, which
/// `serde_json` deserializes into `Some(String)` unchanged — no migration, no schema bump.
/// `mode` is a second, independent feature 010 addition (FR-011;
/// contracts/persistence-schema.md).
#[derive(Debug, Serialize, Deserialize)]
pub struct StoredSession {
    id: uuid::Uuid,
    #[serde(default)]
    worktree_dir: Option<String>,
    #[serde(default)]
    title: Option<String>,
    /// A label derived from the conversation's first turn (feature 032, C8.1): present only for a
    /// session with no title. Additive, defaulted and skipped when absent, so a file with no derived
    /// labels is exactly what an older build wrote and reads — no `schema_version` bump (research
    /// R2). A record holding both keys loads `Named`: a title outranks a label (FR-005).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(default)]
    mode: StoredTerminalMode,
    /// Closed via FR-015a (bugfix BUG-003). `#[serde(default)]` — absent/`false` for a live
    /// session written before this feature; no `schema_version` bump. **Not authoritative** — a
    /// fast in-memory convenience only. The durable source of truth reconciliation (FR-020c)
    /// consults is the AI CLI provider's own marker file (`src/provider.rs`
    /// `mark_archived`/`is_archived`), which survives even if this field's own file is lost.
    #[serde(default)]
    archived: bool,
    /// Which AI CLI this session runs (feature 026, FR-013). `#[serde(default)]` → `ClaudeCode`,
    /// which is the correct answer for every session written before that feature, and **no
    /// `schema_version` bump** — additive and defaulted, by exactly the argument `mode` and
    /// `archived` already carry (research R8).
    #[serde(default)]
    provider: StoredAiCli,
    /// How many attention events the session has had (feature 039, FR-008a). `#[serde(default)]`
    /// → `0`, which is the answer for every session written before the feature, and no
    /// `schema_version` bump: additive and defaulted, as `archived` and `provider` are
    /// (research R1).
    #[serde(default)]
    attention_seq: u64,
    /// Whether the session is unread (feature 039, FR-008a, FR-025). `#[serde(default)]` →
    /// `false`: on the first start with the feature no session is unread. Additive and defaulted,
    /// so no `schema_version` bump, as for `attention_seq` (research R1).
    #[serde(default)]
    unread: bool,
    /// The role stored when the session was created (spec 2414 FR-001). Additive, defaulted and
    /// not written when unknown, so a record from before the feature loads with none and no
    /// `schema_version` bump is needed; the daemon reads it as `worker` (FR-007).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    role: Option<Role>,
    /// The depth stored with the role; same rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    depth: Option<u8>,
    /// The session that started this one (feature 551, FR-006). Additive and defaulted, absent
    /// for a top-level session: no `schema_version` bump, a file without it loads every session
    /// top-level (FR-015). Only the id is stored; the status is runtime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin: Option<uuid::Uuid>,
    /// A provider-reported origin that failed the full check was cleared once; set so no later
    /// discovery pass records it again (research R4).
    #[serde(default, skip_serializing_if = "is_false")]
    origin_rejected: bool,
    /// The agent runs reported against the session (feature 552, FR-005). `#[serde(default)]` and
    /// skipped when empty, so a file written before the feature reads as it did and no
    /// `schema_version` bump is needed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    agents: Vec<crate::sessions::agent_run::AgentRun>,
    /// Whether the session is its location's main session (feature 776, FR-020). Additive and
    /// defaulted: a record written before the marker loads `false` and the reader derives the
    /// main; nothing is rewritten on load.
    #[serde(default, skip_serializing_if = "is_false")]
    main: bool,
    /// Terminal or structured (feature 938, FR-004). Additive and defaulted, and not written for a
    /// terminal session, so a record from before the feature loads terminal, a terminal record is
    /// written exactly as before, and no `schema_version` bump is needed.
    #[serde(default, skip_serializing_if = "SessionKind::is_terminal")]
    kind: SessionKind,
    /// A structured session's permission mode (#942, FR-013, FR-015). Additive and defaulted, and
    /// not written for `Default`, so a record from before the feature loads `Default`, a Default
    /// record is written exactly as before, and no `schema_version` bump is needed.
    #[serde(default, skip_serializing_if = "PermissionMode::is_default")]
    permission_mode: PermissionMode,
    /// The CLI fell back from Auto to Default at launch (#2206, FR-009). Additive and defaulted,
    /// and not written when false, so a record from before the feature loads false and is written
    /// exactly as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    auto_unavailable: bool,
    /// The session's model choice (#943, FR-017). Additive and defaulted, and not written for
    /// `Default`, so an older record loads `Default` and no `schema_version` bump is needed.
    #[serde(default, skip_serializing_if = "ModelChoice::is_default")]
    model: ModelChoice,
    /// The session's effort choice (#1554, FR-010). Additive and defaulted, and not written for
    /// `Default`, so an older record loads `Default` and no `schema_version` bump is needed. A
    /// stored level the app no longer accepts loads `Default` rather than failing the record.
    #[serde(
        default,
        skip_serializing_if = "EffortChoice::is_default",
        deserialize_with = "effort_or_default"
    )]
    effort: EffortChoice,
    /// The conversation a structured session resumes after a `/clear` (#943 FR-005a,
    /// provisional). Additive and defaulted, and not written when `None`, so an older record
    /// resumes its own id and no `schema_version` bump is needed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    conversation: Option<uuid::Uuid>,
    /// The daemon had this session's process running and the user did not stop it (#2383,
    /// FR-010). Additive and defaulted, not written when false: no `schema_version` bump.
    #[serde(default, skip_serializing_if = "is_false")]
    was_running: bool,
    /// Startup-resume launches without recovery (#2383, research D7). Additive and defaulted, not
    /// written at 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    resume_attempts: u8,
    /// The previous run ended with an `oom_kill` while this ran (#2383, FR-011). Additive and
    /// defaulted, not written when false.
    #[serde(default, skip_serializing_if = "is_false")]
    lost_to_oom: bool,
    /// A turn of the session was open (BUG-2995). Additive and defaulted, not written when false.
    #[serde(default, skip_serializing_if = "is_false")]
    in_turn: bool,
    /// When its open turn was cut off, in Unix seconds (BUG-2995). Additive and defaulted, not
    /// written when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    interrupted_at: Option<i64>,
    /// The location the session's task was shared from (BUG-2626). Additive and defaulted, not
    /// written when absent: a record from before it reads as it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    task_from: Option<PathBuf>,
}

fn is_zero(value: &u8) -> bool {
    *value == 0
}

/// A stored effort choice, or `Default` when the stored value is not one the app accepts (#1554
/// T011): a bad level never costs the rest of the session record.
fn effort_or_default<'de, D>(deserializer: D) -> Result<EffortChoice, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Serde-mapped mirror of [`AiCli`] (feature 026), kept separate for the same reason
/// [`StoredTerminalMode`] is: the persisted spelling stays free to diverge from the in-memory one.
///
/// **Deliberately without `#[serde(other)]`.** Forward compatibility with a CLI this build does not
/// know is the obvious thing to want here, and it is the wrong thing: falling back means starting
/// the *wrong CLI* in the user's worktree. An unknown value is a load error for that project file,
/// and the store's existing malformed-file recovery already covers it — declining to load is the
/// safer failure.
///
/// `Pi` joined in feature 029, and the absence of `#[serde(other)]` is what made that addition
/// safe in the direction that matters: a file written by a newer build refuses to load on an older
/// one rather than silently reading Pi as `claude` and running the wrong agent in the worktree.
/// Still additive and still defaulted, so no `schema_version` bump — every session written before
/// Pi existed reads back exactly as it did (FR-002, FR-021).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
enum StoredAiCli {
    #[default]
    ClaudeCode,
    Copilot,
    Pi,
    Codex,
    OpenCode,
}

impl From<AiCli> for StoredAiCli {
    fn from(which: AiCli) -> Self {
        match which {
            AiCli::ClaudeCode => StoredAiCli::ClaudeCode,
            AiCli::Copilot => StoredAiCli::Copilot,
            AiCli::Pi => StoredAiCli::Pi,
            AiCli::Codex => StoredAiCli::Codex,
            AiCli::OpenCode => StoredAiCli::OpenCode,
        }
    }
}

impl From<StoredAiCli> for AiCli {
    fn from(which: StoredAiCli) -> Self {
        match which {
            StoredAiCli::ClaudeCode => AiCli::ClaudeCode,
            StoredAiCli::Copilot => AiCli::Copilot,
            StoredAiCli::Pi => AiCli::Pi,
            StoredAiCli::Codex => AiCli::Codex,
            StoredAiCli::OpenCode => AiCli::OpenCode,
        }
    }
}

/// Serde-mapped mirror of [`TerminalMode`] (feature 010, research R5): kept as a separate type
/// rather than deriving `Serialize`/`Deserialize` directly on the pure-core enum, so the
/// persisted *shape* can evolve independently (mirrors `title`/`SessionLabel`).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
enum StoredTerminalMode {
    #[default]
    AiCli,
    Regular,
}

impl From<TerminalMode> for StoredTerminalMode {
    fn from(mode: TerminalMode) -> Self {
        match mode {
            TerminalMode::AiCli => StoredTerminalMode::AiCli,
            TerminalMode::Regular => StoredTerminalMode::Regular,
        }
    }
}

impl From<StoredTerminalMode> for TerminalMode {
    fn from(mode: StoredTerminalMode) -> Self {
        match mode {
            StoredTerminalMode::AiCli => TerminalMode::AiCli,
            StoredTerminalMode::Regular => TerminalMode::Regular,
        }
    }
}

impl StoredSession {
    fn location_to_stored(location: &SessionLocation) -> Option<String> {
        match location {
            SessionLocation::Worktree(dir) => Some(dir.clone()),
            SessionLocation::Default => None,
        }
    }

    fn stored_to_location(worktree_dir: Option<String>) -> SessionLocation {
        match worktree_dir {
            Some(dir) => SessionLocation::Worktree(dir),
            None => SessionLocation::Default,
        }
    }

    /// Build the persisted form of a live [`Session`] (shared by the catalog's legacy migration
    /// path, the per-project state file and the daemon's per-session record file, #2309 FR-007).
    pub fn from_session(session: &Session) -> Self {
        Self {
            id: session.id.0,
            worktree_dir: Self::location_to_stored(&session.location),
            title: match &session.label {
                SessionLabel::Named(t) => Some(t.clone()),
                SessionLabel::Pending | SessionLabel::Derived(_) => None,
            },
            label: match &session.label {
                SessionLabel::Derived(l) => Some(l.clone()),
                SessionLabel::Pending | SessionLabel::Named(_) => None,
            },
            mode: session.mode.into(),
            archived: session.archived,
            provider: session.provider.into(),
            attention_seq: session.attention_seq,
            unread: session.unread,
            role: session.standing.map(Standing::role),
            depth: session.standing.map(|s| s.depth().0),
            origin: session.origin.map(|o| o.id.0),
            origin_rejected: session.origin_rejected,
            agents: session.agents.clone(),
            main: session.main,
            kind: session.kind,
            permission_mode: session.permission_mode,
            auto_unavailable: session.auto_unavailable,
            model: session.model.clone(),
            effort: session.effort.clone(),
            conversation: session.conversation,
            was_running: session.was_running,
            resume_attempts: session.resume_attempts,
            lost_to_oom: session.lost_to_oom,
            in_turn: session.in_turn,
            interrupted_at: session.interrupted_at,
            task_from: session.task_from.clone(),
        }
    }

    /// Restore a live [`Session`] from its persisted form (shared by the catalog's legacy
    /// migration path and the per-project state file).
    pub fn into_session(self) -> Session {
        let label = match (self.title, self.label) {
            (Some(t), _) => SessionLabel::Named(t),
            (None, Some(l)) if !l.is_empty() => SessionLabel::Derived(l),
            (None, _) => SessionLabel::Pending,
        };
        let mut session = Session::restored_of_kind(
            SessionId::from_uuid(self.id),
            Self::stored_to_location(self.worktree_dir),
            label,
            self.mode.into(),
            // A **constructor argument**, alongside the other identity fields — not assigned
            // afterwards the way `archived` is on the line below. `Session::provider` has no
            // setter and no mutation path by design (FR-001, FR-005), and this struct's fields
            // being `pub` means an assignment here would look like compliance and be the opposite.
            self.provider.into(),
            // A constructor argument for the same reason as `provider`: fixed for life (FR-002).
            self.kind,
        );
        session.archived = self.archived;
        session.attention_seq = self.attention_seq;
        session.unread = self.unread;
        // A record with a depth stored its role too; one without either is filled by the daemon
        // after load with the migration default (spec 2414 FR-007).
        session.standing = self
            .depth
            .map(|depth| Standing::stored(self.role.unwrap_or(Role::Worker), Depth(depth)));
        session.origin = self
            .origin
            .map(|id| crate::sessions::origin::SessionOrigin {
                id: SessionId::from_uuid(id),
                status: crate::sessions::origin::OriginStatus::Known,
            });
        session.origin_rejected = self.origin_rejected;
        session.agents = self.agents;
        // The daemon that recorded a run as running is gone, so its stop report cannot arrive
        // (feature 552, FR-005).
        session.in_turn = self.in_turn;
        session.interrupted_at = self.interrupted_at;
        session.stop_agent_runs();
        session.main = self.main;
        session.permission_mode = self.permission_mode;
        session.auto_unavailable = self.auto_unavailable;
        session.model = self.model;
        session.effort = self.effort;
        session.conversation = self.conversation;
        session.was_running = self.was_running;
        session.resume_attempts = self.resume_attempts;
        session.lost_to_oom = self.lost_to_oom;
        session.task_from = self.task_from;
        session
    }
}

impl StoredCatalog {
    fn from_workspace(ws: &Workspace) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            last_active: ws.active.clone(),
            projects: ws
                .projects
                .iter()
                .map(|p| StoredProject {
                    path: p.path.clone(),
                    display_name: p.display_name.clone(),
                    is_git_repo: p.is_git_repo,
                    // Never re-emitted (`skip_serializing`) — populating them here is harmless
                    // and keeps this method a straightforward mirror of `into_workspace`, but the
                    // per-project state file (see `save`) is what actually persists this data now.
                    sessions: ws
                        .sessions
                        .get(&p.path)
                        .map(|list| list.iter().map(StoredSession::from_session).collect())
                        .unwrap_or_default(),
                    worktree_display_names: ws
                        .worktree_names
                        .get(&p.path)
                        .cloned()
                        .unwrap_or_default(),
                    area: p.area.clone(),
                })
                .collect(),
        }
    }

    /// Consume the catalog into a [`Workspace`]. `sessions`/`worktree_names` are populated from
    /// whatever each `StoredProject` still carries embedded — for a post-split save that's always
    /// empty (bugfix BUG-001: `skip_serializing`); for a pre-split file it's the real data, and
    /// serves as the one-time migration seed `JsonFileStore::load` falls back to when a project's
    /// own state file does not exist yet.
    fn into_workspace(self) -> Workspace {
        let mut sessions: BTreeMap<PathBuf, Vec<Session>> = BTreeMap::new();
        let mut worktree_names: BTreeMap<PathBuf, BTreeMap<String, String>> = BTreeMap::new();
        let projects: Vec<Project> = self
            .projects
            .into_iter()
            .map(|p| {
                let restored: Vec<Session> = p
                    .sessions
                    .into_iter()
                    .map(StoredSession::into_session)
                    .collect();
                if !restored.is_empty() {
                    sessions.insert(p.path.clone(), restored);
                }
                if !p.worktree_display_names.is_empty() {
                    worktree_names.insert(p.path.clone(), p.worktree_display_names);
                }
                Project {
                    path: p.path,
                    display_name: p.display_name,
                    is_git_repo: p.is_git_repo,
                    // Availability is not persisted; assume available until the caller
                    // refreshes it against the filesystem (FR-022).
                    availability: Availability::Available,
                    area: p.area,
                }
            })
            .collect();

        // A `last_active` that does not match a known project is treated as no active
        // project (storage-schema contract).
        let active = self
            .last_active
            .filter(|path| projects.iter().any(|p| &p.path == path));

        Workspace {
            projects,
            active,
            sessions,
            worktree_names,
            // 016 BUG-002: same as `foreground_by_project` below — per project, never in the
            // catalog, filled in by `load` from each project's own state file.
            included_worktrees: BTreeMap::new(),
            // Feature 025: never carried by the catalog itself. It lives in each project's own
            // state file and is filled in by `load` after this, alongside that project's sessions.
            foreground_by_project: BTreeMap::new(),
            // Never persisted at all — it describes this run's reading of the disk (FR-011).
            unreadable_projects: BTreeSet::new(),
            // Feature 484: per project, filled in by `load` from each project's own state file.
            pane_layouts: BTreeMap::new(),
            // Feature 491: per project, filled in by `load` from each project's own state file.
            bindings: BTreeMap::new(),
            // Feature 533: per project, filled in by `load` from each project's own state file.
            issue_sources: BTreeMap::new(),
            // Spec 1857: likewise; the legacy catalog fallback leaves them empty.
            worktree_ids: BTreeMap::new(),
            worktree_parents: BTreeMap::new(),
            worktree_roles: BTreeMap::new(),
        }
    }
}

/// The on-disk shape of one project's own state (bugfix BUG-001): sessions and worktree
/// display-name overrides, addressed by [`project_id`] rather than nested under the catalog.
/// Same forward-compatibility rules as the catalog (unknown fields ignored, every omitted field
/// defaults, `schema_version` included — FR-012c).
#[derive(Debug, Default, Serialize, Deserialize)]
struct StoredProjectState {
    /// Missing → `0` (002 BUG-006, FR-012c), for the reasons [`StoredCatalog::schema_version`]
    /// records, with the same warning for a future migration gate: `0` means *unknown*, not
    /// *older than v1*. Here the cost of requiring it was worse than a reset: the project was
    /// marked unreadable (029 FR-011), its file was never rewritten, and so the loss recurred on
    /// every launch. Saves still write [`SCHEMA_VERSION`].
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    sessions: Vec<StoredSession>,
    #[serde(default)]
    worktree_display_names: BTreeMap<String, String>,
    /// The session this project was last showing (feature 025, FR-001).
    ///
    /// `#[serde(default)]` and no `schema_version` bump, for the reason recorded above for the
    /// BUG-001 split: a file written before this field existed loads with `None`, which means "no
    /// memory" and is exactly today's behaviour; a file carrying it, read by an older build, has
    /// one unknown field that `serde` ignores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_session: Option<SessionId>,
    /// Worktrees outside `.claude/worktrees/` this project shows anyway (016 BUG-002, FR-030).
    ///
    /// `#[serde(default)]` and no `schema_version` bump, for the reason `last_session` records: a
    /// file written before this field existed loads with none, which is exactly today's behaviour,
    /// and an older build reading one that carries it ignores an unknown field.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    included_worktrees: Vec<PathBuf>,
    /// Read and ignored (feature 552, FR-010): worktree provenance, written by features 029 to
    /// 582. Never written back, so a file that carried it is rewritten without it.
    #[serde(default, skip_serializing)]
    #[allow(dead_code)]
    created_worktrees: Vec<String>,
    /// Read and ignored (feature 552, FR-010): the one-time provenance backfill marker.
    #[serde(default, skip_serializing)]
    #[allow(dead_code)]
    provenance_migrated: bool,
    /// The project's terminal-pane layout (feature 484, FR-013), in the form of
    /// contracts/pane-layout-file.md.
    ///
    /// `#[serde(default)]` and no `schema_version` bump, for the reason `last_session` records. It
    /// is held as a raw JSON value, not a typed one, so that a layout from a newer build, or one
    /// that is malformed, fails *this field only* when it is read (FR-014): typed, one bad shape
    /// would fail the whole file and mark the project unreadable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pane_layout: Option<serde_json::Value>,
    /// Which daemon each worktree runs on (feature 491, FR-003, FR-006): worktree `dir_name` to
    /// daemon id, with the reserved key `""` for the Default location.
    ///
    /// `#[serde(default)]` and no `schema_version` bump, for the reason `last_session` records;
    /// omitted when empty so a file nobody bound anything in stays byte-for-byte what it was.
    /// Entries naming an id the registry no longer holds are kept: they read as "no daemon" and are
    /// never rewritten (FR-014).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    bindings: BTreeMap<String, DaemonId>,
    /// The issue source the add-worktree dialog last used in this project (feature 533, FR-016).
    ///
    /// `#[serde(default)]` and no `schema_version` bump, for the reason `last_session` records:
    /// `None` reads as GitHub, which is the dialog before the field existed, and an older build
    /// reading a file that carries it ignores one unknown field. Written by the client alone
    /// ([`ProjectStore::save_issue_source`]), like `bindings`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_issue_source"
    )]
    issue_source: Option<crate::trackers::jira::IssueProvider>,
    /// The stable id of each worktree (spec 1857, FR-014): `dir_name` to id.
    ///
    /// `#[serde(default)]`, omitted when empty and no `schema_version` bump, for the reason
    /// `last_session` records; a file without it loads with none and ids are minted lazily on the
    /// first worktree refresh (`contracts/storage-parent.md`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    worktree_ids: BTreeMap<String, WorktreeId>,
    /// The parent link of each child worktree (spec 1857), keyed by the child's id; same
    /// serialization rules as `worktree_ids`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    worktree_parents: BTreeMap<WorktreeId, ParentLink>,
    /// The role and depth of each worktree created with no parent link (spec 2414 D3), keyed by
    /// id; same serialization rules as `worktree_ids`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    worktree_roles: BTreeMap<WorktreeId, Standing>,
}

/// A stored issue source this build cannot read is no memory (feature 533, FR-016): it reads as
/// GitHub, and does not fail the whole file, which also holds the project's sessions.
fn lenient_issue_source<'de, D>(
    d: D,
) -> Result<Option<crate::trackers::jira::IssueProvider>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).ok())
}

impl StoredProjectState {
    fn from_workspace(ws: &Workspace, project_path: &Path) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            sessions: ws
                .sessions
                .get(project_path)
                .map(|list| list.iter().map(StoredSession::from_session).collect())
                .unwrap_or_default(),
            worktree_display_names: ws
                .worktree_names
                .get(project_path)
                .cloned()
                .unwrap_or_default(),
            last_session: ws.foreground_by_project.get(project_path).copied(),
            included_worktrees: ws
                .included_worktrees
                .get(project_path)
                .cloned()
                .unwrap_or_default(),
            created_worktrees: Vec::new(),
            provenance_migrated: false,
            pane_layout: ws
                .pane_layouts
                .get(project_path)
                .map(PaneLayout::to_json_value),
            bindings: ws.bindings.get(project_path).cloned().unwrap_or_default(),
            issue_source: ws.issue_sources.get(project_path).copied(),
            worktree_ids: ws
                .worktree_ids
                .get(project_path)
                .cloned()
                .unwrap_or_default(),
            worktree_parents: ws
                .worktree_parents
                .get(project_path)
                .cloned()
                .unwrap_or_default(),
            worktree_roles: ws
                .worktree_roles
                .get(project_path)
                .cloned()
                .unwrap_or_default(),
        }
    }
}

/// How a single project's state file resolved (bugfix BUG-001; mirrors [`LoadStatus`] but scoped
/// to one project rather than the whole catalog, per FR-012a's fault-isolation guarantee).
#[allow(clippy::large_enum_variant)] // a transient load result, never stored in a collection
enum ProjectStateLoad {
    /// The file existed and parsed — its data is authoritative for this project.
    Found(StoredProjectState),
    /// No state file exists yet for this project — the caller falls back to whatever the
    /// catalog's own legacy-migration fields carry (empty for a project that never had one).
    Missing,
    /// The file existed but did not parse (or could not be read for another reason) — degrades
    /// to empty for this project only (research R8's precedent, scoped down by FR-012a: a fault
    /// here MUST NOT touch the catalog or any other project's state).
    Corrupt,
}

/// A stable, filesystem-safe identifier for a project's own state file, derived from its
/// canonical path (bugfix BUG-001). Deterministic within one build of this app: `DefaultHasher`
/// uses fixed keys (unlike `RandomState`), so the same path always yields the same id for as
/// long as the app's Rust toolchain doesn't change its standard hasher algorithm — a change there
/// would only orphan existing per-project files (degrading them to empty on next load, same as
/// any other missing-file case), never crash or corrupt data.
fn project_id(path: &Path) -> String {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The id a project's files are named with (`projects/<id>.json`), for a sibling store that keys
/// a file by project: the Jira token file (feature 533, contracts/jira-connection.md §3).
pub fn project_id_of(path: &Path) -> String {
    project_id(path)
}

/// The directory the Jira token files live in: `<data_dir>/jira` (feature 533,
/// contracts/jira-connection.md §3).
pub fn jira_token_dir() -> Option<PathBuf> {
    crate::platform::paths::data_subdir("jira")
}

/// The token file of `project` in `dir`: `<dir>/<project_id_of(project)>.token`.
pub fn jira_token_path(dir: &Path, project: &Path) -> PathBuf {
    dir.join(jira_token_file_name(project))
}

/// The token file's name alone, for `owner_only::write`.
pub fn jira_token_file_name(project: &Path) -> String {
    format!("{}.token", project_id(project))
}

/// The file `project`'s advanced Jira mode and last run query are remembered in, beside its token:
/// `<dir>/<project_id_of(project)>.query.json` (feature 1186, FR-013).
pub fn jira_query_path(dir: &Path, project: &Path) -> PathBuf {
    dir.join(jira_query_file_name(project))
}

/// The remembered query file's name alone, for `owner_only::write`.
pub fn jira_query_file_name(project: &Path) -> String {
    format!("{}.query.json", project_id(project))
}

/// The directory the remembered GitHub selector files live in: `<data_dir>/github` (feature 1400,
/// contracts/source-and-storage.md §5).
pub fn github_selector_dir() -> Option<PathBuf> {
    crate::platform::paths::data_subdir("github")
}

/// The file `project`'s GitHub selector is remembered in: `<dir>/<project_id_of(project)>.selector.json`
/// (feature 1400, FR-021).
pub fn github_selector_path(dir: &Path, project: &Path) -> PathBuf {
    dir.join(github_selector_file_name(project))
}

/// The remembered selector file's name alone, for `owner_only::write`.
pub fn github_selector_file_name(project: &Path) -> String {
    format!("{}.selector.json", project_id(project))
}

/// Path of the temporary file used for an atomic write to `path`.
///
/// Unique per call, not derived from `path` alone (T153, BUG-025). A staging path that only the
/// target decides is *shared* by every writer of that target: two of them open it with
/// `O_TRUNC` before either has written, and the shorter document lands over the longer one's
/// bytes. Rename-atomicity does not help — by the time either renames, the single staging file
/// already holds the mixture. The process id separates writers in different processes; the
/// counter separates threads and successive writes within one.
pub(crate) fn temp_path_for(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nonce = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().unwrap_or_else(|| OsStr::new("state.json"));
    let mut staging = name.to_os_string();
    staging.push(format!(".{}.{nonce}.tmp", std::process::id()));
    path.with_file_name(staging)
}

/// Read `path` and parse it; a missing or unreadable file yields `T::default()` and is left where
/// it is, an unparseable one is kept aside as `<name>.corrupt` and `T::default()` loads.
fn read_or_quarantine<T: Default, E>(path: &Path, parse: impl FnOnce(&str) -> Result<T, E>) -> T {
    let Ok(text) = std::fs::read_to_string(path) else {
        return T::default();
    };
    parse(&text).unwrap_or_else(|_| {
        let mut aside = path.as_os_str().to_os_string();
        aside.push(".corrupt");
        let _ = std::fs::rename(path, PathBuf::from(aside));
        T::default()
    })
}

/// Path a corrupt file at `path` is moved to before recovery.
pub(crate) fn backup_path_for(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

/// Hold the exclusive lock that serialises read-modify-write cycles on one project's state file
/// (feature 491): the daemon's `save` and the client's `save_binding` both rewrite it. A sidecar,
/// because the write replaces the file by rename, so a lock on it would be on a dead inode.
fn lock_project_state(path: &Path) -> io::Result<std::fs::File> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(path.with_extension("json.lock"))?;
    lock.lock()?;
    Ok(lock)
}

/// Write `state` to `path` atomically (temp file in the same directory, then rename), creating
/// the parent directory if needed. Shared by every per-project state write.
fn write_project_state(path: &Path, state: &StoredProjectState, durable: bool) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(state)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    write_atomic_with(path, &json, durable)
}

/// Write `json` to a fresh staging file beside `target`, then rename it over `target`. On either
/// failure the staging file is removed rather than left behind: staging paths are unique per write
/// now (T153), so a leaked one is a file nobody will ever reuse or clean up.
pub fn write_atomic(target: &Path, json: &str) -> io::Result<()> {
    write_atomic_with(target, json, false)
}

/// [`write_atomic`], and when `durable` the staged bytes and then the rename are synced to disk, so
/// a power loss leaves the old whole file or the new one, never a lost resume-attempt count
/// (#2383, contracts/resume.md step 4). Only that write asks for it: an fsync on every catalog
/// write delayed the second of two back-to-back session starts past the conversation binder's
/// first poll.
pub fn write_atomic_with(target: &Path, json: &str, durable: bool) -> io::Result<()> {
    use std::io::Write;
    let temp = &temp_path_for(target);
    let staged = std::fs::File::create(temp).and_then(|mut f| {
        f.write_all(json.as_bytes())?;
        if durable {
            f.sync_all()?;
        }
        Ok(())
    });
    if let Err(err) = staged {
        let _ = std::fs::remove_file(temp);
        return Err(err);
    }
    if let Err(err) = std::fs::rename(temp, target) {
        let _ = std::fs::remove_file(temp);
        return Err(err);
    }
    // The rename itself is durable only once the directory is synced (Unix; Windows cannot open one).
    #[cfg(unix)]
    if durable {
        if let Some(dir) = target.parent().filter(|d| !d.as_os_str().is_empty()) {
            // Best effort: some mounts reject fsync on a directory, and the file is already in place.
            let _ = std::fs::File::open(dir).and_then(|d| d.sync_all());
        }
    }
    Ok(())
}

/// Load one project's state file at `path` (bugfix BUG-001). Never fails: see
/// [`ProjectStateLoad`].
fn load_project_state(path: &Path) -> ProjectStateLoad {
    let contents = match std::fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return ProjectStateLoad::Missing,
        Err(_) => return ProjectStateLoad::Corrupt,
    };
    match serde_json::from_str::<StoredProjectState>(&contents) {
        Ok(state) => ProjectStateLoad::Found(state),
        // Corrupt: recover to empty for this project only (FR-012a), and leave the file exactly
        // as found (029 FR-011). It used to be renamed aside here, which preserved the bytes but
        // hid the damage from the *next* reader of the same store — the daemon the client has just
        // spawned reads a merely missing file, marks nothing unreadable, and runs the one-time
        // FR-006 backfill against evidence that has just been discarded, writing its done-marker.
        // Leaving the file in place makes every reader reach the same verdict, and [`save`] then
        // declines to overwrite it.
        Err(_) => ProjectStateLoad::Corrupt,
    }
}

/// The file stem of `location`'s setup files: `default` or `wt-<dir_name>`.
fn setup_stem(location: &SessionLocation) -> String {
    match location {
        SessionLocation::Default => "default".to_owned(),
        SessionLocation::Worktree(dir) => format!("wt-{dir}"),
    }
}

/// The location a setup file stem names; `None` for a stem that is neither.
fn setup_location(stem: &str) -> Option<SessionLocation> {
    match stem {
        "default" => Some(SessionLocation::Default),
        _ => stem
            .strip_prefix("wt-")
            .filter(|dir| !dir.is_empty())
            .map(|dir| SessionLocation::Worktree(dir.to_owned())),
    }
}

/// One location's setup output as kept on disk (feature 1289, FR-021): the index of its first
/// line, which is also how many lines were dropped before it, and the lines.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SetupLog {
    pub first_line: u64,
    pub lines: Vec<String>,
}

/// The header line of a setup log, followed by the index of its first line.
const SETUP_LOG_HEADER: &str = "#micold-setup-log first_line=";

impl SetupLog {
    /// Read a log: the header, when there is one, then a line per output line. A log with no
    /// header starts at line 0.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut lines = text.lines();
        let mut first_line = 0;
        let mut kept = Vec::new();
        if let Some(head) = lines.next() {
            match head
                .strip_prefix(SETUP_LOG_HEADER)
                .and_then(|n| n.parse().ok())
            {
                Some(n) => first_line = n,
                None => kept.push(head.to_owned()),
            }
        }
        kept.extend(lines.map(str::to_owned));
        Self {
            first_line,
            lines: kept,
        }
    }

    /// The log as written: the header, then each line.
    #[must_use]
    pub fn render(&self) -> String {
        let mut text = format!("{SETUP_LOG_HEADER}{}\n", self.first_line);
        for line in &self.lines {
            text.push_str(line);
            text.push('\n');
        }
        text
    }
}

/// One location's stored setup: its last run's record and output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSetup {
    pub location: SessionLocation,
    pub run: crate::workspaces::setup::SetupRun,
    pub log: SetupLog,
}

/// The production [`ProjectStore`]: a JSON file in the per-user data directory, plus one sibling
/// state file per known project (bugfix BUG-001).
#[derive(Debug, Clone)]
pub struct JsonFileStore {
    path: PathBuf,
}

impl JsonFileStore {
    /// Read-modify-write one field of a project's state file under its lock, for the fields the
    /// client writes alone (a binding, the issue source).
    ///
    /// A missing file is refused rather than created: a state file with only that field in it
    /// would be authoritative on the next load and hide the sessions a pre-split catalog still
    /// carries. A corrupt one is refused for the reason `save` skips it.
    fn edit_existing_state(
        &self,
        project_path: &Path,
        edit: impl FnOnce(&mut StoredProjectState),
    ) -> io::Result<()> {
        let path = self.project_state_path(project_path);
        let _lock = lock_project_state(&path)?;
        let mut state = match load_project_state(&path) {
            ProjectStateLoad::Found(state) => state,
            ProjectStateLoad::Missing | ProjectStateLoad::Corrupt => {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "the project's state file is not readable yet",
                ));
            }
        };
        edit(&mut state);
        write_project_state(&path, &state, false)
    }

    /// A store backed by an explicit file path (used by tests with a temp directory).
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// A store at the conventional per-user location: `<data_dir>/projects.json`, where
    /// `data_dir` is resolved by `directories` (XDG / Application Support / AppData). The
    /// application tuple MUST stay stable across releases (storage-schema contract).
    /// Returns `None` if no home/data directory can be determined.
    pub fn default_location() -> Option<Self> {
        crate::platform::paths::data_subdir("projects.json").map(Self::at)
    }

    /// Move an unreadable catalog aside and say where it went (002 BUG-007).
    ///
    /// Never over an earlier copy: a second recovery that renamed onto `projects.json.bak` would
    /// destroy the list the first recovery's notice told the user to restore from. So the first
    /// free name of `projects.json.bak`, `projects.json.bak.2`, … is used. `None` when the rename
    /// failed (or, absurdly, every name is taken) — the caller then has no copy to name.
    fn preserve_unreadable(&self) -> Option<PathBuf> {
        const MAX_COPIES: u32 = 100;
        let first = backup_path_for(&self.path);
        let target = std::iter::once(first.clone())
            .chain((2..=MAX_COPIES).map(|n| {
                let mut name = first.as_os_str().to_os_string();
                name.push(format!(".{n}"));
                PathBuf::from(name)
            }))
            // Only a name that is certainly absent is free: a stat that fails for any other reason
            // may be hiding an earlier copy, and `rename` would replace it.
            .find(|candidate| {
                matches!(std::fs::symlink_metadata(candidate), Err(err) if err.kind() == io::ErrorKind::NotFound)
            })?;
        std::fs::rename(&self.path, &target).ok()?;
        Some(target)
    }

    /// Directory holding every project's own state file (bugfix BUG-001): a `projects/`
    /// subdirectory next to the catalog file.
    fn project_state_dir(&self) -> PathBuf {
        match self.path.parent() {
            Some(parent) => parent.join("projects"),
            None => PathBuf::from("projects"),
        }
    }

    /// The state file for a specific project, addressed by [`project_id`] (bugfix BUG-001).
    /// `pub` so tests can locate it directly without duplicating the naming scheme.
    pub fn project_state_path(&self, project_path: &Path) -> PathBuf {
        self.project_state_dir()
            .join(format!("{}.json", project_id(project_path)))
    }

    /// Directory holding every project's review comments (feature 482): `reviews/` beside
    /// `projects/`.
    fn reviews_dir(&self) -> PathBuf {
        match self.path.parent() {
            Some(parent) => parent.join("reviews"),
            None => PathBuf::from("reviews"),
        }
    }

    /// A project's review file, addressed by [`project_id`]. `pub` so tests can find it.
    pub fn reviews_path(&self, project_path: &Path) -> PathBuf {
        self.reviews_dir()
            .join(format!("{}.json", project_id(project_path)))
    }

    /// Load a project's review comments (feature 482). Never fails: a missing file is an empty
    /// review; an unparseable one is kept aside as `<name>.corrupt` and an empty review loads.
    pub fn load_reviews(&self, project_path: &Path) -> ReviewFile {
        let path = self.reviews_path(project_path);
        read_or_quarantine(&path, ReviewFile::from_json)
    }

    /// Write a project's review comments atomically (temp file, then rename).
    pub fn save_reviews(&self, project_path: &Path, file: &ReviewFile) -> io::Result<()> {
        let path = self.reviews_path(project_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_atomic(&path, &file.to_json())
    }

    /// Delete a project's review file (feature 482, W11). An already-absent file is success.
    pub fn remove_reviews(&self, project_path: &Path) -> io::Result<()> {
        match std::fs::remove_file(self.reviews_path(project_path)) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        }
    }

    /// Directory holding every project's run groups (feature 483): `runs/` beside `reviews/`.
    fn runs_dir(&self) -> PathBuf {
        self.sibling_dir("runs")
    }

    /// The directory `name` beside the catalog file, where the per-project files of one kind live.
    fn sibling_dir(&self, name: &str) -> PathBuf {
        match self.path.parent() {
            Some(parent) => parent.join(name),
            None => PathBuf::from(name),
        }
    }

    /// A project's runs file, addressed by [`project_id`]. `pub` so tests can find it.
    pub fn runs_path(&self, project_path: &Path) -> PathBuf {
        self.runs_dir()
            .join(format!("{}.json", project_id(project_path)))
    }

    /// Load a project's run groups (feature 483). Never fails: a missing file is no groups; an
    /// unparseable one is kept aside as `<name>.corrupt` and no groups load.
    pub fn load_runs(&self, project_path: &Path) -> RunsFile {
        let path = self.runs_path(project_path);
        read_or_quarantine(&path, RunsFile::from_json)
    }

    /// Write a project's run groups atomically (temp file, then rename).
    pub fn save_runs(&self, project_path: &Path, file: &RunsFile) -> io::Result<()> {
        let path = self.runs_path(project_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_atomic(&path, &file.to_json())
    }

    /// A project's sidebar layout file (feature 1786): `layouts/<project id>.json` beside `runs/`,
    /// written by the retired desktop app (#1959) and only deleted now.
    /// `pub` so tests can find it.
    pub fn layouts_path(&self, project_path: &Path) -> PathBuf {
        self.sibling_dir("layouts")
            .join(format!("{}.json", project_id(project_path)))
    }

    /// Delete a project's sidebar layout (feature 1786): it goes with a forgotten project, so the
    /// same path added again starts with no groups. A missing file is not an error.
    pub fn remove_layout(&self, project_path: &Path) -> io::Result<()> {
        match std::fs::remove_file(self.layouts_path(project_path)) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        }
    }

    /// Delete a project's runs file (feature 483, W5). An already-absent file is success.
    pub fn remove_runs(&self, project_path: &Path) -> io::Result<()> {
        match std::fs::remove_file(self.runs_path(project_path)) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        }
    }

    /// Directory holding every project's setup records and logs, and the run id counter
    /// (feature 1289): `setup/` beside `runs/`.
    pub fn setup_dir(&self) -> PathBuf {
        self.sibling_dir("setup")
    }

    /// The file holding the next setup run id, unique across the daemon (data-model §RunId).
    pub fn setup_counter_path(&self) -> PathBuf {
        self.setup_dir().join("next_run_id")
    }

    /// One project's setup folder, addressed by [`project_id`].
    fn setup_project_dir(&self, project_path: &Path) -> PathBuf {
        self.setup_dir().join(project_id(project_path))
    }

    /// The last setup run's record at `location`: `<stem>.json`, the stem `default` or
    /// `wt-<dir_name>`.
    pub fn setup_record_path(&self, project_path: &Path, location: &SessionLocation) -> PathBuf {
        self.setup_project_dir(project_path)
            .join(format!("{}.json", setup_stem(location)))
    }

    /// The last setup run's output at `location`: `<stem>.log`, one line per output line after a
    /// header naming the first line's index ([`SetupLog`]).
    pub fn setup_log_path(&self, project_path: &Path, location: &SessionLocation) -> PathBuf {
        self.setup_project_dir(project_path)
            .join(format!("{}.log", setup_stem(location)))
    }

    /// The next setup run id stored, `None` when there is none or it does not parse.
    pub fn load_setup_counter(&self) -> Option<u64> {
        std::fs::read_to_string(self.setup_counter_path())
            .ok()?
            .trim()
            .parse()
            .ok()
    }

    /// Store the next setup run id, atomically.
    pub fn save_setup_counter(&self, next: u64) -> io::Result<()> {
        std::fs::create_dir_all(self.setup_dir())?;
        write_atomic(&self.setup_counter_path(), &next.to_string())
    }

    /// Every location of `project` with a setup record, with its record and log. Never fails: a
    /// record that does not parse is kept aside as `<name>.corrupt` and skipped; a missing or
    /// unreadable log is empty.
    pub fn load_setup(&self, project_path: &Path) -> Vec<StoredSetup> {
        let Ok(entries) = std::fs::read_dir(self.setup_project_dir(project_path)) else {
            return Vec::new();
        };
        let mut stored = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension() != Some(OsStr::new("json")) {
                continue;
            }
            let Some(location) = path
                .file_stem()
                .and_then(OsStr::to_str)
                .and_then(setup_location)
            else {
                continue;
            };
            let run: Option<crate::workspaces::setup::SetupRun> =
                read_or_quarantine(&path, |text| serde_json::from_str(text).map(Some));
            if let Some(run) = run {
                let log = std::fs::read_to_string(path.with_extension("log"))
                    .map(|text| SetupLog::parse(&text))
                    .unwrap_or_default();
                stored.push(StoredSetup { location, run, log });
            }
        }
        stored
    }

    /// Write the setup record at `location` atomically.
    pub fn save_setup_record(
        &self,
        project_path: &Path,
        location: &SessionLocation,
        run: &crate::workspaces::setup::SetupRun,
    ) -> io::Result<()> {
        let path = self.setup_record_path(project_path, location);
        std::fs::create_dir_all(self.setup_project_dir(project_path))?;
        let json = serde_json::to_string_pretty(run)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        write_atomic(&path, &json)
    }

    /// Replace the setup log at `location` with `log`, atomically (a new run, or a compaction).
    pub fn write_setup_log(
        &self,
        project_path: &Path,
        location: &SessionLocation,
        log: &SetupLog,
    ) -> io::Result<()> {
        std::fs::create_dir_all(self.setup_project_dir(project_path))?;
        write_atomic(&self.setup_log_path(project_path, location), &log.render())
    }

    /// Add `lines` at the end of the setup log at `location`.
    pub fn append_setup_log(
        &self,
        project_path: &Path,
        location: &SessionLocation,
        lines: &[String],
    ) -> io::Result<()> {
        use std::io::Write;
        std::fs::create_dir_all(self.setup_project_dir(project_path))?;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.setup_log_path(project_path, location))?;
        let mut text = String::new();
        for line in lines {
            text.push_str(line);
            text.push('\n');
        }
        file.write_all(text.as_bytes())
    }

    /// Delete the setup record and log at `location`, or, with `None`, the project's whole setup
    /// folder (a worktree delete, a project removal). Already absent is success.
    pub fn remove_setup(
        &self,
        project_path: &Path,
        location: Option<&SessionLocation>,
    ) -> io::Result<()> {
        let absent_ok = |result: io::Result<()>| match result {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        };
        match location {
            Some(location) => {
                absent_ok(std::fs::remove_file(
                    self.setup_record_path(project_path, location),
                ))?;
                absent_ok(std::fs::remove_file(
                    self.setup_log_path(project_path, location),
                ))
            }
            None => absent_ok(std::fs::remove_dir_all(
                self.setup_project_dir(project_path),
            )),
        }
    }

    /// Delete a project's per-project state file when the project is forgotten (feature 014,
    /// FR-005). An already-absent file is success — forgetting a project that never had a state
    /// file (no sessions/overrides) is not an error, and the call is idempotent. Removing this
    /// file is what makes the discarded session metadata durable: `save` only (re)writes state
    /// files for projects still in the catalog, so without this the forgotten project's file would
    /// linger and could be reloaded if the folder were re-opened (FR-012). This file lives in the
    /// application's own data directory, never inside the project folder (so FR-006 is untouched).
    pub fn remove_project_state(&self, project_path: &Path) -> io::Result<()> {
        let path = self.project_state_path(project_path);
        // The lock sidecar (feature 491) goes with it; best effort, it holds nothing.
        let _ = std::fs::remove_file(path.with_extension("json.lock"));
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err),
        }
    }
}

impl ProjectStore for JsonFileStore {
    fn setup_files(&self) -> Option<&JsonFileStore> {
        Some(self)
    }

    fn load_reviews(&self, project_path: &Path) -> ReviewFile {
        JsonFileStore::load_reviews(self, project_path)
    }

    fn save_reviews(&self, project_path: &Path, file: &ReviewFile) -> io::Result<()> {
        JsonFileStore::save_reviews(self, project_path, file)
    }

    fn remove_reviews(&self, project_path: &Path) -> io::Result<()> {
        JsonFileStore::remove_reviews(self, project_path)
    }

    fn load_runs(&self, project_path: &Path) -> RunsFile {
        JsonFileStore::load_runs(self, project_path)
    }

    fn save_runs(&self, project_path: &Path, file: &RunsFile) -> io::Result<()> {
        JsonFileStore::save_runs(self, project_path, file)
    }

    fn remove_runs(&self, project_path: &Path) -> io::Result<()> {
        JsonFileStore::remove_runs(self, project_path)
    }

    fn remove_layout(&self, project_path: &Path) -> io::Result<()> {
        JsonFileStore::remove_layout(self, project_path)
    }

    /// Delegate to the inherent method (fully-qualified so it never re-enters this trait method).
    fn remove_project_state(&self, project_path: &Path) -> io::Result<()> {
        JsonFileStore::remove_project_state(self, project_path)
    }

    fn is_missing(&self) -> bool {
        matches!(std::fs::symlink_metadata(&self.path), Err(err) if err.kind() == io::ErrorKind::NotFound)
    }

    fn save_binding(&self, project_path: &Path, key: &str, daemon: DaemonId) -> io::Result<()> {
        self.edit_existing_state(project_path, |state| {
            state.bindings.insert(key.to_string(), daemon);
        })
    }

    fn save_issue_source(
        &self,
        project_path: &Path,
        source: crate::trackers::jira::IssueProvider,
    ) -> io::Result<()> {
        self.edit_existing_state(project_path, |state| state.issue_source = Some(source))
    }

    fn remove_binding(&self, project_path: &Path, key: &str) -> io::Result<()> {
        let path = self.project_state_path(project_path);
        let _lock = lock_project_state(&path)?;
        let ProjectStateLoad::Found(mut state) = load_project_state(&path) else {
            return Ok(());
        };
        if state.bindings.remove(key).is_none() {
            return Ok(());
        }
        write_project_state(&path, &state, false)
    }

    fn load(&self) -> LoadOutcome {
        let mut preserved = None;
        let (status, stored) = match std::fs::read_to_string(&self.path) {
            Ok(contents) => match serde_json::from_str::<StoredCatalog>(&contents) {
                Ok(stored) => (LoadStatus::Loaded, stored),
                Err(_) => {
                    // Corrupt: preserve the bad file (best-effort) and recover to empty.
                    preserved = self.preserve_unreadable();
                    (
                        LoadStatus::Recovered,
                        StoredCatalog {
                            schema_version: SCHEMA_VERSION,
                            last_active: None,
                            projects: Vec::new(),
                        },
                    )
                }
            },
            Err(err) if err.kind() == io::ErrorKind::NotFound => (
                LoadStatus::Missing,
                StoredCatalog {
                    schema_version: SCHEMA_VERSION,
                    last_active: None,
                    projects: Vec::new(),
                },
            ),
            // Unreadable for any other reason — bytes that are not UTF-8, a file this user may not
            // read: recover rather than crash (Principle IV), and move it aside exactly as a parse
            // failure is (002 BUG-007). Left in place, the next save would write the empty
            // catalog over the only copy of the list.
            Err(_) => {
                preserved = self.preserve_unreadable();
                (
                    LoadStatus::Recovered,
                    StoredCatalog {
                        schema_version: SCHEMA_VERSION,
                        last_active: None,
                        projects: Vec::new(),
                    },
                )
            }
        };

        // Legacy fallback: whatever `sessions`/`worktree_display_names` a pre-split catalog
        // still carries embedded (bugfix BUG-001) — empty for any post-split save.
        let mut workspace = stored.into_workspace();

        // Each project's own state file is authoritative once it exists; a fault loading one is
        // isolated to that project and never affects the catalog or any other project (FR-012a).
        for project in &workspace.projects {
            let state_path = self.project_state_path(&project.path);
            match load_project_state(&state_path) {
                ProjectStateLoad::Found(state) => {
                    if state.sessions.is_empty() {
                        workspace.sessions.remove(&project.path);
                    } else {
                        let restored = state
                            .sessions
                            .into_iter()
                            .map(StoredSession::into_session)
                            .collect();
                        workspace.sessions.insert(project.path.clone(), restored);
                    }
                    if state.worktree_display_names.is_empty() {
                        workspace.worktree_names.remove(&project.path);
                    } else {
                        workspace
                            .worktree_names
                            .insert(project.path.clone(), state.worktree_display_names);
                    }
                    // 016 BUG-002. Absent in a file written before the field existed, which is
                    // "nothing included" — every worktree comes from where it lives, as before.
                    if state.included_worktrees.is_empty() {
                        workspace.included_worktrees.remove(&project.path);
                    } else {
                        workspace
                            .included_worktrees
                            .insert(project.path.clone(), state.included_worktrees);
                    }
                    // Feature 025. Absent in a file written before this field existed, which is
                    // "no memory" — the behaviour this application had until now.
                    // Feature 484 (FR-014): a layout this build cannot honour is absent, and the
                    // rest of the file has already loaded.
                    match state.pane_layout.map(PaneLayout::from_json_value) {
                        Some(Some(layout)) => {
                            workspace.pane_layouts.insert(project.path.clone(), layout);
                        }
                        Some(None) => {
                            eprintln!(
                                "micold: ignoring the pane layout of {}: unreadable or from a newer version",
                                project.path.display()
                            );
                            workspace.pane_layouts.remove(&project.path);
                        }
                        None => {
                            workspace.pane_layouts.remove(&project.path);
                        }
                    }
                    if state.bindings.is_empty() {
                        workspace.bindings.remove(&project.path);
                    } else {
                        workspace
                            .bindings
                            .insert(project.path.clone(), state.bindings);
                    }
                    // Spec 1857: absent in a file written before the feature, which is "no ids and
                    // no parents yet".
                    if state.worktree_ids.is_empty() {
                        workspace.worktree_ids.remove(&project.path);
                    } else {
                        workspace
                            .worktree_ids
                            .insert(project.path.clone(), state.worktree_ids);
                    }
                    if state.worktree_parents.is_empty() {
                        workspace.worktree_parents.remove(&project.path);
                    } else {
                        workspace
                            .worktree_parents
                            .insert(project.path.clone(), state.worktree_parents);
                    }
                    if state.worktree_roles.is_empty() {
                        workspace.worktree_roles.remove(&project.path);
                    } else {
                        workspace
                            .worktree_roles
                            .insert(project.path.clone(), state.worktree_roles);
                    }
                    match state.issue_source {
                        Some(source) => {
                            workspace.issue_sources.insert(project.path.clone(), source);
                        }
                        None => {
                            workspace.issue_sources.remove(&project.path);
                        }
                    }
                    match state.last_session {
                        Some(id) => {
                            workspace
                                .foreground_by_project
                                .insert(project.path.clone(), id);
                        }
                        None => {
                            workspace.foreground_by_project.remove(&project.path);
                        }
                    }
                }
                ProjectStateLoad::Missing => {
                    // Keep whatever the legacy catalog fallback already populated (possibly
                    // nothing, for a project that never had sessions/overrides).
                }
                ProjectStateLoad::Corrupt => {
                    // The failure is named so a save does not overwrite the unreadable file.
                    workspace.unreadable_projects.insert(project.path.clone());
                    workspace.sessions.remove(&project.path);
                    workspace.worktree_names.remove(&project.path);
                    // …and shows no worktree it could only have learned about from that file.
                    workspace.included_worktrees.remove(&project.path);
                    // A project whose state cannot be read has no memory either — a launch must
                    // start normally rather than restore against sessions it could not load
                    // (feature 025, FR-010).
                    workspace.foreground_by_project.remove(&project.path);
                    workspace.pane_layouts.remove(&project.path);
                    workspace.bindings.remove(&project.path);
                    workspace.issue_sources.remove(&project.path);
                    workspace.worktree_ids.remove(&project.path);
                    workspace.worktree_parents.remove(&project.path);
                    workspace.worktree_roles.remove(&project.path);
                }
            }
        }

        LoadOutcome {
            workspace,
            status,
            preserved,
        }
    }

    fn save(&self, workspace: &Workspace) -> io::Result<()> {
        self.save_with(workspace, false)
    }

    fn save_durable(&self, workspace: &Workspace) -> io::Result<()> {
        self.save_with(workspace, true)
    }
}

impl JsonFileStore {
    fn save_with(&self, workspace: &Workspace, durable: bool) -> io::Result<()> {
        // Each project's own state is written FIRST and independently (FR-012a): a failure
        // writing one project's file never prevents another project's file (or the catalog
        // below) from being written. Doing this before the catalog write (rather than after)
        // matters for a project migrating for the first time — bugfix (2026-07-23, found by
        // code review): if the catalog were written (and its legacy fields stripped) before a
        // migrating project's own state-file write is attempted, a failure there would lose that
        // project's only copy of its data. Tracking which writes failed lets the catalog below
        // keep a fallback copy for exactly those projects.
        let mut first_err = None;
        let mut state_write_failed = vec![false; workspace.projects.len()];
        for (i, project) in workspace.projects.iter().enumerate() {
            if workspace.unreadable_projects.contains(&project.path) {
                // 029 FR-011: this run could not read this project's state, so everything held in
                // memory for it is the empty shape that failure degraded to. Writing that back
                // would overwrite the true record set with nothing, and would leave the next run
                // reading a well-formed file that merely has no records — indistinguishable from a
                // project awaiting migration, which is how a transient read failure consumes the
                // one-time backfill. A later run that can read the file saves it as usual.
                continue;
            }
            let mut state = StoredProjectState::from_workspace(workspace, &project.path);
            let path = self.project_state_path(&project.path);
            // Feature 491: bindings are written by the client alone (`save_binding`), so what is
            // on disk wins over this snapshot, which may predate it.
            // The read and the write are one critical section with `save_binding`'s, so a binding
            // written between this save's load and its write is not lost. A binding is never
            // removed here: one outliving its worktree is dropped by nobody yet (follow-up).
            let _lock = match lock_project_state(&path) {
                Ok(lock) => lock,
                Err(err) => {
                    first_err.get_or_insert(err);
                    state_write_failed[i] = true;
                    continue;
                }
            };
            if let ProjectStateLoad::Found(on_disk) = load_project_state(&path) {
                state.bindings.extend(on_disk.bindings);
                // Feature 533: likewise the issue source, which the client writes alone.
                state.issue_source = on_disk.issue_source.or(state.issue_source);
            }
            if let Err(err) = write_project_state(&path, &state, durable) {
                first_err.get_or_insert(err);
                state_write_failed[i] = true;
            }
        }

        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut stored = StoredCatalog::from_workspace(workspace);
        // `from_workspace` populates every project's `sessions`/`worktree_display_names` fully
        // (mirroring the pre-split shape); clear them back to empty except where this save's own
        // state-file write just failed, so `skip_serializing_if` keeps the catalog slim in the
        // normal case while preserving a fallback exactly where one might be needed.
        for (project, failed) in stored.projects.iter_mut().zip(state_write_failed.iter()) {
            if !failed {
                project.sessions.clear();
                project.worktree_display_names.clear();
            }
        }
        let json = serde_json::to_string_pretty(&stored)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

        // Atomic write: temp file in the same directory, then rename over the target.
        write_atomic_with(&self.path, &json, durable)?;

        match first_err {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }
}

// ---------------------------------------------------------------------------------------
// In-memory fake for unit tests. Public (not `#[cfg(test)]`) so integration tests in
// `tests/` can share it, matching `FakeGit` (FR-019, feature 021 T048). Pure — no disk.
// ---------------------------------------------------------------------------------------

use std::sync::Mutex;

/// An in-memory [`ProjectStore`] for tests: serves a fixed catalog and records every write.
///
/// Replaces three hand-written `FakeStore`s in the daemon's test binaries, each of which had to
/// implement `save` in order to call `load` — the coverage gap T042's narrowness check was
/// actually measuring. The trait itself is right-sized: `Catalog`, its only consumer, exercises
/// all three operations.
///
/// `Mutex` rather than `RefCell` because the daemon boxes its store as `Send + Sync`.
#[derive(Debug, Default)]
pub struct FakeProjectStore {
    inner: Mutex<FakeStoreState>,
}

#[derive(Debug, Default)]
struct FakeStoreState {
    workspace: Workspace,
    status: Option<LoadStatus>,
    /// The copy a recovered load reports, from [`FakeProjectStore::recovered_into`].
    preserved: Option<PathBuf>,
    /// Every catalog handed to `save`, in call order.
    saves: Vec<Workspace>,
    /// Every path handed to `remove_project_state`, in call order.
    removals: Vec<PathBuf>,
    /// When set, the next `save` fails with this kind — a full disk, a read-only home.
    fail_next_save: Option<io::ErrorKind>,
    /// Review comments per project, as `save_reviews` left them.
    reviews: BTreeMap<PathBuf, ReviewFile>,
    /// Run groups per project, as `save_runs` left them.
    runs: BTreeMap<PathBuf, RunsFile>,
}

impl FakeProjectStore {
    /// A store that has never been written: an empty catalog, [`LoadStatus::Missing`].
    pub fn new() -> Self {
        Self::default()
    }

    /// A store serving `workspace` as a clean [`LoadStatus::Loaded`].
    pub fn loaded(workspace: Workspace) -> Self {
        let fake = Self::new();
        {
            let mut state = fake.inner.lock().expect("fake lock");
            state.workspace = workspace;
            state.status = Some(LoadStatus::Loaded);
        }
        fake
    }

    /// A store whose file was unparseable: an empty catalog, [`LoadStatus::Recovered`].
    pub fn recovered() -> Self {
        let fake = Self::new();
        fake.inner.lock().expect("fake lock").status = Some(LoadStatus::Recovered);
        fake
    }

    /// As [`Self::recovered`], with the unreadable file reported as moved to `preserved`.
    pub fn recovered_into(preserved: impl Into<PathBuf>) -> Self {
        let fake = Self::recovered();
        fake.inner.lock().expect("fake lock").preserved = Some(preserved.into());
        fake
    }

    /// Make the next [`ProjectStore::save`] fail.
    pub fn failing_save(self, kind: io::ErrorKind) -> Self {
        self.inner.lock().expect("fake lock").fail_next_save = Some(kind);
        self
    }

    /// Every catalog handed to `save`, in call order — empty if nothing was persisted.
    pub fn saves(&self) -> Vec<Workspace> {
        self.inner.lock().expect("fake lock").saves.clone()
    }

    /// Every path handed to `remove_project_state`, in call order.
    pub fn removals(&self) -> Vec<PathBuf> {
        self.inner.lock().expect("fake lock").removals.clone()
    }
}

impl ProjectStore for FakeProjectStore {
    fn load(&self) -> LoadOutcome {
        let state = self.inner.lock().expect("fake lock");
        LoadOutcome {
            workspace: state.workspace.clone(),
            status: state.status.unwrap_or(LoadStatus::Missing),
            preserved: state.preserved.clone(),
        }
    }

    fn save(&self, workspace: &Workspace) -> io::Result<()> {
        let mut state = self.inner.lock().expect("fake lock");
        if let Some(kind) = state.fail_next_save.take() {
            return Err(io::Error::new(kind, "fake: save refused"));
        }
        state.saves.push(workspace.clone());
        state.workspace = workspace.clone();
        Ok(())
    }

    fn save_binding(&self, project_path: &Path, key: &str, daemon: DaemonId) -> io::Result<()> {
        self.inner
            .lock()
            .expect("fake lock")
            .workspace
            .bindings
            .entry(project_path.to_path_buf())
            .or_default()
            .insert(key.to_string(), daemon);
        Ok(())
    }

    fn save_issue_source(
        &self,
        project_path: &Path,
        source: crate::trackers::jira::IssueProvider,
    ) -> io::Result<()> {
        self.inner
            .lock()
            .expect("fake lock")
            .workspace
            .issue_sources
            .insert(project_path.to_path_buf(), source);
        Ok(())
    }

    fn remove_binding(&self, project_path: &Path, key: &str) -> io::Result<()> {
        self.inner
            .lock()
            .expect("fake lock")
            .workspace
            .unbind(project_path, key);
        Ok(())
    }

    fn remove_project_state(&self, project_path: &Path) -> io::Result<()> {
        self.inner
            .lock()
            .expect("fake lock")
            .removals
            .push(project_path.to_path_buf());
        Ok(())
    }

    fn load_reviews(&self, project_path: &Path) -> ReviewFile {
        self.inner
            .lock()
            .expect("fake lock")
            .reviews
            .get(project_path)
            .cloned()
            .unwrap_or_default()
    }

    fn save_reviews(&self, project_path: &Path, file: &ReviewFile) -> io::Result<()> {
        self.inner
            .lock()
            .expect("fake lock")
            .reviews
            .insert(project_path.to_path_buf(), file.clone());
        Ok(())
    }

    fn remove_reviews(&self, project_path: &Path) -> io::Result<()> {
        self.inner
            .lock()
            .expect("fake lock")
            .reviews
            .remove(project_path);
        Ok(())
    }

    fn load_runs(&self, project_path: &Path) -> RunsFile {
        self.inner
            .lock()
            .expect("fake lock")
            .runs
            .get(project_path)
            .cloned()
            .unwrap_or_default()
    }

    fn save_runs(&self, project_path: &Path, file: &RunsFile) -> io::Result<()> {
        self.inner
            .lock()
            .expect("fake lock")
            .runs
            .insert(project_path.to_path_buf(), file.clone());
        Ok(())
    }

    fn remove_runs(&self, project_path: &Path) -> io::Result<()> {
        self.inner
            .lock()
            .expect("fake lock")
            .runs
            .remove(project_path);
        Ok(())
    }
}

#[cfg(test)]
mod attention_seq_tests {
    //! Feature 039 (FR-008a, research R1): the attention sequence is stored with the session.

    use super::*;

    /// A count no default produces, so a dropped field cannot read back as it.
    const COUNTED: u64 = 3;

    fn session_with(attention_seq: u64) -> Session {
        let mut session = Session::restored(
            SessionId::from_uuid(uuid::Uuid::from_u128(0x039)),
            SessionLocation::Default,
            SessionLabel::Pending,
            TerminalMode::AiCli,
            AiCli::ClaudeCode,
        );
        session.attention_seq = attention_seq;
        session
    }

    fn workspace_with(project: &Path, session: Session) -> Workspace {
        Workspace {
            projects: vec![Project::new(
                project.to_path_buf(),
                false,
                Availability::Available,
            )],
            sessions: BTreeMap::from([(project.to_path_buf(), vec![session])]),
            ..Default::default()
        }
    }

    #[test]
    fn a_session_stored_without_role_or_depth_loads_with_no_standing() {
        let before_the_feature = r#"{ "id": "00000000-0000-0000-0000-000000002414" }"#;
        let stored: StoredSession = serde_json::from_str(before_the_feature)
            .expect("a session written before spec 2414 still loads");
        assert_eq!(
            stored.into_session().standing,
            None,
            "nothing was stored, so the daemon fills it from the location"
        );
    }

    #[test]
    fn a_sessions_standing_round_trips_and_an_unset_one_is_not_written() {
        let mut session = Session::start_new(SessionLocation::Default, AiCli::ClaudeCode);
        let plain = serde_json::to_value(StoredSession::from_session(&session)).unwrap();
        assert!(
            plain.get("role").is_none() && plain.get("depth").is_none(),
            "no standing, no keys: {plain}"
        );

        session.standing = Some(Standing::worker(crate::workspaces::depth::Depth(2)));
        let json = serde_json::to_string(&StoredSession::from_session(&session)).unwrap();
        assert!(json.contains(r#""role":"worker""#), "{json}");
        let back = serde_json::from_str::<StoredSession>(&json)
            .unwrap()
            .into_session();
        assert_eq!(back.standing, session.standing, "role and depth survive");
    }

    #[test]
    fn a_coordinator_standing_round_trips_with_its_role_and_depth() {
        let mut session = Session::start_new(SessionLocation::Default, AiCli::ClaudeCode);
        session.standing = Some(Standing::stored(
            Role::Coordinator,
            crate::workspaces::depth::Depth(1),
        ));
        let json = serde_json::to_string(&StoredSession::from_session(&session)).unwrap();
        assert!(json.contains(r#""role":"coordinator""#), "{json}");
        let back = serde_json::from_str::<StoredSession>(&json)
            .unwrap()
            .into_session();
        let standing = back.standing.expect("a stored standing loads back");
        assert_eq!(standing.role(), Role::Coordinator, "role survives");
        assert_eq!(
            standing.depth(),
            crate::workspaces::depth::Depth(1),
            "depth survives"
        );
    }

    #[test]
    fn a_session_stored_without_an_attention_sequence_reads_as_zero() {
        let before_the_feature = r#"{ "id": "00000000-0000-0000-0000-000000000039" }"#;
        let stored: StoredSession = serde_json::from_str(before_the_feature)
            .expect("a session written before the feature still loads");
        assert_eq!(
            stored.into_session().attention_seq,
            0,
            "a session stored before the feature has had no attention event"
        );
    }

    /// BUG-2995: a record without the fields was cut off in nothing, and one with an open turn or
    /// a running agent run loads with the turn open.
    #[test]
    fn an_open_turn_is_read_back_and_an_older_record_has_none() {
        let read = |fields: &str| {
            let json = format!(r#"{{ "id": "00000000-0000-0000-0000-000000000039"{fields} }}"#);
            serde_json::from_str::<StoredSession>(&json)
                .expect("the record loads")
                .into_session()
        };
        let old = read("");
        assert_eq!((old.in_turn, old.interrupted_at), (false, None));

        let mut session = session_with(0);
        let plain = serde_json::to_value(StoredSession::from_session(&session)).unwrap();
        assert!(plain.get("in_turn").is_none() && plain.get("interrupted_at").is_none());
        session.in_turn = true;
        session.interrupted_at = Some(7);
        let back = StoredSession::from_session(&session).into_session();
        assert_eq!((back.in_turn, back.interrupted_at), (true, Some(7)));

        let run = crate::sessions::agent_run::AgentRun {
            agent_id: "one".into(),
            agent_type: None,
            transcript: None,
            state: crate::sessions::agent_run::AgentRunState::Running,
            provider: AiCli::ClaudeCode,
        };
        session.in_turn = false;
        session.agents = vec![run];
        assert!(StoredSession::from_session(&session).into_session().in_turn);
    }

    #[test]
    fn a_store_round_trip_keeps_the_attention_sequence() {
        let dir = tempfile::tempdir().expect("a store directory");
        let project = dir.path().join("project");
        std::fs::create_dir(&project).expect("a project directory");
        let store = JsonFileStore::at(dir.path().join("projects.json"));

        store
            .save(&workspace_with(&project, session_with(COUNTED)))
            .expect("the catalog saves");
        let loaded = store.load().workspace;

        assert_eq!(
            loaded.sessions[&project][0].attention_seq, COUNTED,
            "the count of attention events is read back as it was written"
        );
    }

    #[test]
    fn the_attention_sequence_leaves_the_schema_version_as_it_was() {
        let project = Path::new("/project");
        let state = StoredProjectState::from_workspace(
            &workspace_with(project, session_with(COUNTED)),
            project,
        );
        let json = serde_json::to_value(&state).expect("the project state serialises");
        assert_eq!(
            json["schema_version"], 1,
            "the field is additive and defaulted, so files keep schema version 1 (research R1)"
        );
    }
}

#[cfg(test)]
mod unread_tests {
    //! Feature 039 (FR-008a, FR-025, research R1): unread state is stored with the session.

    use super::*;

    fn session_with(unread: bool) -> Session {
        let mut session = Session::restored(
            SessionId::from_uuid(uuid::Uuid::from_u128(0x039)),
            SessionLocation::Default,
            SessionLabel::Pending,
            TerminalMode::AiCli,
            AiCli::ClaudeCode,
        );
        session.unread = unread;
        session
    }

    fn workspace_with(project: &Path, session: Session) -> Workspace {
        Workspace {
            projects: vec![Project::new(
                project.to_path_buf(),
                false,
                Availability::Available,
            )],
            sessions: BTreeMap::from([(project.to_path_buf(), vec![session])]),
            ..Default::default()
        }
    }

    #[test]
    fn a_session_stored_without_unread_reads_as_read() {
        let before_the_feature = r#"{ "id": "00000000-0000-0000-0000-000000000039" }"#;
        let stored: StoredSession = serde_json::from_str(before_the_feature)
            .expect("a session written before the feature still loads");
        assert!(
            !stored.into_session().unread,
            "on the first start with the feature no session is unread"
        );
    }

    #[test]
    fn a_store_round_trip_keeps_unread() {
        let dir = tempfile::tempdir().expect("a store directory");
        let project = dir.path().join("project");
        std::fs::create_dir(&project).expect("a project directory");
        let store = JsonFileStore::at(dir.path().join("projects.json"));

        store
            .save(&workspace_with(&project, session_with(true)))
            .expect("the catalog saves");
        let loaded = store.load().workspace;

        assert!(
            loaded.sessions[&project][0].unread,
            "a session that was unread when it was written is unread when it is read back"
        );
    }

    #[test]
    fn unread_is_written_to_the_sessions_state_file_and_to_no_other_file() {
        let dir = tempfile::tempdir().expect("a store directory");
        let store_dir = dir.path().join("store");
        let project = dir.path().join("project");
        std::fs::create_dir(&project).expect("a project directory");
        let store = JsonFileStore::at(store_dir.join("projects.json"));

        store
            .save(&workspace_with(&project, session_with(true)))
            .expect("the catalog saves");

        let mut naming_unread = Vec::new();
        let mut pending = vec![store_dir];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(&dir).expect("a readable store directory") {
                let path = entry.expect("a directory entry").path();
                if path.is_dir() {
                    pending.push(path);
                } else if std::fs::read_to_string(&path)
                    .expect("a readable store file")
                    .contains("\"unread\"")
                {
                    naming_unread.push(path);
                }
            }
        }
        assert_eq!(
            naming_unread,
            vec![store.project_state_path(&project)],
            "unread state is in the file that holds the project's sessions and nowhere else"
        );
    }
}

#[cfg(test)]
mod project_id_of_tests {
    //! Feature 533: the Jira token file is named with the project's store id.
    use super::*;

    #[test]
    fn the_public_accessor_names_the_projects_state_file() {
        let store = JsonFileStore::at(PathBuf::from("/data/projects.json"));
        let project = PathBuf::from("/work/app");
        let file = store.project_state_path(&project);
        assert_eq!(
            file.file_stem().and_then(|s| s.to_str()),
            Some(project_id_of(&project).as_str())
        );
    }
}

#[cfg(test)]
mod setup_store_tests {
    //! Feature 1289 (T031, data-model §settings and store): setup records and output logs.
    use super::*;
    use crate::workspaces::setup::{RunId, SetupCommand, SetupRun, SetupState};

    fn store_in(dir: &Path) -> JsonFileStore {
        JsonFileStore::at(dir.join("projects.json"))
    }

    fn wt(dir: &str) -> SessionLocation {
        SessionLocation::Worktree(dir.into())
    }

    fn run(id: u64) -> SetupRun {
        SetupRun::start(RunId(id), SetupCommand::parse("true").unwrap(), 1)
    }

    #[test]
    fn the_setup_paths_are_named_by_project_and_location() {
        let store = JsonFileStore::at(PathBuf::from("/data/projects.json"));
        let project = Path::new("/work/app");
        assert_eq!(store.setup_dir(), PathBuf::from("/data/setup"));
        assert_eq!(
            store.setup_counter_path(),
            PathBuf::from("/data/setup/next_run_id")
        );
        let record = store.setup_record_path(project, &SessionLocation::Default);
        assert!(record.ends_with(format!("{}/default.json", project_id_of(project))));
        assert!(store
            .setup_log_path(project, &wt("x"))
            .ends_with("wt-x.log"));
        assert!(store
            .setup_record_path(project, &wt("x"))
            .ends_with("wt-x.json"));
    }

    #[test]
    fn records_logs_and_the_counter_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let project = Path::new("/work/app");
        assert_eq!(store.load_setup_counter(), None);
        store.save_setup_counter(7).unwrap();
        assert_eq!(store.load_setup_counter(), Some(7));
        store.save_setup_record(project, &wt("x"), &run(3)).unwrap();
        store
            .write_setup_log(
                project,
                &wt("x"),
                &SetupLog {
                    first_line: 5,
                    lines: vec!["a".into()],
                },
            )
            .unwrap();
        store
            .append_setup_log(project, &wt("x"), &["b".into(), "c".into()])
            .unwrap();
        store
            .save_setup_record(project, &SessionLocation::Default, &run(4))
            .unwrap();
        let mut loaded = store.load_setup(project);
        loaded.sort_by_key(|s| s.run.id());
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].location, wt("x"));
        assert_eq!(loaded[0].run, run(3));
        assert_eq!(
            loaded[0].log,
            SetupLog {
                first_line: 5,
                lines: vec!["a".into(), "b".into(), "c".into()],
            }
        );
        assert_eq!(loaded[1].location, SessionLocation::Default);
        assert_eq!(loaded[1].log, SetupLog::default(), "no log yet");
    }

    #[test]
    fn a_log_written_without_a_header_starts_at_line_zero() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let project = Path::new("/work/app");
        store.save_setup_record(project, &wt("x"), &run(1)).unwrap();
        std::fs::write(store.setup_log_path(project, &wt("x")), "one\ntwo\n").unwrap();
        let loaded = store.load_setup(project);
        assert_eq!(loaded[0].log.first_line, 0);
        assert_eq!(loaded[0].log.lines, ["one", "two"]);
    }

    #[test]
    fn remove_setup_removes_one_location_or_the_whole_project() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let project = Path::new("/work/app");
        for location in [wt("x"), wt("y")] {
            store
                .save_setup_record(project, &location, &run(1))
                .unwrap();
            store
                .append_setup_log(project, &location, &["l".into()])
                .unwrap();
        }
        store.remove_setup(project, Some(&wt("x"))).unwrap();
        assert!(!store.setup_record_path(project, &wt("x")).exists());
        assert!(!store.setup_log_path(project, &wt("x")).exists());
        assert!(store.setup_record_path(project, &wt("y")).exists());
        assert!(store.setup_log_path(project, &wt("y")).exists());
        store.remove_setup(project, Some(&wt("x"))).unwrap();
        store.remove_setup(project, None).unwrap();
        assert!(!store
            .setup_record_path(project, &wt("y"))
            .parent()
            .unwrap()
            .exists());
        store.remove_setup(project, None).unwrap();
    }

    #[test]
    fn a_corrupt_record_is_quarantined_and_does_not_load() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let project = Path::new("/work/app");
        store.save_setup_record(project, &wt("x"), &run(1)).unwrap();
        let path = store.setup_record_path(project, &wt("x"));
        let ended = run(2).finish(SetupState::Succeeded, 3).unwrap();
        store.save_setup_record(project, &wt("y"), &ended).unwrap();
        std::fs::write(&path, "{ not json").unwrap();
        let loaded = store.load_setup(project);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].location, wt("y"));
        let mut aside = path.as_os_str().to_os_string();
        aside.push(".corrupt");
        assert!(
            PathBuf::from(aside).exists(),
            "the corrupt record is kept aside"
        );
        assert!(!path.exists());
    }
}

#[cfg(test)]
mod worktree_parent_tests {
    //! Spec 1857 (`contracts/storage-parent.md`): worktree ids and parent links in the project state.

    use super::*;
    use crate::workspaces::worktree::ParentRef;
    use serde_json::json;

    fn workspace_with_links(project: &Path) -> (Workspace, WorktreeId, WorktreeId) {
        let (parent, child) = (WorktreeId::mint(), WorktreeId::mint());
        let ws = Workspace {
            projects: vec![Project::new(
                project.to_path_buf(),
                false,
                Availability::Available,
            )],
            worktree_ids: BTreeMap::from([(
                project.to_path_buf(),
                BTreeMap::from([("p".to_string(), parent), ("c".to_string(), child)]),
            )]),
            worktree_parents: BTreeMap::from([(
                project.to_path_buf(),
                BTreeMap::from([(
                    child,
                    ParentLink {
                        parent: ParentRef::Worktree(parent),
                        removed: false,
                        last_name: "p".into(),
                        depth: Some(2),
                        role: None,
                    },
                )]),
            )]),
            ..Default::default()
        };
        (ws, parent, child)
    }

    #[test]
    fn ids_and_parent_links_round_trip_through_the_store() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        std::fs::create_dir(&project).unwrap();
        let store = JsonFileStore::at(dir.path().join("projects.json"));
        let (ws, parent, child) = workspace_with_links(&project);

        store.save(&ws).unwrap();
        let loaded = store.load().workspace;

        assert_eq!(loaded.worktree_ids[&project]["p"], parent);
        let link = &loaded.worktree_parents[&project][&child];
        assert_eq!(link.parent, ParentRef::Worktree(parent));
        assert!(!link.removed);
        assert_eq!(link.last_name, "p");
        assert_eq!(
            link.depth,
            Some(2),
            "the stored depth survives a round trip"
        );
    }

    #[test]
    fn a_links_depth_survives_a_project_relocation() {
        let (old, new) = (Path::new("/old/project"), Path::new("/new/project"));
        let (mut ws, _, child) = workspace_with_links(old);
        let state = StoredProjectState::from_workspace(&ws, old);
        let text = serde_json::to_string(&state).unwrap();
        let moved: StoredProjectState = serde_json::from_str(&text).unwrap();
        ws.worktree_parents.clear();
        ws.worktree_parents
            .insert(new.to_path_buf(), moved.worktree_parents);
        assert_eq!(
            ws.worktree_parents[new][&child].depth,
            Some(2),
            "the project state holds no path, so a moved project keeps every depth"
        );
    }

    #[test]
    fn both_maps_are_omitted_when_empty_and_a_file_without_them_loads_empty() {
        let project = Path::new("/project");
        let state = StoredProjectState::from_workspace(&Workspace::default(), project);
        let json = serde_json::to_value(&state).unwrap();
        assert!(json.get("worktree_ids").is_none(), "{json}");
        assert!(json.get("worktree_parents").is_none(), "{json}");

        let old: StoredProjectState =
            serde_json::from_str(r#"{"schema_version":1,"sessions":[]}"#).unwrap();
        assert!(old.worktree_ids.is_empty() && old.worktree_parents.is_empty());
    }

    #[test]
    fn the_stored_form_matches_the_contract() {
        let project = Path::new("/project");
        let (ws, parent, child) = workspace_with_links(project);
        let state = StoredProjectState::from_workspace(&ws, project);
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["worktree_ids"]["p"], json!(parent));
        assert_eq!(
            json["worktree_parents"][json!(child).as_str().unwrap()],
            json!({"parent": {"worktree": parent}, "removed": false, "last_name": "p", "depth": 2})
        );
        let root = ParentLink {
            parent: ParentRef::Default,
            removed: false,
            last_name: String::new(),
            depth: None,
            role: None,
        };
        assert_eq!(serde_json::to_value(&root).unwrap()["parent"], "default");
    }

    #[test]
    fn worktree_roles_round_trip_and_a_file_without_them_loads_an_empty_map() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        std::fs::create_dir(&project).unwrap();
        let store = JsonFileStore::at(dir.path().join("projects.json"));
        let (mut ws, _, _) = workspace_with_links(&project);
        let unlinked = WorktreeId::mint();
        ws.worktree_roles = BTreeMap::from([(
            project.clone(),
            BTreeMap::from([(
                unlinked,
                Standing::worker(crate::workspaces::depth::Depth(1)),
            )]),
        )]);
        store.save(&ws).unwrap();
        let loaded = store.load().workspace;
        assert_eq!(
            loaded.worktree_roles[&project][&unlinked],
            Standing::worker(crate::workspaces::depth::Depth(1)),
            "the role-only record survives a round trip"
        );

        let old: StoredProjectState =
            serde_json::from_str(r#"{"schema_version":1,"sessions":[]}"#).unwrap();
        assert!(
            old.worktree_roles.is_empty(),
            "a file written before the feature has no roles"
        );
        let empty = StoredProjectState::from_workspace(&Workspace::default(), &project);
        let json = serde_json::to_value(&empty).unwrap();
        assert!(
            json.get("worktree_roles").is_none(),
            "omitted when empty: {json}"
        );
    }

    #[test]
    fn the_legacy_catalog_fallback_leaves_them_empty() {
        let catalog = r#"{"schema_version":1,"projects":[{"path":"/legacy","display_name":"l",
            "is_git_repo":false,"worktree_display_names":{"feat-x":"X"}}]}"#;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("projects.json");
        std::fs::write(&path, catalog).unwrap();
        let ws = JsonFileStore::at(path).load().workspace;
        assert!(ws.worktree_ids.is_empty() && ws.worktree_parents.is_empty());
    }
}

#[cfg(test)]
mod session_record_tests {
    //! #2309 (FR-007, research D4): the public conversion pair keeps every field a record needs.

    use super::*;
    use crate::sessions::structured::effort::EffortChoice;

    #[test]
    fn the_public_conversion_pair_round_trips_every_record_field() {
        let id = uuid::Uuid::from_u128(0x2309);
        let mut session = Session::restored_of_kind(
            SessionId::from_uuid(id),
            SessionLocation::Worktree("wt-a".into()),
            SessionLabel::Named("a title".into()),
            TerminalMode::AiCli,
            AiCli::ClaudeCode,
            SessionKind::Structured,
        );
        session.permission_mode = PermissionMode::Plan;
        session.auto_unavailable = true;
        session.model = ModelChoice::Named(
            crate::sessions::structured::model::ModelName::parse("opus").unwrap(),
        );
        session.effort = EffortChoice::Level(
            crate::sessions::structured::effort::EffortLevel::parse("high").unwrap(),
        );
        session.main = true;
        session.unread = true;
        session.conversation = Some(uuid::Uuid::from_u128(0x77));

        let json = serde_json::to_string(&StoredSession::from_session(&session)).unwrap();
        let back = serde_json::from_str::<StoredSession>(&json)
            .unwrap()
            .into_session();

        assert_eq!(back.id, session.id);
        assert_eq!(back.location, session.location);
        assert_eq!(back.label, session.label);
        assert_eq!(back.provider, session.provider);
        assert_eq!(back.kind, session.kind);
        assert_eq!(back.permission_mode, PermissionMode::Plan);
        assert!(back.auto_unavailable && back.main && back.unread);
        assert_eq!(back.model, session.model);
        assert_eq!(back.effort, session.effort);
        assert_eq!(back.conversation, session.conversation);
    }

    /// BUG-2626: the location a session's task was shared from survives the record; a record
    /// without it (written before) reads as none.
    #[test]
    fn the_location_a_task_was_shared_from_round_trips_and_defaults_to_none() {
        let mut session = Session::restored_of_kind(
            SessionId::from_uuid(uuid::Uuid::from_u128(0x2626)),
            SessionLocation::Worktree("child".into()),
            SessionLabel::Pending,
            TerminalMode::AiCli,
            AiCli::ClaudeCode,
            SessionKind::Terminal,
        );
        let plain = serde_json::to_value(StoredSession::from_session(&session)).unwrap();
        assert!(plain.get("task_from").is_none(), "not written when absent");
        assert_eq!(
            serde_json::from_value::<StoredSession>(plain)
                .unwrap()
                .into_session()
                .task_from,
            None
        );
        session.task_from = Some("/p/.claude/worktrees/parent".into());
        let json = serde_json::to_string(&StoredSession::from_session(&session)).unwrap();
        let back = serde_json::from_str::<StoredSession>(&json)
            .unwrap()
            .into_session();
        assert_eq!(back.task_from, session.task_from);
    }
}

#[cfg(test)]
mod durable_write_tests {
    //! #2383: only the resume-attempt write is fsynced; the plain write leaves no staging file and
    //! the durable one writes the same bytes. (The fsync cost itself is not observable here: the
    //! `codex_resume` two-session test is the regression guard for it.)
    use super::*;

    #[test]
    fn both_writes_leave_the_same_bytes_and_no_staging_file() {
        let dir = tempfile::tempdir().unwrap();
        let (plain, durable) = (dir.path().join("a.json"), dir.path().join("b.json"));
        write_atomic(&plain, "{\"x\":1}").unwrap();
        write_atomic_with(&durable, "{\"x\":1}", true).unwrap();
        assert_eq!(
            std::fs::read_to_string(&plain).unwrap(),
            std::fs::read_to_string(&durable).unwrap()
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn save_durable_persists_the_catalog_like_save() {
        let dir = tempfile::tempdir().unwrap();
        let store = JsonFileStore::at(dir.path().join("projects.json"));
        store.save_durable(&Workspace::default()).unwrap();
        assert!(dir.path().join("projects.json").exists());
    }
}
