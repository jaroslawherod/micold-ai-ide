//! The harness additions of a project's workers in a session (#2996, FR-023, research R12): a plugin
//! directory of the runtime, outside every worktree, which the CLI loads beside what the
//! repositories have. The CLI puts the plugin's name before each name in it, so nothing of a
//! repository is hidden; an addition with a name that a repository has is left out here.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use micold_core::fleet::worker_report::{NotInEffect, NotInEffectCause};
use micold_core::sessions::additions::{is_name, misfit, Additions, HookFile, Kind, Server};
use micold_core::sessions::session::{AiCli, SessionId};
use serde_json::{json, Map, Value};

/// The plugin's name, which the CLI puts before those of the additions.
pub(crate) const PLUGIN: &str = "project-additions";

/// Where a session is and what it runs.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    /// The directory of its plugin, [`dir_of`].
    pub dir: &'a Path,
    /// This program, the guard of the hooks.
    pub daemon: &'a Path,
    /// Its working directory, where the harness repository is.
    pub cwd: &'a Path,
    /// The worktrees of the other repositories.
    pub others: &'a [PathBuf],
    /// Its CLI.
    pub cli: AiCli,
}

/// What a session gets of the additions.
#[derive(Debug, Default)]
pub struct LaidOut {
    /// The plugin directory, when something is in it.
    pub plugin: Option<PathBuf>,
    /// The added instructions.
    pub instructions: Option<String>,
    /// What it does not get, and why.
    pub not_in_effect: Vec<NotInEffect>,
}

/// The directory of `session`'s additions.
#[must_use]
pub fn dir_of(session: SessionId) -> PathBuf {
    micold_core::platform::paths::data_subdir("additions")
        .unwrap_or_else(|| std::env::temp_dir().join("micold-daemon-additions"))
        .join(session.0.simple().to_string())
}

/// The entries of `dir`, by name.
fn entries(dir: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    let read = std::fs::read_dir(dir).into_iter().flatten();
    read.flatten().filter_map(|entry| {
        let name = entry.file_name().into_string().ok()?;
        Some((name, entry.path()))
    })
}

/// The skills of the config directory `dir` (a repository's `.claude`, the user's, a plugin).
pub(crate) fn skills_in(dir: &Path) -> impl Iterator<Item = String> {
    let entries = entries(&dir.join("skills"));
    entries.filter_map(|(name, path)| path.is_dir().then_some(name))
}

/// The `.md` files of `dir`, without the ending: the commands or agents of a config directory.
pub(crate) fn markdown_in(dir: &Path) -> impl Iterator<Item = String> {
    entries(dir).filter_map(|(name, _)| name.strip_suffix(".md").map(str::to_owned))
}

/// The JSON in `path`; null when there is none.
pub(crate) fn json_of(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// The names of the servers of `file`, a `.mcp.json` or what has its `mcpServers`.
pub(crate) fn servers_of(file: &Value) -> impl Iterator<Item = String> + '_ {
    let servers = file["mcpServers"].as_object().into_iter().flatten();
    servers.map(|(name, _)| name.clone())
}

/// The names that the repositories of a session have for an addition of `kind`: a skill or a command,
/// a script of their hooks, which have no other name, and a server.
fn names_of(kind: Kind, place: &Place<'_>) -> BTreeSet<String> {
    match kind {
        Kind::Skill => {
            // The CLI loads the skills of every repository, and the commands of the first alone.
            let others = place.others.iter().map(PathBuf::as_path);
            let skills = std::iter::once(place.cwd)
                .chain(others)
                .flat_map(|dir| skills_in(&dir.join(".claude")));
            skills
                .chain(markdown_in(&place.cwd.join(".claude/commands")))
                .collect()
        }
        Kind::Hook => entries(&place.cwd.join(".claude/hooks"))
            .filter_map(|(name, _)| name.split('.').next().map(str::to_owned))
            .collect(),
        Kind::McpServer => servers_of(&json_of(&place.cwd.join(".mcp.json"))).collect(),
    }
}

/// Write the plugin of a session that starts now, anew.
#[must_use]
pub fn lay_out(additions: &Additions, place: &Place<'_>) -> LaidOut {
    let mut laid = LaidOut::default();
    if let Err(error) = forget(place.dir) {
        tracing::warn!(%error, "the additions of the last start could not be removed");
    }
    if place.cli != AiCli::ClaudeCode {
        let because = NotInEffectCause::Cli;
        let all = additions.settings();
        laid.not_in_effect = all
            .map(|setting| NotInEffect { setting, because })
            .collect();
        return laid;
    }
    laid.instructions.clone_from(&additions.instructions);
    let mut taken = additions.clone();
    for kind in Kind::ALL {
        let of_repository = names_of(kind, place);
        let all = match kind {
            Kind::Skill => &mut taken.skills,
            Kind::Hook => &mut taken.hooks,
            Kind::McpServer => &mut taken.mcp_servers,
        };
        all.retain(|name, content| {
            let because = if of_repository.contains(name) {
                NotInEffectCause::Repository
            } else if !is_name(name) || misfit(kind, name, content).is_some() {
                NotInEffectCause::Unknown
            } else {
                return true;
            };
            let setting = kind.setting(name);
            laid.not_in_effect.push(NotInEffect { setting, because });
            false
        });
    }
    taken.instructions = None;
    if taken == Additions::default() {
        return laid;
    }
    match write(&taken, place) {
        Ok(()) => laid.plugin = Some(place.dir.to_owned()),
        Err(error) => {
            tracing::warn!(%error, "the additions could not be written; the session starts without");
            let because = NotInEffectCause::Unknown;
            let all = taken.settings();
            let all = all.map(|setting| NotInEffect { setting, because });
            laid.not_in_effect.extend(all);
        }
    }
    laid
}

/// Remove the additions of a session that is over.
pub fn forget(dir: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(error) if dir.exists() => Err(error),
        _ => Ok(()),
    }
}

/// Write the plugin of `additions`, all of which [`misfit`] took.
fn write(additions: &Additions, place: &Place<'_>) -> io::Result<()> {
    let put = |path: &str, text: &str| {
        let path = place.dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap_or(place.dir))?;
        std::fs::write(path, text)
    };
    let about = json!({
        "name": PLUGIN,
        "version": "1.0.0",
        "description": "What a user confirmed for the workers of this project.",
    });
    put(".claude-plugin/plugin.json", &about.to_string())?;
    for (name, text) in &additions.skills {
        put(&format!("skills/{name}/SKILL.md"), text)?;
    }
    let mut hooks: Map<String, Value> = Map::new();
    for (name, content) in &additions.hooks {
        let Ok(mut file) = HookFile::parse(content) else {
            continue;
        };
        let groups = file.hooks.values_mut().flatten();
        for (at, one) in groups.flat_map(|group| &mut group.hooks).enumerate() {
            // A file, so that no shell has to read the command as a word, whatever its length.
            let script = format!("hooks/{name}-{at}.sh");
            put(&script, &one.command)?;
            one.command = format!(
                "{} hook-guard {}",
                super::hooks::shell_quoted(place.daemon),
                super::hooks::shell_quoted(&place.dir.join(script))
            );
        }
        let Value::Object(of_events) = json!(file.hooks) else {
            continue;
        };
        for (event, groups) in of_events {
            let all = hooks.entry(event).or_insert_with(|| json!([]));
            if let (Value::Array(all), Value::Array(groups)) = (all, groups) {
                all.extend(groups);
            }
        }
    }
    if !hooks.is_empty() {
        put("hooks/hooks.json", &json!({ "hooks": hooks }).to_string())?;
    }
    let servers = additions.mcp_servers.iter();
    let servers = servers.filter_map(|(name, text)| Some((name, Server::parse(text).ok()?)));
    let servers: BTreeMap<_, _> = servers.collect();
    if !servers.is_empty() {
        put(".mcp.json", &json!({ "mcpServers": servers }).to_string())?;
    }
    Ok(())
}
