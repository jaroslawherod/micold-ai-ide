//! Token use (#3141): the launch note.

use std::path::Path;

use micold_core::platform::mcp::jsonrpc::ListScope;
use micold_core::sessions::token_use::estimate::is_code;
use micold_core::sessions::token_use::{LaunchNote, Owner, PartKind, Piece, Source, Thing};
use micold_core::workspaces::depth::Role;
use micold_daemon::sessions::token_use::launch_note::{take, Launch};

/// Every file holds this, and no note may.
const SECRET: &str = "SECRET-TEXT";

fn put(dir: &Path, path: &str, text: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn servers(names: &[&str]) -> String {
    let all: Vec<String> = names
        .iter()
        .map(|name| format!(r#""{name}":{{"command":"{SECRET}"}}"#))
        .collect();
    format!("{{\"mcpServers\":{{{}}}}}", all.join(","))
}

fn hooks(event: &str, matcher: &str) -> String {
    format!(
        r#"{{"hooks":{{"{event}":[{{"matcher":"{matcher}","hooks":[{{"type":"command","command":"{SECRET}"}}]}}]}}}}"#
    )
}

struct Dirs {
    root: tempfile::TempDir,
}

impl Dirs {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let at = root.path();
        for (path, text) in [
            ("repo/.claude/skills/build/SKILL.md", SECRET.to_owned()),
            ("repo/.claude/skills/both/SKILL.md", SECRET.to_owned()),
            ("repo/.claude/commands/ship.md", SECRET.to_owned()),
            ("repo/.claude/agents/reviewer.md", SECRET.to_owned()),
            ("repo/.claude/settings.json", hooks("PreToolUse", "Bash")),
            ("repo/.claude/settings.local.json", hooks("Stop", "")),
            ("repo/.mcp.json", servers(&["gh"])),
            ("other/.claude/skills/deploy/SKILL.md", SECRET.to_owned()),
            ("plugin/.mcp.json", servers(&["added"])),
            ("plugin/hooks/hooks.json", hooks("PostToolUse", "Edit")),
            ("plugin/skills/tests/SKILL.md", SECRET.to_owned()),
            ("user/skills/both/SKILL.md", SECRET.to_owned()),
            ("user/skills/mine/SKILL.md", SECRET.to_owned()),
            ("user/commands/note.md", SECRET.to_owned()),
            ("user/agents/reviewer.md", SECRET.to_owned()),
            ("user/agents/helper.md", SECRET.to_owned()),
            ("user/settings.json", hooks("SessionStart", "startup")),
            ("user/.claude.json", servers(&["own", "gh"])),
        ] {
            put(at, path, &text);
        }
        Self { root }
    }

    fn take(&self, pieces: &[(Owner, String)], tools: Option<ListScope>) -> LaunchNote {
        let at = self.root.path();
        take(&Launch {
            at: 7,
            conversation: "c-1",
            terminal: false,
            role: Some(Role::Worker),
            pieces,
            tools,
            cwd: &at.join("repo"),
            others: &[at.join("other")],
            plugin: Some(&at.join("plugin")),
            user: Some(&at.join("user")),
            user_file: Some(&at.join("user/.claude.json")),
        })
    }
}

#[test]
fn a_launch_note_has_the_sizes_of_the_pieces_and_of_the_listed_tools() {
    let owner = Owner::new(Source::Micold, PartKind::RolePrompt, Thing::Other, "");
    let prose = format!("{SECRET} you are a worker");
    let code = "{}();=<>[]".to_owned();
    let pieces = [
        (owner.clone(), prose.clone()),
        (owner.clone(), code.clone()),
    ];
    let dirs = Dirs::new();
    let note = dirs.take(&pieces, Some(ListScope::Structured));
    assert_eq!(
        (
            note.at,
            note.conversation.as_str(),
            note.terminal,
            note.role.as_str()
        ),
        (7, "c-1", false, "worker")
    );
    let piece = |text: &str| Piece {
        owner: owner.clone(),
        bytes: text.len() as u64,
        code: is_code(text),
    };
    assert_eq!(note.pieces, [piece(&prose), piece(&code)]);
    assert!(!note.pieces[0].code && note.pieces[1].code);

    let listed = micold_core::platform::mcp::tools::list_result_with_prompt();
    let listed = listed["tools"].as_array().unwrap();
    assert_eq!(note.tools.len(), listed.len());
    for (size, tool) in note.tools.iter().zip(listed) {
        let mut tool = tool.clone();
        let name = format!("mcp__micold__{}", tool["name"].as_str().unwrap());
        tool["name"] = name.clone().into();
        assert_eq!(size.name, name);
        assert_eq!(size.bytes, tool.to_string().len() as u64);
    }
    let terminal = dirs.take(&[], Some(ListScope::Terminal));
    assert_eq!(terminal.tools.len() + 1, note.tools.len());
    assert!(dirs.take(&[], None).tools.is_empty());
}

#[test]
fn a_launch_note_says_whose_each_name_is_and_keeps_no_text() {
    use Source::{ClaudeCode as User, Harness as Project};
    let note = Dirs::new().take(&[], None);
    let names = |of: &std::collections::BTreeMap<String, Source>| {
        of.iter()
            .map(|(name, source)| (name.clone(), *source))
            .collect::<Vec<_>>()
    };
    let expected = |of: &[(&str, Source)]| {
        of.iter()
            .map(|(name, source)| ((*name).to_owned(), *source))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&note.servers),
        expected(&[
            ("gh", Project),
            ("own", User),
            ("plugin_project-additions_added", Project),
        ])
    );
    // The user's own skill goes before the repository's, the repository's agent before the user's.
    assert_eq!(
        names(&note.skills),
        expected(&[
            ("both", User),
            ("build", Project),
            ("deploy", Project),
            ("mine", User),
            ("note", User),
            ("project-additions:tests", Project),
            ("ship", Project),
        ])
    );
    assert_eq!(
        names(&note.agents),
        expected(&[("helper", User), ("reviewer", Project)])
    );
    assert_eq!(
        names(&note.hooks),
        expected(&[
            ("PostToolUse:Edit", Project),
            ("PreToolUse:Bash", Project),
            ("SessionStart:startup", User),
            ("Stop", Project),
        ])
    );
    let text = serde_json::to_string(&note).unwrap();
    assert!(!text.contains(SECRET), "{text}");
}
