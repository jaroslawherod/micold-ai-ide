//! Finding, reading and validating the daemon's configuration file at start (#1524, contract R8,
//! research D3).
//!
//! `micold-daemon [--config <path>] [--kind kubernetes]`. `--config` wins. Otherwise the pod's
//! mounted file `/run/micold/config/daemon.toml`, else `<data_dir>/daemon.toml`. A daemon without a
//! file has no runtime and does not start: Kubernetes is the only one (#2492, FR-003). Everything
//! here is pure over its inputs, which the binary supplies from the process.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

use micold_core::platform::daemon_config::{self, ConfigError, DaemonConfig, Kind, Severity};
use micold_core::platform::protocol::hashing::sha256;

use crate::platform::settings::DaemonSettings;

/// The variable a session's environment carries so a daemon started from inside it knows (R8).
pub const NESTED_ENV: &str = "MICOLD_DAEMON_CONFIG";

/// Where the file is looked for without `--config`.
#[derive(Debug, Clone)]
pub struct DefaultLocations {
    /// `/run/micold/config/daemon.toml`, where a pod mounts it. Wins.
    pub mounted: PathBuf,
    /// `<data_dir>/daemon.toml`; `None` when no data directory can be determined.
    pub data_dir: Option<PathBuf>,
}

impl DefaultLocations {
    /// The locations on this machine, with the data directory as `settings` would resolve it.
    pub fn system(data_dir: Option<PathBuf>) -> Self {
        Self {
            mounted: PathBuf::from("/run/micold/config/daemon.toml"),
            data_dir: data_dir.map(|dir| dir.join("daemon.toml")),
        }
    }

    /// The first location that holds a file.
    fn found(&self) -> Option<&Path> {
        [Some(self.mounted.as_path()), self.data_dir.as_deref()]
            .into_iter()
            .flatten()
            .find(|path| path.is_file())
    }
}

/// The command line after the program name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartupArgs {
    /// `--config <path>`.
    pub config: Option<PathBuf>,
    /// `--kind <kind>`.
    pub kind: Option<Kind>,
}

/// Parses `[--config <path>] [--kind <kind>]`.
pub fn parse_args(args: &[OsString]) -> Result<StartupArgs, String> {
    let mut out = StartupArgs::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.to_str() {
            Some("--config") => {
                let value = rest.next().ok_or("--config needs a path")?;
                out.config = Some(PathBuf::from(value));
            }
            Some("--kind") => {
                let value = rest.next().and_then(|v| v.to_str());
                out.kind = Some(value.ok_or("--kind needs a value")?.parse::<Kind>()?);
            }
            _ => {
                return Err(format!(
                    "unexpected argument {arg:?} (usage: micold-daemon [--config <path>] \
                     [--kind kubernetes])"
                ))
            }
        }
    }
    Ok(out)
}

/// Why the daemon could not start from its configuration.
#[derive(Debug)]
pub enum LoadError {
    /// The daemon was started from inside a session and was not told which file to read.
    Nested,
    /// No file at a default location, so no runtime is named.
    NoRuntime,
    /// The file `--config` names does not exist.
    Missing { path: PathBuf },
    /// The file exists and cannot be read.
    Unreadable {
        path: PathBuf,
        error: std::io::Error,
    },
    /// The file breaks a rule; one finding per line, each `file:line:column: message`.
    Invalid(Vec<ConfigError>),
}

impl LoadError {
    /// Whether the refusal is the runtime (contracts/daemon-startup.md): the daemon then exits 2.
    pub fn unsupported_runtime(&self) -> bool {
        match self {
            Self::NoRuntime => true,
            Self::Invalid(findings) => findings
                .iter()
                .any(|f| f.rule == daemon_config::RUNTIME_RULE),
            _ => false,
        }
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Nested => write!(
                f,
                "{NESTED_ENV} is set, so this daemon was started from inside a session; it will \
                 not read the default configuration location. Start it with --config <path>"
            ),
            LoadError::NoRuntime => write!(f, "{}", daemon_config::unsupported_runtime(None)),
            LoadError::Missing { path } => {
                write!(
                    f,
                    "the configuration file {} does not exist",
                    path.display()
                )
            }
            LoadError::Unreadable { path, error } => {
                write!(
                    f,
                    "cannot read the configuration file {}: {error}",
                    path.display()
                )
            }
            LoadError::Invalid(findings) => {
                let lines: Vec<String> = findings
                    .iter()
                    .filter(|f| f.severity == Severity::Error)
                    .map(ToString::to_string)
                    .collect();
                write!(f, "{}", lines.join("\n"))
            }
        }
    }
}

impl std::error::Error for LoadError {}

/// A configuration file read, validated and ready to serve.
#[derive(Debug, Clone)]
pub struct LoadedFile {
    pub path: PathBuf,
    pub config: DaemonConfig,
    /// Content hash of the file and every secret it names, as [`fingerprint`] computes it.
    pub hash: String,
    /// Findings of severity warning, for the log.
    pub warnings: Vec<ConfigError>,
}

/// The outcome of start-up loading.
#[derive(Debug, Clone)]
pub struct Startup {
    pub file: LoadedFile,
    pub settings: DaemonSettings,
}

/// Parses and validates `text` (the content of `origin`): the same rules as `config check
/// --files`, so a file the application delivered after its own check is not refused here for a
/// rule the application did not know. Returns the configuration and its warnings, or every error.
pub fn validate_text(
    text: &str,
    origin: &str,
) -> Result<(DaemonConfig, Vec<ConfigError>), Vec<ConfigError>> {
    let (config, mut findings) = daemon_config::diagnose(text, origin);
    let Some(config) = config else {
        return Err(findings);
    };
    findings.extend(daemon_config::check_files(text, origin, &config));
    if findings.iter().any(|f| f.severity == Severity::Error) {
        return Err(findings);
    }
    Ok((config, findings))
}

/// Hex SHA-256 over the file's bytes and, for each secret it names, whether it is there and what
/// it holds. Length-prefixed, so no two different inputs collide by concatenation.
pub fn fingerprint(config_bytes: &[u8], secrets: &[&Path]) -> String {
    let mut input = Vec::with_capacity(config_bytes.len() + 16);
    input.extend_from_slice(&(config_bytes.len() as u64).to_be_bytes());
    input.extend_from_slice(config_bytes);
    for path in secrets {
        let (tag, bytes) = match std::fs::read(path) {
            Ok(bytes) => (1u8, bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (0, Vec::new()),
            Err(_) => (2, Vec::new()),
        };
        input.push(tag);
        input.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
        input.extend_from_slice(&bytes);
    }
    sha256(&input).iter().map(|b| format!("{b:02x}")).collect()
}

/// The file beside the daemon's own that the listener writes for a worker's pod (#2996).
const WORKER_FILE: &str = "worker.toml";

/// Whether the worker's file beside the configuration file `config` says that a daemon which starts
/// again in its pod holds its resume. Keys of a later release are passed over: only `daemon.toml`
/// refuses those.
#[must_use]
pub fn hold_resume(config: &Path) -> bool {
    let path = config.with_file_name(WORKER_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(path = %path.display(), %error, "the worker's file was not read");
            }
            return false;
        }
    };
    match text.parse::<toml_edit::DocumentMut>() {
        Ok(file) => file.get("hold_resume").and_then(toml_edit::Item::as_bool) == Some(true),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "the worker's file cannot be understood");
            false
        }
    }
}

/// Reads and validates the file at `path`.
pub fn load_file(path: &Path) -> Result<LoadedFile, LoadError> {
    let bytes = std::fs::read(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            LoadError::Missing {
                path: path.to_path_buf(),
            }
        } else {
            LoadError::Unreadable {
                path: path.to_path_buf(),
                error,
            }
        }
    })?;
    let text = String::from_utf8(bytes.clone()).map_err(|_| LoadError::Unreadable {
        path: path.to_path_buf(),
        error: std::io::Error::new(std::io::ErrorKind::InvalidData, "the file is not UTF-8"),
    })?;
    let origin = path.display().to_string();
    let (config, findings) = validate_text(&text, &origin).map_err(LoadError::Invalid)?;
    let secrets: Vec<&Path> = daemon_config::secret_entries(&config)
        .into_iter()
        .map(|(_, p)| p)
        .collect();
    Ok(LoadedFile {
        path: path.to_path_buf(),
        hash: fingerprint(&bytes, &secrets),
        warnings: findings,
        config,
    })
}

/// Decides which file to read, reads it, and builds the settings.
pub fn load_startup(
    args: &StartupArgs,
    env: &dyn Fn(&str) -> Option<OsString>,
    defaults: &DefaultLocations,
) -> Result<Startup, LoadError> {
    let nested = env(NESTED_ENV).is_some_and(|v| !v.is_empty());
    let file = match &args.config {
        Some(path) => load_file(path)?,
        None if nested => return Err(LoadError::Nested),
        None => load_file(defaults.found().ok_or(LoadError::NoRuntime)?)?,
    };
    let mut settings = DaemonSettings::resolve(Some(&file.config), env);
    settings.config_path =
        Some(std::path::absolute(&file.path).unwrap_or_else(|_| file.path.clone()));
    Ok(Startup { file, settings })
}
