//! The registry of session daemons and the worktree-to-daemon binding (feature 491).
//!
//! The client owns the list; each daemon stays an independent process. Everything here is a pure
//! rule over plain data, so it is testable without a runtime (Constitution Principle I).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::fleet::sandbox::SandboxProfile;

/// The longest container name [`default_container_name`] returns.
pub const DEFAULT_CONTAINER_NAME_MAX: usize = 63;

/// The fewest characters a container name may have: Docker and Podman refuse a one-character name
/// (feature 1422).
pub const CONTAINER_NAME_MIN: usize = 2;

/// Whether `name`, trimmed, has at least [`CONTAINER_NAME_MIN`] characters (characters, not bytes).
pub fn container_name_long_enough(name: &str) -> bool {
    name.trim().chars().count() >= CONTAINER_NAME_MIN
}

/// The container name a daemon named `name` gets when none is typed (feature 1116): the name
/// trimmed, each run of characters outside `[A-Za-z0-9_.-]` replaced by one `-`, cut to
/// [`DEFAULT_CONTAINER_NAME_MAX`], then stripped of leading non-alphanumerics and trailing
/// `-`, `_` and `.`. `None` when nothing usable is left.
pub fn default_container_name(name: &str) -> Option<String> {
    let mut mapped = String::new();
    let mut replaced = false;
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
            mapped.push(c);
            replaced = false;
        } else if !replaced {
            mapped.push('-');
            replaced = true;
        }
    }
    mapped.truncate(DEFAULT_CONTAINER_NAME_MAX);
    let kept = mapped
        .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
        .trim_end_matches(['-', '_', '.']);
    (!kept.is_empty()).then(|| kept.to_string())
}

/// What a remote-over-SSH daemon's runtime is called wherever a row shows it.
pub const SSH_RUNTIME_LABEL: &str = "Remote over SSH";

/// Stable key of a daemon. Allocated from the registry's counter and never reused, so removing a
/// daemon and adding another of the same name cannot inherit its bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DaemonId(pub u32);

/// A daemon's display name: trimmed, non-empty, unique case-insensitively within a registry.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DaemonName(String);

/// The container runtime's settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RawContainerSettings")]
pub struct ContainerSettings {
    /// What the container may reach and run.
    #[serde(default)]
    pub profile: SandboxProfile,
    /// The container's name, which is also how an existing one is found and adopted.
    pub container_name: String,
    /// The loopback port the container's SSH server is published on.
    pub port: u16,
    /// A one-time notice from the read-repair, kept until a start on the basic image succeeds
    /// (FR-016). Omitted from the file when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migration: Option<MigrationNotice>,
}

/// What the read-repair did to a stored daemon that the user should be told (FR-016).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationNotice {
    /// The stored image was the released daemon image; the daemon moves to the basic image on its
    /// next start.
    MovedOffReleasedImage,
    /// The saved settings named an item #1002 removed — the SSH agent or the git credential store of
    /// a container daemon, the git credentials or SSH key of a Kubernetes one (FR-003). Kept on the
    /// [`DaemonEntry`] until the user dismisses it.
    RemovedGitCredentials,
}

/// The credential that replaces the removed items, named once so that a change of credential source
/// (decision D7) edits one line. A macro, not only a `const`, so [`MigrationNotice::message`] can
/// stay a `&'static str` built with `concat!`.
macro_rules! scoped_credential {
    () => {
        "a short-lived GitHub App token scoped to the one repository a session works on"
    };
}

/// What replaces the removed git credential items (FR-003).
pub const SCOPED_CREDENTIAL: &str = scoped_credential!();

impl MigrationNotice {
    /// The row text (contracts/daemon-settings.md).
    pub fn message(self) -> &'static str {
        match self {
            MigrationNotice::MovedOffReleasedImage => {
                "Moved off the released daemon image; it moves to the basic image on its next start."
            }
            MigrationNotice::RemovedGitCredentials => concat!(
                "The SSH agent, SSH key and git credentials items were removed: they handed the ",
                "sandbox your whole git identity. A sandbox started before this change is replaced ",
                "on its next start, ending any session still running in it. Until ",
                scoped_credential!(),
                " is set up, the sandbox cannot push."
            ),
        }
    }
}

/// The stored shape of [`ContainerSettings`]: the profile's read may have moved it off the released
/// image, which becomes the stored [`MigrationNotice`].
#[derive(Deserialize)]
struct RawContainerSettings {
    #[serde(default)]
    profile: SandboxProfile,
    container_name: String,
    port: u16,
    #[serde(default)]
    migration: Option<MigrationNotice>,
}

impl From<RawContainerSettings> for ContainerSettings {
    fn from(mut raw: RawContainerSettings) -> Self {
        if raw.profile.take_moved_off_released() {
            raw.migration = Some(MigrationNotice::MovedOffReleasedImage);
        }
        Self {
            profile: raw.profile,
            container_name: raw.container_name,
            port: raw.port,
            migration: raw.migration,
        }
    }
}

/// What a daemon runs in. Runtime is data, so later runtimes add a variant, not a surface.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DaemonRuntime {
    /// A detached process on this machine.
    Host,
    /// A container on this machine.
    Container(ContainerSettings),
    /// A host reached through the user's own `ssh` (feature 489).
    Ssh(crate::fleet::ssh::SshSettings),
    /// A pod in a Kubernetes cluster reached through the API server's port-forward (feature 686).
    Kubernetes(crate::fleet::kube_settings::KubeSettings),
    /// A runtime this build does not know: kept verbatim on save, never started.
    Unsupported {
        /// The `kind` the file named.
        kind: String,
        /// The whole stored value, written back unchanged.
        raw: serde_json::Value,
    },
}

/// One configured daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RawDaemonEntry")]
pub struct DaemonEntry {
    /// Stable identity.
    pub id: DaemonId,
    /// Display name.
    pub name: DaemonName,
    /// What it runs in.
    pub runtime: DaemonRuntime,
    /// Connect this daemon when the app launches.
    #[serde(default)]
    pub auto_start: bool,
    /// A one-time notice about this daemon's saved settings, kept until the user dismisses it
    /// ([`DaemonRegistry::dismiss_notice`]). Today only [`MigrationNotice::RemovedGitCredentials`]:
    /// [`ContainerSettings::migration`] is cleared by a start, which this must survive. Omitted from
    /// the file when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<MigrationNotice>,
    /// The settings the daemon's `daemon.toml` is rendered from beyond what the runtime holds
    /// (#1525, FR-005). Omitted from the file while none is set.
    #[serde(default, skip_serializing_if = "FileSettings::is_empty")]
    pub file: FileSettings,
}

/// One `[[projects]]` entry of a daemon's configuration file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSetting {
    /// The project's path on the daemon's machine.
    pub path: PathBuf,
    /// The repository to clone it from, when it is not already there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
}

/// One `[[ai.cli]]` entry as Settings stores it (#1532, FR-013d). Only the fields Settings →
/// Daemons offers; `env`, `token_file`, `place` and `use_machine_sign_in` have no form field yet
/// and stay at the file's own default until a later milestone adds one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiCliSetting {
    /// The CLI this entry configures.
    pub id: crate::platform::daemon_config::CliId,
    /// `false` drops the CLI from provisioning; `true`/unset offers it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// A `MAJOR.MINOR.PATCH` override of the pinned version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Appended after the CLI's own launch arguments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// The default model (`claude_code` only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The CLI's endpoint (`claude_code` and `codex` only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_base_url: Option<String>,
    /// A delivered sign-in's path on the daemon's machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in_file: Option<PathBuf>,
    /// An API key file's path on the daemon's machine, read when used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_file: Option<PathBuf>,
    /// The CLI's user settings file (container and pod only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_file: Option<PathBuf>,
}

/// What a daemon's configuration file holds that the runtime does not decide. Unset means the
/// daemon uses the kind's default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSettings {
    /// `daemon.data_dir`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_dir: Option<PathBuf>,
    /// `storage.clone_root`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clone_root: Option<PathBuf>,
    /// `auth.client_token_file`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_token_file: Option<PathBuf>,
    /// `daemon.idle_stop`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_stop: Option<crate::platform::daemon_config::IdleStopSetting>,
    /// The `[[projects]]` entries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<ProjectSetting>,
    /// The `[startup]` table: the start script and how it runs (#1533, FR-010). An inline script's
    /// text is not here: it is a file in the app data (`StartupScript::Inline`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub startup: Option<StartupSettings>,
    /// The SSH key, signing key, CA bundle and session files (#1536).
    #[serde(default, skip_serializing_if = "SessionExtras::is_empty")]
    pub extras: SessionExtras,
    /// The `[[ai.cli]]` entries Settings → Daemons configures (#1532, FR-013d).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ai_cli: Vec<AiCliSetting>,
    /// `daemon.id`: the id a provisioned daemon announces to the orchestrator (#1726, R6),
    /// generated once by [`new_wire_id`]. `None` for the host daemon, which is `local`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wire_id: Option<crate::platform::protocol::routing::WireDaemonId>,
}

/// A new wire id for the daemon named `name` (#1726, R6): `slugify(name)-<8 hex>`, the hex from a
/// fresh UUID so two machines' daemons never collide; `daemon-<8 hex>` when nothing of the name is
/// left, the name part trimmed so the whole fits 63 characters.
pub fn new_wire_id(name: &str) -> crate::platform::protocol::routing::WireDaemonId {
    let suffix = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let mut slug = crate::workspaces::naming::slugify(name);
    slug.truncate(crate::platform::protocol::routing::MAX_DAEMON_ID_LEN - suffix.len() - 1);
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "daemon" } else { slug };
    crate::platform::protocol::routing::WireDaemonId::new(format!("{slug}-{suffix}"))
        .expect("a slug and hex are a valid id")
}

/// A file copied into the session home (`[[session.files]]`, #1536).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionFileSetting {
    /// The read-only source on the daemon's machine.
    pub file: PathBuf,
    /// The target, relative to the session home.
    pub target: PathBuf,
    /// An octal mode such as `0600`; unset takes the schema's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

/// The extras a sandbox daemon's sessions get (#1536, FR-036..038): `[git] ssh_key_file`,
/// `known_hosts_file`, `signing_key_file`, `[network] ca_file` and `[[session.files]]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionExtras {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_key_file: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known_hosts_file: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_key_file: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ca_file: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<SessionFileSetting>,
}

impl SessionExtras {
    /// Whether nothing is set.
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// Where a daemon's start script comes from (#1533).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupScript {
    /// A script file the user picked.
    File(PathBuf),
    /// Text written in Settings, kept as `<app data>/daemons/<id>/startup.sh`; the entry holds only
    /// this marker, never the text.
    Inline,
}

/// A daemon's start script and the `[startup]` keys around it (#1533, FR-010). Unset keys take
/// the schema's defaults: no timeout, `refuse`, `every_start`, the environment exported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupSettings {
    /// The script.
    pub script: StartupScript,
    /// `startup.shell`; unset is the daemon's default shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<PathBuf>,
    /// `startup.timeout_secs`, kept signed so an out-of-range value reaches the check's reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<i64>,
    /// `startup.on_failure`.
    #[serde(default)]
    pub on_failure: crate::platform::daemon_config::OnFailure,
    /// `startup.run`.
    #[serde(default)]
    pub run: crate::platform::daemon_config::RunPolicy,
    /// `startup.env_file`: the path of a file of secrets, never their values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env_file: Option<PathBuf>,
    /// `startup.export_env`.
    #[serde(default = "default_export_env")]
    pub export_env: bool,
}

fn default_export_env() -> bool {
    true
}

impl StartupSettings {
    /// Settings for `script` with every other key at its default.
    pub fn new(script: StartupScript) -> Self {
        Self {
            script,
            shell: None,
            timeout_secs: None,
            on_failure: Default::default(),
            run: Default::default(),
            env_file: None,
            export_env: true,
        }
    }
}

/// Whether the application delivers a start script to a daemon of `kind` (#1533). Settings offers
/// the Start script group only for a kind that does, so no savable group sits on main without
/// delivery. Each delivery milestone turns its kind on: host and SSH (#1526), container (#1527,
/// delivered by #1533 M5), pod (#1528, delivered by #1533 M6): every kind delivers now.
pub fn start_script_delivered(kind: crate::platform::daemon_config::Kind) -> bool {
    use crate::platform::daemon_config::Kind;
    matches!(
        kind,
        Kind::Host | Kind::Ssh | Kind::Container | Kind::Kubernetes
    )
}

impl FileSettings {
    /// Whether nothing is set.
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// The stored shape of [`DaemonEntry`]: reading the runtime's settings may have dropped a removed
/// git credential item, which becomes the stored notice (FR-002, FR-003).
#[derive(Deserialize)]
struct RawDaemonEntry {
    id: DaemonId,
    name: DaemonName,
    runtime: DaemonRuntime,
    #[serde(default)]
    auto_start: bool,
    #[serde(default)]
    notice: Option<MigrationNotice>,
    #[serde(default)]
    file: FileSettings,
}

impl From<RawDaemonEntry> for DaemonEntry {
    fn from(mut raw: RawDaemonEntry) -> Self {
        if take_removed_git_credentials(&mut raw.runtime) {
            raw.notice = Some(MigrationNotice::RemovedGitCredentials);
        }
        Self {
            id: raw.id,
            name: raw.name,
            runtime: raw.runtime,
            auto_start: raw.auto_start,
            notice: raw.notice,
            file: raw.file,
        }
    }
}

/// Whether reading `runtime`'s settings dropped an item #1002 removed; clears the flag, so the
/// notice is raised once per read and, after the next save drops the names, never again.
fn take_removed_git_credentials(runtime: &mut DaemonRuntime) -> bool {
    match runtime {
        DaemonRuntime::Container(c) => c.profile.take_removed_git_credentials(),
        DaemonRuntime::Kubernetes(k) => k.take_removed_git_credentials(),
        _ => false,
    }
}

/// Why a registry change was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    /// Another daemon has this name, ignoring case.
    DuplicateName,
    /// The name is empty after trimming.
    BlankName,
    /// Another daemon already uses this container name or port.
    ContainerInUse {
        /// The daemon that holds it.
        other: DaemonId,
    },
    /// Another remote daemon already reaches this host, user and port (FR-016).
    SshDuplicate {
        /// The daemon that holds it.
        other: DaemonId,
    },
    /// A field is missing or out of range.
    InvalidField {
        /// Which field.
        field: &'static str,
    },
    /// A host daemon exists already.
    HostExists,
    /// No daemon has this id.
    UnknownDaemon,
}

/// The ordered list of daemons and the counter ids are allocated from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DaemonRegistry {
    entries: Vec<DaemonEntry>,
    next_id: u32,
}

/// Where a worktree runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    /// On this daemon.
    Bound(DaemonId),
    /// Its daemon was removed, or it never had one a legacy default can supply.
    NoDaemon,
}

impl DaemonName {
    /// Trim and check a name (uniqueness is the registry's rule).
    pub fn new(raw: &str) -> Result<Self, RegistryError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(RegistryError::BlankName);
        }
        Ok(Self(trimmed.to_string()))
    }

    /// The name as shown.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl DaemonRuntime {
    /// The [`Self::label`] of every variant, for the one test that lists them (#2492, FR-003): M6
    /// reduces it to `["Kubernetes", "Unsupported"]`.
    pub const LABELS: [&'static str; 5] = [
        "Host",
        "Container",
        SSH_RUNTIME_LABEL,
        "Kubernetes",
        "Unsupported",
    ];

    /// The plain value shown in lists.
    pub fn label(&self) -> &'static str {
        match self {
            DaemonRuntime::Host => "Host",
            DaemonRuntime::Container(_) => "Container",
            DaemonRuntime::Ssh(_) => SSH_RUNTIME_LABEL,
            DaemonRuntime::Kubernetes(_) => "Kubernetes",
            DaemonRuntime::Unsupported { .. } => "Unsupported",
        }
    }

    /// Whether this build can start a daemon of this runtime.
    pub fn is_startable(&self) -> bool {
        !matches!(self, DaemonRuntime::Unsupported { .. })
    }
}

/// Why no port could be picked for a container daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortPickError {
    /// The source gave only taken or zero ports, or failed.
    NoFreePort,
}

/// How many ports `pick_free_port` asks for before it gives up.
const PORT_PICK_ATTEMPTS: usize = 16;

/// The first port `next` yields that is non-zero and not in `taken`; gives up after 16 misses or
/// on an error from `next`.
pub fn pick_free_port(
    taken: &[u16],
    next: &mut dyn FnMut() -> std::io::Result<u16>,
) -> Result<u16, PortPickError> {
    for _ in 0..PORT_PICK_ATTEMPTS {
        let port = next().map_err(|_| PortPickError::NoFreePort)?;
        if port != 0 && !taken.contains(&port) {
            return Ok(port);
        }
    }
    Err(PortPickError::NoFreePort)
}

/// A port the OS hands out on the loopback interface: bindable at this instant.
pub fn os_free_loopback_port() -> std::io::Result<u16> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    Ok(listener.local_addr()?.port())
}

impl DaemonRegistry {
    /// Give every daemon but the host a wire id it lacks (#1726, R6): entries saved before ids
    /// existed get one the next time the app loads them. `true` when one was added.
    pub fn ensure_wire_ids(&mut self) -> bool {
        let mut added = false;
        for entry in &mut self.entries {
            if !matches!(entry.runtime, DaemonRuntime::Host) && entry.file.wire_id.is_none() {
                entry.file.wire_id = Some(new_wire_id(entry.name.as_str()));
                added = true;
            }
        }
        added
    }

    /// Every stored container port.
    pub fn container_ports(&self) -> Vec<u16> {
        self.entries
            .iter()
            .filter_map(|e| match &e.runtime {
                DaemonRuntime::Container(c) => Some(c.port),
                _ => None,
            })
            .collect()
    }

    /// A registry over stored entries and the stored counter.
    pub fn new(entries: Vec<DaemonEntry>, next_id: u32) -> Self {
        Self { entries, next_id }
    }

    /// The entries in order.
    pub fn entries(&self) -> &[DaemonEntry] {
        &self.entries
    }

    /// Clear the migration notice of a container daemon that started on the basic image (FR-016).
    /// Whether there was one to clear.
    pub fn clear_migration(&mut self, id: DaemonId) -> bool {
        let Some(DaemonRuntime::Container(c)) = self
            .entries
            .iter_mut()
            .find(|e| e.id == id)
            .map(|e| &mut e.runtime)
        else {
            return false;
        };
        c.migration.take().is_some()
    }

    /// The id the next added daemon receives.
    pub fn next_id(&self) -> u32 {
        self.next_id
    }

    /// The entry with this id.
    pub fn get(&self, id: DaemonId) -> Option<&DaemonEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Add a daemon; returns its new id.
    pub fn add(
        &mut self,
        name: &str,
        runtime: DaemonRuntime,
        auto_start: bool,
    ) -> Result<DaemonId, RegistryError> {
        self.add_resolved(
            name,
            runtime,
            auto_start,
            &crate::fleet::ssh::config_hosts::literal_identity,
        )
    }

    /// [`Self::add`], judging "the same remote machine" by `identity` (what `ssh -G` resolved)
    /// instead of the host as typed, so two aliases of one machine are one daemon (R12).
    pub fn add_resolved(
        &mut self,
        name: &str,
        runtime: DaemonRuntime,
        auto_start: bool,
        identity: &dyn Fn(&crate::fleet::ssh::SshTarget) -> crate::fleet::ssh::SshIdentity,
    ) -> Result<DaemonId, RegistryError> {
        let name = DaemonName::new(name)?;
        self.check(None, &name, &runtime, identity)?;
        let id = DaemonId(self.next_id.max(1));
        self.next_id = id.0 + 1;
        self.entries.push(DaemonEntry {
            id,
            name,
            runtime,
            auto_start,
            notice: None,
            file: FileSettings::default(),
        });
        self.ensure_wire_ids();
        Ok(id)
    }

    /// Replace a daemon's name, runtime and auto-start; its id never changes.
    pub fn edit(
        &mut self,
        id: DaemonId,
        name: &str,
        runtime: DaemonRuntime,
        auto_start: bool,
    ) -> Result<(), RegistryError> {
        self.edit_resolved(
            id,
            name,
            runtime,
            auto_start,
            &crate::fleet::ssh::config_hosts::literal_identity,
        )
    }

    /// [`Self::edit`], judging the remote machine by `identity` as [`Self::add_resolved`] does.
    pub fn edit_resolved(
        &mut self,
        id: DaemonId,
        name: &str,
        runtime: DaemonRuntime,
        auto_start: bool,
        identity: &dyn Fn(&crate::fleet::ssh::SshTarget) -> crate::fleet::ssh::SshIdentity,
    ) -> Result<(), RegistryError> {
        let name = DaemonName::new(name)?;
        if self.get(id).is_none() {
            return Err(RegistryError::UnknownDaemon);
        }
        self.check(Some(id), &name, &runtime, identity)?;
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.name = name;
            entry.runtime = runtime;
            entry.auto_start = auto_start;
        }
        Ok(())
    }

    /// Replace a daemon's file settings.
    pub fn set_file(&mut self, id: DaemonId, file: FileSettings) -> Result<(), RegistryError> {
        let entry = self
            .entries
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or(RegistryError::UnknownDaemon)?;
        // The wire id is the app's, not a setting: a file from Settings never drops it (#1726).
        let wire_id = file.wire_id.clone().or_else(|| entry.file.wire_id.take());
        entry.file = FileSettings { wire_id, ..file };
        Ok(())
    }

    /// The rules every change must satisfy, ignoring the entry being edited.
    fn check(
        &self,
        editing: Option<DaemonId>,
        name: &DaemonName,
        runtime: &DaemonRuntime,
        identity: &dyn Fn(&crate::fleet::ssh::SshTarget) -> crate::fleet::ssh::SshIdentity,
    ) -> Result<(), RegistryError> {
        let others = || self.entries.iter().filter(|e| Some(e.id) != editing);
        if others().any(|e| e.name.0.to_lowercase() == name.0.to_lowercase()) {
            return Err(RegistryError::DuplicateName);
        }
        match runtime {
            DaemonRuntime::Host => {
                if others().any(|e| e.runtime == DaemonRuntime::Host) {
                    return Err(RegistryError::HostExists);
                }
            }
            DaemonRuntime::Container(c) => {
                if c.container_name.trim().is_empty() {
                    return Err(RegistryError::InvalidField {
                        field: "container_name",
                    });
                }
                if c.port == 0 {
                    return Err(RegistryError::InvalidField { field: "port" });
                }
                if c.profile.image.validate().iter().any(|p| p.is_fatal()) {
                    return Err(RegistryError::InvalidField { field: "image" });
                }
                let holder = others().find_map(|e| match &e.runtime {
                    DaemonRuntime::Container(o)
                        if o.container_name == c.container_name || o.port == c.port =>
                    {
                        Some(e.id)
                    }
                    _ => None,
                });
                if let Some(other) = holder {
                    return Err(RegistryError::ContainerInUse { other });
                }
            }
            // The entry's fields were validated when its target was built; a deserialized one is
            // re-checked here so a hand-edited file cannot add a blank host.
            DaemonRuntime::Ssh(settings) => {
                crate::fleet::ssh::SshTarget::new(
                    &settings.target.host,
                    settings.target.user.as_deref(),
                    settings.target.port,
                    settings.target.key_file.clone(),
                )?;
                let wanted = identity(&settings.target);
                let holder = others().find_map(|e| match &e.runtime {
                    DaemonRuntime::Ssh(o) if identity(&o.target) == wanted => Some(e.id),
                    _ => None,
                });
                if let Some(other) = holder {
                    return Err(RegistryError::SshDuplicate { other });
                }
            }
            // Whether the kube context exists is a start-time question (FR-018).
            DaemonRuntime::Kubernetes(settings) => settings.validate()?,
            // A runtime this build cannot run is only ever loaded, never added.
            DaemonRuntime::Unsupported { .. } => {
                return Err(RegistryError::InvalidField { field: "runtime" });
            }
        }
        Ok(())
    }

    /// Remove a daemon. Nothing else changes: its bindings simply resolve to no daemon.
    pub fn remove(&mut self, id: DaemonId) -> Option<DaemonEntry> {
        let at = self.entries.iter().position(|e| e.id == id)?;
        Some(self.entries.remove(at))
    }

    /// Drop a daemon's one-time notice, once the user has seen it (FR-003). Whether it had one.
    pub fn dismiss_notice(&mut self, id: DaemonId) -> bool {
        self.entries
            .iter_mut()
            .find(|e| e.id == id)
            .and_then(|e| e.notice.take())
            .is_some()
    }
}

/// Consecutive failed dials before a daemon that never connected is shown unreachable. With the
/// client's one-second reconnect backoff this stays inside the 5 s budget of SC-002.
pub const UNREACHABLE_AFTER_FAILURES: u32 = 3;

/// Where one daemon's connection stands (FR-009).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DaemonState {
    /// Being brought up or dialled; not yet connected.
    Starting,
    /// Handshake done; sessions can run.
    Connected,
    /// A connection that was established was lost and automatic attempts to restore it are in
    /// progress (feature 489, FR-008).
    Reconnecting {
        /// What the last attempt, or the loss, reported.
        reason: String,
    },
    /// No connection. A local daemon keeps retrying after a failed start; a remote one makes one
    /// try per start, and none after the user stopped the attempts ([`ATTEMPTS_STOPPED`]).
    Unreachable {
        /// What the last attempt reported.
        reason: String,
    },
    /// The daemon and the client disagree on version; retrying cannot help.
    VersionMismatch {
        /// The client's version.
        client: String,
        /// The daemon's version.
        daemon: String,
    },
    /// Neither spawned nor reconnected until started.
    Stopped,
}

/// The reason an [`DaemonState::Unreachable`] daemon shows after the user stopped the attempts.
pub const ATTEMPTS_STOPPED: &str = "attempts stopped";

/// Something that happened to one daemon's connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DaemonEvent {
    /// The user, or the launch, asked it to run.
    Start,
    /// The handshake succeeded.
    Connected,
    /// A dial or bring-up attempt failed.
    DialFailed(String),
    /// An established connection ended.
    Lost(String),
    /// The daemon refused the handshake on a version difference.
    Refused {
        /// The client's version.
        client: String,
        /// The daemon's version.
        daemon: String,
    },
    /// The user stopped it, or it was removed.
    Stop,
    /// A bring-up attempt that makes exactly one try (an SSH daemon) failed: unreachable at once,
    /// with no further dial until the user starts it again.
    StartFailed(String),
    /// The user stopped the reconnect attempts of a [`DaemonState::Reconnecting`] daemon.
    GiveUp,
    /// The user asked to reconnect now: the attempts start again with the first delay.
    Reconnect,
    /// The client found the daemon's pod gone (deleted, evicted, node lost): the daemon is
    /// `Stopped` with this reason, and nothing recreates the pod until the user starts it
    /// (feature 686, FR-011).
    Gone(String),
}

/// A state change of exactly one daemon: the only thing a transition reports (FR-007).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateChange {
    /// The daemon that changed.
    pub id: DaemonId,
    /// What it is now.
    pub to: DaemonState,
}

/// One daemon's state and the bookkeeping its transitions need.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Link {
    state: DaemonState,
    /// Consecutive failed dials since the last start or success.
    failures: u32,
    /// A connection succeeded since the last `Start` (FR-019: a drop is then `disconnected`).
    established: bool,
    /// The user stopped the attempts, so an unreachable daemon is not dialled.
    attempts_stopped: bool,
    /// Bumped when the user reconnects, so the daemon's actor restarts with the first delay.
    epoch: u32,
    /// Whether the connection had been established when `epoch` was last bumped: the restarted
    /// actor then retries a failed first dial instead of reporting a failed start.
    resumed: bool,
    /// Why a daemon whose pod is gone is stopped; cleared by the next start (feature 686).
    stopped_reason: Option<String>,
}

impl Link {
    fn new(state: DaemonState) -> Self {
        Self {
            state,
            failures: 0,
            established: false,
            attempts_stopped: false,
            epoch: 0,
            resumed: false,
            stopped_reason: None,
        }
    }

    /// The state this link moves to on `event`, with its bookkeeping updated.
    fn next_state(&mut self, event: DaemonEvent) -> Option<DaemonState> {
        match (&self.state, event) {
            (DaemonState::Stopped, DaemonEvent::Start) => {
                self.stopped_reason = None;
                self.established = false;
                self.resumed = false;
                self.attempts_stopped = false;
                Some(DaemonState::Starting)
            }
            (DaemonState::Stopped, _) => None,
            (_, DaemonEvent::Gone(reason)) => {
                self.stopped_reason = Some(reason);
                Some(DaemonState::Stopped)
            }
            (_, DaemonEvent::Stop) => {
                self.stopped_reason = None;
                Some(DaemonState::Stopped)
            }
            (DaemonState::Connected, DaemonEvent::Start | DaemonEvent::Reconnect) => None,
            (_, DaemonEvent::Start) => {
                self.failures = 0;
                self.established = false;
                self.resumed = false;
                self.attempts_stopped = false;
                Some(DaemonState::Starting)
            }
            // Attempts are in progress: restart them with the first delay, the state unchanged.
            (DaemonState::Reconnecting { .. }, DaemonEvent::Reconnect) => {
                self.epoch += 1;
                self.resumed = self.established;
                None
            }
            (_, DaemonEvent::Reconnect) => {
                self.failures = 0;
                self.attempts_stopped = false;
                self.epoch += 1;
                self.resumed = self.established;
                Some(DaemonState::Starting)
            }
            (DaemonState::Reconnecting { .. }, DaemonEvent::GiveUp) => {
                self.attempts_stopped = true;
                Some(DaemonState::Unreachable {
                    reason: ATTEMPTS_STOPPED.to_string(),
                })
            }
            (_, DaemonEvent::GiveUp) => None,
            (_, DaemonEvent::Connected) => {
                self.failures = 0;
                self.established = true;
                self.attempts_stopped = false;
                Some(DaemonState::Connected)
            }
            (_, DaemonEvent::Refused { client, daemon }) => {
                Some(DaemonState::VersionMismatch { client, daemon })
            }
            // A mismatch is not cured by a dial that fails again.
            (DaemonState::VersionMismatch { .. }, _) => None,
            (_, DaemonEvent::StartFailed(reason)) => Some(DaemonState::Unreachable { reason }),
            // The user stopped the attempts: a late report restarts nothing.
            (DaemonState::Unreachable { .. }, _) if self.attempts_stopped => None,
            (
                DaemonState::Connected,
                DaemonEvent::Lost(reason) | DaemonEvent::DialFailed(reason),
            ) => Some(DaemonState::Reconnecting { reason }),
            // The end of an attempt follows its failure; it must not erase the failure's reason.
            (DaemonState::Reconnecting { .. }, DaemonEvent::Lost(_)) => None,
            (DaemonState::Reconnecting { .. }, DaemonEvent::DialFailed(reason)) => {
                Some(DaemonState::Reconnecting { reason })
            }
            (_, DaemonEvent::Lost(reason) | DaemonEvent::DialFailed(reason)) => {
                self.failures += 1;
                match self.state {
                    DaemonState::Starting if self.failures < UNREACHABLE_AFTER_FAILURES => None,
                    _ => Some(DaemonState::Unreachable { reason }),
                }
            }
        }
    }
}

/// The state of every daemon, each folded independently of the others.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DaemonStates {
    states: BTreeMap<DaemonId, Link>,
    /// The container daemons whose running container is a released-image one, reached over the
    /// token channel until it is restarted (feature 806, FR-017).
    legacy: std::collections::BTreeSet<DaemonId>,
}

impl DaemonStates {
    /// States at app launch: `Starting` for an `auto_start` daemon this build can run, `Stopped`
    /// otherwise, so a stopped daemon is neither spawned nor reconnected.
    pub fn at_launch(registry: &DaemonRegistry) -> Self {
        let mut states = Self::default();
        for entry in registry.entries() {
            let state = if entry.auto_start && entry.runtime.is_startable() {
                DaemonState::Starting
            } else {
                DaemonState::Stopped
            };
            states.insert(entry.id, state);
        }
        states
    }

    /// Track `id` in `state`.
    pub fn insert(&mut self, id: DaemonId, state: DaemonState) {
        self.states.insert(id, Link::new(state));
    }

    /// Forget `id`.
    pub fn remove(&mut self, id: DaemonId) {
        self.states.remove(&id);
        self.legacy.remove(&id);
    }

    /// Record that `id`'s container is a running released-image one (or no longer is).
    pub fn set_legacy(&mut self, id: DaemonId, legacy: bool) {
        if legacy {
            self.legacy.insert(id);
        } else {
            self.legacy.remove(&id);
        }
    }

    /// Whether `id`'s container is a released-image one, dialled with its token.
    pub fn is_legacy(&self, id: DaemonId) -> bool {
        self.legacy.contains(&id)
    }

    /// Every tracked daemon, in id order.
    pub fn ids(&self) -> Vec<DaemonId> {
        self.states.keys().copied().collect()
    }

    /// The daemon's state, when tracked.
    pub fn state(&self, id: DaemonId) -> Option<&DaemonState> {
        self.states.get(&id).map(|link| &link.state)
    }

    /// Whether a connection to `id` succeeded since it was last started.
    pub fn established(&self, id: DaemonId) -> bool {
        self.states.get(&id).is_some_and(|link| link.established)
    }

    /// Why `id` is stopped, when its pod was found gone (feature 686, FR-011).
    pub fn stopped_reason(&self, id: DaemonId) -> Option<&str> {
        self.states.get(&id)?.stopped_reason.as_deref()
    }

    /// The restart counter of `id`'s actor: it changes when the user reconnects.
    pub fn epoch(&self, id: DaemonId) -> u32 {
        self.states.get(&id).map_or(0, |link| link.epoch)
    }

    /// Whether `id`'s current actor continues a connection that had been established.
    pub fn resumed(&self, id: DaemonId) -> bool {
        self.states.get(&id).is_some_and(|link| link.resumed)
    }

    /// Whether the client should be dialling this daemon: tracked, not stopped, and not left
    /// unreachable by the user stopping the attempts.
    pub fn should_dial(&self, id: DaemonId) -> bool {
        self.states.get(&id).is_some_and(|link| {
            link.state != DaemonState::Stopped
                && !(link.attempts_stopped && matches!(link.state, DaemonState::Unreachable { .. }))
        })
    }

    /// Fold `event` into `id`'s state, touching no other daemon. `None` when nothing changed.
    pub fn apply(&mut self, id: DaemonId, event: DaemonEvent) -> Option<StateChange> {
        let link = self.states.get_mut(&id)?;
        let next = link.next_state(event).filter(|n| *n != link.state)?;
        link.state = next.clone();
        Some(StateChange { id, to: next })
    }
}

/// One worktree location of one project: the project's path and the worktree's `dir_name`, `""`
/// for the Default location (the key bindings use).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorktreeRef {
    /// The project's path.
    pub project: std::path::PathBuf,
    /// The worktree's name; `""` for the Default location.
    pub worktree: String,
}

/// One row of the Daemons list (FR-010): the runtime is a plain label, never a layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonView {
    /// Stable identity.
    pub id: DaemonId,
    /// Display name.
    pub name: String,
    /// The runtime as a plain value ([`DaemonRuntime::label`]).
    pub runtime_label: String,
    /// Where the client dials it.
    pub endpoint: String,
    /// The version the daemon reported, once connected.
    pub version: Option<String>,
    /// Where its connection stands.
    pub state: DaemonState,
    /// The worktrees bound to it.
    pub bound: Vec<WorktreeRef>,
    /// What is being done now, when it takes long enough to say (copying the build to an SSH
    /// host, feature 489).
    pub activity: Option<String>,
    /// AI CLIs whose install failed at the last start, each naming the CLI and the installer's
    /// output; the daemon is connected without them (feature 806, FR-012).
    pub install_warnings: Vec<String>,
    /// A sentence under the row about the image the daemon runs on (FR-016, FR-017): the stored
    /// migration notice, or that a running container is still on the released image.
    pub notice: Option<String>,
    /// The notice includes the entry's own one-time notice ([`DaemonEntry::notice`]), which the
    /// user dismisses from the row (FR-003).
    pub notice_dismissable: bool,
    /// Stopping (and so restarting) it is not offered yet: a container still on the released image
    /// is replaced only when no session is running in it (FR-017).
    pub stop_blocked: bool,
    /// For a remote daemon in `VersionMismatch`: both versions, which side is older and the way out
    /// (feature 489, FR-011). `None` for every other row.
    pub explanation: Option<String>,
    /// The daemon is mismatched, older, and proved to have no running session: the row offers to
    /// replace it (feature 489, FR-011).
    pub replace_offered: bool,
    /// A replacement of it is under way.
    pub replacing: bool,
    /// For a Kubernetes daemon stopped because its pod is gone: why (feature 686, FR-011).
    pub stopped_reason: Option<String>,
    /// One line per project of a sandboxed daemon about its git credential (#1002, FR-013).
    pub credential_lines: Vec<CredentialLine>,
    /// What stopped the daemon's configuration file from being delivered: one line per error of
    /// the check `micold-daemon config check` runs (FR-013f). Empty when the file is valid.
    pub config_errors: Vec<String>,
    /// The start script or its settings changed since the daemon started: Settings says it
    /// applies after a restart (#1533, US5.2).
    pub startup_restart: bool,
}

/// A line of a daemon's row about one project's git credential (#1002, FR-013, FR-008).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialLine {
    /// The sentence, naming the project and, when there is no credential, what to do.
    pub text: String,
    /// It needs the user: no credential, or one expiring within a day.
    pub warning: bool,
}

/// What a running released-image container's row says (FR-017).
pub const LEGACY_NOTICE: &str = "Still running on the released daemon image; restart it with no sessions running to move it to the basic image.";

/// Most recent connection errors kept per daemon.
pub const MAX_CONNECTION_ERRORS: usize = 20;
/// Most recent log lines kept per daemon.
pub const MAX_LOG_LINES: usize = 200;

/// One failed dial or lost connection, as the details view lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionError {
    /// What the attempt reported.
    pub reason: String,
}

/// What one daemon's details view shows: bounded, newest last, oldest dropped first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DaemonDiagnostics {
    errors: std::collections::VecDeque<ConnectionError>,
    log: std::collections::VecDeque<String>,
}

impl DaemonDiagnostics {
    /// Record a connection error, dropping the oldest past [`MAX_CONNECTION_ERRORS`].
    pub fn record_error(&mut self, reason: impl Into<String>) {
        if self.errors.len() == MAX_CONNECTION_ERRORS {
            self.errors.pop_front();
        }
        self.errors.push_back(ConnectionError {
            reason: reason.into(),
        });
    }

    /// Append a log line, dropping the oldest past [`MAX_LOG_LINES`].
    pub fn push_log(&mut self, line: impl Into<String>) {
        if self.log.len() == MAX_LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(line.into());
    }

    /// The recent errors, oldest first.
    pub fn errors(&self) -> Vec<ConnectionError> {
        self.errors.iter().cloned().collect()
    }

    /// The log tail, oldest first.
    pub fn log(&self) -> Vec<String> {
        self.log.iter().cloned().collect()
    }
}

/// The single daemon a pre-feature `daemon` block stands for (R5): id 1, named by its runtime,
/// carrying the legacy container name and port so a running container is adopted, not recreated.
pub fn migrated_entry(config: &crate::platform::settings::DaemonConfig) -> DaemonEntry {
    use crate::fleet::sandbox::placement::PlacementKind;
    let (name, runtime) = match config.placement {
        PlacementKind::HostProcess => ("Host", DaemonRuntime::Host),
        PlacementKind::LocalSandbox => (
            "Container",
            DaemonRuntime::Container({
                let mut profile = config.sandbox.clone();
                let moved = profile.take_moved_off_released();
                ContainerSettings {
                    profile,
                    container_name: crate::fleet::sandbox::CONTAINER_NAME.to_string(),
                    port: crate::fleet::endpoint::DEFAULT_SANDBOX_PORT,
                    migration: moved.then_some(MigrationNotice::MovedOffReleasedImage),
                }
            }),
        ),
    };
    let mut runtime = runtime;
    let removed = take_removed_git_credentials(&mut runtime);
    DaemonEntry {
        id: DaemonId(1),
        name: DaemonName(name.to_string()),
        runtime,
        // Today's daemon is always brought up at launch.
        auto_start: true,
        notice: removed.then_some(MigrationNotice::RemovedGitCredentials),
        file: FileSettings::default(),
    }
}

impl DaemonEntry {
    /// The container's name, when this daemon runs in one.
    pub fn container_name(&self) -> Option<&str> {
        match &self.runtime {
            DaemonRuntime::Container(c) => Some(&c.container_name),
            _ => None,
        }
    }

    /// The daemon's own state directory under `base` (the per-user state directory): the legacy
    /// default daemon keeps `base` itself so its running container is adopted, every other
    /// container daemon gets `base/daemons/<slug>`.
    pub fn state_dir(
        &self,
        base: &std::path::Path,
        legacy_default: Option<DaemonId>,
    ) -> Option<std::path::PathBuf> {
        let DaemonRuntime::Container(c) = &self.runtime else {
            return None;
        };
        if legacy_default == Some(self.id) {
            return Some(base.to_path_buf());
        }
        let slug: String = c
            .container_name
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                    ch.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        Some(base.join("daemons").join(slug))
    }

    /// Where this daemon's SSH keys live on the host (`<state dir>/ssh`).
    pub fn keys_dir(
        &self,
        base: &std::path::Path,
        legacy_default: Option<DaemonId>,
    ) -> Option<std::path::PathBuf> {
        self.state_dir(base, legacy_default)
            .map(|dir| dir.join(crate::fleet::provision::keys::KEYS_DIR))
    }

    /// Where this daemon's token lives on the host.
    pub fn token_path(
        &self,
        base: &std::path::Path,
        legacy_default: Option<DaemonId>,
    ) -> Option<std::path::PathBuf> {
        self.state_dir(base, legacy_default)
            .map(|dir| crate::platform::protocol::auth::host_token_path(&dir))
    }
}

impl Binding {
    /// Resolve a worktree's binding from the project's stored map, keyed by worktree `dir_name`
    /// with `""` for the Default location.
    pub fn resolve(
        bindings: &BTreeMap<String, DaemonId>,
        key: &str,
        registry: &DaemonRegistry,
        legacy_default: Option<DaemonId>,
    ) -> Binding {
        let id = bindings.get(key).copied().or(legacy_default);
        match id {
            Some(id) if registry.get(id).is_some() => Binding::Bound(id),
            _ => Binding::NoDaemon,
        }
    }
}

impl Binding {
    /// [`Binding::resolve`] for a location of `project`: a worktree of a remote project (feature
    /// 489) is always bound to the daemon whose host it is on, whatever is stored, so a location
    /// discovered rather than created cannot fall to another daemon.
    pub fn resolve_for(
        project: &std::path::Path,
        bindings: &BTreeMap<String, DaemonId>,
        key: &str,
        registry: &DaemonRegistry,
        legacy_default: Option<DaemonId>,
    ) -> Binding {
        match crate::fleet::ssh::RemoteLocation::parse(project) {
            Some(remote) if registry.get(remote.daemon).is_some() => Binding::Bound(remote.daemon),
            Some(_) => Binding::NoDaemon,
            None => Binding::resolve(bindings, key, registry, legacy_default),
        }
    }
}

impl Serialize for DaemonRuntime {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error;
        let value = match self {
            DaemonRuntime::Host => serde_json::json!({ "kind": "host" }),
            DaemonRuntime::Container(c) => {
                let mut value = serde_json::to_value(c).map_err(S::Error::custom)?;
                value["kind"] = "container".into();
                value
            }
            DaemonRuntime::Ssh(c) => {
                let mut value = serde_json::to_value(c).map_err(S::Error::custom)?;
                value["kind"] = "ssh".into();
                value
            }
            DaemonRuntime::Kubernetes(c) => {
                let mut value = serde_json::to_value(c).map_err(S::Error::custom)?;
                value["kind"] = "kubernetes".into();
                value
            }
            DaemonRuntime::Unsupported { raw, .. } => raw.clone(),
        };
        value.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for DaemonRuntime {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = serde_json::Value::deserialize(deserializer)?;
        let kind = raw
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string();
        Ok(match kind.as_str() {
            "host" => DaemonRuntime::Host,
            "container" => match serde_json::from_value::<ContainerSettings>(raw.clone()) {
                Ok(c) => DaemonRuntime::Container(c),
                // A container entry this build cannot read is kept, not repaired.
                Err(_) => DaemonRuntime::Unsupported { kind, raw },
            },
            "ssh" => match serde_json::from_value::<crate::fleet::ssh::SshSettings>(raw.clone()) {
                Ok(c) => DaemonRuntime::Ssh(c),
                Err(_) => DaemonRuntime::Unsupported { kind, raw },
            },
            "kubernetes" => {
                match serde_json::from_value::<crate::fleet::kube_settings::KubeSettings>(
                    raw.clone(),
                ) {
                    Ok(c) => DaemonRuntime::Kubernetes(c),
                    Err(_) => DaemonRuntime::Unsupported { kind, raw },
                }
            }
            _ => DaemonRuntime::Unsupported { kind, raw },
        })
    }
}
