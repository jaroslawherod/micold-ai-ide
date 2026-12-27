//! `micold-daemon orchestrator config check` (#1733 M4, FR-019, US7): validates the `[auth]` table
//! and the bind rule of an orchestrator configuration and reports every problem as `key: reason`.
//! A reason never carries a secret (it names a file, never what is in it). The orchestrator runs
//! the same validator when it starts, so a deployment fails with the same words (SC-008).

use std::ffi::OsString;
use std::io;
use std::net::SocketAddr;
use std::path::Path;

use micold_core::access::token::KeySet;
use micold_core::platform::daemon_config::{Auth, AuthProvider, Severity};

use crate::platform::config::{self, AuthSettings};

/// The providers this build knows.
const PROVIDERS: [&str; 2] = ["github", "google"];

/// One problem: the configuration key and why it is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The key, like `auth.providers.github.client_secret_file`.
    pub key: String,
    /// What is wrong.
    pub reason: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.key, self.reason)
    }
}

fn problem(problems: &mut Vec<Problem>, key: impl Into<String>, reason: impl Into<String>) {
    let (key, reason) = (key.into(), reason.into());
    if !problems.iter().any(|p| p.key == key && p.reason == reason) {
        problems.push(Problem { key, reason });
    }
}

/// Whether `host` is a loopback host name or address.
fn loopback_host(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// `(scheme, host)` of an absolute URL, or why it is not one.
fn split_url(text: &str) -> Result<(&str, &str), &'static str> {
    let Some((scheme, rest)) = text.split_once("://") else {
        return Err("is not an absolute URL (scheme://host/...)");
    };
    if text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("has whitespace or a control character");
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let authority = authority.rsplit('@').next().unwrap_or_default();
    let host = match authority.strip_prefix('[') {
        Some(inner) => inner.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    };
    if host.is_empty() {
        return Err("names no host");
    }
    Ok((scheme, host))
}

/// A URL a browser returns to or a provider endpoint: http or https, and https unless the host is
/// loopback.
fn check_url(problems: &mut Vec<Problem>, key: &str, text: &str, https_unless_loopback: bool) {
    match split_url(text) {
        Err(why) => problem(problems, key, format!("{text:?} {why}")),
        Ok((scheme, host)) => {
            if !matches!(scheme, "http" | "https") {
                problem(
                    problems,
                    key,
                    format!("{text:?} has scheme {scheme:?}; only http and https are allowed"),
                );
            } else if https_unless_loopback && scheme == "http" && !loopback_host(host) {
                problem(
                    problems,
                    key,
                    format!("{text:?} is http; use https unless the host is loopback"),
                );
            }
        }
    }
}

/// A secret file: exists, is a file, can be read and is not empty. Never reports its content.
fn check_secret_file(problems: &mut Vec<Problem>, key: &str, path: &Path) {
    match std::fs::metadata(path) {
        Err(e) => problem(
            problems,
            key,
            format!("{} cannot be read: {}", path.display(), e.kind()),
        ),
        Ok(meta) if !meta.is_file() => {
            problem(problems, key, format!("{} is not a file", path.display()));
        }
        Ok(_) => match std::fs::read(path) {
            Err(e) => problem(
                problems,
                key,
                format!("{} cannot be read: {}", path.display(), e.kind()),
            ),
            Ok(bytes) if bytes.iter().all(u8::is_ascii_whitespace) => {
                problem(problems, key, format!("{} is empty", path.display()));
            }
            Ok(_) => {}
        },
    }
}

fn check_provider(problems: &mut Vec<Problem>, id: &str, provider: &AuthProvider) {
    let key = |field: &str| format!("auth.providers.{id}.{field}");
    if provider.client_id.trim().is_empty() {
        problem(problems, key("client_id"), "is empty");
    }
    check_secret_file(
        problems,
        &key("client_secret_file"),
        provider.client_secret_file.path(),
    );
    for (field, value) in [
        ("authorize_url", &provider.authorize_url),
        ("token_url", &provider.token_url),
        ("api_url", &provider.api_url),
        ("discovery_url", &provider.discovery_url),
    ] {
        if let Some(text) = value {
            check_url(problems, &key(field), text, false);
        }
    }
}

/// Every problem of `auth` (the `[auth]` table) with the client API bound to `api_addr`.
pub fn check(auth: Option<&Auth>, api_addr: Option<SocketAddr>) -> Vec<Problem> {
    let mut problems = Vec::new();
    if let Err(e) = AuthSettings::from_file(auth) {
        // `auth.some.key ...` or `auth.some.key: ...`: the key leads the message.
        let text = e.to_string();
        let (key, reason) = text
            .split_once(": ")
            .or_else(|| text.split_once(' '))
            .unwrap_or(("auth", text.as_str()));
        problem(&mut problems, key, reason);
    }
    let configured = auth.map_or(0, |a| {
        usize::from(a.providers.github.is_some()) + usize::from(a.providers.google.is_some())
    });
    if let Some(auth) = auth {
        for (id, provider) in [
            ("github", &auth.providers.github),
            ("google", &auth.providers.google),
        ] {
            if let Some(provider) = provider {
                check_provider(&mut problems, id, provider);
            }
        }
        for uri in &auth.redirect_uris {
            check_url(&mut problems, "auth.redirect_uris", uri, true);
        }
        if configured > 0 && auth.redirect_uris.is_empty() {
            problem(
                &mut problems,
                "auth.redirect_uris",
                "a sign-in provider is configured, so at least one redirect URI must be listed",
            );
        }
        if let Some(callback) = &auth.callback_url {
            check_url(&mut problems, "auth.callback_url", callback, true);
        }
        if let Some(file) = &auth.signing_key_file {
            match std::fs::read_to_string(file.path()) {
                Err(e) => problem(
                    &mut problems,
                    "auth.signing_key_file",
                    format!("{} cannot be read: {}", file.path().display(), e.kind()),
                ),
                Ok(text) => {
                    if KeySet::from_pem(&text).is_err() {
                        problem(
                            &mut problems,
                            "auth.signing_key_file",
                            format!(
                                "{} holds no Ed25519 private key in PKCS#8 PEM",
                                file.path().display()
                            ),
                        );
                    }
                }
            }
        }
        if let Some(file) = &auth.bootstrap_code_file {
            check_secret_file(&mut problems, "auth.bootstrap_code_file", file.path());
        }
    }
    if let Some(addr) = api_addr.filter(|addr| !addr.ip().is_loopback()) {
        if configured == 0 {
            problem(
                &mut problems,
                "auth.providers",
                format!(
                    "the client API address {addr} is not loopback, so a sign-in provider must be configured; none is (FR-016)"
                ),
            );
        }
    }
    problems
}

/// Every problem of the configuration file text `text` (named `origin`): unknown provider ids,
/// whatever the daemon configuration schema refuses, then [`check`].
pub fn check_text(text: &str, origin: &str, api_addr: Option<SocketAddr>) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut document = match text.parse::<toml_edit::DocumentMut>() {
        Ok(document) => document,
        Err(e) => {
            problem(&mut problems, "config", format!("{origin}: {e}"));
            return problems;
        }
    };
    let mut unknown = Vec::new();
    if let Some(providers) = document
        .get_mut("auth")
        .and_then(|auth| auth.get_mut("providers"))
        .and_then(toml_edit::Item::as_table_like_mut)
    {
        unknown = providers
            .iter()
            .map(|(id, _)| id.to_owned())
            .filter(|id| !PROVIDERS.contains(&id.as_str()))
            .collect();
        for id in &unknown {
            providers.remove(id);
        }
    }
    for id in &unknown {
        problem(
            &mut problems,
            format!("auth.providers.{id}"),
            "is not a sign-in provider (expected github or google)",
        );
    }
    let (config, findings) =
        micold_core::platform::daemon_config::diagnose(&document.to_string(), origin);
    for finding in findings.iter().filter(|f| f.severity == Severity::Error) {
        let key = if finding.key.is_empty() {
            "config"
        } else {
            finding.key.as_str()
        };
        problem(&mut problems, key, finding.message.clone());
    }
    let auth = config.as_ref().and_then(|c| c.auth.as_ref());
    for found in check(auth, api_addr) {
        problem(&mut problems, found.key, found.reason);
    }
    problems
}

/// `orchestrator config check [--config FILE] [--api-addr ADDR]`: `args` follow `config`. Prints
/// `ok` and returns when the file is sound; else an error holding one `key: reason` line per
/// problem (the process then exits non-zero).
pub fn main(args: &[OsString]) -> io::Result<()> {
    let mut rest = args.iter();
    if rest.next().is_none_or(|arg| arg != "check") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: micold-daemon orchestrator config check [--config FILE] [--api-addr ADDR]",
        ));
    }
    let parsed = config::OrchestratorArgs::parse(&args[1..])?;
    let env_data_dir = std::env::var_os(config::DATA_DIR_ENV).filter(|v| !v.is_empty());
    let default = crate::platform::runtime::implicit_config(
        parsed.data_dir.as_deref().map(Path::as_os_str),
        env_data_dir.as_deref(),
        micold_core::platform::paths::data_dir(),
    );
    let path = parsed
        .config
        .clone()
        .or_else(|| default.filter(|path| path.is_file()));
    let api_addr = match parsed
        .api_addr
        .clone()
        .or_else(|| std::env::var_os(config::API_ADDR_ENV).filter(|v| !v.is_empty()))
    {
        Some(value) => Some(
            value
                .to_str()
                .and_then(|text| text.parse::<SocketAddr>().ok())
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "--api-addr is not an address like 127.0.0.1:8730",
                    )
                })?,
        ),
        None => None,
    };
    let problems = match &path {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|e| {
                io::Error::new(
                    e.kind(),
                    format!("config: {} cannot be read: {}", path.display(), e.kind()),
                )
            })?;
            check_text(&text, &path.display().to_string(), api_addr)
        }
        None => check(None, api_addr),
    };
    if problems.is_empty() {
        println!("ok");
        return Ok(());
    }
    let lines: Vec<String> = problems.iter().map(ToString::to_string).collect();
    Err(io::Error::new(io::ErrorKind::InvalidData, lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(problems: &[Problem]) -> Vec<&str> {
        problems.iter().map(|p| p.key.as_str()).collect()
    }

    #[test]
    fn a_sound_configuration_has_no_problem() {
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("secret");
        std::fs::write(&secret, "s3cr3t-value\n").unwrap();
        let text = format!(
            "schema = 1\n[daemon]\nname = \"o\"\nkind = \"kubernetes\"\n[auth]\ncallback_url = \"https://o.example/auth/callback\"\nredirect_uris = [\"https://c.example/sign-in\", \"http://127.0.0.1:8081/sign-in\"]\n[auth.providers.github]\nclient_id = \"id\"\nclient_secret_file = \"{}\"\n",
            secret.display()
        );
        let found = check_text(&text, "daemon.toml", Some("0.0.0.0:8730".parse().unwrap()));
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn every_seeded_fault_is_reported_with_its_key_and_no_secret() {
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("secret");
        std::fs::write(&secret, "TOP-SECRET-VALUE").unwrap();
        let empty = dir.path().join("empty");
        std::fs::write(&empty, "\n").unwrap();
        let bad_key = dir.path().join("key.pem");
        std::fs::write(&bad_key, "TOP-SECRET-KEY-TEXT").unwrap();
        let text = format!(
            r#"schema = 1
[daemon]
name = "o"
kind = "kubernetes"
[auth]
callback_url = "ftp://o.example/cb"
redirect_uris = ["/relative", "http://c.example/sign-in", "javascript://x/y"]
signing_key_file = "{key}"
bootstrap_code_file = "{missing}"
[auth.providers.github]
client_id = ""
client_secret_file = "{missing}"
token_url = "not a url"
[auth.providers.google]
client_id = "g"
client_secret_file = "{empty}"
[auth.providers.gitlab]
client_id = "x"
client_secret_file = "{secret}"
"#,
            key = bad_key.display(),
            missing = dir.path().join("nope").display(),
            empty = empty.display(),
            secret = secret.display(),
        );
        let found = check_text(&text, "daemon.toml", None);
        let keys = keys(&found);
        for expected in [
            "auth.providers.gitlab",
            "auth.providers.github.client_id",
            "auth.providers.github.client_secret_file",
            "auth.providers.github.token_url",
            "auth.providers.google.client_secret_file",
            "auth.redirect_uris",
            "auth.callback_url",
            "auth.signing_key_file",
            "auth.bootstrap_code_file",
        ] {
            assert!(
                keys.contains(&expected),
                "{expected} missing from {found:?}"
            );
        }
        let shown: String = found.iter().map(|p| format!("{p}\n")).collect();
        for secret in ["TOP-SECRET-VALUE", "TOP-SECRET-KEY-TEXT"] {
            assert!(!shown.contains(secret), "{shown}");
        }
    }

    #[test]
    fn a_non_loopback_bind_needs_a_provider_and_loopback_does_not() {
        let open: SocketAddr = "0.0.0.0:8730".parse().unwrap();
        let loopback: SocketAddr = "127.0.0.1:8730".parse().unwrap();
        assert_eq!(keys(&check(None, Some(open))), ["auth.providers"]);
        assert!(check(None, Some(loopback)).is_empty());
        assert!(check(None, None).is_empty());
    }

    #[test]
    fn a_redirect_uri_must_be_absolute_with_an_allowed_scheme_and_https_off_loopback() {
        for (uri, ok) in [
            ("https://c.example/a", true),
            ("http://localhost:3000/a", true),
            ("http://[::1]:3000/a", true),
            ("http://127.0.0.1/a", true),
            ("http://c.example/a", false),
            ("c.example/a", false),
            ("ftp://c.example/a", false),
            ("https:///a", false),
        ] {
            let mut problems = Vec::new();
            check_url(&mut problems, "auth.redirect_uris", uri, true);
            assert_eq!(problems.is_empty(), ok, "{uri}");
        }
    }

    /// The `orchestrator.auth.config` block of a chart values file, unindented, if it has one.
    fn auth_config_block(values: &str) -> Option<String> {
        let mut lines = values.lines();
        let head = lines.find(|line| line.trim_end().ends_with("config: |"))?;
        let outer = head.len() - head.trim_start().len();
        let body: Vec<&str> = lines
            .take_while(|line| {
                line.trim().is_empty() || line.len() - line.trim_start().len() > outer
            })
            .collect();
        let indent = body
            .iter()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.len() - line.trim_start().len())
            .min()?;
        Some(
            body.iter()
                .map(|line| format!("{}\n", line.get(indent..).unwrap_or("")))
                .collect(),
        )
    }

    /// #2486: the kind jobs deploy these values, and an `[auth]` table the orchestrator refuses
    /// crash-loops its pod. Only the secret files (mounted in the cluster) are absent here.
    #[test]
    fn every_deployed_auth_config_passes_the_check() {
        let deploy = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy");
        let mut checked = 0;
        // The values clusters are installed with, a directory per environment, and the chart's own test values.
        let dirs = std::fs::read_dir(deploy.join("environments"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .chain([deploy.join("helm/micold/ci")]);
        for entry in dirs.flat_map(|dir| std::fs::read_dir(dir).unwrap()) {
            let path = entry.unwrap().path();
            let Some(block) = auth_config_block(&std::fs::read_to_string(&path).unwrap()) else {
                continue;
            };
            checked += 1;
            let text = format!(
                "schema = 1\n[daemon]\nname = \"o\"\nkind = \"kubernetes\"\n[auth]\n{block}"
            );
            let found: Vec<Problem> = check_text(&text, &path.display().to_string(), None)
                .into_iter()
                .filter(|p| !p.key.ends_with("_file"))
                .collect();
            assert!(found.is_empty(), "{}: {found:?}", path.display());
        }
        assert!(
            checked > 0,
            "no auth config found under {}",
            deploy.display()
        );
    }
}
