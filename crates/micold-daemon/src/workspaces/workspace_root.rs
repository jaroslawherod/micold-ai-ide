//! The root of a multi-repository workspace (#2778 M2, FR-090 to FR-094, research R16): the
//! worktrees sit at `<root>/<label>`; the harness repository's `.claude/`, `.mcp.json` and
//! `CLAUDE.md` are copied to the root, where the session starts, and each of its hooks is wrapped
//! to run in the harness worktree with `$CLAUDE_PROJECT_DIR` set to it. Nothing of another
//! repository is copied: its `CLAUDE.md` and skills load on demand from its own directory, and
//! its deny rules reach the session anchored in the `--settings` file (`hooks.rs`).

use std::fs;
use std::io;
use std::path::Path;

use micold_core::workspaces::multi_repository::{
    workspace_layers, wrap_hook, FileState, RepoFiles, WorkspacePlan,
};
use serde_json::Value;

/// Why a workspace session was not started (`WorkspaceProvision`).
#[derive(Debug)]
pub enum WorkspaceRefusal {
    /// The unit id cannot name a directory.
    InvalidUnit,
    /// The harness repository is not among the worktrees.
    HarnessMissing,
    /// This daemon has no data directory to keep workspace roots in.
    NoDataDir,
    /// Laying out the root or registering its project failed.
    Io(io::Error),
    /// The catalog refused the session (one is at the root already).
    Create(crate::platform::catalog::CreateSessionError),
}

impl From<io::Error> for WorkspaceRefusal {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Lay out a several-repository workspace at `root` (FR-090 to FR-096): `<root>/<label>` links to
/// each worktree in `worktrees` (label, path), the harness (`harness` is a label among them) is
/// copied to the root with its hooks wrapped, and the plan says which deny rules, skills and
/// warnings apply. `managed` are the managed deny rules the plan starts from.
pub fn provision_workspace(
    root: &Path,
    worktrees: &[(String, std::path::PathBuf)],
    harness: &str,
    managed: &[String],
) -> io::Result<WorkspacePlan> {
    fs::create_dir_all(root)?;
    for (label, path) in worktrees {
        let link = root.join(label);
        if link.symlink_metadata().is_err() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(path, &link)?;
        }
    }
    let (plan, harness_path) = workspace_plan(worktrees, harness, managed)?;
    provision_root(root, &harness_path)?;
    Ok(plan)
}

/// What [`provision_workspace`] plans, read from the worktrees with nothing written, and the
/// harness worktree.
pub fn workspace_plan(
    worktrees: &[(String, std::path::PathBuf)],
    harness: &str,
    managed: &[String],
) -> io::Result<(WorkspacePlan, std::path::PathBuf)> {
    let mut files = Vec::new();
    let mut harness_files = None;
    for (label, path) in worktrees {
        let read = read_repo_files(label, path);
        if label == harness {
            harness_files = Some((read, path.clone()));
        } else {
            files.push(read);
        }
    }
    let Some((harness_files, harness_path)) = harness_files else {
        return Err(io::Error::other(
            "the harness repository is not in the workspace",
        ));
    };
    Ok((
        workspace_layers(&harness_files, &files, managed),
        harness_path,
    ))
}

/// What `worktree` holds of the harness files, as `workspace_layers` reads them.
pub fn read_repo_files(label: &str, worktree: &Path) -> RepoFiles {
    let state = |file: &Path| match fs::read_to_string(file) {
        Err(_) => FileState::Absent,
        Ok(text) => serde_json::from_str(&text).map_or(FileState::Unparseable, FileState::Parsed),
    };
    let mut skills: Vec<String> = fs::read_dir(worktree.join(".claude/skills"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    skills.sort();
    RepoFiles {
        label: label.to_owned(),
        settings: state(&worktree.join(".claude/settings.json")),
        mcp: state(&worktree.join(".mcp.json")),
        skills,
    }
}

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

    #[test]
    fn a_workspace_links_its_worktrees_and_plans_the_other_repositories_denies() {
        let tmp = tempfile::tempdir().unwrap();
        let (api, web) = (tmp.path().join("a"), tmp.path().join("w"));
        fs::create_dir_all(api.join(".claude/skills/lint")).unwrap();
        fs::create_dir_all(web.join(".claude/skills/lint")).unwrap();
        fs::write(
            web.join(".claude/settings.json"),
            r#"{"permissions":{"deny":["Read(./secrets/**)"]},"hooks":{}}"#,
        )
        .unwrap();
        let root = tmp.path().join("ws");
        let plan = provision_workspace(
            &root,
            &[("api".into(), api.clone()), ("web".into(), web.clone())],
            "api",
            &[],
        )
        .unwrap();
        assert!(root.join("web/.claude").is_dir() && root.join("api").is_dir());
        assert_eq!(plan.harness.as_deref(), Some("api"));
        assert_eq!(plan.deny, vec!["Read(./web/secrets/**)".to_owned()]);
        assert!(
            !plan.warnings.is_empty(),
            "the lint clash and hooks are warned"
        );
        // Provisioning again is harmless.
        provision_workspace(
            &root,
            &[("api".into(), api), ("web".into(), web)],
            "api",
            &[],
        )
        .unwrap();
    }

    #[test]
    fn a_harness_outside_the_workspace_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let err = provision_workspace(&tmp.path().join("ws"), &[], "api", &[]).unwrap_err();
        assert!(err.to_string().contains("harness"));
    }
}
