//! The harness precedence layer of a multi-repository workspace (#2778 M2, R17, FR-090..097,
//! plan.md "The workspace root and the harness"). Pure: the daemon parses each repository's
//! `.claude/settings.json` and `.mcp.json` and lists its skills; [`workspace_layers`] says what the
//! runtime provides. No merge: the harness applies whole at the workspace root, the other
//! repositories add only their path-anchored deny rules, and everything else of theirs is ignored
//! and listed as a warning (FR-095).

use serde_json::Value;

/// One repository's harness files as the daemon read them from its worktree.
#[derive(Debug, Clone, PartialEq)]
pub enum FileState {
    /// No such file.
    Absent,
    /// The file is there and is not JSON (FR-095: ignored, warned).
    Unparseable,
    /// The parsed file.
    Parsed(Value),
}

/// What the daemon read from one repository's worktree.
#[derive(Debug, Clone, PartialEq)]
pub struct RepoFiles {
    /// The repository's label, its directory under the workspace root.
    pub label: String,
    /// `.claude/settings.json`.
    pub settings: FileState,
    /// `.mcp.json`.
    pub mcp: FileState,
    /// The names under `.claude/skills/`.
    pub skills: Vec<String>,
}

/// A warning shown in project settings (FR-095), keyed by its text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum Warning {
    /// `skill` is in the harness and in `other`; the harness's copy is the one listed.
    SkillClash {
        skill: String,
        harness: String,
        other: String,
    },
    /// A non-harness repository's file is not JSON; nothing of it applies.
    Unparseable { repository: String, file: String },
    /// A non-harness repository's setting that does not apply in a workspace (`item` names it:
    /// `hooks`, `mcp`, `allow`, `ask`, `env`, or `deny <rule>` for a deny with no path).
    Ignored { repository: String, item: String },
}

/// What the runtime provides for one workspace (empty for a one-repository project, FR-090).
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct WorkspacePlan {
    /// The harness repository's label, whose files are copied to the root; `None` when the
    /// workspace is the one repository's worktree.
    pub harness: Option<String>,
    /// Deny rules for the per-session `--settings` file: the managed ones, then each other
    /// repository's path rules anchored under `./<label>/`. No harness allow loosens them.
    pub deny: Vec<String>,
    /// The skills listed at the root and the repository each comes from (harness first).
    pub skills: Vec<(String, String)>,
    /// Warnings, sorted.
    pub warnings: Vec<Warning>,
}

/// Rewrite deny rule `rule` of repository `label` under `./<label>/` (`Read(./secrets/**)` of
/// `web` is `Read(./web/secrets/**)`); `None` for a rule with no path, which then does not apply.
/// Only the file tools carry a path; an absolute path or one leaving the repository has no anchor.
pub fn anchor_deny(label: &str, rule: &str) -> Option<String> {
    let (tool, rest) = rule.split_once('(')?;
    let path = rest.strip_suffix(')')?;
    if !matches!(
        tool,
        "Read" | "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "Glob" | "Grep"
    ) {
        return None;
    }
    let path = path.strip_prefix("./").unwrap_or(path);
    if path.is_empty()
        || path.starts_with('/')
        || path.starts_with('~')
        || path.split('/').any(|s| s == "..")
    {
        return None;
    }
    Some(format!("{tool}(./{label}/{path})"))
}

fn single_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The command a harness hook runs: in the harness worktree, with `$CLAUDE_PROJECT_DIR` set to it.
pub fn wrap_hook(harness_worktree: &str, command: &str) -> String {
    let dir = single_quoted(harness_worktree);
    format!("cd {dir} && CLAUDE_PROJECT_DIR={dir} {command}")
}

/// The plan for a workspace of `harness` and `others`, under the `managed` deny rules (FR-096).
pub fn workspace_layers(
    harness: &RepoFiles,
    others: &[RepoFiles],
    managed: &[String],
) -> WorkspacePlan {
    if others.is_empty() {
        return WorkspacePlan::default();
    }
    let mut plan = WorkspacePlan {
        harness: Some(harness.label.clone()),
        deny: managed.to_vec(),
        skills: harness
            .skills
            .iter()
            .map(|s| (s.clone(), harness.label.clone()))
            .collect(),
        warnings: Vec::new(),
    };
    for other in others {
        let ignore = |item: &str| Warning::Ignored {
            repository: other.label.clone(),
            item: item.to_owned(),
        };
        let unparseable = |file: &str| Warning::Unparseable {
            repository: other.label.clone(),
            file: file.to_owned(),
        };
        match &other.settings {
            FileState::Absent => {}
            FileState::Unparseable => plan.warnings.push(unparseable(".claude/settings.json")),
            FileState::Parsed(settings) => {
                let permissions = settings.get("permissions");
                let rules = |key: &str| -> Vec<String> {
                    permissions
                        .and_then(|p| p.get(key))
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default()
                };
                for rule in rules("deny") {
                    match anchor_deny(&other.label, &rule) {
                        Some(anchored) => plan.deny.push(anchored),
                        None => plan.warnings.push(ignore(&format!("deny {rule}"))),
                    }
                }
                for key in ["allow", "ask"] {
                    if !rules(key).is_empty() {
                        plan.warnings.push(ignore(key));
                    }
                }
                for key in ["env", "hooks"] {
                    if settings.get(key).is_some() {
                        plan.warnings.push(ignore(key));
                    }
                }
            }
        }
        match &other.mcp {
            FileState::Absent => {}
            FileState::Unparseable => plan.warnings.push(unparseable(".mcp.json")),
            FileState::Parsed(_) => plan.warnings.push(ignore("mcp")),
        }
        // Only the harness's copy shadows: two other repositories' skills both stay nested.
        for skill in &other.skills {
            if harness.skills.contains(skill) {
                plan.warnings.push(Warning::SkillClash {
                    skill: skill.clone(),
                    harness: harness.label.clone(),
                    other: other.label.clone(),
                });
            } else {
                plan.skills.push((skill.clone(), other.label.clone()));
            }
        }
    }
    plan.skills.sort();
    plan.warnings.sort();
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn repo(label: &str, settings: FileState, mcp: FileState, skills: &[&str]) -> RepoFiles {
        RepoFiles {
            label: label.into(),
            settings,
            mcp,
            skills: skills.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn plain(label: &str) -> RepoFiles {
        repo(label, FileState::Absent, FileState::Absent, &[])
    }

    fn ignored(repository: &str, item: &str) -> Warning {
        Warning::Ignored {
            repository: repository.into(),
            item: item.into(),
        }
    }

    #[test]
    fn one_repository_gives_the_empty_plan() {
        let only = repo(
            "api",
            FileState::Parsed(json!({"permissions": {"allow": ["Bash(ls)"]}})),
            FileState::Absent,
            &["deploy"],
        );
        assert_eq!(
            workspace_layers(&only, &[], &["Bash(rm:*)".into()]),
            WorkspacePlan::default()
        );
    }

    #[test]
    fn harness_only_lists_its_skills_and_keeps_managed_denies() {
        let plan = workspace_layers(
            &repo("api", FileState::Absent, FileState::Absent, &["deploy"]),
            &[plain("web")],
            &["Bash(rm:*)".into()],
        );
        assert_eq!(plan.harness.as_deref(), Some("api"));
        assert_eq!(plan.deny, ["Bash(rm:*)"]);
        assert_eq!(plan.skills, [("deploy".into(), "api".into())]);
        assert_eq!(plan.warnings, []);
    }

    #[test]
    fn a_deny_with_a_path_is_anchored_and_one_without_is_ignored() {
        assert_eq!(
            anchor_deny("web", "Read(./secrets/**)").as_deref(),
            Some("Read(./web/secrets/**)")
        );
        assert_eq!(
            anchor_deny("web", "Edit(secrets/**)").as_deref(),
            Some("Edit(./web/secrets/**)")
        );
        assert_eq!(anchor_deny("web", "Bash(curl:*)"), None);
        assert_eq!(anchor_deny("web", "WebFetch"), None);
        assert_eq!(anchor_deny("web", "Read(/etc/passwd)"), None);
        assert_eq!(anchor_deny("web", "Read(../x)"), None);
        let web = repo(
            "web",
            FileState::Parsed(
                json!({"permissions": {"deny": ["Read(./secrets/**)", "Bash(curl:*)"]}}),
            ),
            FileState::Absent,
            &[],
        );
        let plan = workspace_layers(&plain("api"), &[web], &[]);
        assert_eq!(plan.deny, ["Read(./web/secrets/**)"]);
        assert_eq!(plan.warnings, [ignored("web", "deny Bash(curl:*)")]);
    }

    #[test]
    fn a_harness_allow_does_not_remove_an_anchored_or_managed_deny() {
        let api = repo(
            "api",
            FileState::Parsed(
                json!({"permissions": {"allow": ["Read(./web/secrets/**)", "Bash(rm:*)"]},
                                     "hooks": {"PreToolUse": []}}),
            ),
            FileState::Absent,
            &[],
        );
        let web = repo(
            "web",
            FileState::Parsed(json!({"permissions": {"deny": ["Read(./secrets/**)"]}})),
            FileState::Absent,
            &[],
        );
        let plan = workspace_layers(&api, &[web], &["Bash(rm:*)".into()]);
        assert_eq!(plan.deny, ["Bash(rm:*)", "Read(./web/secrets/**)"]);
    }

    #[test]
    fn everything_else_of_another_repository_is_ignored_and_warned() {
        let web = repo(
            "web",
            FileState::Parsed(
                json!({"permissions": {"allow": ["Bash(ls)"], "ask": ["Bash(git push:*)"]},
                                     "hooks": {"PostToolUse": []}, "env": {"X": "1"}}),
            ),
            FileState::Parsed(json!({"mcpServers": {"web-db": {}}})),
            &[],
        );
        let plan = workspace_layers(&plain("api"), &[web], &[]);
        assert_eq!(plan.deny, Vec::<String>::new());
        assert_eq!(
            plan.warnings,
            [
                ignored("web", "allow"),
                ignored("web", "ask"),
                ignored("web", "env"),
                ignored("web", "hooks"),
                ignored("web", "mcp"),
            ]
        );
    }

    #[test]
    fn a_skill_clash_lists_the_harness_copy_and_names_both_repositories() {
        let plan = workspace_layers(
            &repo(
                "api",
                FileState::Absent,
                FileState::Absent,
                &["deploy", "lint"],
            ),
            &[repo(
                "web",
                FileState::Absent,
                FileState::Absent,
                &["deploy", "storybook"],
            )],
            &[],
        );
        assert_eq!(
            plan.skills,
            [
                ("deploy".into(), "api".into()),
                ("lint".into(), "api".into()),
                ("storybook".into(), "web".into()),
            ]
        );
        assert_eq!(
            plan.warnings,
            [Warning::SkillClash {
                skill: "deploy".into(),
                harness: "api".into(),
                other: "web".into()
            }]
        );
    }

    #[test]
    fn an_unparseable_file_of_another_repository_is_warned_and_adds_nothing() {
        let web = repo("web", FileState::Unparseable, FileState::Unparseable, &[]);
        let plan = workspace_layers(&plain("api"), &[web], &[]);
        assert_eq!(plan.deny, Vec::<String>::new());
        assert_eq!(
            plan.warnings,
            [
                Warning::Unparseable {
                    repository: "web".into(),
                    file: ".claude/settings.json".into()
                },
                Warning::Unparseable {
                    repository: "web".into(),
                    file: ".mcp.json".into()
                },
            ]
        );
    }

    #[test]
    fn switching_the_harness_swaps_which_repository_is_anchored() {
        let api = repo(
            "api",
            FileState::Parsed(json!({"permissions": {"deny": ["Read(./keys/**)"]}, "hooks": {}})),
            FileState::Absent,
            &[],
        );
        let web = repo(
            "web",
            FileState::Parsed(json!({"permissions": {"deny": ["Read(./secrets/**)"]}})),
            FileState::Absent,
            &[],
        );
        let first = workspace_layers(&api, std::slice::from_ref(&web), &[]);
        assert_eq!(
            (first.harness.as_deref(), first.deny.as_slice()),
            (Some("api"), &["Read(./web/secrets/**)".to_owned()][..])
        );
        let second = workspace_layers(&web, std::slice::from_ref(&api), &[]);
        assert_eq!(second.harness.as_deref(), Some("web"));
        assert_eq!(second.deny, ["Read(./api/keys/**)"]);
        assert_eq!(second.warnings, [ignored("api", "hooks")]);
    }

    #[test]
    fn a_harness_hook_runs_in_the_harness_worktree() {
        assert_eq!(
            wrap_hook("/ws/api", "./scripts/check.sh"),
            "cd '/ws/api' && CLAUDE_PROJECT_DIR='/ws/api' ./scripts/check.sh"
        );
        assert_eq!(
            wrap_hook("/ws/it's", "true"),
            "cd '/ws/it'\\''s' && CLAUDE_PROJECT_DIR='/ws/it'\\''s' true"
        );
    }
}
