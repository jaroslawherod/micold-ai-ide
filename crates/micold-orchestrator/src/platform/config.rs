//! The orchestrator's own settings (#1981, FR-019): where it keeps its registry (`--data-dir`) and
//! which local socket it binds (`--socket`); `--config` names the file with the `[database]` table
//! (#1948). `--data-dir` and `--socket` each have an environment twin, and a flag wins
//! over its variable, a variable over the default. The defaults are today's: the user's data
//! directory and the orchestrator endpoint beside the daemon's. A default is only resolved when
//! neither a flag nor a variable gives the value, so a container that passes both never touches
//! `HOME` or `XDG_RUNTIME_DIR`.

use std::ffi::OsString;
use std::io;
use std::num::NonZeroU32;
use std::path::PathBuf;

use micold_core::access::ca::CertLifetime;
use micold_core::fleet::endpoint::Endpoint;
use micold_core::platform::client_api::origin::OriginAllowList;
use micold_core::platform::limits::Limit;
use micold_daemon::fleet::carrier::url_host;

/// The variable that sets the data directory when `--data-dir` is absent.
pub const DATA_DIR_ENV: &str = "MICOLD_ORCHESTRATOR_DATA_DIR";
/// The variable that sets the socket when `--socket` is absent.
pub const SOCKET_ENV: &str = "MICOLD_ORCHESTRATOR_SOCKET";
/// The variable that sets the ops listener's address when `--ops-addr` is absent.
pub const OPS_ADDR_ENV: &str = "MICOLD_ORCHESTRATOR_OPS_ADDR";
/// The variable that sets the client API listener's address when `--api-addr` is absent (#1732).
pub const API_ADDR_ENV: &str = "MICOLD_ORCHESTRATOR_API_ADDR";
/// The variable that sets the allowed web origins, comma separated, when no `--allow-origin` is
/// given (#1732).
pub const ALLOW_ORIGINS_ENV: &str = "MICOLD_ORCHESTRATOR_ALLOW_ORIGINS";

/// The variable that sets the enrollment listener's address when `--enroll-listen` is absent
/// (#1729).
pub const ENROLL_LISTEN_ENV: &str = "MICOLD_ORCHESTRATOR_ENROLL_LISTEN";
/// The variable that sets the public URL when `--public-url` is absent (#1729).
pub const PUBLIC_URL_ENV: &str = "MICOLD_ORCHESTRATOR_PUBLIC_URL";
/// The variable that sets the certificate lifetime when `--cert-lifetime` is absent (#1729).
pub const CERT_LIFETIME_ENV: &str = "MICOLD_ORCHESTRATOR_CERT_LIFETIME";

/// Where the orchestrator runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrchestratorConfig {
    /// The directory the registry lives under (`orchestrator/registry.json` inside it).
    pub data_dir: PathBuf,
    /// The socket it binds and the lock beside it.
    pub endpoint: Endpoint,
    /// Where the ops listener (`/healthz`, `/readyz`) binds; none by default.
    pub ops_addr: Option<std::net::SocketAddr>,
    /// Where the client API (`/api/ws`, #1732) listens; off by default, loopback only until TLS
    /// (#1733).
    pub api_addr: Option<std::net::SocketAddr>,
    /// The web origins allowed to open `/api/ws` (FR-004).
    pub allow_origins: OriginAllowList,
    /// Where the HTTPS enrollment endpoint listens (#1729); off by default.
    pub enroll_listen: Option<std::net::SocketAddr>,
    /// The orchestrator's public `https://` base URL (#1729): its host is the name the enrollment
    /// server certificate carries.
    pub public_url: Option<String>,
    /// How long issued certificates are valid: 1 h to 7 d, default 24 h (FR-002).
    pub cert_lifetime: CertLifetime,
    /// The TLS WebSocket listener for daemon links (#1730, FR-001); off by default.
    pub link_listener: Option<LinkListenerSettings>,
    /// How people sign in (#1733).
    pub auth: AuthSettings,
    /// Daemon provisioning (#1957); off unless the file's `[provisioning]` table enables it.
    pub provisioning: ProvisioningSettings,
    /// The rate limits and caps (#1742).
    pub limits: LimitSettings,
    /// The board's default limits and rules (#2814, FR-011).
    pub kanban: micold_core::coordination::kanban::KanbanDefaults,
}

/// The `[provisioning]` table with its defaults filled in (#1957).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvisioningSettings {
    /// Whether the orchestrator provisions daemons.
    pub enabled: bool,
    /// The URL a provisioned daemon dials the orchestrator on.
    pub advertise_url: Option<String>,
    /// The only namespace the Kubernetes adapter writes.
    pub pod_namespace: Option<String>,
    /// The image of the daemon that the `pod` backend makes by itself (#3074).
    pub pod_image: Option<String>,
    /// Which backend makes the daemons: one per deployment (#2689, FR-015).
    pub backend: Backend,
    /// The `DaemonTemplate` the `crd` backend's instances name.
    pub crd_template: String,
    /// The listener credential file; with it the enrollment listener serves `/listener/v1`.
    pub listener_credential_file: Option<std::path::PathBuf>,
    /// The listener's Lease, read for its liveness (FR-019).
    pub listener_lease: String,
    /// Seconds from an instance's first status until its daemon must have linked (#2460, 120).
    pub crd_enrol_secs: u64,
    /// Seconds a coordinator's dedicated daemon may stay unlinked before its pod is lost
    /// (#2460 FR-008, 180).
    pub coordinator_relink_secs: u64,
    /// What a coordinator's daemon unlinked for longer than that is (BUG-2829).
    pub coordinator_on_unlinked: OnUnlinked,
}

impl Default for ProvisioningSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            advertise_url: None,
            pod_namespace: None,
            pod_image: None,
            backend: Backend::default(),
            crd_template: DEFAULT_CRD_TEMPLATE.to_owned(),
            listener_credential_file: None,
            listener_lease: DEFAULT_LISTENER_LEASE.to_owned(),
            crd_enrol_secs: DEFAULT_CRD_ENROL_SECS,
            coordinator_relink_secs: DEFAULT_COORDINATOR_RELINK_SECS,
            coordinator_on_unlinked: OnUnlinked::default(),
        }
    }
}

/// What becomes of a coordinator's daemon unlinked past the relink bound (BUG-2829).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OnUnlinked {
    /// It is lost: its instance is retired, with its volume where the template deletes it, its
    /// units are stopped and a new instance is made.
    #[default]
    Replace,
    /// It is waited for as long as its instance exists, and its units stay running: the local
    /// stack, whose pods and volumes come back after any restart.
    Keep,
}

/// The provisioner backend (#2689): `crd` (default, jaro 2026-12-18) or `pod` (#1957).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Backend {
    /// A `DaemonInstance` per daemon; the listener makes the pod.
    #[default]
    Crd,
    /// The orchestrator makes the pod itself.
    Pod,
}

/// The template a `crd` instance names when none is configured.
pub const DEFAULT_CRD_TEMPLATE: &str = "default";
/// The listener's Lease name when none is configured.
pub const DEFAULT_LISTENER_LEASE: &str = "micold-listener";
/// `crd` or `pod`.
pub const PROVISION_BACKEND_ENV: &str = "MICOLD_PROVISION_BACKEND";
/// The `DaemonTemplate` name.
pub const PROVISION_CRD_TEMPLATE_ENV: &str = "MICOLD_PROVISION_CRD_TEMPLATE";
/// The listener credential file the orchestrator checks the bearer against.
pub const PROVISION_LISTENER_CREDENTIAL_ENV: &str = "MICOLD_PROVISION_LISTENER_CREDENTIAL_FILE";
/// The `crd` enrol bound when none is configured: 120 s (#2689, #2460 US2).
pub const DEFAULT_CRD_ENROL_SECS: u64 = 120;
/// The `crd` enrol bound, seconds (the chart's `provisioner.crd.enrolSeconds`).
pub const PROVISION_CRD_ENROL_ENV: &str = "MICOLD_PROVISION_CRD_ENROL_SECS";
/// The relink bound of a coordinator's dedicated daemon when none is configured: 180 s (#2460).
pub const DEFAULT_COORDINATOR_RELINK_SECS: u64 = 180;
/// The relink bound, seconds (the chart's `provisioner.crd.relinkSeconds`).
pub const COORDINATOR_RELINK_ENV: &str = "MICOLD_COORDINATOR_RELINK_SECS";
/// `replace` or `keep` (the chart's `provisioner.crd.onUnlinked`).
pub const COORDINATOR_ON_UNLINKED_ENV: &str = "MICOLD_COORDINATOR_ON_UNLINKED";
/// The listener Lease name.
pub const PROVISION_LISTENER_LEASE_ENV: &str = "MICOLD_PROVISION_LISTENER_LEASE";

/// The chart's switch for the pod provisioner: the sessions namespace.
pub const PROVISION_POD_NAMESPACE_ENV: &str = "MICOLD_PROVISION_POD_NAMESPACE";
/// The in-cluster URL a provisioned daemon dials.
pub const PROVISION_ADVERTISE_URL_ENV: &str = "MICOLD_PROVISION_ADVERTISE_URL";
/// The image of the daemon that the `pod` backend makes by itself (#3074).
pub const PROVISION_POD_IMAGE_ENV: &str = "MICOLD_PROVISION_POD_IMAGE";

impl ProvisioningSettings {
    /// The chart's environment on top of the file: a namespace in `env` switches provisioning on
    /// (the chart sets it only with `provisioner.enabled`), even over `enabled = false`; the file's
    /// namespace and URL win.
    pub fn with_env(mut self, env: impl Fn(&str) -> Option<String>) -> Self {
        let set = |name: &str| env(name).filter(|value| !value.is_empty());
        if let Some(namespace) = set(PROVISION_POD_NAMESPACE_ENV) {
            self.enabled = true;
            self.pod_namespace.get_or_insert(namespace);
        }
        if let Some(url) = set(PROVISION_ADVERTISE_URL_ENV) {
            self.advertise_url.get_or_insert(url);
        }
        if let Some(image) = set(PROVISION_POD_IMAGE_ENV) {
            self.pod_image.get_or_insert(image);
        }
        match set(PROVISION_BACKEND_ENV).as_deref() {
            Some("pod") => self.backend = Backend::Pod,
            Some("crd") => self.backend = Backend::Crd,
            Some(other) => {
                tracing::warn!(backend = other, "unknown provisioner backend, using crd")
            }
            None => {}
        }
        if let Some(template) = set(PROVISION_CRD_TEMPLATE_ENV) {
            self.crd_template = template;
        }
        if let Some(file) = set(PROVISION_LISTENER_CREDENTIAL_ENV) {
            self.listener_credential_file = Some(file.into());
        }
        if let Some(lease) = set(PROVISION_LISTENER_LEASE_ENV) {
            self.listener_lease = lease;
        }
        match set(COORDINATOR_ON_UNLINKED_ENV).as_deref() {
            Some("replace") => self.coordinator_on_unlinked = OnUnlinked::Replace,
            Some("keep") => self.coordinator_on_unlinked = OnUnlinked::Keep,
            Some(other) => {
                tracing::warn!(
                    value = other,
                    "unknown {COORDINATOR_ON_UNLINKED_ENV}, ignored"
                )
            }
            None => {}
        }
        let secs = |name: &str, into: &mut u64| match set(name).map(|v| v.parse::<u64>()) {
            Some(Ok(secs)) if secs > 0 => *into = secs,
            Some(_) => tracing::warn!("{name} is not a positive number, using {into}"),
            None => {}
        };
        secs(PROVISION_CRD_ENROL_ENV, &mut self.crd_enrol_secs);
        secs(COORDINATOR_RELINK_ENV, &mut self.coordinator_relink_secs);
        self
    }

    /// The settings `file` gives, defaults elsewhere; an error names the key.
    pub fn from_file(
        file: Option<&micold_core::platform::daemon_config::ProvisioningConfig>,
    ) -> io::Result<Self> {
        let Some(file) = file else {
            return Ok(Self::default());
        };
        Ok(Self {
            enabled: file.enabled,
            advertise_url: file.advertise_url.clone(),
            pod_namespace: file.pod_namespace.clone(),
            pod_image: file.pod_image.clone(),
            ..Self::default()
        })
    }
}

/// The sign-in settings (#1733): the file's `[auth]` table with its defaults filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthSettings {
    /// The EdDSA signing keys (PEM); generated under the data directory when none is given.
    pub signing_key_file: Option<PathBuf>,
    /// Access-token lifetime, seconds (FR-006).
    pub access_ttl: u64,
    /// Refresh-token lifetime, seconds (FR-008).
    pub refresh_ttl: u64,
    /// How long a socket may take to send its first frame (FR-002).
    pub socket_auth_timeout: std::time::Duration,
    /// Sign-in attempts per key per minute (FR-017).
    pub rate_limit_per_minute: u32,
    /// The client URLs a sign-in may return to (FR-005), matched exactly.
    pub redirect_uris: Vec<String>,
    /// The configured sign-in providers (FR-004).
    pub providers: Vec<ProviderSettings>,
    /// The orchestrator's `/auth/callback` URL as providers redirect to it.
    pub callback_url: Option<String>,
    /// The mounted Secret holding the bootstrap code (FR-013).
    pub bootstrap_code_file: Option<PathBuf>,
    /// Peers whose `X-Forwarded-For` the rate limiter believes (FR-017).
    pub trusted_proxies: Vec<std::net::IpAddr>,
    /// How long an unfinished sign-in may take, seconds (FR-005).
    pub flow_ttl: u64,
}

/// One configured sign-in provider, its endpoint URLs filled in (#1733, FR-004, FR-024).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderSettings {
    /// Which provider.
    pub provider: micold_core::access::auth::Provider,
    /// The OAuth client id.
    pub client_id: String,
    /// The file holding the client secret.
    pub client_secret_file: PathBuf,
    /// GitHub: the authorize endpoint.
    pub authorize_url: String,
    /// GitHub: the token endpoint.
    pub token_url: String,
    /// GitHub: the REST API base.
    pub api_url: String,
    /// Google: the OpenID discovery document.
    pub discovery_url: String,
}

impl ProviderSettings {
    fn of(
        provider: micold_core::access::auth::Provider,
        file: &micold_core::platform::daemon_config::AuthProvider,
    ) -> io::Result<Self> {
        use micold_core::access::auth::Provider;
        let key = provider.as_str();
        if file.client_id.trim().is_empty() {
            return Err(invalid(format!("auth.providers.{key}.client_id is empty")));
        }
        let pick = |value: &Option<String>, default: &str| {
            value.clone().unwrap_or_else(|| default.to_owned())
        };
        let (authorize, token, api, discovery) = match provider {
            Provider::GitHub => (
                "https://github.com/login/oauth/authorize",
                "https://github.com/login/oauth/access_token",
                "https://api.github.com",
                "",
            ),
            Provider::Google => (
                "",
                "",
                "",
                "https://accounts.google.com/.well-known/openid-configuration",
            ),
        };
        Ok(Self {
            provider,
            client_id: file.client_id.clone(),
            client_secret_file: file.client_secret_file.path().to_path_buf(),
            authorize_url: pick(&file.authorize_url, authorize),
            token_url: pick(&file.token_url, token),
            api_url: pick(&file.api_url, api),
            discovery_url: pick(&file.discovery_url, discovery),
        })
    }
}

impl Default for AuthSettings {
    fn default() -> Self {
        Self {
            signing_key_file: None,
            access_ttl: micold_core::access::signin::DEFAULT_ACCESS_TTL_SECS,
            refresh_ttl: micold_core::access::signin::DEFAULT_REFRESH_TTL_SECS,
            socket_auth_timeout: std::time::Duration::from_secs(10),
            rate_limit_per_minute: 10,
            redirect_uris: Vec::new(),
            providers: Vec::new(),
            callback_url: None,
            bootstrap_code_file: None,
            trusted_proxies: Vec::new(),
            flow_ttl: micold_core::access::flow::FLOW_TTL_SECS,
        }
    }
}

impl AuthSettings {
    /// The settings `file` (the `[auth]` table) gives, defaults elsewhere; an error names the key.
    pub fn from_file(
        file: Option<&micold_core::platform::daemon_config::Auth>,
    ) -> io::Result<Self> {
        let mut settings = Self::default();
        let Some(file) = file else {
            return Ok(settings);
        };
        let duration = |key: &str, text: &Option<String>| -> io::Result<Option<u64>> {
            match text {
                None => Ok(None),
                Some(text) => match parse_duration(text).filter(|d| !d.is_zero()) {
                    Some(d) => Ok(Some(d.as_secs())),
                    None => Err(invalid(format!(
                        "auth.{key} {text:?} is not a duration like 15m, 30d or 90s"
                    ))),
                },
            }
        };
        settings.signing_key_file = file
            .signing_key_file
            .as_ref()
            .map(|p| p.path().to_path_buf());
        if let Some(secs) = duration("access_ttl", &file.access_ttl)? {
            settings.access_ttl = secs;
        }
        if let Some(secs) = duration("refresh_ttl", &file.refresh_ttl)? {
            settings.refresh_ttl = secs;
        }
        if let Some(secs) = duration("socket_auth_timeout", &file.socket_auth_timeout)? {
            settings.socket_auth_timeout = std::time::Duration::from_secs(secs);
        }
        if let Some(limit) = file.rate_limit_per_minute {
            if limit == 0 {
                return Err(invalid(
                    "auth.rate_limit_per_minute must be at least 1".to_owned(),
                ));
            }
            settings.rate_limit_per_minute = limit;
        }
        settings.redirect_uris = file.redirect_uris.clone();
        if let Some(secs) = duration("flow_ttl", &file.flow_ttl)? {
            settings.flow_ttl = secs;
        }
        use micold_core::access::auth::Provider;
        for (provider, entry) in [
            (Provider::GitHub, &file.providers.github),
            (Provider::Google, &file.providers.google),
        ] {
            if let Some(entry) = entry {
                settings
                    .providers
                    .push(ProviderSettings::of(provider, entry)?);
            }
        }
        settings.callback_url = file.callback_url.clone();
        if !settings.providers.is_empty() && settings.callback_url.is_none() {
            return Err(invalid(
                "auth.callback_url: a sign-in provider is configured, so the orchestrator's /auth/callback URL must be given".to_owned(),
            ));
        }
        settings.bootstrap_code_file = file
            .bootstrap_code_file
            .as_ref()
            .map(|p| p.path().to_path_buf());
        for text in &file.trusted_proxies {
            let ip = text.parse().map_err(|_| {
                invalid(format!(
                    "auth.trusted_proxies {text:?} is not an IP address"
                ))
            })?;
            settings.trusted_proxies.push(ip);
        }
        Ok(settings)
    }

    /// The signing keys: the file `signing_key_file` names, else `<data_dir>/auth/signing-key.pem`,
    /// generated with mode `0600` when it does not exist and reused after (FR-016). Only the key
    /// ids are ever logged.
    pub fn signing_keys(
        &self,
        data_dir: &std::path::Path,
    ) -> io::Result<micold_core::access::token::KeySet> {
        use micold_core::access::token::KeySet;
        let path = match &self.signing_key_file {
            Some(path) => path.clone(),
            None => data_dir.join("auth").join("signing-key.pem"),
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => KeySet::from_pem(&text)
                .map_err(|e| invalid(format!("auth.signing_key_file {}: {e}", path.display()))),
            Err(e) if e.kind() == io::ErrorKind::NotFound && self.signing_key_file.is_none() => {
                let (pem, keys) = KeySet::generate().map_err(io::Error::other)?;
                if write_private(&path, &pem)? {
                    tracing::info!(key_ids = ?keys.key_ids(), "generated the orchestrator signing key");
                    return Ok(keys);
                }
                // Another start-up made it first: use its key.
                let text = std::fs::read_to_string(&path)?;
                KeySet::from_pem(&text)
                    .map_err(|e| invalid(format!("auth.signing_key_file {}: {e}", path.display())))
            }
            Err(e) => Err(invalid(format!(
                "auth.signing_key_file {}: {e}",
                path.display()
            ))),
        }
    }
}

/// The orchestrator's limits (#1742): the file's `[limits]` table with its defaults filled in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitSettings {
    /// Requests per second one `/api/ws` connection may send (FR-003); default 20.
    pub session_requests_per_second: Limit,
    /// How many requests one connection may send at once; ignored when the rate is `Off`.
    pub session_request_burst: NonZeroU32,
    /// `/api/ws` upgrades per minute one source address may make (FR-003a); default 60.
    pub upgrades_per_minute: Limit,
    /// Bytes per second one daemon link carries, each direction on its own (FR-005); default
    /// 32 MiB.
    pub link_bytes_per_second: Limit,
}

/// The default session request rate (per second).
pub const DEFAULT_SESSION_REQUESTS_PER_SECOND: NonZeroU32 = NonZeroU32::new(20).unwrap();
/// The default session request burst.
pub const DEFAULT_SESSION_REQUEST_BURST: NonZeroU32 = NonZeroU32::new(100).unwrap();
/// The default upgrades per minute per source address.
pub const DEFAULT_UPGRADES_PER_MINUTE: NonZeroU32 = NonZeroU32::new(60).unwrap();
/// The default link bandwidth cap (bytes per second, per direction): 32 MiB.
pub const DEFAULT_LINK_BYTES_PER_SECOND: NonZeroU32 = NonZeroU32::new(32 * 1024 * 1024).unwrap();

impl Default for LimitSettings {
    fn default() -> Self {
        Self {
            session_requests_per_second: Limit::On(DEFAULT_SESSION_REQUESTS_PER_SECOND),
            session_request_burst: DEFAULT_SESSION_REQUEST_BURST,
            upgrades_per_minute: Limit::On(DEFAULT_UPGRADES_PER_MINUTE),
            link_bytes_per_second: Limit::On(DEFAULT_LINK_BYTES_PER_SECOND),
        }
    }
}

impl LimitSettings {
    /// The settings `file` (the `[limits]` table) gives, defaults elsewhere; a zero, negative or
    /// unknown value is an error naming the key (FR-006).
    pub fn from_file(
        file: Option<&micold_core::platform::daemon_config::Limits>,
    ) -> io::Result<Self> {
        let mut settings = Self::default();
        let Some(file) = file else {
            return Ok(settings);
        };
        if let Some(raw) = &file.session_requests_per_second {
            settings.session_requests_per_second =
                Limit::parse("limits.session_requests_per_second", raw).map_err(invalid)?;
        }
        if let Some(raw) = &file.upgrades_per_minute {
            settings.upgrades_per_minute =
                Limit::parse("limits.upgrades_per_minute", raw).map_err(invalid)?;
        }
        if let Some(raw) = &file.link_bytes_per_second {
            settings.link_bytes_per_second =
                Limit::parse("limits.link_bytes_per_second", raw).map_err(invalid)?;
        }
        if let Some(burst) = file.session_request_burst {
            settings.session_request_burst = u32::try_from(burst)
                .ok()
                .and_then(NonZeroU32::new)
                .ok_or_else(|| {
                    invalid(format!(
                        "limits.session_request_burst = {burst}: a burst is a positive integer"
                    ))
                })?;
        }
        Ok(settings)
    }
}

/// Write `text` to `path`, whole or not at all: it is written to a private temporary file (mode
/// 0600, parent directories made) and linked into place, so a crash leaves no partial key and a
/// concurrent start-up cannot overwrite the winner's. `false` when `path` already exists.
fn write_private(path: &std::path::Path, text: &str) -> io::Result<bool> {
    use std::io::Write as _;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("tmp{}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    let linked = std::fs::hard_link(&temporary, path);
    let _ = std::fs::remove_file(&temporary);
    match linked {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}

/// Where the daemon-link listener binds and the files it serves with (#1730): `[link_listener]`,
/// its address overridden by `--link-listen`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkListenerSettings {
    /// The address it binds.
    pub listen: std::net::SocketAddr,
    /// The server certificate chain.
    pub cert_file: PathBuf,
    /// The server private key.
    pub key_file: PathBuf,
    /// The CA bundle client certificates must chain to.
    pub client_ca_file: PathBuf,
}

/// The values used when neither a flag nor a variable gives one.
pub trait Defaults {
    /// The data directory.
    fn data_dir(&self) -> io::Result<PathBuf>;
    /// The endpoint.
    fn endpoint(&self) -> io::Result<Endpoint>;
}

/// Today's defaults: [`micold_core::platform::paths::data_dir`] and
/// [`micold_core::fleet::endpoint::orchestrator_endpoint`].
pub struct SystemDefaults;

impl Defaults for SystemDefaults {
    fn data_dir(&self) -> io::Result<PathBuf> {
        micold_core::platform::paths::data_dir().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "no data directory to keep the orchestrator registry in (pass --data-dir or set {DATA_DIR_ENV})"
                ),
            )
        })
    }

    fn endpoint(&self) -> io::Result<Endpoint> {
        micold_core::fleet::endpoint::orchestrator_endpoint()
    }
}

/// The endpoint for an explicit socket path: the lock sits beside it, as in `run_with`. Unlike the
/// default, the directory is not checked for an owner-only mode: whoever names the path owns that
/// choice (in the chart it is a pod-private `emptyDir`, reachable only by the pod's containers).
pub fn endpoint_at(socket: PathBuf) -> Endpoint {
    Endpoint {
        lock_path: socket.with_extension("lock"),
        socket_path: socket,
    }
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// The orchestrator's arguments as given, before any variable or default fills a gap.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrchestratorArgs {
    /// `--data-dir`.
    pub data_dir: Option<PathBuf>,
    /// `--socket`.
    pub socket: Option<PathBuf>,
    /// `--config`: the configuration file holding the `[database]` table (#1948).
    pub config: Option<PathBuf>,
    /// `--ops-addr`, unparsed.
    pub ops_addr: Option<OsString>,
    /// `--api-addr`, unparsed.
    pub api_addr: Option<OsString>,
    /// Every `--allow-origin`, in order.
    pub allow_origins: Vec<String>,
    /// `--enroll-listen`, unparsed.
    pub enroll_listen: Option<OsString>,
    /// `--public-url`.
    pub public_url: Option<OsString>,
    /// `--cert-lifetime`, unparsed.
    pub cert_lifetime: Option<OsString>,
    /// `--link-listen`, unparsed (#1730).
    pub link_listen: Option<OsString>,
    /// The configuration file's `[link_listener]` table, filled in from the file, not a flag.
    pub link_listener_file: Option<micold_core::platform::daemon_config::LinkListenerConfig>,
    /// The configuration file's `[auth]` table, filled in from the file, not a flag (#1733).
    pub auth_file: Option<micold_core::platform::daemon_config::Auth>,
    /// The configuration file's `[provisioning]` table, filled in from the file (#1957).
    pub provisioning_file: Option<micold_core::platform::daemon_config::ProvisioningConfig>,
    /// The configuration file's `[limits]` table, filled in from the file, not a flag (#1742).
    pub limits_file: Option<micold_core::platform::daemon_config::Limits>,
    /// The configuration file's `[kanban]` table, filled in from the file, not a flag (#2814).
    pub kanban_file: Option<micold_core::coordination::kanban::KanbanFile>,
}

impl OrchestratorArgs {
    /// Parse `args` (the arguments after `orchestrator`). `--flag value` and `--flag=value` both
    /// work; an unknown argument is an error that names it, and so is a flag with no or an empty
    /// value.
    pub fn parse(args: &[OsString]) -> io::Result<Self> {
        let mut out = Self::default();
        let mut rest = args.iter();
        while let Some(arg) = rest.next() {
            let text = arg
                .to_str()
                .ok_or_else(|| invalid(format!("orchestrator argument {arg:?} is not UTF-8")))?;
            let (name, inline) = match text.split_once('=') {
                Some((name, value)) if name.starts_with("--") => {
                    (name, Some(OsString::from(value)))
                }
                _ => (text, None),
            };
            if !matches!(
                name,
                "--data-dir"
                    | "--socket"
                    | "--config"
                    | "--ops-addr"
                    | "--api-addr"
                    | "--allow-origin"
                    | "--enroll-listen"
                    | "--public-url"
                    | "--cert-lifetime"
                    | "--link-listen"
            ) {
                return Err(invalid(format!(
                    "unknown orchestrator argument {name:?} (expected --data-dir, --socket, --config, --ops-addr, --api-addr, --allow-origin, --enroll-listen, --public-url, --cert-lifetime or --link-listen)"
                )));
            }
            let value = match inline {
                Some(value) => value,
                // `--data-dir --socket=/x` is a missing value, not a directory named `--socket=/x`.
                None => rest
                    .next()
                    .filter(|next| !next.to_string_lossy().starts_with("--"))
                    .cloned()
                    .ok_or_else(|| invalid(format!("{name} needs a value")))?,
            };
            if value.is_empty() {
                return Err(invalid(format!("{name} needs a non-empty value")));
            }
            match name {
                "--data-dir" => out.data_dir = Some(PathBuf::from(value)),
                "--socket" => out.socket = Some(PathBuf::from(value)),
                "--config" => out.config = Some(PathBuf::from(value)),
                "--api-addr" => out.api_addr = Some(value),
                "--allow-origin" => out.allow_origins.push(value.to_string_lossy().into_owned()),
                "--enroll-listen" => out.enroll_listen = Some(value),
                "--public-url" => out.public_url = Some(value),
                "--cert-lifetime" => out.cert_lifetime = Some(value),
                "--link-listen" => out.link_listen = Some(value),
                _ => out.ops_addr = Some(value),
            }
        }
        Ok(out)
    }
}

impl OrchestratorConfig {
    /// Resolve the settings from `args` (the arguments after `orchestrator`), then `env`, then
    /// `defaults`: [`OrchestratorArgs::parse`], then [`OrchestratorConfig::resolve`].
    pub fn from_args_env(
        args: &[OsString],
        env: &dyn Fn(&str) -> Option<OsString>,
        defaults: &dyn Defaults,
    ) -> io::Result<Self> {
        Self::resolve(OrchestratorArgs::parse(args)?, env, defaults)
    }

    /// Fill what `args` leave out from `env`, then `defaults`. An empty variable counts as unset.
    /// A default is resolved only when neither gives the value.
    pub fn resolve(
        args: OrchestratorArgs,
        env: &dyn Fn(&str) -> Option<OsString>,
        defaults: &dyn Defaults,
    ) -> io::Result<Self> {
        let from_env = |name: &str| {
            env(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let data_dir = match args.data_dir.or_else(|| from_env(DATA_DIR_ENV)) {
            Some(dir) => dir,
            None => defaults.data_dir()?,
        };
        let endpoint = match args.socket.or_else(|| from_env(SOCKET_ENV)) {
            Some(socket) => endpoint_at(socket),
            None => defaults.endpoint()?,
        };
        let ops_addr = addr_of(args.ops_addr, "--ops-addr", env, OPS_ADDR_ENV)?;
        let api_addr = addr_of(args.api_addr, "--api-addr", env, API_ADDR_ENV)?;
        let auth = AuthSettings::from_file(args.auth_file.as_ref())?;
        let provisioning = ProvisioningSettings::from_file(args.provisioning_file.as_ref())?
            .with_env(|name| env(name).map(|v| v.to_string_lossy().into_owned()));
        let limits = LimitSettings::from_file(args.limits_file.as_ref())?;
        let kanban = args.kanban_file.as_ref().map_or_else(
            || Ok(Default::default()),
            |table| {
                table
                    .resolve()
                    .map_err(|e| invalid(format!("[kanban] {e}")))
            },
        )?;
        if let Some(addr) = api_addr.filter(|addr| !addr.ip().is_loopback()) {
            if auth.providers.is_empty() {
                return Err(invalid(format!(
                    "auth.providers: the client API address {addr} is not loopback, so a sign-in provider must be configured; none is (FR-016)"
                )));
            }
        }
        let enroll_listen = addr_of(
            args.enroll_listen,
            "--enroll-listen",
            env,
            ENROLL_LISTEN_ENV,
        )?;
        let public_url = args
            .public_url
            .or_else(|| env(PUBLIC_URL_ENV).filter(|value| !value.is_empty()))
            .map(|value| {
                let text = value.to_string_lossy().into_owned();
                match url_host(&text) {
                    Some(_) => Ok(text.trim_end_matches('/').to_owned()),
                    None => Err(invalid(format!(
                        "--public-url {text:?} is not an https:// URL with a host"
                    ))),
                }
            })
            .transpose()?;
        if let Some(addr) = enroll_listen.filter(|addr| addr.ip().is_unspecified()) {
            if public_url.is_none() {
                return Err(invalid(format!(
                    "--enroll-listen {addr} names no host for the enrollment certificate: \
                     pass --public-url (or listen on a specific address)"
                )));
            }
        }
        let cert_lifetime = match args
            .cert_lifetime
            .or_else(|| env(CERT_LIFETIME_ENV).filter(|value| !value.is_empty()))
        {
            None => CertLifetime::default(),
            Some(value) => {
                let text = value.to_string_lossy().into_owned();
                parse_duration(&text)
                    .and_then(|duration| CertLifetime::new(duration).ok())
                    .ok_or_else(|| {
                        invalid(format!(
                            "--cert-lifetime {text:?} is not a duration from 1h to 7d (like 24h or 3d)"
                        ))
                    })?
            }
        };
        let origins = if args.allow_origins.is_empty() {
            env(ALLOW_ORIGINS_ENV)
                .map(|value| {
                    value
                        .to_string_lossy()
                        .split(',')
                        .map(str::trim)
                        .filter(|o| !o.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        } else {
            args.allow_origins
        };
        let allow_origins = OriginAllowList::new(&origins).map_err(invalid)?;
        let link_listener = Self::link_listener_of(args.link_listen, args.link_listener_file)?;
        Ok(Self {
            data_dir,
            endpoint,
            ops_addr,
            api_addr,
            allow_origins,
            enroll_listen,
            public_url,
            cert_lifetime,
            link_listener,
            auth,
            provisioning,
            limits,
            kanban,
        })
    }

    /// The link listener `flag` (`--link-listen`) and the file's `[link_listener]` give: the flag's
    /// address wins; with neither, no listener. An address needs the table's three files.
    fn link_listener_of(
        flag: Option<OsString>,
        file: Option<micold_core::platform::daemon_config::LinkListenerConfig>,
    ) -> io::Result<Option<LinkListenerSettings>> {
        let listen = match (flag, file.as_ref().and_then(|f| f.listen.as_ref())) {
            (Some(flag), _) => socket_addr(&flag, "--link-listen")?,
            (None, Some(listen)) => socket_addr(&OsString::from(listen), "link_listener.listen")?,
            (None, None) => return Ok(None),
        };
        let path = |pick: fn(
            &micold_core::platform::daemon_config::LinkListenerConfig,
        )
            -> Option<&micold_core::platform::daemon_config::SecretPath>| {
            file.as_ref().and_then(pick).map(|p| p.path().to_path_buf())
        };
        match (
            path(|f| f.cert_file.as_ref()),
            path(|f| f.key_file.as_ref()),
            path(|f| f.client_ca_file.as_ref()),
        ) {
            (Some(cert_file), Some(key_file), Some(client_ca_file)) => {
                Ok(Some(LinkListenerSettings {
                    listen,
                    cert_file,
                    key_file,
                    client_ca_file,
                }))
            }
            _ => Err(invalid(format!(
                "the link listener on {listen} needs [link_listener] cert_file, key_file and \
             client_ca_file in the configuration file"
            ))),
        }
    }

    /// The host the enrollment server certificate names: the public URL's, else the listen
    /// address's.
    pub fn enroll_host(&self) -> Option<String> {
        self.public_url
            .as_deref()
            .and_then(url_host)
            .or_else(|| self.enroll_listen.map(|addr| addr.ip().to_string()))
    }
}

/// `30s`, `90m`, `24h`, `7d` or plain seconds.
pub fn parse_duration(text: &str) -> Option<std::time::Duration> {
    let text = text.trim();
    let (digits, unit) = match text.char_indices().find(|(_, c)| !c.is_ascii_digit()) {
        Some((at, _)) => text.split_at(at),
        None => (text, "s"),
    };
    let count: u64 = digits.parse().ok()?;
    let per = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 3_600,
        "d" => 86_400,
        _ => return None,
    };
    count.checked_mul(per).map(std::time::Duration::from_secs)
}

/// The address the flag gives, else the variable `name`, else none.
fn addr_of(
    flag: Option<OsString>,
    flag_name: &str,
    env: &dyn Fn(&str) -> Option<OsString>,
    name: &str,
) -> io::Result<Option<std::net::SocketAddr>> {
    match flag {
        Some(value) => Ok(Some(socket_addr(&value, flag_name)?)),
        None => match env(name).filter(|value| !value.is_empty()) {
            Some(value) => Ok(Some(socket_addr(&value, name)?)),
            None => Ok(None),
        },
    }
}

/// `value` as an address, or an error naming `source`.
fn socket_addr(value: &OsString, source: &str) -> io::Result<std::net::SocketAddr> {
    value
        .to_str()
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| {
            invalid(format!(
                "{source} {value:?} is not an address like 0.0.0.0:9090"
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::HashMap;

    /// Defaults that say where they came from, and count how often they were asked.
    #[derive(Default)]
    struct FakeDefaults {
        asked: Cell<u32>,
    }

    impl Defaults for FakeDefaults {
        fn data_dir(&self) -> io::Result<PathBuf> {
            self.asked.set(self.asked.get() + 1);
            Ok(PathBuf::from("/default/data"))
        }

        fn endpoint(&self) -> io::Result<Endpoint> {
            self.asked.set(self.asked.get() + 1);
            Ok(Endpoint {
                socket_path: PathBuf::from("/default/orchestrator.sock"),
                lock_path: PathBuf::from("/default/orchestrator.lock"),
            })
        }
    }

    /// Defaults that cannot be resolved, as in a container with no `HOME`.
    struct NoDefaults;

    impl Defaults for NoDefaults {
        fn data_dir(&self) -> io::Result<PathBuf> {
            Err(io::Error::new(io::ErrorKind::NotFound, "no data dir"))
        }

        fn endpoint(&self) -> io::Result<Endpoint> {
            Err(io::Error::new(io::ErrorKind::NotFound, "no runtime dir"))
        }
    }

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let map: HashMap<String, OsString> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), OsString::from(v)))
            .collect();
        move |name| map.get(name).cloned()
    }

    fn resolve(list: &[&str], env: &[(&str, &str)]) -> io::Result<OrchestratorConfig> {
        OrchestratorConfig::from_args_env(&args(list), &env_of(env), &FakeDefaults::default())
    }

    /// (case, args, env, data dir, socket, lock)
    type PrecedenceCase<'a> = (
        &'a str,
        &'a [&'a str],
        &'a [(&'a str, &'a str)],
        &'a str,
        &'a str,
        &'a str,
    );

    #[test]
    fn precedence_is_flag_then_env_then_default() {
        let cases: &[PrecedenceCase] = &[
            (
                "nothing given",
                &[],
                &[],
                "/default/data",
                "/default/orchestrator.sock",
                "/default/orchestrator.lock",
            ),
            (
                "env only",
                &[],
                &[(DATA_DIR_ENV, "/env/data"), (SOCKET_ENV, "/env/o.sock")],
                "/env/data",
                "/env/o.sock",
                "/env/o.lock",
            ),
            (
                "flag over env",
                &["--data-dir", "/flag/data", "--socket", "/flag/o.sock"],
                &[(DATA_DIR_ENV, "/env/data"), (SOCKET_ENV, "/env/o.sock")],
                "/flag/data",
                "/flag/o.sock",
                "/flag/o.lock",
            ),
            (
                "flag=value form",
                &[
                    "--data-dir=/var/lib/micold",
                    "--socket=/run/micold/orchestrator.sock",
                ],
                &[],
                "/var/lib/micold",
                "/run/micold/orchestrator.sock",
                "/run/micold/orchestrator.lock",
            ),
            (
                "mixed sources",
                &["--socket=/flag/o.sock"],
                &[(DATA_DIR_ENV, "/env/data")],
                "/env/data",
                "/flag/o.sock",
                "/flag/o.lock",
            ),
            (
                "empty env counts as unset",
                &[],
                &[(DATA_DIR_ENV, ""), (SOCKET_ENV, "")],
                "/default/data",
                "/default/orchestrator.sock",
                "/default/orchestrator.lock",
            ),
            (
                "last flag wins",
                &["--data-dir=/first", "--data-dir", "/second"],
                &[],
                "/second",
                "/default/orchestrator.sock",
                "/default/orchestrator.lock",
            ),
            (
                "value with an equals sign",
                &["--data-dir=/a=b"],
                &[],
                "/a=b",
                "/default/orchestrator.sock",
                "/default/orchestrator.lock",
            ),
        ];
        for (case, list, env, data_dir, socket, lock) in cases {
            let config = resolve(list, env).unwrap_or_else(|e| panic!("{case}: {e}"));
            assert_eq!(
                config.data_dir,
                PathBuf::from(data_dir),
                "{case}: a flag beats its variable, a variable beats the default"
            );
            assert_eq!(
                config.endpoint.socket_path,
                PathBuf::from(socket),
                "{case}: the socket follows the same precedence"
            );
            assert_eq!(
                config.endpoint.lock_path,
                PathBuf::from(lock),
                "{case}: an explicit socket's lock sits beside it with the .lock extension"
            );
        }
    }

    #[test]
    fn bad_arguments_are_errors_that_name_them() {
        // (case, args, text the message must contain)
        let cases: &[(&str, &[&str], &str)] = &[
            ("unknown flag", &["--ops"], "\"--ops\""),
            ("unknown flag=value", &["--port=9090"], "\"--port\""),
            ("stray word", &["serve"], "\"serve\""),
            ("missing value", &["--data-dir"], "--data-dir needs a value"),
            (
                "a flag where the value goes",
                &["--data-dir", "--socket=/x"],
                "--data-dir needs a value",
            ),
            (
                "empty inline value",
                &["--socket="],
                "--socket needs a non-empty value",
            ),
        ];
        for (case, list, needle) in cases {
            let err = resolve(list, &[]).expect_err(case);
            assert_eq!(
                err.kind(),
                io::ErrorKind::InvalidInput,
                "{case}: a bad argument is the caller's mistake"
            );
            assert!(
                err.to_string().contains(needle),
                "{case}: the message names the argument, got {err}"
            );
        }
    }

    #[test]
    fn config_names_the_database_file_beside_the_other_flags() {
        for list in [
            &["--config", "/etc/micold/daemon.toml", "--socket=/s.sock"][..],
            &["--socket", "/s.sock", "--config=/etc/micold/daemon.toml"][..],
        ] {
            let parsed = OrchestratorArgs::parse(&args(list)).expect("valid arguments");
            assert_eq!(
                parsed.config,
                Some(PathBuf::from("/etc/micold/daemon.toml")),
                "{list:?}"
            );
            assert_eq!(parsed.socket, Some(PathBuf::from("/s.sock")), "{list:?}");
            assert_eq!(parsed.data_dir, None, "{list:?}");
        }
        let err = OrchestratorArgs::parse(&args(&["--config"])).expect_err("no value");
        assert!(err.to_string().contains("--config needs a value"), "{err}");
    }

    #[test]
    fn defaults_are_not_resolved_when_both_values_are_given() {
        let defaults = FakeDefaults::default();
        OrchestratorConfig::from_args_env(
            &args(&["--data-dir=/d"]),
            &env_of(&[(SOCKET_ENV, "/s.sock")]),
            &defaults,
        )
        .expect("flag and env give every value");
        assert_eq!(
            defaults.asked.get(),
            0,
            "a container without HOME or XDG_RUNTIME_DIR must not hit the default lookups"
        );
        let config = OrchestratorConfig::from_args_env(
            &args(&["--data-dir=/d", "--socket=/s.sock"]),
            &env_of(&[]),
            &NoDefaults,
        )
        .expect("unresolvable defaults are fine when the flags are given");
        assert_eq!(config.data_dir, PathBuf::from("/d"), "the flag is used");
    }

    #[test]
    fn an_unresolvable_default_is_an_error() {
        let err = OrchestratorConfig::from_args_env(&[], &env_of(&[]), &NoDefaults)
            .expect_err("nothing given and no default");
        assert_eq!(
            err.kind(),
            io::ErrorKind::NotFound,
            "the default's own error is passed on"
        );
    }

    /// FR-019: `--ops-addr` over its variable; none by default; a bad value names its source.
    #[test]
    fn the_api_listener_is_off_unless_an_address_is_given() {
        assert_eq!(resolve(&[], &[]).unwrap().api_addr, None);
        let flag = resolve(
            &["--api-addr", "127.0.0.1:8730"],
            &[(API_ADDR_ENV, "127.0.0.1:1")],
        );
        assert_eq!(
            flag.unwrap().api_addr,
            Some("127.0.0.1:8730".parse().unwrap())
        );
        let env = resolve(&[], &[(API_ADDR_ENV, "[::1]:8730")]);
        assert_eq!(env.unwrap().api_addr, Some("[::1]:8730".parse().unwrap()));
    }

    #[test]
    fn a_non_loopback_api_address_without_a_provider_is_refused_naming_the_key() {
        let error = resolve(&["--api-addr=0.0.0.0:8730"], &[]).unwrap_err();
        assert!(error.to_string().contains("auth.providers"), "{error}");
    }

    #[test]
    fn a_loopback_api_address_and_a_non_loopback_ops_address_start() {
        let config = resolve(
            &["--api-addr=127.0.0.1:8730", "--ops-addr=0.0.0.0:9090"],
            &[],
        )
        .unwrap();
        assert_eq!(config.api_addr, Some("127.0.0.1:8730".parse().unwrap()));
        assert_eq!(config.ops_addr, Some("0.0.0.0:9090".parse().unwrap()));
    }

    #[test]
    fn without_a_limits_table_the_session_limit_is_20_per_second_burst_100() {
        let settings = LimitSettings::from_file(None).unwrap();
        assert_eq!(
            (
                settings.session_requests_per_second,
                settings.session_request_burst.get()
            ),
            (Limit::On(NonZeroU32::new(20).unwrap()), 100),
            "the defaults of data-model Limit policy"
        );
    }

    fn limits_table(
        rate: Option<micold_core::platform::limits::RawLimit>,
        burst: Option<i64>,
    ) -> micold_core::platform::daemon_config::Limits {
        micold_core::platform::daemon_config::Limits {
            session_requests_per_second: rate,
            session_request_burst: burst,
            upgrades_per_minute: None,
            link_bytes_per_second: None,
        }
    }

    #[test]
    fn the_upgrade_and_link_limits_default_to_60_and_32_mib_and_accept_off() {
        use micold_core::platform::limits::RawLimit;
        let settings = LimitSettings::from_file(None).unwrap();
        assert_eq!(
            settings.upgrades_per_minute,
            Limit::On(NonZeroU32::new(60).unwrap())
        );
        assert_eq!(
            settings.link_bytes_per_second,
            Limit::On(NonZeroU32::new(33_554_432).unwrap())
        );
        let mut file = limits_table(None, None);
        file.upgrades_per_minute = Some(RawLimit::Text("off".to_owned()));
        file.link_bytes_per_second = Some(RawLimit::Text("off".to_owned()));
        let settings = LimitSettings::from_file(Some(&file)).unwrap();
        assert_eq!(
            (settings.upgrades_per_minute, settings.link_bytes_per_second),
            (Limit::Off, Limit::Off)
        );
    }

    #[test]
    fn a_zero_upgrade_or_link_limit_fails_startup_naming_its_key() {
        use micold_core::platform::limits::RawLimit;
        for key in ["limits.upgrades_per_minute", "limits.link_bytes_per_second"] {
            let mut file = limits_table(None, None);
            if key.ends_with("minute") {
                file.upgrades_per_minute = Some(RawLimit::Number(0));
            } else {
                file.link_bytes_per_second = Some(RawLimit::Number(0));
            }
            let error = LimitSettings::from_file(Some(&file)).expect_err("zero is never a limit");
            assert!(error.to_string().contains(key), "names {key}: {error}");
        }
    }

    #[test]
    fn the_session_limit_can_be_turned_off_explicitly() {
        use micold_core::platform::limits::RawLimit;
        let file = limits_table(Some(RawLimit::Text("off".to_owned())), None);
        let settings = LimitSettings::from_file(Some(&file)).unwrap();
        assert_eq!(settings.session_requests_per_second, Limit::Off);
    }

    #[test]
    fn a_zero_session_rate_or_burst_fails_startup_naming_the_key() {
        use micold_core::platform::limits::RawLimit;
        for (file, key) in [
            (
                limits_table(Some(RawLimit::Number(0)), None),
                "limits.session_requests_per_second",
            ),
            (limits_table(None, Some(0)), "limits.session_request_burst"),
        ] {
            let error = LimitSettings::from_file(Some(&file)).expect_err("zero is never a limit");
            assert!(
                error.to_string().contains(key),
                "the error names {key}: {error}"
            );
        }
        let file = limits_table(Some(RawLimit::Number(7)), Some(9));
        let settings = LimitSettings::from_file(Some(&file)).unwrap();
        assert_eq!(
            (
                settings.session_requests_per_second,
                settings.session_request_burst.get()
            ),
            (Limit::On(NonZeroU32::new(7).unwrap()), 9),
            "given values replace the defaults"
        );
    }

    #[test]
    fn the_auth_table_gives_its_values_and_a_bad_one_is_named_by_key() {
        use micold_core::platform::daemon_config::Auth;
        let file = Auth {
            client_token_file: None,
            signing_key_file: None,
            access_ttl: Some("5m".to_owned()),
            refresh_ttl: Some("1d".to_owned()),
            socket_auth_timeout: Some("3s".to_owned()),
            rate_limit_per_minute: Some(4),
            redirect_uris: vec!["http://127.0.0.1:8731/".to_owned()],
            providers: Default::default(),
            callback_url: None,
            bootstrap_code_file: None,
            trusted_proxies: vec!["127.0.0.1".to_owned()],
            flow_ttl: Some("2m".to_owned()),
        };
        let settings = AuthSettings::from_file(Some(&file)).unwrap();
        assert_eq!(
            (
                settings.access_ttl,
                settings.refresh_ttl,
                settings.rate_limit_per_minute
            ),
            (300, 86_400, 4)
        );
        assert_eq!(settings.flow_ttl, 120);
        assert_eq!(
            settings.trusted_proxies,
            vec![std::net::IpAddr::from([127, 0, 0, 1])]
        );
        let github = micold_core::platform::daemon_config::AuthProvider {
            client_id: "cid".to_owned(),
            client_secret_file: micold_core::platform::daemon_config::SecretPath::new("/s/github"),
            authorize_url: None,
            token_url: Some("http://fake-idp:8080/login/oauth/access_token".to_owned()),
            api_url: None,
            discovery_url: None,
        };
        let with_provider = Auth {
            providers: micold_core::platform::daemon_config::AuthProviders {
                github: Some(github),
                google: None,
            },
            ..file.clone()
        };
        let error = AuthSettings::from_file(Some(&with_provider)).unwrap_err();
        assert!(error.to_string().contains("auth.callback_url"), "{error}");
        let settings = AuthSettings::from_file(Some(&Auth {
            callback_url: Some("http://127.0.0.1:8730/auth/callback".to_owned()),
            ..with_provider
        }))
        .unwrap();
        let github = &settings.providers[0];
        assert_eq!(
            github.token_url,
            "http://fake-idp:8080/login/oauth/access_token"
        );
        assert_eq!(
            github.authorize_url,
            "https://github.com/login/oauth/authorize"
        );
        let bad_proxy = Auth {
            trusted_proxies: vec!["proxy.local".to_owned()],
            ..file.clone()
        };
        let error = AuthSettings::from_file(Some(&bad_proxy)).unwrap_err();
        assert!(
            error.to_string().contains("auth.trusted_proxies"),
            "{error}"
        );
        assert_eq!(
            settings.socket_auth_timeout,
            std::time::Duration::from_secs(3)
        );
        let bad = Auth {
            access_ttl: Some("soon".to_owned()),
            ..file
        };
        let error = AuthSettings::from_file(Some(&bad)).unwrap_err();
        assert!(error.to_string().contains("auth.access_ttl"), "{error}");
        assert_eq!(
            AuthSettings::from_file(None).unwrap(),
            AuthSettings::default()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_signing_key_is_generated_private_under_the_data_dir_and_reused() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let settings = AuthSettings::default();
        let first = settings.signing_keys(dir.path()).unwrap();
        let path = dir.path().join("auth").join("signing-key.pem");
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let again = settings.signing_keys(dir.path()).unwrap();
        assert_eq!(first.key_ids(), again.key_ids());
    }

    #[test]
    fn a_missing_configured_key_file_is_an_error_naming_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let settings = AuthSettings {
            signing_key_file: Some(dir.path().join("absent.pem")),
            ..AuthSettings::default()
        };
        let error = settings.signing_keys(dir.path()).unwrap_err();
        assert!(
            error.to_string().contains("auth.signing_key_file"),
            "{error}"
        );
    }

    #[test]
    fn allowed_origins_repeat_as_flags_or_come_comma_separated_from_env() {
        let flags = resolve(
            &[
                "--allow-origin",
                "http://127.0.0.1:8731",
                "--allow-origin=http://localhost:8731",
            ],
            &[(ALLOW_ORIGINS_ENV, "http://other:1")],
        )
        .unwrap()
        .allow_origins;
        assert!(flags.allows(Some("http://localhost:8731"), false));
        assert!(
            !flags.allows(Some("http://other:1"), false),
            "a flag wins over the variable"
        );
        let env = resolve(&[], &[(ALLOW_ORIGINS_ENV, "http://a:1, http://b:2")])
            .unwrap()
            .allow_origins;
        assert!(env.allows(Some("http://a:1"), false) && env.allows(Some("http://b:2"), false));
    }

    #[test]
    fn a_malformed_allowed_origin_is_refused() {
        assert!(resolve(&["--allow-origin", "*"], &[]).is_err());
    }

    #[test]
    fn ops_addr_is_flag_then_env_then_none() {
        let both = ["--data-dir", "/d", "--socket", "/s"];
        assert_eq!(resolve(&both, &[]).unwrap().ops_addr, None);
        assert_eq!(
            resolve(&both, &[(OPS_ADDR_ENV, "")]).unwrap().ops_addr,
            None
        );
        let env = [(OPS_ADDR_ENV, "127.0.0.1:1")];
        assert_eq!(
            resolve(&both, &env).unwrap().ops_addr,
            Some("127.0.0.1:1".parse().unwrap())
        );
        let flagged = [
            "--data-dir",
            "/d",
            "--socket",
            "/s",
            "--ops-addr=0.0.0.0:9090",
        ];
        assert_eq!(
            resolve(&flagged, &env).unwrap().ops_addr,
            Some("0.0.0.0:9090".parse().unwrap())
        );
        let bad_flag = resolve(
            &["--data-dir", "/d", "--socket", "/s", "--ops-addr", "x"],
            &[],
        )
        .unwrap_err()
        .to_string();
        assert!(bad_flag.contains("--ops-addr"), "{bad_flag}");
        let bad_env = resolve(&both, &[(OPS_ADDR_ENV, "nope")])
            .unwrap_err()
            .to_string();
        assert!(bad_env.contains(OPS_ADDR_ENV), "{bad_env}");
    }

    // ---- #1729: the enrollment endpoint's settings ----

    #[test]
    fn the_enrollment_settings_default_to_off_and_a_day() {
        let config = resolve(&[], &[]).unwrap();
        assert_eq!(config.enroll_listen, None);
        assert_eq!(config.public_url, None);
        assert_eq!(config.cert_lifetime, CertLifetime::default());
        assert_eq!(config.enroll_host(), None);
    }

    #[test]
    fn the_enrollment_flags_beat_their_variables() {
        let config = resolve(
            &[
                "--enroll-listen",
                "10.0.0.5:8443",
                "--public-url=https://orch.example:8443/",
                "--cert-lifetime",
                "48h",
            ],
            &[
                (ENROLL_LISTEN_ENV, "10.0.0.9:1"),
                (PUBLIC_URL_ENV, "https://other.example"),
                (CERT_LIFETIME_ENV, "2h"),
            ],
        )
        .unwrap();
        assert_eq!(config.enroll_listen, Some("10.0.0.5:8443".parse().unwrap()));
        assert_eq!(
            config.public_url.as_deref(),
            Some("https://orch.example:8443")
        );
        assert_eq!(config.cert_lifetime.as_secs(), 48 * 3600);
        assert_eq!(config.enroll_host().as_deref(), Some("orch.example"));
        let env = resolve(
            &[],
            &[(CERT_LIFETIME_ENV, "2h"), (ENROLL_LISTEN_ENV, "10.0.0.9:1")],
        )
        .unwrap();
        assert_eq!(env.cert_lifetime.as_secs(), 7200);
        assert_eq!(env.enroll_host().as_deref(), Some("10.0.0.9"));
    }

    #[test]
    fn a_lifetime_outside_one_hour_to_seven_days_or_unparsable_is_refused() {
        for bad in ["30m", "8d", "soon", "0", "-1h"] {
            let error = resolve(&["--cert-lifetime", bad], &[]).unwrap_err();
            assert!(
                error.to_string().contains("--cert-lifetime"),
                "{bad}: {error}"
            );
        }
        assert_eq!(
            resolve(&["--cert-lifetime", "3600"], &[])
                .unwrap()
                .cert_lifetime
                .as_secs(),
            3600
        );
        assert_eq!(
            resolve(&["--cert-lifetime", "7d"], &[])
                .unwrap()
                .cert_lifetime
                .as_secs(),
            7 * 86_400
        );
    }

    #[test]
    fn a_public_url_must_be_https_and_an_unspecified_listen_address_needs_one() {
        assert!(resolve(&["--public-url", "http://orch.example"], &[]).is_err());
        assert!(resolve(&["--public-url", "orch.example"], &[]).is_err());
        let error = resolve(&["--enroll-listen", "0.0.0.0:8443"], &[]).unwrap_err();
        assert!(error.to_string().contains("--public-url"), "{error}");
        assert!(resolve(
            &[
                "--enroll-listen",
                "0.0.0.0:8443",
                "--public-url",
                "https://[2001:db8::1]:8443"
            ],
            &[]
        )
        .is_ok());
        assert_eq!(
            url_host("https://[2001:db8::1]:8443/x").as_deref(),
            Some("2001:db8::1")
        );
    }

    // ---- #1730: the daemon-link listener ----

    fn listener_file(
        listen: Option<&str>,
    ) -> micold_core::platform::daemon_config::LinkListenerConfig {
        use micold_core::platform::daemon_config::SecretPath;
        micold_core::platform::daemon_config::LinkListenerConfig {
            listen: listen.map(str::to_owned),
            cert_file: Some(SecretPath::new("/s/c.pem")),
            key_file: Some(SecretPath::new("/s/k.pem")),
            client_ca_file: Some(SecretPath::new("/s/ca.pem")),
        }
    }

    fn with_file(
        list: &[&str],
        file: Option<micold_core::platform::daemon_config::LinkListenerConfig>,
    ) -> io::Result<OrchestratorConfig> {
        let mut parsed = OrchestratorArgs::parse(&args(list))?;
        parsed.link_listener_file = file;
        OrchestratorConfig::resolve(parsed, &env_of(&[]), &FakeDefaults::default())
    }

    #[test]
    fn the_provisioning_table_fills_its_settings_and_defaults() {
        use micold_core::platform::daemon_config::ProvisioningConfig;
        let off = resolve(&[], &[]).unwrap().provisioning;
        assert!(!off.enabled);
        assert_eq!(off.pod_image, None);
        let mut parsed = OrchestratorArgs::parse(&args(&[])).unwrap();
        parsed.provisioning_file = Some(ProvisioningConfig {
            advertise_url: Some("https://o.example".to_owned()),
            pod_namespace: Some("sessions".to_owned()),
            pod_image: Some("registry.example/daemon:1".to_owned()),
            enabled: true,
        });
        let on = OrchestratorConfig::resolve(parsed, &env_of(&[]), &FakeDefaults::default())
            .unwrap()
            .provisioning;
        assert!(on.enabled);
        assert_eq!(on.advertise_url.as_deref(), Some("https://o.example"));
        assert_eq!(on.pod_namespace.as_deref(), Some("sessions"));
        assert_eq!(on.pod_image.as_deref(), Some("registry.example/daemon:1"));
    }

    #[test]
    fn the_charts_environment_switches_provisioning_on_and_the_file_wins() {
        let env = |name: &str| match name {
            PROVISION_POD_NAMESPACE_ENV => Some("sessions".to_owned()),
            PROVISION_ADVERTISE_URL_ENV => Some("https://env.example".to_owned()),
            _ => None,
        };
        let on = ProvisioningSettings::default().with_env(env);
        assert!(on.enabled);
        assert_eq!(on.pod_namespace.as_deref(), Some("sessions"));
        assert_eq!(on.advertise_url.as_deref(), Some("https://env.example"));
        let file = ProvisioningSettings {
            advertise_url: Some("https://file.example".to_owned()),
            ..ProvisioningSettings::default()
        };
        assert_eq!(
            file.with_env(env).advertise_url.as_deref(),
            Some("https://file.example")
        );
        let empty = |_: &str| Some(String::new());
        assert!(!ProvisioningSettings::default().with_env(empty).enabled);
    }

    /// #3074 FR-011: the daemon that the pod backend makes by itself needs an image from somewhere.
    #[test]
    fn the_chart_names_the_pod_backends_image_and_the_file_wins() {
        let image = |image: &'static str| {
            move |name: &str| (name == PROVISION_POD_IMAGE_ENV).then(|| image.to_owned())
        };
        let chart = ProvisioningSettings::default().with_env(image("chart/daemon:2"));
        assert_eq!(chart.pod_image.as_deref(), Some("chart/daemon:2"));
        let empty = ProvisioningSettings::default().with_env(image(""));
        assert_eq!(empty.pod_image, None);
        let file = ProvisioningSettings {
            pod_image: Some("file/daemon:1".to_owned()),
            ..ProvisioningSettings::default()
        };
        let both = file.with_env(image("chart/daemon:2"));
        assert_eq!(both.pod_image.as_deref(), Some("file/daemon:1"));
    }

    #[test]
    fn the_backend_defaults_to_crd_and_the_chart_can_pick_pod() {
        let default = ProvisioningSettings::default();
        assert_eq!(default.backend, Backend::Crd);
        assert_eq!(default.crd_template, "default");
        assert_eq!(default.listener_lease, "micold-listener");
        let env = |name: &str| match name {
            PROVISION_BACKEND_ENV => Some("pod".to_owned()),
            PROVISION_CRD_TEMPLATE_ENV => Some("keep".to_owned()),
            PROVISION_LISTENER_CREDENTIAL_ENV => Some("/run/listener/token".to_owned()),
            _ => None,
        };
        let set = ProvisioningSettings::default().with_env(env);
        assert_eq!(set.backend, Backend::Pod);
        assert_eq!(set.crd_template, "keep");
        assert_eq!(
            set.listener_credential_file,
            Some(std::path::PathBuf::from("/run/listener/token"))
        );
    }

    #[test]
    fn the_chart_sets_the_crd_enrol_and_relink_bounds_and_a_bad_value_keeps_the_default() {
        let defaults = ProvisioningSettings::default();
        assert_eq!(
            (defaults.crd_enrol_secs, defaults.coordinator_relink_secs),
            (120, 180)
        );
        let env = |value: &'static str| {
            move |name: &str| {
                [PROVISION_CRD_ENROL_ENV, COORDINATOR_RELINK_ENV]
                    .contains(&name)
                    .then(|| value.to_owned())
            }
        };
        let set = ProvisioningSettings::default().with_env(env("30"));
        assert_eq!((set.crd_enrol_secs, set.coordinator_relink_secs), (30, 30));
        for bad in ["0", "soon"] {
            let kept = ProvisioningSettings::default().with_env(env(bad));
            assert_eq!(
                (kept.crd_enrol_secs, kept.coordinator_relink_secs),
                (120, 180),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_chart_says_what_an_unlinked_coordinator_is_and_a_bad_value_keeps_the_default() {
        for (value, want) in [
            (None, OnUnlinked::Replace),
            (Some("keep"), OnUnlinked::Keep),
            (Some("replace"), OnUnlinked::Replace),
            (Some("forever"), OnUnlinked::Replace),
        ] {
            let env = |name: &str| {
                (name == COORDINATOR_ON_UNLINKED_ENV)
                    .then_some(value)
                    .flatten()
                    .map(str::to_owned)
            };
            let set = ProvisioningSettings::default().with_env(env);
            assert_eq!(set.coordinator_on_unlinked, want, "{value:?}");
        }
    }

    #[test]
    fn the_link_listener_is_off_unless_the_file_or_the_flag_gives_an_address() {
        assert_eq!(resolve(&[], &[]).unwrap().link_listener, None);
        assert_eq!(
            with_file(&[], Some(listener_file(None)))
                .unwrap()
                .link_listener,
            None
        );
        let file = with_file(&[], Some(listener_file(Some("0.0.0.0:8443"))))
            .unwrap()
            .link_listener
            .unwrap();
        assert_eq!(file.listen, "0.0.0.0:8443".parse().unwrap());
        assert_eq!(file.client_ca_file, PathBuf::from("/s/ca.pem"));
    }

    #[test]
    fn the_link_listen_flag_overrides_the_files_address() {
        let config = with_file(
            &["--link-listen", "127.0.0.1:9443"],
            Some(listener_file(Some("0.0.0.0:8443"))),
        )
        .unwrap();
        assert_eq!(
            config.link_listener.unwrap().listen,
            "127.0.0.1:9443".parse().unwrap()
        );
    }

    #[test]
    fn a_link_listen_address_without_the_files_or_unparsable_is_refused() {
        let error = with_file(&["--link-listen=0.0.0.0:8443"], None).unwrap_err();
        assert!(error.to_string().contains("client_ca_file"), "{error}");
        let error =
            with_file(&["--link-listen", "nowhere"], Some(listener_file(None))).unwrap_err();
        assert!(error.to_string().contains("--link-listen"), "{error}");
    }
}
