//! The daemon reads and writes its own start script (#2061 M6a3b, plan.md *M6a3b design*).
//!
//! The web orchestrator spawns no daemon, so nothing delivers a start script to one: the daemon
//! rewrites the `[startup]` table of the configuration file it started with, every other table, key
//! and comment kept, and keeps an inline script as [`INLINE_SCRIPT`] beside that file. `env_file`
//! names a file of secrets only the machine's owner sets, so a write keeps it as the file has it and
//! a removal is refused while it is set. The file keeps its mode and is written through a symlink;
//! the inline script is owner-only; no directory's mode changes. Nothing here runs the script:
//! `startup` is restart-only.

use std::path::{Path, PathBuf};

use micold_core::daemon_config::{DaemonConfig, OnFailure, RunPolicy, Startup};
use micold_core::protocol::messages::{
    StartupOnFailure, StartupRunPolicy, StartupScriptForm, StartupScriptSource,
};

/// The file an inline script is kept in, beside the configuration file. A name of its own, so a
/// script the owner wrote by hand beside the file is never taken for it (nor removed).
pub const INLINE_SCRIPT: &str = "web-startup.sh";

/// The largest inline script a client may write.
pub const MAX_INLINE_BYTES: usize = 64 * 1024;

/// Why a read or write was refused: `code` is the wire's `detail`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// `not_editable`, `invalid_startup` or `io_failed`.
    pub code: &'static str,
    /// For the person.
    pub message: String,
}

fn invalid(message: impl Into<String>) -> Refusal {
    Refusal {
        code: "invalid_startup",
        message: message.into(),
    }
}

fn io_failed(what: &str, err: &std::io::Error) -> Refusal {
    tracing::warn!(%err, what, "the start script could not be saved");
    Refusal {
        code: "io_failed",
        message: format!("the {what} could not be written"),
    }
}

/// Whether a daemon of this configuration may change its start script: a container or pod
/// daemon's file is built by its provisioning on every start, so an edit inside would be lost.
pub fn editable(config: &DaemonConfig) -> bool {
    !config.daemon.kind.is_sandbox()
}

/// The configuration file at `config_path` by an absolute path: a daemon started with a relative
/// `--config` keeps the path as given.
pub fn config_file(config_path: &Path) -> PathBuf {
    std::path::absolute(config_path).unwrap_or_else(|_| config_path.to_path_buf())
}

/// Where the inline script of the configuration file at `config_path` (absolute) is kept.
pub fn inline_path(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .unwrap_or(Path::new("/"))
        .join(INLINE_SCRIPT)
}

/// The `[startup]` table as a client edits it, the inline script's text read from `inline`.
/// **Blocking** for an inline script.
pub fn form_of(startup: Option<&Startup>, inline: &Path) -> Option<StartupScriptForm> {
    let startup = startup?;
    // An inline script that cannot be read shows as its path, not as empty text.
    let source = match (startup.script_file == inline)
        .then(|| std::fs::read(inline))
        .transpose()
    {
        Ok(Some(bytes)) => {
            StartupScriptSource::Inline(String::from_utf8_lossy(&bytes).into_owned())
        }
        Ok(None) => StartupScriptSource::File(startup.script_file.display().to_string()),
        Err(err) => {
            tracing::warn!(%err, "the inline start script could not be read");
            StartupScriptSource::File(startup.script_file.display().to_string())
        }
    };
    Some(StartupScriptForm {
        source,
        shell: startup.shell.as_ref().map(|s| s.display().to_string()),
        timeout_secs: startup.timeout_secs.and_then(|t| u64::try_from(t).ok()),
        on_failure: match startup.on_failure.unwrap_or_default() {
            OnFailure::Refuse => StartupOnFailure::Refuse,
            OnFailure::Warn => StartupOnFailure::Warn,
        },
        run: match startup.run.unwrap_or_default() {
            RunPolicy::EveryStart => StartupRunPolicy::EveryStart,
            RunPolicy::OncePerContainer => StartupRunPolicy::OncePerContainer,
        },
        export_env: startup.export_env.unwrap_or(true),
    })
}

/// The checks a form must pass before anything is rendered.
fn check_form(form: &StartupScriptForm) -> Result<(), Refusal> {
    match &form.source {
        StartupScriptSource::Inline(text) if text.trim().is_empty() => {
            Err(invalid("the script is empty"))
        }
        StartupScriptSource::Inline(text) if text.len() > MAX_INLINE_BYTES => Err(invalid(
            format!("the script is longer than {} KiB", MAX_INLINE_BYTES / 1024),
        )),
        StartupScriptSource::File(path) if !Path::new(path).is_absolute() => Err(invalid(format!(
            "the script path \"{path}\" is not absolute"
        ))),
        _ => match &form.shell {
            Some(shell) if !Path::new(shell).is_absolute() => Err(invalid(format!(
                "the shell \"{shell}\" is not an absolute path"
            ))),
            _ => Ok(()),
        },
    }
}

/// `text` (the configuration file `origin`) with its `[startup]` table replaced by `form`'s, or
/// removed for `None`; every other key and comment, and `env_file`, kept. The result is checked as
/// the daemon would load it.
pub fn render(
    text: &str,
    origin: &str,
    form: Option<&StartupScriptForm>,
    inline: &Path,
) -> Result<String, Refusal> {
    use toml_edit::{value, DocumentMut, Item, Table};
    if let Some(form) = form {
        check_form(form)?;
    }
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| invalid(e.message().to_owned()))?;
    let env_file = doc
        .get("startup")
        .and_then(|startup| startup.get("env_file"))
        .and_then(Item::as_value)
        .cloned();
    if form.is_none() && env_file.is_some() {
        return Err(invalid(
            "the start script has a secrets file (env_file) set on the daemon's machine: remove it there",
        ));
    }
    doc.remove("startup");
    if let Some(form) = form {
        let mut table = Table::new();
        table["script_file"] = value(match &form.source {
            StartupScriptSource::Inline(_) => inline.display().to_string(),
            StartupScriptSource::File(path) => path.clone(),
        });
        if let Some(shell) = &form.shell {
            table["shell"] = value(shell.as_str());
        }
        if let Some(secs) = form.timeout_secs {
            table["timeout_secs"] = value(i64::try_from(secs).unwrap_or(i64::MAX));
        }
        table["on_failure"] = value(match form.on_failure {
            StartupOnFailure::Refuse => "refuse",
            StartupOnFailure::Warn => "warn",
        });
        table["run"] = value(match form.run {
            StartupRunPolicy::EveryStart => "every_start",
            StartupRunPolicy::OncePerContainer => "once_per_container",
        });
        if let Some(env_file) = env_file {
            table["env_file"] = Item::Value(env_file);
        }
        table["export_env"] = value(form.export_env);
        doc.insert("startup", Item::Table(table));
    }
    let out = doc.to_string();
    micold_core::daemon_config::parse(&out, origin).map_err(|errors| {
        invalid(
            errors
                .first()
                .map(|e| format!("{}: {}", e.key, e.message))
                .unwrap_or_else(|| "the configuration would not load".to_owned()),
        )
    })?;
    Ok(out)
}

/// Write `form` into the configuration file at `config_path` (absolute), which `config` was loaded
/// from, and answer the start script as the written file has it. The inline script goes first, so
/// the file is checked as the daemon loads it (its files included) before it is replaced; a refusal
/// or a failed write puts the inline script back as it was. Moving off an inline script removes it
/// once the file no longer names it. **Blocking.**
pub fn write(
    config_path: &Path,
    config: &DaemonConfig,
    form: Option<&StartupScriptForm>,
) -> Result<Option<StartupScriptForm>, Refusal> {
    if !editable(config) {
        return Err(not_editable());
    }
    let inline = inline_path(config_path);
    let origin = config_path.display().to_string();
    let text =
        std::fs::read_to_string(config_path).map_err(|e| io_failed("configuration file", &e))?;
    let rendered = render(&text, &origin, form, &inline)?;
    // What the file names now, not what was last applied: the watcher may hold an older one.
    let was_inline = micold_core::daemon_config::parse(&text, &origin)
        .ok()
        .and_then(|now| now.startup)
        .or_else(|| config.startup.clone())
        .is_some_and(|s| s.script_file == inline);
    let new_inline = match form.map(|f| &f.source) {
        Some(StartupScriptSource::Inline(text)) => Some(text.as_bytes()),
        _ => None,
    };
    let old_script = new_inline.and_then(|_| std::fs::read(&inline).ok());
    let restore = || match &old_script {
        Some(bytes) => {
            let _ = replace_file(&inline, bytes, Some(OWNER_ONLY));
        }
        None => {
            let _ = std::fs::remove_file(&inline);
        }
    };
    if let Some(bytes) = new_inline {
        replace_file(&inline, bytes, Some(OWNER_ONLY))
            .map_err(|e| io_failed("start script", &e))?;
    }
    let written = match crate::config_load::validate_text(&rendered, &origin) {
        Err(errors) => Err(invalid(
            errors
                .iter()
                .find(|e| e.severity == micold_core::daemon_config::Severity::Error)
                .map(|e| format!("{}: {}", e.key, e.message))
                .unwrap_or_else(|| "the configuration would not load".to_owned()),
        )),
        Ok((written, _)) => {
            // Through a symlink, keeping the file's mode.
            let target = std::fs::canonicalize(config_path).unwrap_or_else(|_| config_path.into());
            replace_file(&target, rendered.as_bytes(), mode_of(&target))
                .map(|()| written)
                .map_err(|e| io_failed("configuration file", &e))
        }
    };
    let written = written.inspect_err(|_| {
        if new_inline.is_some() {
            restore();
        }
    })?;
    if was_inline && new_inline.is_none() {
        if let Err(e) = std::fs::remove_file(&inline) {
            if e.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(err = %e, "the old inline start script could not be removed");
            }
        }
    }
    Ok(form_of(written.startup.as_ref(), &inline))
}

/// The inline script's mode.
const OWNER_ONLY: u32 = 0o600;

/// The permission bits of `path`, `None` where there are none to keep.
fn mode_of(path: &Path) -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .ok()
            .map(|m| m.permissions().mode() & 0o7777)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// Replace `target` whole: a temporary file beside it with `mode` (Unix) before any content, synced,
/// then renamed over it. The directory is left as it is.
fn replace_file(target: &Path, bytes: &[u8], mode: Option<u32>) -> std::io::Result<()> {
    use std::io::Write;
    let dir = target.parent().unwrap_or(Path::new("/"));
    let name = target
        .file_name()
        .ok_or(std::io::ErrorKind::InvalidInput)?
        .to_string_lossy();
    let tmp = dir.join(format!(".{name}.tmp"));
    let _ = std::fs::remove_file(&tmp);
    let result = (|| {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(OWNER_ONLY);
        }
        let mut out = options.open(&tmp)?;
        #[cfg(unix)]
        if let Some(mode) = mode {
            use std::os::unix::fs::PermissionsExt;
            out.set_permissions(std::fs::Permissions::from_mode(mode))?;
        }
        #[cfg(not(unix))]
        let _ = mode;
        out.write_all(bytes)?;
        out.sync_all()?;
        drop(out);
        std::fs::rename(&tmp, target)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// The refusal for a daemon that may not change its start script.
pub fn not_editable() -> Refusal {
    Refusal {
        code: "not_editable",
        message: "this daemon's start script is set where it is provisioned, not here".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str =
        "# my daemon\nschema = 1\n[daemon]\nname = \"t\" # the name\nkind = \"host\"\n";

    fn form(source: StartupScriptSource) -> StartupScriptForm {
        StartupScriptForm {
            source,
            shell: Some("/bin/bash".into()),
            timeout_secs: Some(300),
            on_failure: StartupOnFailure::Warn,
            run: StartupRunPolicy::OncePerContainer,
            export_env: false,
        }
    }

    fn parse(text: &str) -> DaemonConfig {
        micold_core::daemon_config::parse(text, "t").expect("loads")
    }

    #[test]
    fn render_writes_the_table_and_keeps_every_other_line() {
        let inline = Path::new("/cfg/web-startup.sh");
        let out = render(
            BASE,
            "t",
            Some(&form(StartupScriptSource::Inline("echo hi".into()))),
            inline,
        )
        .unwrap();
        assert!(out.starts_with(BASE), "{out}");
        let startup = parse(&out).startup.unwrap();
        assert_eq!(startup.script_file, inline);
        assert_eq!(startup.timeout_secs, Some(300));
        assert_eq!(startup.on_failure, Some(OnFailure::Warn));
        assert_eq!(startup.run, Some(RunPolicy::OncePerContainer));
        assert_eq!(startup.export_env, Some(false));
    }

    #[test]
    fn render_keeps_the_env_file_and_replaces_the_rest() {
        let text = format!(
            "{BASE}[startup]\nscript_file = \"/old.sh\"\nenv_file = \"/secrets/env\"\ntimeout_secs = 9\n"
        );
        let out = render(
            &text,
            "t",
            Some(&StartupScriptForm {
                shell: None,
                timeout_secs: None,
                ..form(StartupScriptSource::File("/srv/new.sh".into()))
            }),
            Path::new("/cfg/web-startup.sh"),
        )
        .unwrap();
        let startup = parse(&out).startup.unwrap();
        assert_eq!(startup.script_file, Path::new("/srv/new.sh"));
        assert_eq!(
            startup.env_file.map(|e| e.path().to_path_buf()),
            Some(PathBuf::from("/secrets/env"))
        );
        assert_eq!(startup.timeout_secs, None);
        assert_eq!(startup.shell, None);
    }

    #[test]
    fn render_none_removes_the_table() {
        let text = format!("{BASE}[startup]\nscript_file = \"/old.sh\"\n");
        let out = render(&text, "t", None, Path::new("/cfg/web-startup.sh")).unwrap();
        assert!(parse(&out).startup.is_none());
        assert!(out.starts_with(BASE));
    }

    #[test]
    fn render_refuses_what_would_not_load_or_makes_no_sense() {
        let inline = Path::new("/cfg/web-startup.sh");
        for bad in [
            form(StartupScriptSource::Inline("  \n".into())),
            form(StartupScriptSource::Inline(
                "x".repeat(MAX_INLINE_BYTES + 1),
            )),
            form(StartupScriptSource::File("rel/s.sh".into())),
            StartupScriptForm {
                shell: Some("bash".into()),
                ..form(StartupScriptSource::File("/s.sh".into()))
            },
            StartupScriptForm {
                timeout_secs: Some(3601),
                ..form(StartupScriptSource::File("/s.sh".into()))
            },
        ] {
            let refusal = render(BASE, "t", Some(&bad), inline).unwrap_err();
            assert_eq!(refusal.code, "invalid_startup", "{bad:?}");
        }
    }

    #[test]
    fn write_keeps_an_inline_script_beside_the_file_and_reads_it_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.toml");
        std::fs::write(&path, BASE).unwrap();
        let script = form(StartupScriptSource::Inline("echo hi\n".into()));
        write(&path, &parse(BASE), Some(&script)).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let config = parse(&text);
        let inline = inline_path(&path);
        assert_eq!(std::fs::read_to_string(&inline).unwrap(), "echo hi\n");
        assert_eq!(form_of(config.startup.as_ref(), &inline), Some(script));

        let elsewhere = dir.path().join("mine.sh");
        std::fs::write(&elsewhere, "true").unwrap();
        let by_path = form(StartupScriptSource::File(elsewhere.display().to_string()));
        write(&path, &config, Some(&by_path)).unwrap();
        assert!(!inline.exists(), "moving off an inline script removes it");
        let config = parse(&std::fs::read_to_string(&path).unwrap());
        assert_eq!(form_of(config.startup.as_ref(), &inline), Some(by_path));
    }

    #[test]
    fn a_removal_is_refused_while_the_owner_set_a_secrets_file() {
        let text = format!("{BASE}[startup]\nscript_file = \"/old.sh\"\nenv_file = \"/e\"\n");
        let refusal = render(&text, "t", None, Path::new("/cfg/web-startup.sh")).unwrap_err();
        assert_eq!(refusal.code, "invalid_startup");
    }

    #[test]
    fn a_relative_configuration_path_is_made_absolute() {
        let file = config_file(Path::new("daemon.toml"));
        assert!(file.is_absolute(), "{}", file.display());
        assert!(inline_path(&file).is_absolute());
    }

    #[test]
    fn a_refused_write_puts_the_old_inline_script_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.toml");
        let token = dir.path().join("token");
        std::fs::write(&token, "t").unwrap();
        let base = format!("{BASE}[auth]\nclient_token_file = '{}'\n", token.display());
        std::fs::write(&path, &base).unwrap();
        let first = form(StartupScriptSource::Inline("echo one\n".into()));
        write(&path, &parse(&base), Some(&first)).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        // A file the daemon needs went missing: the daemon would not load the new file.
        std::fs::remove_file(&token).unwrap();
        let second = form(StartupScriptSource::Inline("echo two\n".into()));
        let refusal = write(&path, &parse(&text), Some(&second)).unwrap_err();
        assert_eq!(refusal.code, "invalid_startup", "{refusal:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        assert_eq!(
            std::fs::read_to_string(inline_path(&path)).unwrap(),
            "echo one\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_file_keeps_its_mode_and_symlink_and_the_directory_its_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        let real = dir.path().join("real.toml");
        std::fs::write(&real, BASE).unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o640)).unwrap();
        let link = dir.path().join("daemon.toml");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let script = form(StartupScriptSource::Inline("echo hi\n".into()));
        write(&link, &parse(BASE), Some(&script)).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert!(std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(std::fs::read_to_string(&real)
            .unwrap()
            .contains("[startup]"));
        assert_eq!(mode(&real), 0o640);
        assert_eq!(mode(dir.path()), 0o755);
        assert_eq!(mode(&inline_path(&link)), 0o600);
    }

    #[test]
    fn write_refuses_a_missing_script_file_and_a_sandbox_daemon() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.toml");
        std::fs::write(&path, BASE).unwrap();
        let missing = form(StartupScriptSource::File("/nonexistent/s.sh".into()));
        let refusal = write(&path, &parse(BASE), Some(&missing)).unwrap_err();
        assert_eq!(refusal.code, "invalid_startup");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            BASE,
            "nothing written"
        );

        let container = BASE.replace("\"host\"", "\"container\"");
        let config = parse(&container);
        assert!(!editable(&config));
        let refusal = write(&path, &config, None).unwrap_err();
        assert_eq!(refusal.code, "not_editable");
    }
}
