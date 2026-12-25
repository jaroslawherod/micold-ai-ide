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

use micold_core::platform::daemon_config::{DaemonConfig, OnFailure, RunPolicy, Startup};
use micold_core::platform::protocol::messages::{
    StartupOnFailure, StartupRunPolicy, StartupScriptForm, StartupScriptSource,
};

/// The file an inline script is kept in, beside the configuration file. A name of its own, so a
/// script the owner wrote by hand beside the file is never taken for it (nor removed).
pub const INLINE_SCRIPT: &str = "web-startup.sh";

/// What a daemon that answers `StartupScriptGet` and `StartupScriptSet` announces on its link: an
/// orchestrator sends them to no other daemon (a daemon of protocol 97-100 still links).
pub const CAPABILITY: &str = "startup-edit/1";

/// The largest inline script a client may write.
pub const MAX_INLINE_BYTES: usize = 64 * 1024;

/// Why a read or write was refused: `code` is the wire's `detail`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// `not_editable`, `invalid_startup`, `env_file_set`, `config_invalid` or `io_failed`.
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

/// Whether a daemon of this configuration may change its start script: never for a pod's,
/// whose file its provisioning builds on every start, so an edit inside would be lost.
pub fn editable(config: &DaemonConfig) -> bool {
    match config.daemon.kind {
        micold_core::platform::daemon_config::Kind::Kubernetes => false,
    }
}

/// The configuration file at `config_path` by an absolute path: a daemon started with a relative
/// `--config` keeps the path as given.
/// `..` and a symlinked directory are resolved, so the inline file has one spelling; the file's own
/// name is kept (a symlinked file is written through at [`write`]).
pub fn config_file(config_path: &Path) -> PathBuf {
    let absolute = std::path::absolute(config_path).unwrap_or_else(|_| config_path.to_path_buf());
    match (
        absolute.parent().map(std::fs::canonicalize),
        absolute.file_name(),
    ) {
        (Some(Ok(dir)), Some(name)) => dir.join(name),
        _ => absolute,
    }
}

/// Whether `a` and `b` name one file (one of them may be spelled through a symlink or `..`).
fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(a), Ok(b)) if a == b
        )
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
    let source = match same_file(&startup.script_file, inline)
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
    // The file itself does not parse: nothing in the form is at fault.
    let mut doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| Refusal {
        code: "config_invalid",
        message: e.message().to_owned(),
    })?;
    let env_file = doc
        .get("startup")
        .and_then(|startup| startup.get("env_file"))
        .and_then(Item::as_value)
        .cloned();
    if form.is_none() && env_file.is_some() {
        return Err(Refusal {
            code: "env_file_set",
            message: "the start script has a secrets file (env_file) set on the daemon's machine: \
                      remove it there"
                .to_owned(),
        });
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
    micold_core::platform::daemon_config::parse(&out, origin)
        .map_err(|errors| refused_load(&errors))?;
    Ok(out)
}

/// The `[startup]` table the file at `config_path` names now, or the applied one when the file does
/// not load: the watcher may hold a newer file back (a secret it names is missing).
fn on_disk(config_path: &Path, applied: &DaemonConfig) -> Option<Startup> {
    std::fs::read_to_string(config_path)
        .ok()
        .and_then(|text| {
            micold_core::platform::daemon_config::parse(&text, &config_path.display().to_string())
                .ok()
        })
        .map_or_else(|| applied.startup.clone(), |now| now.startup)
}

/// Whether the daemon may change its start script, and the script as the file at `config_path`
/// (absolute) names it. **Blocking.**
pub fn read(config_path: &Path, applied: &DaemonConfig) -> (bool, Option<StartupScriptForm>) {
    let inline = inline_path(config_path);
    (
        editable(applied),
        form_of(on_disk(config_path, applied).as_ref(), &inline),
    )
}

/// An old inline script, kept to put back: its bytes and what the file was.
type Kept = Option<(Vec<u8>, Option<std::fs::Metadata>)>;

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
    // What the file names now, not what was last applied; the applied one only if it does not load.
    let was_inline = match micold_core::platform::daemon_config::parse(&text, &origin) {
        Ok(now) => now.startup,
        Err(_) => config.startup.clone(),
    }
    .is_some_and(|s| same_file(&s.script_file, &inline));
    let new_inline = match form.map(|f| &f.source) {
        Some(StartupScriptSource::Inline(text)) => Some(text.as_bytes()),
        _ => None,
    };
    let kept: Kept = match new_inline.map(|_| std::fs::read(&inline)) {
        None => None,
        Some(Ok(bytes)) => Some((bytes, std::fs::metadata(&inline).ok())),
        Some(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => None,
        Some(Err(e)) => return Err(io_failed("start script", &e)),
    };
    if let Some(bytes) = new_inline {
        replace_file(&inline, bytes, None).map_err(|e| io_failed("start script", &e))?;
    }
    let written = match crate::platform::config_load::validate_text(&rendered, &origin) {
        Err(errors) => Err(refused_load(&errors)),
        Ok((written, _)) => {
            // Through a symlink, keeping the file's mode and owner.
            let target = std::fs::canonicalize(config_path).unwrap_or_else(|_| config_path.into());
            let like = std::fs::metadata(&target).ok();
            replace_file(&target, rendered.as_bytes(), like.as_ref())
                .map(|()| written)
                .map_err(|e| io_failed("configuration file", &e))
        }
    };
    let written = written.inspect_err(|_| {
        if new_inline.is_some() {
            put_back(&inline, &kept);
        }
    })?;
    let names_inline = written
        .startup
        .as_ref()
        .is_some_and(|s| same_file(&s.script_file, &inline));
    if was_inline && !names_inline {
        if let Err(e) = std::fs::remove_file(&inline) {
            if e.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(err = %e, "the old inline start script could not be removed");
            }
        }
    }
    Ok(form_of(written.startup.as_ref(), &inline))
}

/// The refusal for a file the daemon would not load: `invalid_startup` when any error is about a
/// `startup` key (what the form set), else `config_invalid` (the start script is not what is wrong).
fn refused_load(errors: &[micold_core::platform::daemon_config::ConfigError]) -> Refusal {
    let is_error = |e: &&micold_core::platform::daemon_config::ConfigError| {
        e.severity == micold_core::platform::daemon_config::Severity::Error
    };
    let of_startup = |e: &&micold_core::platform::daemon_config::ConfigError| {
        e.key == "startup" || e.key.starts_with("startup.")
    };
    let startup = errors.iter().filter(is_error).find(of_startup);
    let shown = startup.or_else(|| errors.iter().find(is_error));
    let message = shown.map_or_else(
        || "the configuration would not load".to_owned(),
        |e| format!("{}: {}", e.key, e.message),
    );
    match (startup, shown) {
        (None, Some(_)) => Refusal {
            code: "config_invalid",
            message,
        },
        _ => invalid(message),
    }
}

/// Put the inline script back as `kept` holds it, or remove it when there was none.
fn put_back(inline: &Path, kept: &Kept) {
    let result = match kept {
        Some((bytes, like)) => replace_file(inline, bytes, like.as_ref()),
        None => match std::fs::remove_file(inline) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        },
    };
    if let Err(err) = result {
        tracing::error!(%err, "the start script could not be put back after a refused write");
    }
}

/// Replace `target` whole (`owner_only::replace_with`: a temporary file beside it, synced, renamed,
/// the directory synced and its mode left alone). The new file takes the mode and owner of `like`,
/// the file it replaces; owner-only without one.
pub(crate) fn replace_file(
    target: &Path,
    bytes: &[u8],
    like: Option<&std::fs::Metadata>,
) -> std::io::Result<()> {
    use std::io::Write;
    let dir = target.parent().unwrap_or(Path::new("/"));
    let name = target
        .file_name()
        .ok_or(std::io::ErrorKind::InvalidInput)?
        .to_string_lossy()
        .into_owned();
    micold_core::platform::owner_only::replace_with(dir, &name, |out| {
        #[cfg(unix)]
        if let Some(like) = like {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            // The owner first (a change of owner may clear set-id bits), then the mode; user and
            // group apart, since a daemon may keep one and not the other. A file left in another
            // group than the old one gets no group access, so no new group can read it.
            let _ = std::os::unix::fs::fchown(&*out, Some(like.uid()), None);
            let _ = std::os::unix::fs::fchown(&*out, None, Some(like.gid()));
            let mut mode = like.mode() & 0o7777;
            if out.metadata()?.gid() != like.gid() {
                mode &= !0o070;
            }
            out.set_permissions(std::fs::Permissions::from_mode(mode))?;
        }
        #[cfg(not(unix))]
        let _ = like;
        out.write_all(bytes)
    })
    .map(|_| ())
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
        "# my daemon\nschema = 1\n[daemon]\nname = \"t\" # the name\nkind = \"kubernetes\"\n";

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
        micold_core::platform::daemon_config::parse(text, "t").expect("loads")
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
    fn the_inline_file_spelled_through_dot_dot_is_read_as_inline() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        let path = dir.path().join("daemon.toml");
        let inline = inline_path(&path);
        std::fs::write(&inline, "echo hi\n").unwrap();
        let spelled = dir.path().join("sub/../web-startup.sh");
        let text = format!("{BASE}[startup]\nscript_file = \"{}\"\n", spelled.display());
        std::fs::write(&path, &text).unwrap();
        let config = parse(&text);
        assert_eq!(
            form_of(config.startup.as_ref(), &inline).map(|f| f.source),
            Some(StartupScriptSource::Inline("echo hi\n".into()))
        );
    }

    #[test]
    fn a_removal_is_refused_while_the_owner_set_a_secrets_file() {
        let text = format!("{BASE}[startup]\nscript_file = \"/old.sh\"\nenv_file = \"/e\"\n");
        let refusal = render(&text, "t", None, Path::new("/cfg/web-startup.sh")).unwrap_err();
        assert_eq!(refusal.code, "env_file_set");
    }

    #[test]
    fn a_problem_outside_the_start_script_is_config_invalid() {
        let broken = BASE.replace("\"kubernetes\"", "\"bogus\"");
        let script = form(StartupScriptSource::File("/s.sh".into()));
        let refusal = render(
            &broken,
            "t",
            Some(&script),
            Path::new("/cfg/web-startup.sh"),
        )
        .unwrap_err();
        assert_eq!(refusal.code, "config_invalid", "{refusal:?}");
        let refusal = render(
            "[daemon",
            "t",
            Some(&script),
            Path::new("/cfg/web-startup.sh"),
        )
        .unwrap_err();
        assert_eq!(refusal.code, "config_invalid", "{refusal:?}");
    }

    #[test]
    fn a_relative_configuration_path_is_made_absolute() {
        let file = config_file(Path::new("daemon.toml"));
        assert!(file.is_absolute(), "{}", file.display());
        assert!(inline_path(&file).is_absolute());
    }

    #[test]
    fn a_pods_start_script_is_not_edited_here() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.toml");
        std::fs::write(&path, BASE).unwrap();
        let config = parse(BASE);
        assert!(!editable(&config));
        let script = form(StartupScriptSource::Inline("echo hi\n".into()));
        for change in [Some(&script), None] {
            let refusal = write(&path, &config, change).unwrap_err();
            assert_eq!(refusal.code, "not_editable");
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), BASE);
        assert!(!inline_path(&path).exists());
    }
}
