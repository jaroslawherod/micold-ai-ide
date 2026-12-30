//! Persistence boundary for a daemon's settings.
//!
//! Fronted as a trait so logic stays testable without the real user data directory
//! (Constitution Principle I). The production `JsonFileSettingsStore` reuses the pattern in
//! `store.rs`: `serde_json` + `directories`, an atomic temp-file+rename write, and a
//! missing/corrupt file that degrades to defaults rather than crashing (Principle IV;
//! FR-019). On-disk format is the durable contract in
//! `specs/003-material-design-layout/contracts/settings-schema.md`.

use crate::trackers::issue_types::{default_mapping, LabelTypeEntry};
use crate::trackers::jira::{JiraBaseUrl, JiraConnection};
use crate::workspaces::store::LoadStatus;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// The current on-disk settings schema version (see the settings-schema contract). Bumped to
/// `2` in feature 006 when `scrollback_lines` was added (missing field still defaults on read).
/// Bumped to `3` in feature 011 when the environment-include fields were added (same
/// missing-field-defaults contract). Bumped to `4` in feature 027 for the nested `daemon` block —
/// same contract again, so a v3 file still loads without a migration step.
const SETTINGS_VERSION: u32 = 4;

/// The lines of scrollback every session's terminal keeps. Matches `alacritty_terminal 0.25`'s
/// `Config::scrolling_history` default (feature 006, FR-021).
pub const DEFAULT_SCROLLBACK_LINES: usize = 10_000;
/// Environment-include default: on by default (feature 011, FR-004).
pub const DEFAULT_ENV_INCLUDE_ENABLED: bool = true;
/// Environment-include default timeout, in seconds (FR-004).
pub const DEFAULT_ENV_INCLUDE_TIMEOUT_SECS: u64 = 10;
/// Minimum accepted environment-include timeout.
pub const MIN_ENV_INCLUDE_TIMEOUT_SECS: u64 = 1;
/// Maximum accepted environment-include timeout.
pub const MAX_ENV_INCLUDE_TIMEOUT_SECS: u64 = 60;

fn default_env_include_enabled() -> bool {
    DEFAULT_ENV_INCLUDE_ENABLED
}

fn default_env_include_timeout_secs() -> u64 {
    DEFAULT_ENV_INCLUDE_TIMEOUT_SECS
}

/// The platform's conventional interactive-shell startup file, joined onto `home` (feature 011,
/// research R7): `<home>/.bashrc` on Linux/macOS (sourced via bash — FR-017), or the current
/// user's PowerShell profile on Windows (FR-018). Pure and argument-driven, mirroring
/// `terminal.rs::default_shell_command` — the impure home-directory lookup happens once at the
/// call site (`default_env_include_script_path_string`), not here.
pub fn default_env_include_path(home: Option<&Path>) -> PathBuf {
    let base = home.unwrap_or_else(|| Path::new(""));
    base.join(".bashrc")
}

fn default_env_include_script_path_string() -> String {
    let home = directories::UserDirs::new().map(|dirs| dirs.home_dir().to_path_buf());
    default_env_include_path(home.as_deref())
        .to_string_lossy()
        .into_owned()
}

/// Clamp a requested environment-include timeout into the supported range.
pub fn clamp_env_include_timeout(secs: u64) -> u64 {
    secs.clamp(MIN_ENV_INCLUDE_TIMEOUT_SECS, MAX_ENV_INCLUDE_TIMEOUT_SECS)
}

/// One project's Jira connection changing (feature 533). Sent alone so two windows saving
/// different projects never overwrite each other's map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JiraConnectionChange {
    /// The project, as the wire names it elsewhere.
    pub project: String,
    /// What happens to its connection.
    pub change: JiraChange,
}

/// What a [`JiraConnectionChange`] does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum JiraChange {
    /// Store this connection, replacing any.
    Upsert(JiraConnection),
    /// Remove the project's connection.
    Remove,
}

impl JiraConnectionChange {
    /// Apply the change to a connections map.
    pub fn apply(&self, map: &mut BTreeMap<String, JiraConnection>) {
        match &self.change {
            JiraChange::Upsert(connection) => {
                map.insert(self.project.clone(), connection.clone());
            }
            JiraChange::Remove => {
                map.remove(&self.project);
            }
        }
    }
}

/// One project's Jira base URL changing (feature 1122, D4). Sent alone, as a
/// [`JiraConnectionChange`] is, so two windows saving different projects never overwrite each
/// other's map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JiraBaseUrlChange {
    /// The project, keyed as its Jira connection is ([`crate::trackers::jira::connection_key`]).
    pub project: String,
    /// The new value; `None` unsets the project's base URL.
    pub url: Option<JiraBaseUrl>,
}

impl JiraBaseUrlChange {
    /// Apply the change to a base-URL map: set or remove only this project's entry.
    pub fn apply(&self, map: &mut BTreeMap<String, JiraBaseUrl>) {
        match &self.url {
            Some(url) => {
                map.insert(self.project.clone(), url.clone());
            }
            None => {
                map.remove(&self.project);
            }
        }
    }
}

/// The persisted application settings document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Whether environment-include is active (feature 011, FR-001/FR-004).
    #[serde(default = "default_env_include_enabled")]
    pub env_include_enabled: bool,
    /// The script path to source for environment-include (FR-002/FR-004).
    #[serde(default = "default_env_include_script_path_string")]
    pub env_include_script_path: String,
    /// How long, in seconds, sourcing the script may run before being treated as hung
    /// (FR-003/FR-004).
    #[serde(default = "default_env_include_timeout_secs")]
    pub env_include_timeout_secs: u64,
    /// The registry of session daemons (feature 491, FR-001). An entry of a removed runtime is kept
    /// as it was stored (#2492, FR-008).
    #[serde(default)]
    pub daemons: Vec<crate::fleet::daemons::DaemonEntry>,
    /// The id the next added daemon receives; never reused.
    #[serde(default)]
    pub next_daemon_id: u32,
    /// The daemon a worktree with no stored binding runs on. Written by older builds.
    #[serde(default)]
    pub legacy_default_daemon: Option<crate::fleet::daemons::DaemonId>,
    /// Template for the first prompt of a new worktree's session (feature 1161, FR-001). Stored
    /// verbatim, newlines kept; text that fails `PromptTemplate::parse` is kept too (FR-013) and
    /// treated as empty by whoever renders it. Service-owned because the
    /// MCP tools render it in the service. Empty means no default prompt.
    #[serde(default)]
    pub default_prompt_template: String,
    /// Whether the service saves terminal output to disk so a service restart keeps it
    /// (feature 041, FR-026). On by default; off, the saved histories are deleted and nothing more
    /// is written. Service-owned: the service is what writes the files.
    #[serde(default = "default_save_terminal_history")]
    pub save_terminal_history: bool,
    /// The ordered label-to-type mapping an issue pick reads (feature 034, FR-016, FR-017).
    ///
    /// Read leniently, as the stored document is: an entry that does not parse is dropped and the
    /// rest kept; a value that is not a list reads as the default table (see `known_entries`).
    #[serde(default = "default_mapping", deserialize_with = "known_entries")]
    pub issue_label_types: Vec<LabelTypeEntry>,
    /// Whether pull request status is read from GitHub and shown on worktree rows (feature 040,
    /// FR-029). On until the user turns it off (FR-030); a project without a GitHub token sends
    /// nothing either way. Service-owned like the binding toggle, so every window follows it.
    #[serde(default = "default_pr_status_enabled")]
    pub pr_status_enabled: bool,
    /// Whether new sessions are guarded to their own worktree (feature 1210, FR-008). On by
    /// default; off, sessions launched afterwards get no `PreToolUse` guard and no
    /// `permissions.deny` rules. Service-owned: the spawn reads it, and running sessions keep
    /// the state they launched with.
    #[serde(default = "default_worktree_guard_enabled")]
    pub worktree_guard_enabled: bool,
    /// Whether the Jira integration is on (feature 533, FR-002). Off until the user turns it on:
    /// while off nothing is sent to Jira and no Jira control is shown (FR-001). Service-owned so
    /// every window follows one switch (FR-022).
    #[serde(default)]
    pub jira_enabled: bool,
    /// Each project's Jira connection, keyed by the project path as the wire names it (feature
    /// 533, FR-006). Never holds a token. An entry that no longer parses is dropped on read.
    #[serde(default, deserialize_with = "crate::trackers::jira::known_values")]
    pub jira_connections: BTreeMap<String, JiraConnection>,
    /// Each project's Jira base URL, which its Overview cards build Jira issue links on (feature
    /// 1122, FR-010), keyed as `jira_connections` is. Independent of the connection. An entry
    /// that no longer parses is dropped on read: that project reads as unset.
    #[serde(
        default,
        deserialize_with = "crate::trackers::jira::known_values",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub jira_base_urls: BTreeMap<String, JiraBaseUrl>,
    /// Whether the GitHub issues integration is on (feature 1102, FR-001). On by default, and in a
    /// file written before the switch (FR-007). While off, no GitHub issue request is made and the
    /// New worktree form offers no GitHub issue source. Service-owned so every window follows one
    /// switch (FR-008).
    #[serde(default = "default_github_issues_enabled")]
    pub github_issues_enabled: bool,
}

/// The guard's default when a file predates it: on (feature 1210, FR-008).
fn default_worktree_guard_enabled() -> bool {
    true
}

/// The switch's default when a file predates it: on (feature 041, FR-026, FR-029).
fn default_save_terminal_history() -> bool {
    true
}

/// Pull request status when no choice is stored: on (feature 040, FR-030).
fn default_pr_status_enabled() -> bool {
    true
}

/// The GitHub issues switch when a file predates it: on (feature 1102, FR-007).
fn default_github_issues_enabled() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            env_include_enabled: DEFAULT_ENV_INCLUDE_ENABLED,
            env_include_script_path: default_env_include_script_path_string(),
            env_include_timeout_secs: DEFAULT_ENV_INCLUDE_TIMEOUT_SECS,
            daemons: Vec::new(),
            next_daemon_id: 1,
            legacy_default_daemon: None,
            default_prompt_template: String::new(),
            save_terminal_history: default_save_terminal_history(),
            issue_label_types: default_mapping(),
            pr_status_enabled: default_pr_status_enabled(),
            worktree_guard_enabled: default_worktree_guard_enabled(),
            jira_enabled: false,
            jira_connections: BTreeMap::new(),
            jira_base_urls: BTreeMap::new(),
            github_issues_enabled: default_github_issues_enabled(),
        }
    }
}

impl Settings {
    /// The registry these settings hold.
    pub fn registry(&self) -> crate::fleet::daemons::DaemonRegistry {
        crate::fleet::daemons::DaemonRegistry::new(self.daemons.clone(), self.next_daemon_id)
    }

    /// Store a registry back (its entries and the id counter).
    pub fn set_registry(&mut self, registry: crate::fleet::daemons::DaemonRegistry) {
        self.next_daemon_id = registry.next_id();
        self.daemons = registry.entries().to_vec();
    }
}

/// How a settings load resolved. Always yields usable [`Settings`]; `status` distinguishes a
/// clean first run from a recovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsOutcome {
    /// The loaded settings (defaults on a missing or recovered file).
    pub settings: Settings,
    /// What happened during the load.
    pub status: LoadStatus,
}

/// Load and save application settings on the local filesystem (local-first).
/// What one [`SettingsStore::update`] saw and did.
///
/// The base status is the part a plain `io::Result` cannot carry, and it is the part BUG-025
/// needed: the reset had to be attributed by elimination from the bytes left on disk, because
/// neither log recorded that a settings write had happened at all, let alone what document it
/// merged into (T162).
#[derive(Debug)]
pub struct SettingsWrite {
    /// The status of the read this write used as its base.
    pub base: LoadStatus,
    /// What the write itself did.
    pub result: io::Result<()>,
}

impl SettingsWrite {
    /// One log line naming the writer, the process, the base, and the outcome.
    ///
    /// Formatted here in the library rather than at each call site so it can be asserted on — the
    /// same reason `attach_log_line` lives in the client's library. A diagnostic nothing tests is
    /// a diagnostic that quietly stops being written, which is the failure this task is about.
    pub fn log_line(&self, writer: &str) -> String {
        let pid = std::process::id();
        let base = match self.base {
            LoadStatus::Loaded => "loaded",
            LoadStatus::Missing => "missing",
            LoadStatus::Recovered => "recovered",
        };
        match &self.result {
            Ok(()) => format!("settings write: writer={writer} pid={pid} base={base} result=ok"),
            Err(err) => {
                format!(
                    "settings write: writer={writer} pid={pid} base={base} result=failed err={err}"
                )
            }
        }
    }
}

pub trait SettingsStore {
    /// Load settings. Never fails: a missing or corrupt file yields [`Settings::default`]
    /// with the corresponding [`LoadStatus`] (FR-019).
    fn load(&self) -> SettingsOutcome;

    /// Persist settings. Writes atomically (temp file + rename).
    fn save(&self, settings: &Settings) -> io::Result<()>;

    /// Read the stored settings, apply `change` to them, and write the result back.
    ///
    /// **The only way a writer should persist a change** (FR-010a, FR-010c). Both writers of this
    /// file — the client for its own fields, the service for its five — must merge into the
    /// document that is on disk at save time rather than into a copy of their own, and must not
    /// merge into a base that a failed read produced. Doing that as `load()` then `save()` at each
    /// call site is what BUG-025 was: the status beside the settings is easy to drop, and every
    /// caller dropped it.
    fn update(&self, change: &mut dyn FnMut(&mut Settings)) -> io::Result<()> {
        self.update_reporting(change).result
    }

    /// [`SettingsStore::update`], plus the base status the write used — for the two call sites
    /// that log it (T162). The behaviour is identical; only the report is wider.
    fn update_reporting(&self, change: &mut dyn FnMut(&mut Settings)) -> SettingsWrite {
        // Held across the read *and* the write (FR-010b, T154). Two writers whose read-modify-write
        // cycles interleave both merge into the document from before the other's change, so the
        // later writer writes the earlier one's change away — a perfectly valid file that is
        // missing a setting the user was told had been saved. Staging each write separately (T153)
        // makes the file parseable; only mutual exclusion makes it complete.
        let guard = match self.begin_exclusive() {
            Ok(guard) => guard,
            // No base was read, so there is no honest status to report. `Missing` would claim a
            // first run; the error itself says what happened.
            Err(err) => {
                return SettingsWrite {
                    base: LoadStatus::Missing,
                    result: Err(err),
                }
            }
        };
        let _guard = guard;
        let outcome = self.load();
        // A read that did not return the stored document must not be the base of a write, and a
        // read failure must not destroy the file it failed to read (FR-010c, T159).
        //
        // The test is the file, not the status. `Missing` is a first run — there is nothing to
        // lose and defaults are the right base. `Recovered` after a *corrupt* file is also safe:
        // `load` has already moved that file aside to `.bak`, so nothing survives for this write
        // to destroy. `Recovered` for a file that is still sitting there is the dangerous one —
        // present, never corrupt, merely unreadable this time — and writing defaults over it
        // replaces the saved daemon registry, because the merge preserves top-level keys only.
        if outcome.status != LoadStatus::Loaded && self.stored_document_exists() {
            // Phrased to read correctly inside the client's "Couldn't save your settings: {err}"
            // wrapper and the daemon's operation-error frame (T160) — the message a user sees is
            // the whole point of refusing rather than quietly writing defaults.
            return SettingsWrite {
                base: outcome.status,
                result: Err(io::Error::other(
                    "the settings file could not be read, and saving now would replace it with \
                     defaults",
                )),
            };
        }
        let base = outcome.status;
        let mut settings = outcome.settings;
        change(&mut settings);
        SettingsWrite {
            base,
            result: self.save(&settings),
        }
    }

    /// Whether a stored document is still present after [`SettingsStore::load`] has run.
    ///
    /// Only [`SettingsStore::update`] uses this, to tell a read failure that lost nothing from one
    /// that is about to. Defaults to `false`: an in-memory store has no document on disk that a
    /// save could destroy.
    fn stored_document_exists(&self) -> bool {
        false
    }

    /// Where [`SettingsStore::load`] preserves a file it could not parse, for a store that has
    /// such a place.
    ///
    /// Exists so the recovery can be *reported* naming the file (T158): "your settings were reset"
    /// is an apology, and the same sentence with the path is something the user can act on.
    /// `None` for a store with nothing on disk to preserve.
    fn recovery_path(&self) -> Option<PathBuf> {
        None
    }

    /// Take exclusive access for the duration of one [`SettingsStore::update`], released when the
    /// returned guard drops (FR-010b).
    ///
    /// Defaults to no guard at all: an in-memory store has one copy of the settings behind its own
    /// `Mutex`, and no second process can reach it. Only a store backed by a shared file needs
    /// this, and only that implementation pays for it.
    fn begin_exclusive(&self) -> io::Result<Box<dyn Send>> {
        Ok(Box::new(()))
    }
}

/// The on-disk shape. Unknown fields are ignored on read and **every** field takes its serde
/// default when the document omits it — both give forward compatibility (settings-schema contract).
#[derive(Debug, Serialize, Deserialize)]
struct StoredSettings {
    /// Missing → `0`, the version number no build has ever written (003 BUG-003).
    ///
    /// This field is the one thing in the document nothing reads: no migration and no gate
    /// consumes it, and `into_settings` drops it. Without a default it was nonetheless the one
    /// field a document had to carry, so a settings file written by hand — the one case where the
    /// number cannot be guessed — was rejected as corrupt, moved to `settings.json.bak`, and
    /// replaced by `Settings::default()` with nothing said.
    ///
    /// `0` rather than [`SETTINGS_VERSION`] because it is the honest answer: the document named no
    /// version, and saying so is better than recording a claim that this build wrote it.
    ///
    /// The one hazard in that choice belongs to whoever writes the first migration gate, so it is
    /// written down here rather than left to be found: `0` means *unknown*, not *older than v1*.
    /// The obvious gate, `if settings_version < SETTINGS_VERSION { migrate }`, would run every
    /// migration ever written over a hand-written document that is already in the current shape.
    /// A gate must treat `0` as "no version stated" and leave the document alone.
    #[serde(default)]
    settings_version: u32,
    /// Missing in pre-011 (v2) files → defaults to [`DEFAULT_ENV_INCLUDE_ENABLED`] (`true`).
    #[serde(default = "default_env_include_enabled")]
    env_include_enabled: bool,
    /// Missing in pre-011 (v2) files → defaults to the platform's conventional path.
    #[serde(default = "default_env_include_script_path_string")]
    env_include_script_path: String,
    /// Missing in pre-011 (v2) files → defaults to [`DEFAULT_ENV_INCLUDE_TIMEOUT_SECS`] (`10`).
    #[serde(default = "default_env_include_timeout_secs")]
    env_include_timeout_secs: u64,
    /// Feature 491: absent in every file written before it → no daemons.
    #[serde(default)]
    daemons: Vec<crate::fleet::daemons::DaemonEntry>,
    #[serde(default)]
    next_daemon_id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    legacy_default_daemon: Option<crate::fleet::daemons::DaemonId>,
    /// Missing in files written before 1161 → empty. Additive, so `settings_version` stays.
    #[serde(default)]
    default_prompt_template: String,
    /// Missing in pre-041 files → on (FR-026, FR-029). Additive and defaulted, so
    /// `settings_version` does not move for it either.
    #[serde(default = "default_save_terminal_history")]
    save_terminal_history: bool,
    /// Missing in pre-034 files → the default table (FR-021); `[]` stays `[]`. An entry naming a
    /// type this build does not know (or that does not parse at all) is dropped on read and the
    /// rest kept (R10), and a value that is not a list reads as the default table: one hand edit
    /// must not send the whole document to `.bak`. Additive and defaulted, so
    /// `settings_version` does not move for it.
    #[serde(default = "default_mapping", deserialize_with = "known_entries")]
    issue_label_types: Vec<LabelTypeEntry>,
    /// Missing → on (FR-030). Stored under its own key: every `pr_status_enabled: false` written
    /// while off was the default records no choice, so that key is no longer read. Additive and
    /// defaulted, so `settings_version` does not move for it either.
    #[serde(rename = "pull_request_status", default = "default_pr_status_enabled")]
    pr_status_enabled: bool,
    /// Missing in files written before feature 1210 → on (FR-008). Additive and defaulted, so
    /// `settings_version` does not move for it either.
    #[serde(default = "default_worktree_guard_enabled")]
    worktree_guard_enabled: bool,
    /// Missing in files written before feature 533 → off (FR-002). Additive and defaulted, so
    /// `settings_version` does not move for it either.
    #[serde(default)]
    jira_enabled: bool,
    /// Missing → none; an entry that no longer parses is dropped and the rest kept (FR-006).
    #[serde(default, deserialize_with = "crate::trackers::jira::known_values")]
    jira_connections: BTreeMap<String, JiraConnection>,
    /// Missing in files written before feature 1122 → none; an entry that no longer parses is
    /// dropped and the rest kept (FR-010). Written only when not empty. Additive and defaulted, so
    /// `settings_version` does not move.
    #[serde(
        default,
        deserialize_with = "crate::trackers::jira::known_values",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    jira_base_urls: BTreeMap<String, JiraBaseUrl>,
    /// Missing in files written before feature 1102 → on (FR-007). Additive and defaulted, so
    /// `settings_version` does not move.
    #[serde(default = "default_github_issues_enabled")]
    github_issues_enabled: bool,
}

/// The mapping's entries that parse, in order; an entry with an unknown `type` token is skipped
/// (R10). A value that is not a list at all reads as the default table, as an absent one does: one
/// bad hand edit must not send the whole document to `.bak`.
fn known_entries<'de, D>(deserializer: D) -> Result<Vec<LabelTypeEntry>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::Array(entries) => entries
            .into_iter()
            .filter_map(|entry| serde_json::from_value(entry).ok())
            .collect(),
        _ => default_mapping(),
    })
}

impl StoredSettings {
    fn from_settings(settings: &Settings) -> Self {
        Self {
            settings_version: SETTINGS_VERSION,
            env_include_enabled: settings.env_include_enabled,
            env_include_script_path: settings.env_include_script_path.clone(),
            env_include_timeout_secs: settings.env_include_timeout_secs,
            daemons: settings.daemons.clone(),
            next_daemon_id: settings.next_daemon_id,
            legacy_default_daemon: settings.legacy_default_daemon,
            default_prompt_template: settings.default_prompt_template.clone(),
            save_terminal_history: settings.save_terminal_history,
            issue_label_types: settings.issue_label_types.clone(),
            pr_status_enabled: settings.pr_status_enabled,
            worktree_guard_enabled: settings.worktree_guard_enabled,
            jira_enabled: settings.jira_enabled,
            jira_connections: settings.jira_connections.clone(),
            jira_base_urls: settings.jira_base_urls.clone(),
            github_issues_enabled: settings.github_issues_enabled,
        }
    }

    fn into_settings(self) -> Settings {
        let floor = self.daemons.iter().map(|d| d.id.0 + 1).max().unwrap_or(1);
        Settings {
            env_include_enabled: self.env_include_enabled,
            env_include_script_path: self.env_include_script_path,
            env_include_timeout_secs: clamp_env_include_timeout(self.env_include_timeout_secs),
            daemons: self.daemons,
            next_daemon_id: self.next_daemon_id.max(floor),
            legacy_default_daemon: self.legacy_default_daemon,
            default_prompt_template: self.default_prompt_template,
            save_terminal_history: self.save_terminal_history,
            issue_label_types: self.issue_label_types,
            pr_status_enabled: self.pr_status_enabled,
            worktree_guard_enabled: self.worktree_guard_enabled,
            jira_enabled: self.jira_enabled,
            jira_connections: self.jira_connections,
            jira_base_urls: self.jira_base_urls,
            github_issues_enabled: self.github_issues_enabled,
        }
    }
}

/// The production [`SettingsStore`]: a JSON file in the per-user data directory.
#[derive(Debug, Clone)]
pub struct JsonFileSettingsStore {
    path: PathBuf,
}

impl JsonFileSettingsStore {
    /// A store backed by an explicit file path (used by tests with a temp directory).
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// A store at the conventional per-user location: `<data_dir>/settings.json`, sharing
    /// the same application tuple (and therefore directory) as the projects store
    /// (settings-schema contract). Returns `None` if no data directory can be determined.
    pub fn default_location() -> Option<Self> {
        crate::platform::paths::data_subdir("settings.json").map(Self::at)
    }

    /// The sidecar whose file lock serialises read-modify-write cycles on `settings.json`.
    ///
    /// A sidecar rather than the settings file itself: the write replaces that file by rename, so
    /// a lock held on it would be a lock on an inode no later writer will ever open. The sidecar
    /// is never renamed and never deleted, so every writer that resolves the same settings path
    /// resolves the same lock inode — including the daemon inside the sandbox, where the bind
    /// mount makes the container path and the host path one file.
    fn lock_path(&self) -> PathBuf {
        self.path.with_extension("json.lock")
    }

    /// The document to write: this build's fields laid over whatever is already on disk.
    ///
    /// Rule S-5, new in v4. A settings file written by a newer build and opened by an older one
    /// used to lose the newer build's keys on the next save, silently. The flat schema made that
    /// cheap to ignore — one lost boolean; the nested `daemon` block does not, because one older
    /// build opening the file would drop a whole section.
    ///
    /// Top-level keys only. Preserving unknown keys *nested inside* a block this build does know
    /// about would mean merging recursively into a shape we are simultaneously rewriting, and the
    /// result would be neither the old value nor the new one. Documented rather than attempted.
    fn merged_with_existing(&self, stored: &StoredSettings) -> io::Result<serde_json::Value> {
        let fresh = serde_json::to_value(stored)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

        let Some(existing) = std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        else {
            // No readable file, or one that is not JSON at all: nothing to preserve. A corrupt
            // file is already handled by `load`, which moves it aside.
            return Ok(fresh);
        };

        match (existing, fresh) {
            (serde_json::Value::Object(mut base), serde_json::Value::Object(new)) => {
                for key in REMOVED_SETTINGS_KEYS {
                    base.remove(key);
                }
                base.extend(new);
                Ok(serde_json::Value::Object(base))
            }
            (_, fresh) => Ok(fresh),
        }
    }
}

impl SettingsStore for JsonFileSettingsStore {
    /// Blocks until the lock is ours (T154, T156). Waiting is the right answer over failing: the
    /// critical section is one small read and one small write, the competing writer is about to
    /// release, and a save that returns an error the user must act on — for a conflict the app
    /// resolves by waiting a millisecond — would be noise. What FR-010b forbids is the third
    /// option, proceeding *without* the lock; a lock that cannot be opened at all is a real
    /// failure and is returned as one, which stops the save before anything is written.
    fn begin_exclusive(&self) -> io::Result<Box<dyn Send>> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(self.lock_path())?;
        lock.lock()?;
        Ok(Box::new(lock))
    }

    fn recovery_path(&self) -> Option<PathBuf> {
        Some(crate::workspaces::store::backup_path_for(&self.path))
    }

    /// After a load, the file is still there for every failure except the corrupt one, which
    /// `load` has moved aside to `.bak`. That is exactly the line [`SettingsStore::update`] needs
    /// (FR-010c, T159).
    fn stored_document_exists(&self) -> bool {
        self.path.exists()
    }

    fn load(&self) -> SettingsOutcome {
        let contents = match std::fs::read_to_string(&self.path) {
            Ok(contents) => contents,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return SettingsOutcome {
                    settings: Settings::default(),
                    status: LoadStatus::Missing,
                };
            }
            // Unreadable for any other reason: recover rather than crash (Principle IV).
            Err(_) => {
                return SettingsOutcome {
                    settings: Settings::default(),
                    status: LoadStatus::Recovered,
                };
            }
        };

        match serde_json::from_str::<StoredSettings>(&contents) {
            Ok(stored) => SettingsOutcome {
                settings: stored.into_settings(),
                status: LoadStatus::Loaded,
            },
            Err(_) => {
                // Corrupt: preserve the bad file (best-effort) and recover to defaults.
                let _ = std::fs::rename(
                    &self.path,
                    crate::workspaces::store::backup_path_for(&self.path),
                );
                SettingsOutcome {
                    settings: Settings::default(),
                    status: LoadStatus::Recovered,
                }
            }
        }
    }

    fn save(&self, settings: &Settings) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let stored = StoredSettings::from_settings(settings);
        let json = serde_json::to_string_pretty(&self.merged_with_existing(&stored)?)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

        // Atomic write: temp file in the same directory, then rename over the target. The
        // staging path is this write's alone (T153); sharing one across writers is what produced
        // the truncated documents in BUG-025.
        crate::workspaces::store::write_atomic(&self.path, &json)
    }
}

/// The settings keys earlier versions stored and this one does not know (#2999): read as if absent, and
/// dropped from the file by the next save, so none comes back on a rollback.
pub const REMOVED_SETTINGS_KEYS: [&str; 22] = [
    "theme",
    "reduce_motion",
    "suggestion_chips",
    "show_raw_events",
    "folded_origins",
    "filter_open",
    "composer_options_open",
    "dismissed_offers",
    "review_single_keys",
    "diff_layout",
    "setup_commands",
    "desktop_notifications",
    "notification_kinds",
    "long_task_threshold_secs",
    "scrollback_lines",
    "pi_activity_component",
    "tool_server_enabled",
    "cross_session_access",
    "default_ai_cli",
    "plan_usage_enabled",
    "plan_usage_warn_percent",
    "pr_status_enabled",
];

/// The settings keys the Kubernetes-only runtime retires (#2492, FR-018): the container sandbox's
/// profile, its container name and the image it ran. Each is looked up at the top of the document
/// and inside its `daemon` block. The registry (`daemons`) is not touched: its entries of a removed
/// kind are kept verbatim (FR-008).
pub const RETIRED_SETTINGS_KEYS: [&str; 3] = ["sandbox", "container_name", "image"];

/// What [`migrate_retired_settings`] found, or would remove.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MigrationReport {
    /// Each retired key present, as a dotted path (`daemon.sandbox`), in `RETIRED_SETTINGS_KEYS` order, top level before `daemon`.
    pub removed: Vec<String>,
    /// The copy of the original file, when this run wrote it.
    pub backup: Option<PathBuf>,
}

/// The retired keys `document` holds, as dotted paths.
fn retired_keys_in(document: &serde_json::Value) -> Vec<String> {
    let mut found = Vec::new();
    for key in RETIRED_SETTINGS_KEYS {
        if document.get(key).is_some() {
            found.push(key.to_string());
        }
        if document.get("daemon").and_then(|d| d.get(key)).is_some() {
            found.push(format!("daemon.{key}"));
        }
    }
    found
}

/// Why the daemon does not start on the settings file at `path`: the first retired key it holds, with
/// the migration that removes it (#2492, FR-018). `None` for a file without one, and for a file that
/// is missing or unreadable: loading decides those.
pub fn retired_settings_refusal(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let document: serde_json::Value = serde_json::from_str(&text).ok()?;
    let key = retired_keys_in(&document).into_iter().next()?;
    // The path is in the command too: without it the command takes the default data directory's
    // file, which is another one when `daemon.data_dir` is set.
    let path = path.display();
    Some(format!(
        "unsupported config: key \"{key}\" in {path} was removed; run micold-daemon config --migrate {path}"
    ))
}

/// Remove the retired keys from the settings file at `path` (#2492, FR-018, research R10).
///
/// Run only by the explicit `micold-daemon config --migrate`, never at start-up. Before it writes,
/// it copies the original to `<file>.bak` unless that copy already exists (the first copy is the
/// one worth keeping). With `dry_run` nothing is written. A file without a retired key is left
/// untouched, so a second run is a no-op.
///
/// # Errors
/// The file cannot be read, is not a JSON object, or cannot be written.
pub fn migrate_retired_settings(path: &Path, dry_run: bool) -> io::Result<MigrationReport> {
    let text = std::fs::read_to_string(path)?;
    let mut document: serde_json::Value = serde_json::from_str(&text)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    if !document.is_object() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the settings file is not a JSON object",
        ));
    }
    let removed = retired_keys_in(&document);
    if removed.is_empty() || dry_run {
        return Ok(MigrationReport {
            removed,
            backup: None,
        });
    }
    let backup = crate::workspaces::store::backup_path_for(path);
    let wrote_backup = !backup.exists();
    if wrote_backup {
        std::fs::write(&backup, &text)?;
    }
    for key in RETIRED_SETTINGS_KEYS {
        if let Some(object) = document.as_object_mut() {
            object.remove(key);
        }
        if let Some(daemon) = document.get_mut("daemon").and_then(|d| d.as_object_mut()) {
            daemon.remove(key);
        }
    }
    let json = serde_json::to_string_pretty(&document)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    crate::workspaces::store::write_atomic(path, &json)?;
    Ok(MigrationReport {
        removed,
        backup: wrote_backup.then_some(backup),
    })
}

// ---------------------------------------------------------------------------------------
// In-memory fake for unit tests. Public (not `#[cfg(test)]`) so integration tests in
// `tests/` can share it, matching `FakeGit` (FR-019, feature 021 T048). Pure — no disk.
// ---------------------------------------------------------------------------------------

use std::sync::Mutex;

/// An in-memory [`SettingsStore`] for tests: serves fixed settings and records every write.
///
/// `Mutex` rather than `RefCell` because the daemon boxes its settings store as `Send + Sync`.
#[derive(Debug, Default)]
pub struct FakeSettingsStore {
    inner: Mutex<FakeSettingsState>,
}

#[derive(Debug, Default)]
struct FakeSettingsState {
    settings: Settings,
    status: Option<LoadStatus>,
    /// Every settings value handed to `save`, in call order.
    saves: Vec<Settings>,
    /// When set, the next `save` fails with this kind.
    fail_next_save: Option<io::ErrorKind>,
    /// What [`SettingsStore::recovery_path`] answers; `None` for a store that kept nothing.
    recovery_path: Option<PathBuf>,
}

impl FakeSettingsStore {
    /// A store that has never been written: defaults, [`LoadStatus::Missing`].
    pub fn new() -> Self {
        Self::default()
    }

    /// A store serving `settings` as a clean [`LoadStatus::Loaded`].
    pub fn loaded(settings: Settings) -> Self {
        let fake = Self::new();
        {
            let mut state = fake.inner.lock().expect("fake lock");
            state.settings = settings;
            state.status = Some(LoadStatus::Loaded);
        }
        fake
    }

    /// A store whose file was unparseable: defaults, [`LoadStatus::Recovered`].
    pub fn recovered() -> Self {
        let fake = Self::new();
        fake.inner.lock().expect("fake lock").status = Some(LoadStatus::Recovered);
        fake
    }

    /// A recovered store that kept the unreadable file at `preserved` — the shape
    /// [`JsonFileSettingsStore`] leaves behind, without naming it outside the shell's single
    /// assembly point (FR-018).
    pub fn recovered_keeping(preserved: PathBuf) -> Self {
        let fake = Self::recovered();
        fake.inner.lock().expect("fake lock").recovery_path = Some(preserved);
        fake
    }

    /// Make the next [`SettingsStore::save`] fail.
    pub fn failing_save(self, kind: io::ErrorKind) -> Self {
        self.inner.lock().expect("fake lock").fail_next_save = Some(kind);
        self
    }

    /// Every settings value handed to `save`, in call order.
    pub fn saves(&self) -> Vec<Settings> {
        self.inner.lock().expect("fake lock").saves.clone()
    }
}

impl SettingsStore for FakeSettingsStore {
    fn load(&self) -> SettingsOutcome {
        let state = self.inner.lock().expect("fake lock");
        SettingsOutcome {
            settings: state.settings.clone(),
            status: state.status.unwrap_or(LoadStatus::Missing),
        }
    }

    fn recovery_path(&self) -> Option<PathBuf> {
        self.inner.lock().expect("fake lock").recovery_path.clone()
    }

    fn save(&self, settings: &Settings) -> io::Result<()> {
        let mut state = self.inner.lock().expect("fake lock");
        if let Some(kind) = state.fail_next_save.take() {
            return Err(io::Error::new(kind, "fake: save refused"));
        }
        state.saves.push(settings.clone());
        state.settings = settings.clone();
        Ok(())
    }
}

/// #2999: the settings file of protocol 132 under this version (contracts/settings-file.md).
#[cfg(test)]
mod removed_settings_tests {
    use super::*;

    /// Written by version 132 with every setting at a value other than its default.
    const OLD: &str =
        include_str!("../../../micold-orchestrator/tests/fixtures/daemon_v132/settings.json");
    /// The same with each removed key holding a value of the wrong type.
    const WRONG_TYPES: &str = include_str!(
        "../../../micold-orchestrator/tests/fixtures/daemon_v132/settings_wrong_types.json"
    );

    fn store_of(text: &str) -> (tempfile::TempDir, JsonFileSettingsStore) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, text).unwrap();
        (dir, JsonFileSettingsStore::at(path))
    }

    fn written(store: &JsonFileSettingsStore) -> serde_json::Map<String, serde_json::Value> {
        serde_json::from_str(&std::fs::read_to_string(&store.path).unwrap()).unwrap()
    }

    /// S1, S2: the kept settings have their stored values, whatever the removed keys hold.
    #[test]
    fn an_old_file_loads_whatever_its_removed_keys_hold() {
        let (_dir, store) = store_of(OLD);
        let old = store.load();
        assert_eq!(old.status, LoadStatus::Loaded);
        assert_ne!(old.settings, Settings::default());
        assert!(!old.settings.env_include_enabled);
        let (_dir, store) = store_of(WRONG_TYPES);
        let wrong = store.load();
        assert_eq!(wrong.status, LoadStatus::Loaded);
        assert_eq!(wrong.settings, old.settings);
    }

    /// S3, S4: loading writes nothing; a save drops the removed keys and keeps every other one.
    #[test]
    fn a_save_drops_the_removed_keys_and_keeps_every_other() {
        let (_dir, store) = store_of(OLD);
        let settings = store.load().settings;
        assert_eq!(std::fs::read_to_string(&store.path).unwrap(), OLD);
        let before = written(&store);
        store.save(&settings).unwrap();
        let after = written(&store);
        for (key, value) in &before {
            if REMOVED_SETTINGS_KEYS.contains(&key.as_str()) {
                assert!(!after.contains_key(key), "{key} is dropped");
            } else {
                assert_eq!(after.get(key), Some(value), "{key} is kept");
            }
        }
        assert_eq!(store.load().settings, settings);
    }

    /// The list names keys version 132 really wrote, and none this version still stores.
    #[test]
    fn the_removed_keys_are_those_of_the_old_file_this_version_does_not_know() {
        let (_dir, store) = store_of(OLD);
        let old = written(&store);
        let known =
            serde_json::to_value(StoredSettings::from_settings(&Settings::default())).unwrap();
        for key in REMOVED_SETTINGS_KEYS {
            assert!(old.contains_key(key), "version 132 wrote {key}");
            assert!(known.get(key).is_none(), "{key} is still stored");
        }
    }
}

#[cfg(test)]
mod migrate_retired_tests {
    use super::*;

    const DOCUMENT: &str = r#"{
  "settings_version": 4,
  "env_include_timeout_secs": 25,
  "container_name": "top",
  "daemon": {
    "placement": "local_sandbox",
    "sandbox": { "image_choice": "basic", "survive_logout": true },
    "container_name": "micold-daemon",
    "image": "ghcr.io/x/y:1"
  },
  "daemons": [
    { "id": 1, "name": "box", "runtime": { "container": { "container_name": "kept", "port": 7 } } }
  ]
}"#;

    fn file(text: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, text).unwrap();
        (dir, path)
    }

    fn read(path: &Path) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn removes_the_retired_keys_and_keeps_the_rest_and_the_registry() {
        let (_dir, path) = file(DOCUMENT);
        let report = migrate_retired_settings(&path, false).unwrap();
        assert_eq!(report.removed.len(), 4);
        let after = read(&path);
        assert!(after.get("container_name").is_none());
        assert!(after["daemon"].get("sandbox").is_none());
        assert!(after["daemon"].get("container_name").is_none());
        assert!(after["daemon"].get("image").is_none());
        assert_eq!(after["daemon"]["placement"], "local_sandbox");
        assert_eq!(after["env_include_timeout_secs"], 25);
        assert_eq!(
            after["daemons"],
            read_str(DOCUMENT)["daemons"],
            "registry entries are kept"
        );
    }

    fn read_str(text: &str) -> serde_json::Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn reports_each_key_in_order() {
        let (_dir, path) = file(DOCUMENT);
        let report = migrate_retired_settings(&path, true).unwrap();
        assert_eq!(
            report.removed,
            [
                "daemon.sandbox",
                "container_name",
                "daemon.container_name",
                "daemon.image"
            ]
        );
    }

    #[test]
    fn writes_the_backup_once_and_is_idempotent() {
        let (_dir, path) = file(DOCUMENT);
        let backup = crate::workspaces::store::backup_path_for(&path);
        let first = migrate_retired_settings(&path, false).unwrap();
        assert_eq!(first.backup.as_deref(), Some(backup.as_path()));
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), DOCUMENT);
        let migrated = std::fs::read_to_string(&path).unwrap();

        let second = migrate_retired_settings(&path, false).unwrap();
        assert_eq!(second, MigrationReport::default());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), migrated);
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), DOCUMENT);
    }

    #[test]
    fn keeps_an_existing_backup_when_a_retired_key_returns() {
        let (_dir, path) = file(DOCUMENT);
        let backup = crate::workspaces::store::backup_path_for(&path);
        std::fs::write(&backup, "first copy").unwrap();
        let report = migrate_retired_settings(&path, false).unwrap();
        assert!(!report.removed.is_empty());
        assert_eq!(report.backup, None);
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), "first copy");
    }

    #[test]
    fn a_dry_run_changes_nothing() {
        let (_dir, path) = file(DOCUMENT);
        migrate_retired_settings(&path, true).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), DOCUMENT);
        assert!(!crate::workspaces::store::backup_path_for(&path).exists());
    }

    #[test]
    fn refuses_a_missing_file_and_a_document_that_is_not_an_object() {
        let dir = tempfile::tempdir().unwrap();
        let missing = migrate_retired_settings(&dir.path().join("none.json"), false).unwrap_err();
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);
        let (_d, path) = file("[1]");
        assert_eq!(
            migrate_retired_settings(&path, false).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let (_d2, bad) = file("{ nope");
        assert_eq!(
            migrate_retired_settings(&bad, false).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
