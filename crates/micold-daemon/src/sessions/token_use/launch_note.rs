//! What a launch passes to the CLI, by name and size (#3141, data-model.md *State of the daemon*):
//! the analysis takes the owners of its texts from it. No text is kept.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use micold_core::workspaces::depth::Role;

use crate::platform::task_flows::FlowNames;
use crate::sessions::additions::{json_of, markdown_in, servers_of, skills_in, PLUGIN};
use micold_core::platform::mcp::jsonrpc::{ListScope, SERVER_NAME};
use micold_core::platform::mcp::tools as catalog;
use micold_core::sessions::token_use::estimate::is_code;
use micold_core::sessions::token_use::{LaunchNote, Owner, Piece, Source, ToolSize};

/// One launch, as `ai_cli_extra` makes it.
#[derive(Debug, Clone, Copy)]
pub struct Launch<'a> {
    /// Unix milliseconds.
    pub at: i64,
    pub conversation: &'a str,
    pub terminal: bool,
    pub role: Option<Role>,
    /// The system prompt, in the pieces of `role_prompt::render_parts`.
    pub pieces: &'a [(Owner, String)],
    /// What the tool server lists for the session; none when it is not bound.
    pub tools: Option<ListScope>,
    pub cwd: &'a Path,
    /// The worktrees of the other repositories.
    pub others: &'a [PathBuf],
    /// The plugin directory of the project's additions, when one was laid out.
    pub plugin: Option<&'a Path>,
    /// What the task's flow passes by name, for its worker.
    pub flow: Option<&'a FlowNames>,
    /// The user's config directory of the CLI, and its `.claude.json`.
    pub user: Option<&'a Path>,
    pub user_file: Option<&'a Path>,
}

/// The note of `launch`.
#[must_use]
pub fn take(launch: &Launch<'_>) -> LaunchNote {
    let pieces = launch.pieces.iter().map(|(owner, text)| Piece {
        owner: owner.clone(),
        bytes: text.len() as u64,
        code: is_code(text),
    });
    let role = match launch.role {
        Some(Role::Coordinator) => "coordinator",
        Some(Role::Worker) => "worker",
        None => "",
    };
    LaunchNote {
        at: launch.at,
        conversation: launch.conversation.to_owned(),
        terminal: launch.terminal,
        role: role.to_owned(),
        pieces: pieces.collect(),
        tools: launch.tools.map(tools).unwrap_or_default(),
        servers: servers(launch),
        skills: skills(launch),
        agents: agents(launch),
        hooks: hooks(launch),
    }
}

/// The size of each tool that the tool server lists, under the name the CLI gives it.
fn tools(scope: ListScope) -> Vec<ToolSize> {
    let mut listing = match scope {
        ListScope::Terminal => catalog::list_result(),
        ListScope::Structured => catalog::list_result_with_prompt(),
    };
    let tools = listing["tools"].as_array_mut().into_iter().flatten();
    tools
        .filter_map(|tool| {
            let name = format!("mcp__{SERVER_NAME}__{}", tool["name"].as_str()?);
            tool["name"] = name.clone().into();
            let bytes = tool.to_string().len() as u64;
            Some(ToolSize { name, bytes })
        })
        .collect()
}

/// `names`, all of `source`; a later call of the same name goes before it.
fn owned(into: &mut BTreeMap<String, Source>, source: Source, names: impl Iterator<Item = String>) {
    into.extend(names.map(|name| (name, source)));
}

/// The plugin's name for one of its skills.
fn of_plugin(name: String) -> String {
    format!("{PLUGIN}:{name}")
}

/// The config directories of the repositories, the first one's first.
fn repositories<'a>(launch: &'a Launch<'_>) -> impl Iterator<Item = PathBuf> + 'a {
    let all = std::iter::once(launch.cwd).chain(launch.others.iter().map(PathBuf::as_path));
    all.map(|dir| dir.join(".claude"))
}

/// The user's skills go before those of the repositories, as the CLI takes them.
fn skills(launch: &Launch<'_>) -> BTreeMap<String, Source> {
    let mut all = BTreeMap::new();
    for dir in repositories(launch) {
        owned(&mut all, Source::Harness, skills_in(&dir));
    }
    let commands = launch.cwd.join(".claude/commands");
    owned(&mut all, Source::Harness, markdown_in(&commands));
    if let Some(user) = launch.user {
        owned(&mut all, Source::ClaudeCode, skills_in(user));
        owned(
            &mut all,
            Source::ClaudeCode,
            markdown_in(&user.join("commands")),
        );
    }
    if let Some(plugin) = launch.plugin {
        owned(&mut all, Source::Harness, skills_in(plugin).map(of_plugin));
    }
    if let Some(flow) = launch.flow {
        all.extend(flow.skills.clone());
    }
    all
}

/// The repository's agents go before the user's.
fn agents(launch: &Launch<'_>) -> BTreeMap<String, Source> {
    let mut all = BTreeMap::new();
    if let Some(user) = launch.user {
        owned(
            &mut all,
            Source::ClaudeCode,
            markdown_in(&user.join("agents")),
        );
    }
    let own = launch.cwd.join(".claude/agents");
    owned(&mut all, Source::Harness, markdown_in(&own));
    if let Some(flow) = launch.flow {
        all.extend(flow.agents.clone());
    }
    all
}

/// The user's servers, then the repository's, then those the user keeps for this directory.
fn servers(launch: &Launch<'_>) -> BTreeMap<String, Source> {
    let mut all = BTreeMap::new();
    let user = launch.user_file.map(json_of).unwrap_or_default();
    owned(&mut all, Source::ClaudeCode, servers_of(&user));
    let repository = json_of(&launch.cwd.join(".mcp.json"));
    owned(&mut all, Source::Harness, servers_of(&repository));
    let local = &user["projects"][launch.cwd.to_string_lossy().as_ref()];
    owned(&mut all, Source::ClaudeCode, servers_of(local));
    if let Some(plugin) = launch.plugin {
        let added = json_of(&plugin.join(".mcp.json"));
        let added = servers_of(&added).map(|name| format!("plugin_{PLUGIN}_{name}"));
        owned(&mut all, Source::Harness, added);
    }
    all
}

/// The names the CLI gives the hooks of a settings file: the event, and its matcher where it has
/// one.
fn hook_names(file: &Path) -> Vec<String> {
    let settings = json_of(file);
    let events = settings["hooks"].as_object().into_iter().flatten();
    events
        .flat_map(|(event, groups)| {
            let groups = groups.as_array().into_iter().flatten();
            groups.map(move |group| match group["matcher"].as_str() {
                Some(matcher) if !matcher.is_empty() => format!("{event}:{matcher}"),
                _ => event.clone(),
            })
        })
        .collect()
}

/// A name that the user and the project both have counts as the project's.
fn hooks(launch: &Launch<'_>) -> BTreeMap<String, Source> {
    let mut all = BTreeMap::new();
    if let Some(user) = launch.user {
        let names = hook_names(&user.join("settings.json"));
        owned(&mut all, Source::ClaudeCode, names.into_iter());
    }
    let own = [".claude/settings.json", ".claude/settings.local.json"];
    let own = own.iter().map(|file| launch.cwd.join(file));
    let added = launch.plugin.map(|plugin| plugin.join("hooks/hooks.json"));
    for file in own.chain(added) {
        owned(&mut all, Source::Harness, hook_names(&file).into_iter());
    }
    all
}
