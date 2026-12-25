//! The rules that need the filesystem: V14 (secret file modes), V15 (a required file is missing)
//! and V17 (a placed MCP config defining a server `micold`).
//!
//! Separate from [`super::parse`] because the application validates a file before the files it
//! names exist on the daemon's machine; the daemon and `config check --files` run both.

use std::path::Path;

use super::validate::Doc;
use super::{ConfigError, DaemonConfig, Severity};

/// Checks the files `config` names. `text` and `origin` are the file's content and name, for
/// positions.
pub fn check_files(text: &str, origin: &str, config: &DaemonConfig) -> Vec<ConfigError> {
    let Some(doc) = Doc::parse(text, origin) else {
        return Vec::new();
    };
    let sandbox = config.daemon.kind.is_sandbox();
    let mut out = Vec::new();
    let mut push = |rule: &'static str, key: &str, severity: Severity, message: String| {
        out.push(doc.finding(rule, key, severity, message));
    };

    // V15: required non-secret files. A missing secret is reported unavailable, not refused.
    let mut required: Vec<(String, &Path)> = Vec::new();
    if let Some(p) = config
        .auth
        .as_ref()
        .and_then(|a| a.client_token_file.as_ref())
    {
        required.push(("auth.client_token_file".into(), p.path()));
    }
    for (key, path) in auth_sign_in_secrets(config) {
        required.push((key, path));
    }
    if let Some(startup) = &config.startup {
        required.push(("startup.script_file".into(), &startup.script_file));
    }
    for (i, cli) in config.ai.cli.iter().enumerate() {
        if let Some(p) = &cli.settings_file {
            required.push((format!("ai.cli[{i}].settings_file"), p));
        }
        for (j, place) in cli.place.iter().enumerate() {
            required.push((format!("ai.cli[{i}].place[{j}].file"), &place.file));
        }
    }
    for (key, file) in orchestrator_files(config) {
        required.push((format!("orchestrator.{key}"), file));
    }
    for (key, path) in required {
        if !path.is_file() {
            let shown = path.display();
            push(
                "V15",
                &key,
                Severity::Error,
                format!("`{key}`: file {shown} does not exist"),
            );
        }
    }

    database_files(config, &mut push);
    provider_files(config, &mut push);

    // V14: a secret must be owner-only. A pod's secrets are Secret mounts the kubelet makes
    // `root:<fsGroup>` mode 0440 so the daemon's group can read them; only "other" bits count there.
    let wide = if config.daemon.kind == super::Kind::Kubernetes {
        0o007
    } else {
        0o077
    };
    let secrets = secret_entries(config);
    for (key, path) in secrets {
        if let Some(mode) = super::resolved::mode_of(path)
            .flatten()
            .filter(|mode| mode & wide != 0)
        {
            let severity = if sandbox {
                Severity::Error
            } else {
                Severity::Warning
            };
            push(
                "V14",
                &key,
                severity,
                format!(
                    "`{key}`: secret file {} has mode {mode:04o}; it must be owner-only (0600)",
                    path.display()
                ),
            );
        }
    }

    // V17: a placed MCP config must not define the server `micold`.
    for (i, cli) in config.ai.cli.iter().enumerate() {
        for (j, place) in cli.place.iter().enumerate() {
            if crate::platform::mcp::binding::file_names_micold(&place.file) {
                push(
                    "V17",
                    &format!("ai.cli[{i}].place[{j}].file"),
                    Severity::Error,
                    format!(
                        "placed file {} defines a server named \"{}\", which the tool server binds itself",
                        place.file.display(),
                        crate::platform::mcp::jsonrpc::SERVER_NAME
                    ),
                );
            }
        }
    }
    out
}

/// The sign-in secret files of `[auth]` (#1733): the providers' client secrets and the bootstrap
/// code file, with their keys.
fn auth_sign_in_secrets(config: &DaemonConfig) -> Vec<(String, &Path)> {
    let Some(auth) = config.auth.as_ref() else {
        return Vec::new();
    };
    let mut out: Vec<(String, &Path)> = Vec::new();
    for (name, provider) in [
        ("github", &auth.providers.github),
        ("google", &auth.providers.google),
    ] {
        if let Some(provider) = provider {
            out.push((
                format!("auth.providers.{name}.client_secret_file"),
                provider.client_secret_file.path(),
            ));
        }
    }
    if let Some(p) = &auth.bootstrap_code_file {
        out.push(("auth.bootstrap_code_file".into(), p.path()));
    }
    out
}

/// Every secret file `config` names, with the key that names it (`github.tokens[0].token_file`).
/// The daemon watches and hashes exactly these (research D5); V14 checks their modes.
pub fn secret_entries(config: &DaemonConfig) -> Vec<(String, &Path)> {
    let mut secrets: Vec<(String, &Path)> = Vec::new();
    if let Some(p) = config
        .auth
        .as_ref()
        .and_then(|a| a.client_token_file.as_ref())
    {
        secrets.push(("auth.client_token_file".into(), p.path()));
    }
    secrets.extend(auth_sign_in_secrets(config));
    if let Some(p) = &config.git.ssh_key_file {
        secrets.push(("git.ssh_key_file".into(), p.path()));
    }
    if let Some(p) = &config.git.signing_key_file {
        secrets.push(("git.signing_key_file".into(), p.path()));
    }
    for (i, token) in config.github.tokens.iter().enumerate() {
        secrets.push((
            format!("github.tokens[{i}].token_file"),
            token.token_file.path(),
        ));
    }
    for (i, cli) in config.ai.cli.iter().enumerate() {
        for (key, secret) in [
            ("sign_in_file", &cli.sign_in_file),
            ("token_file", &cli.token_file),
            ("api_key_file", &cli.api_key_file),
            ("provider_file", &cli.provider_file),
        ] {
            if let Some(p) = secret {
                secrets.push((format!("ai.cli[{i}].{key}"), p.path()));
            }
        }
    }
    for (name, secret) in &config.session.secret_env {
        secrets.push((format!("session.secret_env.{name}"), secret.path()));
    }
    if let Some(p) = config.startup.as_ref().and_then(|s| s.env_file.as_ref()) {
        secrets.push(("startup.env_file".into(), p.path()));
    }
    if let Some(p) = config.database.as_ref().and_then(|d| d.url_file.as_ref()) {
        secrets.push(("database.url_file".into(), p.path()));
    }
    for (key, file) in orchestrator_files(config) {
        if matches!(key, "key_file" | "enrollment_token_file") {
            secrets.push((format!("orchestrator.{key}"), file));
        }
    }
    secrets
}

/// The files `[orchestrator]` names, by key (#1728).
fn orchestrator_files(config: &DaemonConfig) -> Vec<(&'static str, &Path)> {
    let Some(o) = &config.orchestrator else {
        return Vec::new();
    };
    [
        ("ca_file", &o.ca_file),
        ("cert_file", &o.cert_file),
        ("key_file", &o.key_file),
        ("enrollment_token_file", &o.enrollment_token_file),
    ]
    .into_iter()
    .filter_map(|(key, p)| p.as_ref().map(|p| (key, p.path())))
    .collect()
}

/// P1 (#1952): a Claude `provider_file` is readable and not blank. A message names the key, the
/// path and a state: never the content.
fn provider_files(
    config: &DaemonConfig,
    push: &mut impl FnMut(&'static str, &str, Severity, String),
) {
    for (i, cli) in config.ai.cli.iter().enumerate() {
        let Some(file) = &cli.provider_file else {
            continue;
        };
        let key = format!("ai.cli[{i}].provider_file");
        let path = file.path().display();
        let state = match file.read() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => "missing",
            Err(_) => "unreadable",
            Ok(value) if value.expose().trim().is_empty() => "empty",
            Ok(_) => continue,
        };
        push(
            "P1",
            &key,
            Severity::Error,
            format!("{key}: {path}: {state}"),
        );
    }
}

/// D3 to D5 (#1948): `database.url_file` is readable, not blank and names a PostgreSQL URL;
/// `database.ca_file` exists. A message names the key, the path and a state, or only the scheme:
/// never the URL, its host or its password.
fn database_files(
    config: &DaemonConfig,
    push: &mut impl FnMut(&'static str, &str, Severity, String),
) {
    let Some(d) = &config.database else { return };
    if let Some(url_file) = &d.url_file {
        let path = url_file.path().display();
        let key = "database.url_file";
        let mut fail = |rule, state: &str| {
            push(rule, key, Severity::Error, format!("{key} {path}: {state}"));
        };
        match url_file.read() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => fail("D3", "missing"),
            Err(_) => fail("D3", "unreadable"),
            Ok(value) if value.expose().trim().is_empty() => fail("D3", "empty"),
            Ok(value) => {
                if let Err(why) = check_url_scheme(value.expose().trim()) {
                    fail("D4", &why);
                }
            }
        }
    }
    if let Some(ca) = &d.ca_file {
        if !ca.path().is_file() {
            push(
                "D5",
                "database.ca_file",
                Severity::Error,
                format!("database.ca_file {}: missing", ca.path().display()),
            );
        }
    }
}

/// `postgres` or `postgresql`; on a refusal the text names only the scheme.
fn check_url_scheme(url: &str) -> Result<(), String> {
    let scheme = url.split_once("://").map(|(scheme, _)| scheme).filter(|s| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b))
    });
    match scheme {
        Some(s) if s.eq_ignore_ascii_case("postgres") || s.eq_ignore_ascii_case("postgresql") => {
            Ok(())
        }
        Some(s) => Err(format!("scheme \"{s}\" is not postgres or postgresql")),
        None => Err("has no URL scheme, not postgres or postgresql".to_string()),
    }
}
