//! The daemon configuration file (`daemon.toml`, schema 1): types, parsing and validation.
//!
//! One typed schema, shared by `micold-daemon` (which reads it) and the application (which
//! validates before it delivers). Keys, defaults and rules are in
//! `specs/daemon-config-file/contracts/daemon-config.md` and `data-model.md` (rules V1–V19).
//!
//! No secret value is ever held here: every secret is a path ([`SecretPath`]) and nothing prints
//! its content.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub mod ai_cli;
pub mod ai_cli_expiry;
mod files;
pub mod matching;
mod resolved;
mod secret;
#[cfg(any(test, feature = "test-support"))]
pub mod test_file;
mod validate;

#[cfg(test)]
mod tests;

pub use files::{check_files, secret_entries};
pub use resolved::{
    readable_by_others, resolved_view, DatabaseView, ResolvedView, SecretState, SecretStatus,
};
pub use secret::{SecretPath, SecretValue};
pub(crate) use validate::is_reserved;
pub use validate::{diagnose, parse, session_file_refusal, ConfigError, Severity};

/// The schema this build writes and reads.
pub const SCHEMA_VERSION: u32 = 1;
/// The oldest schema this build still accepts (migrated in memory), research D2.
pub const OLDEST_SCHEMA: u32 = 1;

/// One parsed `daemon.toml`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DaemonConfig {
    pub schema: u32,
    pub daemon: Daemon,
    #[serde(default)]
    pub listen: Option<ListenTable>,
    #[serde(default)]
    pub auth: Option<Auth>,
    #[serde(default)]
    pub ssh: Option<SshDir>,
    #[serde(default)]
    pub storage: Option<Storage>,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub git: Git,
    #[serde(default)]
    pub github: Github,
    #[serde(default)]
    pub coordinator: Coordinator,
    #[serde(default)]
    pub ai: Ai,
    #[serde(default)]
    pub session: Session,
    #[serde(default)]
    pub network: Option<Network>,
    #[serde(default)]
    pub startup: Option<Startup>,
    #[serde(default)]
    pub orchestrator: Option<Orchestrator>,
    #[serde(default)]
    pub orchestrator_link: Option<OrchestratorLink>,
    #[serde(default)]
    pub database: Option<DatabaseConfig>,
    /// The orchestrator's TLS WebSocket listener for daemon links (#1730, FR-001); off when absent.
    #[serde(default)]
    pub link_listener: Option<LinkListenerConfig>,
    /// `[provisioning]` (#1957): the orchestrator provisions daemons itself; off when absent.
    #[serde(default)]
    pub provisioning: Option<ProvisioningConfig>,
    /// The orchestrator's rate limits and caps (#1742, FR-006); defaults when absent.
    #[serde(default)]
    pub limits: Option<Limits>,
    /// The board's default limits and rules (#2814, FR-011); built-in values when absent.
    #[serde(default)]
    pub kanban: Option<crate::coordination::kanban::KanbanFile>,
}

/// `[provisioning]` (#1957): where provisioned daemons reach the orchestrator, the pod namespace
/// and image the Kubernetes adapter uses and the enable switch.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvisioningConfig {
    /// The URL a provisioned daemon dials the orchestrator on.
    #[serde(default)]
    pub advertise_url: Option<String>,
    /// The only namespace the Kubernetes adapter writes (the chart's `provisioner.namespace`).
    #[serde(default)]
    pub pod_namespace: Option<String>,
    /// The daemon image a pod starts from when the settings name none.
    #[serde(default)]
    pub pod_image: Option<String>,
    /// Whether provisioning is on when the table is present.
    #[serde(default = "default_provisioning_enabled")]
    pub enabled: bool,
}

fn default_provisioning_enabled() -> bool {
    true
}

/// The runtime the file is for. Kubernetes is the only one (#2492, FR-003); a file naming another,
/// or none, is refused with [`unsupported_runtime`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Kubernetes,
}

/// The rule id of the finding for a missing or removed `daemon.kind`, so a caller can tell it from
/// any other refused file (start-up exits 2 for it).
pub const RUNTIME_RULE: &str = "runtime";

/// The refusal of `kind`, or of a file that names none (contracts/daemon-startup.md of #2492).
pub fn unsupported_runtime(kind: Option<&str>) -> String {
    format!(
        "unsupported runtime \"{}\": Kubernetes is the only runtime (see \
         docs/admin-guide/kubernetes-daemons.md)",
        kind.unwrap_or("<missing>")
    )
}

impl DaemonConfig {
    /// The id this daemon announces on the wire: `[daemon] id`, or `local` (#1723).
    pub fn wire_id(&self) -> crate::platform::protocol::routing::WireDaemonId {
        self.daemon.id.clone().unwrap_or_default()
    }
}

impl Kind {
    /// Every kind this build knows, for the one test that lists them (#2492, FR-003).
    pub const ALL: [Kind; 1] = [Kind::Kubernetes];

    /// The name the file uses.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Kubernetes => "kubernetes",
        }
    }
}

impl std::str::FromStr for Kind {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "kubernetes" => Ok(Kind::Kubernetes),
            other => Err(unsupported_runtime(Some(other))),
        }
    }
}

/// `[daemon]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Daemon {
    pub name: String,
    /// The id this daemon announces on the wire (#1723); absent means `local`. A bad value is
    /// refused while the file is read, so no later code sees an invalid id.
    pub id: Option<crate::platform::protocol::routing::WireDaemonId>,
    pub kind: Kind,
    pub data_dir: Option<PathBuf>,
    pub home: Option<PathBuf>,
    pub time_zone: Option<String>,
    pub image: Option<String>,
    pub idle_stop: Option<IdleStopSetting>,
    pub log: Option<String>,
    /// Resume the sessions that were running after a restart (#2383, FR-010); absent means on.
    pub auto_resume_on_restart: Option<bool>,
    /// Resume launches per session before it settles `Failed` (#2383); absent means
    /// [`crate::sessions::session::MAX_RESTART_ATTEMPTS`].
    pub resume_max_attempts: Option<u8>,
}

/// `daemon.idle_stop` as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleStopSetting {
    Default,
    Off,
    Secs(u32),
}

impl serde::Serialize for IdleStopSetting {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Default => serializer.serialize_str("default"),
            Self::Off => serializer.serialize_str("off"),
            Self::Secs(secs) => serializer.serialize_u32(*secs),
        }
    }
}

impl<'de> Deserialize<'de> for IdleStopSetting {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        const EXPECTED: &str = "\"default\", \"off\" or a number of seconds of at least 1";
        impl serde::de::Visitor<'_> for Visitor {
            type Value = IdleStopSetting;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{EXPECTED}")
            }

            fn visit_str<E: serde::de::Error>(self, word: &str) -> Result<Self::Value, E> {
                match word {
                    "default" => Ok(IdleStopSetting::Default),
                    "off" => Ok(IdleStopSetting::Off),
                    other => Err(E::custom(format!(
                        "invalid `idle_stop` \"{other}\" (expected {EXPECTED})"
                    ))),
                }
            }

            fn visit_i64<E: serde::de::Error>(self, secs: i64) -> Result<Self::Value, E> {
                match u32::try_from(secs) {
                    Ok(secs) if secs >= 1 => Ok(IdleStopSetting::Secs(secs)),
                    _ => Err(E::custom(format!(
                        "invalid `idle_stop` {secs} (expected {EXPECTED})"
                    ))),
                }
            }

            fn visit_u64<E: serde::de::Error>(self, secs: u64) -> Result<Self::Value, E> {
                i64::try_from(secs)
                    .map_err(|_| E::custom(format!("invalid `idle_stop` {secs}")))
                    .and_then(|secs| self.visit_i64(secs))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// `[listen]`: exactly one key (V3), checked by validation.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListenTable {
    pub socket: Option<SocketSpec>,
    pub tcp: Option<SocketAddr>,
}

/// `listen.socket`: the per-user endpoint, or an explicit path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocketSpec {
    Auto,
    Path(PathBuf),
}

impl<'de> Deserialize<'de> for SocketSpec {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Ok(if text == "auto" {
            SocketSpec::Auto
        } else {
            SocketSpec::Path(PathBuf::from(text))
        })
    }
}

/// How the daemon listens (the one key of `[listen]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listen {
    Socket(SocketSpec),
    Tcp(SocketAddr),
}

impl ListenTable {
    /// The single listener, or `None` when the table does not hold exactly one key.
    pub fn listen(&self) -> Option<Listen> {
        match (&self.socket, &self.tcp) {
            (Some(socket), None) => Some(Listen::Socket(socket.clone())),
            (None, Some(addr)) => Some(Listen::Tcp(*addr)),
            _ => None,
        }
    }
}

/// `[auth]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Auth {
    pub client_token_file: Option<SecretPath>,
    /// The orchestrator's EdDSA signing keys, PEM, the first signs (#1733, FR-006); generated
    /// under the data directory when absent.
    pub signing_key_file: Option<SecretPath>,
    /// Access-token lifetime, like `15m` (default 15 minutes).
    pub access_ttl: Option<String>,
    /// Refresh-token lifetime, like `30d` (default 30 days).
    pub refresh_ttl: Option<String>,
    /// How long a socket may take to send its first frame, like `10s`.
    pub socket_auth_timeout: Option<String>,
    /// Sign-in attempts per key per minute (default 10); enforced from #1733 M2.
    pub rate_limit_per_minute: Option<u32>,
    /// The client URLs a sign-in may return to (#1733, FR-005): exact matches only.
    #[serde(default)]
    pub redirect_uris: Vec<String>,
    /// The sign-in providers (#1733, FR-004): `[auth.providers.github]`, `[auth.providers.google]`.
    #[serde(default)]
    pub providers: AuthProviders,
    /// The orchestrator's own `/auth/callback` URL as the provider redirects to it; needed once
    /// a provider is configured.
    pub callback_url: Option<String>,
    /// A pre-created Secret holding the first-owner bootstrap code (FR-013); generated and
    /// logged once when absent and no owner exists.
    pub bootstrap_code_file: Option<SecretPath>,
    /// Peer addresses whose `X-Forwarded-For` is believed for rate limiting (FR-017); empty:
    /// never.
    #[serde(default)]
    pub trusted_proxies: Vec<String>,
    /// How long an unfinished sign-in may take, like `10m` (FR-005).
    pub flow_ttl: Option<String>,
}

/// `[auth.providers]` (#1733).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthProviders {
    pub github: Option<AuthProvider>,
    pub google: Option<AuthProvider>,
}

/// One sign-in provider (#1733, FR-004, FR-024). The URLs default to the real provider's; tests
/// point them at the fake identity provider.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthProvider {
    pub client_id: String,
    /// The OAuth client secret, read from this file; never in the configuration itself.
    pub client_secret_file: SecretPath,
    /// GitHub: the authorize endpoint.
    pub authorize_url: Option<String>,
    /// GitHub: the token endpoint.
    pub token_url: Option<String>,
    /// GitHub: the REST API base (`/user` is read from it).
    pub api_url: Option<String>,
    /// Google: the OpenID discovery document.
    pub discovery_url: Option<String>,
}

/// `[ssh]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SshDir {
    pub dir: Option<PathBuf>,
}

/// `[storage]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Storage {
    pub clone_root: Option<PathBuf>,
}

/// `[[projects]]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub path: PathBuf,
    pub remote: Option<String>,
}

/// `[orchestrator]` (#1728): where the orchestrator is and how this daemon proves who it is. Every
/// `*_file` key is a path; no secret value is ever held.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Orchestrator {
    pub url: Option<String>,
    pub ca_file: Option<SecretPath>,
    pub cert_file: Option<SecretPath>,
    pub key_file: Option<SecretPath>,
    pub enrollment_token_file: Option<SecretPath>,
    /// #1729 (FR-018): the SHA-256 of the orchestrator's CA certificate, lower-case hex: pins the
    /// CA when no `ca_file` is given yet.
    pub ca_sha256: Option<String>,
    /// #1729: where `micold-daemon enroll` enrolls, the create reply's `enroll_url`.
    pub enroll_url: Option<String>,
}

/// `[link_listener]` (#1730, FR-001): where an orchestrator accepts daemon links over mTLS
/// WebSocket, its server certificate and the CA client certificates must chain to. Every key is
/// required (rule L3); `--link-listen` overrides `listen`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkListenerConfig {
    /// The address, like `0.0.0.0:8443`.
    pub listen: Option<String>,
    /// The server certificate chain, PEM.
    pub cert_file: Option<SecretPath>,
    /// The server private key, PEM (PKCS#8 or SEC1).
    pub key_file: Option<SecretPath>,
    /// The CA bundle client certificates must chain to, PEM.
    pub client_ca_file: Option<SecretPath>,
}

/// `[limits]` (#1742, FR-006): the orchestrator's limits, per replica. Each limit is a positive
/// integer or `"off"`; zero is refused at startup.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Requests per second one `/api/ws` connection may send (default 20).
    pub session_requests_per_second: Option<crate::platform::limits::RawLimit>,
    /// How many requests one connection may send at once (default 100).
    pub session_request_burst: Option<i64>,
    /// Connection upgrades per minute one source address may make (default 60).
    pub upgrades_per_minute: Option<crate::platform::limits::RawLimit>,
    /// Bytes per second one daemon link carries in each direction (default 32 MiB).
    pub link_bytes_per_second: Option<crate::platform::limits::RawLimit>,
}

/// `[database]` (#1948): the orchestrator's PostgreSQL server. `url_file` names a file holding the
/// URL with its password; no URL is ever held or shown here.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatabaseConfig {
    /// Required (rule D1); an `Option` so its absence is reported by key, not as a parse error.
    pub url_file: Option<SecretPath>,
    /// The CA for TLS to the server.
    pub ca_file: Option<SecretPath>,
    /// Connections in the pool, 1 to 64 (rule D2).
    #[serde(default = "default_pool_size")]
    pub pool_size: u32,
}

/// The pool size when `[database]` gives none.
pub const DEFAULT_POOL_SIZE: u32 = 5;
/// The largest pool size `[database]` accepts.
pub const MAX_POOL_SIZE: u32 = 64;

fn default_pool_size() -> u32 {
    DEFAULT_POOL_SIZE
}

/// `[orchestrator_link]` (#1725): whether this daemon dials the orchestrator, and where. Independent
/// of `[orchestrator]`. Absent or `enabled = false` means no dial, no task and no output.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrchestratorLink {
    /// Dial only when `true`.
    #[serde(default)]
    pub enabled: bool,
    /// The orchestrator's local socket; absent derives it from the daemon's own endpoint.
    pub socket: Option<PathBuf>,
}

/// `[git]`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Git {
    pub isolate_host_helpers: Option<bool>,
    pub ssh_to_https: Option<bool>,
    pub config_file: Option<PathBuf>,
    pub ssh_key_file: Option<SecretPath>,
    pub known_hosts_file: Option<PathBuf>,
    pub signing_key_file: Option<SecretPath>,
}

/// `[coordinator]`: permission rules of a coordinator's session (#2888). A list set here replaces
/// that list of the built-in defaults (`coordinator_permissions`); absent keeps the default.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coordinator {
    pub allow: Option<Vec<String>>,
    pub ask: Option<Vec<String>>,
}

/// `[github]` — the container of `[[github.tokens]]`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Github {
    #[serde(default)]
    pub tokens: Vec<GithubToken>,
}

/// `[[github.tokens]]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GithubToken {
    pub name: String,
    pub token_file: SecretPath,
    pub repos: Option<Vec<RepoPattern>>,
    /// The forge: a host name or a base URL. Absent = `github.com`.
    pub host: Option<String>,
}

/// The forge a token is for when `host` is absent.
pub const DEFAULT_FORGE_HOST: &str = "github.com";

/// `owner/repo` or `owner/*`, case-insensitive (stored lower-cased).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoPattern {
    Exact(String, String),
    Owner(String),
}

impl RepoPattern {
    /// Parses `owner/repo` or `owner/*`.
    pub fn parse(text: &str) -> Option<Self> {
        let (owner, repo) = text.split_once('/')?;
        if owner.is_empty() || repo.is_empty() || repo.contains('/') || owner.contains('*') {
            return None;
        }
        let owner = owner.to_ascii_lowercase();
        if repo == "*" {
            Some(RepoPattern::Owner(owner))
        } else if repo.contains('*') {
            None
        } else {
            Some(RepoPattern::Exact(owner, repo.to_ascii_lowercase()))
        }
    }
}

impl std::fmt::Display for RepoPattern {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RepoPattern::Exact(owner, repo) => write!(f, "{owner}/{repo}"),
            RepoPattern::Owner(owner) => write!(f, "{owner}/*"),
        }
    }
}

impl<'de> Deserialize<'de> for RepoPattern {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        RepoPattern::parse(&text).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "invalid repository pattern \"{text}\" (expected \"owner/repo\" or \"owner/*\")"
            ))
        })
    }
}

/// `[ai]`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ai {
    pub default: Option<CliId>,
    #[serde(default)]
    pub cli: Vec<AiCli>,
}

/// An AI CLI as the file names it (snake_case); mapped to `session::AiCli` by [`CliId::ai_cli`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliId {
    ClaudeCode,
    Copilot,
    Pi,
    Codex,
    Opencode,
}

impl CliId {
    /// Every id, in the order [`crate::sessions::session::AiCli::ALL`] offers them
    /// (#1532).
    pub const ALL: [CliId; 5] = [
        CliId::ClaudeCode,
        CliId::Copilot,
        CliId::Pi,
        CliId::Codex,
        CliId::Opencode,
    ];

    /// The name the file uses.
    pub fn as_str(self) -> &'static str {
        self.ai_cli().tool_name()
    }

    /// The domain value this id names.
    pub fn ai_cli(self) -> crate::sessions::session::AiCli {
        use crate::sessions::session::AiCli;
        match self {
            CliId::ClaudeCode => AiCli::ClaudeCode,
            CliId::Copilot => AiCli::Copilot,
            CliId::Pi => AiCli::Pi,
            CliId::Codex => AiCli::Codex,
            CliId::Opencode => AiCli::OpenCode,
        }
    }
}

/// `[[ai.cli]]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiCli {
    pub id: CliId,
    pub enabled: Option<bool>,
    pub version: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    pub model: Option<String>,
    pub api_base_url: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    pub sign_in_file: Option<SecretPath>,
    pub token_file: Option<SecretPath>,
    pub api_key_file: Option<SecretPath>,
    /// Claude Code only (#1952): run it against a cloud provider; paired with `provider_file`.
    pub provider: Option<ClaudeProvider>,
    pub provider_file: Option<SecretPath>,
    pub settings_file: Option<PathBuf>,
    #[serde(default)]
    pub place: Vec<Place>,
    pub use_machine_sign_in: Option<bool>,
}

/// The cloud provider Claude Code runs against (`ai.cli.provider`, #1952). A value outside these
/// three does not parse, so an unknown provider cannot reach the launch code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClaudeProvider {
    Bedrock,
    Vertex,
    Foundry,
}

impl ClaudeProvider {
    /// The name the file uses.
    pub fn as_str(self) -> &'static str {
        match self {
            ClaudeProvider::Bedrock => "bedrock",
            ClaudeProvider::Vertex => "vertex",
            ClaudeProvider::Foundry => "foundry",
        }
    }
}

/// One entry of `ai.cli.place`: `{ file, as }`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub file: PathBuf,
    #[serde(rename = "as")]
    pub as_path: PathBuf,
}

/// `[session]`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Names of the daemon's own variables every session and setup script also gets, beyond the
    /// basics (#2175, FR-044). Names only; a reserved name is refused (V16).
    #[serde(default)]
    pub env_allowlist: Vec<String>,
    #[serde(default)]
    pub secret_env: BTreeMap<String, SecretPath>,
    #[serde(default)]
    pub files: Vec<SessionFile>,
    /// `max_depth` as written (spec 2286 FR-001): kept raw so any wrong type or value reaches V20.
    #[serde(default)]
    pub max_depth: Option<toml::Value>,
    /// `[session.role_rules]` (spec 2416): each role row's mode, `warn` (the default) or `block`.
    #[serde(default)]
    pub role_rules: crate::platform::mcp::policy::RoleRules,
    /// `[session.start_gate]` (spec 2449): the cap and the resource gate on starting a session.
    #[serde(default)]
    pub start_gate: crate::sessions::start_gate::StartGate,
    /// `[session.worker_auto_compact]` (#2891): whether the CLI of a worker session compacts its
    /// own context when it fills, and at what percent of the window. Absent: the CLI's own.
    #[serde(default)]
    pub worker_auto_compact: crate::sessions::auto_compact::AutoCompactConfig,
    /// `[session.coordinator_auto_compact]` (#3229): the same for a coordinator session, by a window
    /// in tokens. Absent: on, at the default window.
    #[serde(default)]
    pub coordinator_auto_compact: CoordinatorAutoCompactConfig,
}

/// `[session.coordinator_auto_compact]` as written (#3229). What it means:
/// `CoordinatorAutoCompactConfig::setting` in `sessions::auto_compact`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoordinatorAutoCompactConfig {
    /// `on` (also when absent), `default` or `off`.
    #[serde(default)]
    pub mode: Option<String>,
    /// The window in tokens the CLI is told, with `on`.
    #[serde(default)]
    pub window_tokens: Option<i64>,
}

impl Session {
    /// The maximum worktree depth in force: the value set, else 3. On a config that failed V20
    /// it is the default too; only a validated config is ever put in force.
    pub fn max_depth(&self) -> crate::workspaces::depth::MaxDepth {
        self.max_depth_set()
            .and_then(Result::ok)
            .unwrap_or_default()
    }

    /// `max_depth` when present: the maximum, or V20's message.
    pub(crate) fn max_depth_set(
        &self,
    ) -> Option<Result<crate::workspaces::depth::MaxDepth, String>> {
        let value = self.max_depth.as_ref()?;
        Some(
            value
                .as_integer()
                .and_then(|n| crate::workspaces::depth::MaxDepth::try_from(n).ok())
                .ok_or_else(|| {
                    format!(
                        "`session.max_depth` must be a whole number from 1 to {}",
                        crate::workspaces::depth::MaxDepth::HARD_MAX
                    )
                }),
        )
    }
}

/// `[[session.files]]`: `{ file, as, mode }`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionFile {
    pub file: PathBuf,
    #[serde(rename = "as")]
    pub as_path: PathBuf,
    pub mode: Option<String>,
}

/// The mode a `[[session.files]]` copy gets when `mode` is absent.
pub const DEFAULT_FILE_MODE: &str = "0600";

/// `[network]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Network {
    pub ca_file: Option<PathBuf>,
}

/// `startup.on_failure`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnFailure {
    #[default]
    Refuse,
    Warn,
}

/// `startup.run`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunPolicy {
    #[default]
    EveryStart,
    OncePerContainer,
}

/// `[startup]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Startup {
    pub script_file: PathBuf,
    pub shell: Option<PathBuf>,
    /// Signed so a negative value reaches the V13 range check instead of a parse error.
    pub timeout_secs: Option<i64>,
    pub on_failure: Option<OnFailure>,
    pub run: Option<RunPolicy>,
    pub env_file: Option<SecretPath>,
    pub export_env: Option<bool>,
}
