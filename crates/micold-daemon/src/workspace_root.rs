//! The root of a multi-repository workspace (#2778 M2, FR-090 to FR-094, research R16): the
//! worktrees sit at `<root>/<label>`; the harness repository's `.claude/`, `.mcp.json` and
//! `CLAUDE.md` are copied to the root, where the session starts, and each of its hooks is wrapped
//! to run in the harness worktree with `$CLAUDE_PROJECT_DIR` set to it. Nothing of another
//! repository is copied: its `CLAUDE.md` and skills load on demand from its own directory, and
//! its deny rules reach the session anchored in the `--settings` file (`hooks.rs`).

use std::fs;
use std::io;
use std::path::Path;

use micold_core::orchestrator::workspace::wrap_hook;
use serde_json::Value;

/// Copy the harness worktree `harness`'s files into `root` and wrap its hooks. A one-repository
/// workspace is that repository's worktree and needs none of this (FR-090).
pub fn provision_root(root: &Path, harness: &Path) -> io::Result<()> {
    fs::create_dir_all(root)?;
    let claude = harness.join(".claude");
    if claude.is_dir() {
        copy_dir(&claude, &root.join(".claude"))?;
    }
    for file in [".mcp.json", "CLAUDE.md"] {
        let from = harness.join(file);
        if from.is_file() {
            fs::copy(&from, root.join(file))?;
        }
    }
    let settings = root.join(".claude").join("settings.json");
    if settings.is_file() {
        let text = fs::read_to_string(&settings)?;
        // An unparseable harness file is left as it is: the CLI reports it, as in one repository.
        if let Ok(mut value) = serde_json::from_str::<Value>(&text) {
            wrap_hooks(&mut value, &harness.to_string_lossy());
            fs::write(&settings, serde_json::to_vec_pretty(&value)?)?;
        }
    }
    Ok(())
}

/// Wrap every `command` under `hooks.<event>[].hooks[]` of a settings value.
pub fn wrap_hooks(settings: &mut Value, harness_worktree: &str) {
    let Some(events) = settings.get_mut("hooks").and_then(Value::as_object_mut) else {
        return;
    };
    for matchers in events.values_mut().filter_map(Value::as_array_mut) {
        for matcher in matchers {
            let Some(hooks) = matcher.get_mut("hooks").and_then(Value::as_array_mut) else {
                continue;
            };
            for hook in hooks {
                if let Some(Value::String(command)) = hook.get_mut("command") {
                    *command = wrap_hook(harness_worktree, command);
                }
            }
        }
    }
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_harness_files_reach_the_root_with_their_hooks_wrapped() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ws");
        let api = root.join("api");
        let web = root.join("web");
        fs::create_dir_all(api.join(".claude/skills/lint")).unwrap();
        fs::create_dir_all(web.join(".claude")).unwrap();
        fs::write(api.join(".claude/skills/lint/SKILL.md"), "api lint").unwrap();
        fs::write(api.join(".mcp.json"), r#"{"mcpServers":{"api":{}}}"#).unwrap();
        fs::write(api.join("CLAUDE.md"), "api rules").unwrap();
        fs::write(web.join(".mcp.json"), r#"{"mcpServers":{"web":{}}}"#).unwrap();
        let settings = json!({"hooks":{"PostToolUse":[{"matcher":"Edit",
            "hooks":[{"type":"command","command":"./fmt.sh"}]}]}});
        fs::write(api.join(".claude/settings.json"), settings.to_string()).unwrap();

        provision_root(&root, &api).unwrap();

        assert_eq!(
            fs::read_to_string(root.join(".claude/skills/lint/SKILL.md")).unwrap(),
            "api lint"
        );
        assert!(fs::read_to_string(root.join(".mcp.json"))
            .unwrap()
            .contains("api"));
        assert_eq!(
            fs::read_to_string(root.join("CLAUDE.md")).unwrap(),
            "api rules"
        );
        let copied: Value =
            serde_json::from_str(&fs::read_to_string(root.join(".claude/settings.json")).unwrap())
                .unwrap();
        let command = copied["hooks"]["PostToolUse"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        assert_eq!(command, wrap_hook(&api.to_string_lossy(), "./fmt.sh"));
    }

    #[test]
    fn a_harness_without_files_leaves_an_empty_root() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ws");
        fs::create_dir_all(root.join("api")).unwrap();
        provision_root(&root, &root.join("api")).unwrap();
        assert!(!root.join(".claude").exists() && !root.join(".mcp.json").exists());
    }
}
