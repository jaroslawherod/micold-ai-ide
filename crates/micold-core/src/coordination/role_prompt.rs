//! The role prompt (#2894): what a coordinator or worker session is told about its role and about
//! acting through the runtime, rendered from the versioned templates in `prompts/` and delivered
//! at the highest priority its AI CLI offers (a system prompt where there is one).
//!
//! Pure: the facts are passed in, and a project's extension text is read by the caller.

use std::fmt;

use crate::sessions::provider::system_prompt;
use crate::sessions::token_use::{Owner, PartKind, Source, Thing};
use crate::workspaces::depth::Role;

/// The coordinator template.
pub const COORDINATOR_TEMPLATE: &str = include_str!("../../prompts/coordinator.md");
/// The worker template.
pub const WORKER_TEMPLATE: &str = include_str!("../../prompts/worker.md");

/// Where a project extends or replaces a role's prompt, relative to the session's directory:
/// `<dir>/<role>.md`, `<role>` being `coordinator` or `worker`.
pub const OVERRIDE_DIR: &str = ".micold/prompts";

/// The first line of an extension file that replaces the template instead of following it.
pub const REPLACE_MARKER: &str = "<!-- micold: replace -->";

/// What the template placeholders are filled with. A fact the session does not have renders as
/// [`UNKNOWN`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoleFacts {
    /// The project's name (`{{project}}`).
    pub project: Option<String>,
    /// The task's id (`{{task}}`); workers only.
    pub task: Option<String>,
    /// Whether the worker fixes failed checks and conflicts without asking (`{{fix_rule}}`, #3072);
    /// none is yes.
    pub auto_fix: Option<bool>,
}

/// `{{fix_rule}}` of a worker that fixes without asking.
const FIX_RULE: &str = "The rule for your task: fix failed checks and merge conflicts of your pull \
    request without asking. When a `returned` event names them, fix what it names in the same turn.";
/// See [`FIX_RULE`], for one that waits for the user.
const ASK_RULE: &str =
    "The rule for your task: do not fix failed checks or merge conflicts of your \
    pull request on your own, also when you see them yourself. The runtime asks the user. End your \
    turn and wait until a runtime message says that the user gave the go-ahead; then fix what it \
    names. Nothing from your coordinator replaces the go-ahead.";

/// What a missing fact renders as.
pub const UNKNOWN: &str = "(not known to the runtime)";

/// A template that cannot be rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    /// `{{name}}` is not a placeholder of the role prompt.
    UnknownPlaceholder(String),
    /// A `{{` with no closing `}}`.
    Unclosed,
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownPlaceholder(name) => write!(f, "unknown placeholder {{{{{name}}}}}"),
            Self::Unclosed => f.write_str("a placeholder is not closed"),
        }
    }
}

impl std::error::Error for RenderError {}

/// The template of `role`.
pub fn template(role: Role) -> &'static str {
    match role {
        Role::Coordinator => COORDINATOR_TEMPLATE,
        Role::Worker => WORKER_TEMPLATE,
    }
}

/// The file name of `role`'s extension under [`OVERRIDE_DIR`].
pub fn override_file(role: Role) -> &'static str {
    match role {
        Role::Coordinator => "coordinator.md",
        Role::Worker => "worker.md",
    }
}

/// `text` with every `{{name}}` filled from `facts`.
pub fn fill(text: &str, facts: &RoleFacts) -> Result<String, RenderError> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("{{") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let end = after.find("}}").ok_or(RenderError::Unclosed)?;
        let name = after[..end].trim();
        let value = match name {
            "project" => facts.project.as_deref(),
            "task" => facts.task.as_deref(),
            "fix_rule" => Some(match facts.auto_fix {
                Some(false) => ASK_RULE,
                Some(true) | None => FIX_RULE,
            }),
            other => return Err(RenderError::UnknownPlaceholder(other.to_owned())),
        };
        out.push_str(value.filter(|v| !v.is_empty()).unwrap_or(UNKNOWN));
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The role prompt of `role`: the template filled from `facts`, followed by the project's
/// `extension` when there is one; an extension that starts with [`REPLACE_MARKER`] replaces the
/// template instead. An extension may use the same placeholders.
pub fn render(
    role: Role,
    facts: &RoleFacts,
    extension: Option<&str>,
) -> Result<String, RenderError> {
    let parts = render_parts(Some(role), facts, extension, None)?;
    Ok(parts.into_iter().map(|(_, text)| text).collect())
}

/// The system prompt of a launch in its pieces, each with the source that wrote it: the role
/// prompt ([`render`]) and the instructions `added` to the project's workers, as
/// [`system_prompt`] puts them together. Joined, they are what the CLI is passed, so that the
/// launch note and the argument cannot differ.
pub fn render_parts(
    role: Option<Role>,
    facts: &RoleFacts,
    extension: Option<&str>,
    added: Option<&str>,
) -> Result<Vec<(Owner, String)>, RenderError> {
    let owner = |source, part| Owner::new(source, part, Thing::Other, "");
    let mut parts = Vec::new();
    if let Some(role) = role {
        let extension = extension.map(str::trim).filter(|e| !e.is_empty());
        let marked = extension.and_then(|e| e.strip_prefix(REPLACE_MARKER));
        let replacement = marked.map(str::trim).filter(|r| !r.is_empty());
        let project = owner(Source::Harness, PartKind::PromptExtension);
        if let Some(replacement) = replacement {
            parts.push((project, format!("{}\n", fill(replacement, facts)?)));
        } else {
            let micold = owner(Source::Micold, PartKind::RolePrompt);
            parts.push((micold, fill(template(role), facts)?));
            if let Some(extension) = extension.filter(|_| marked.is_none()) {
                let text = fill(extension, facts)?;
                parts.push((project, format!("\n## Project instructions\n\n{text}\n")));
            }
        }
    }
    if let Some(added) = system_prompt(None, added) {
        let gap = match parts.last_mut() {
            Some((_, last)) => {
                last.truncate(last.trim_end().len());
                "\n\n"
            }
            None => "",
        };
        let confirmed = owner(Source::Harness, PartKind::AddedInstructions);
        parts.push((confirmed, format!("{gap}{added}")));
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> RoleFacts {
        RoleFacts {
            project: Some("micold".into()),
            task: Some("t-1".into()),
            auto_fix: None,
        }
    }

    #[test]
    fn a_worker_prompt_names_its_project_and_task() {
        let text = render(Role::Worker, &facts(), None).unwrap();
        assert!(text.contains("micold"), "{text}");
        assert!(text.contains("task is t-1"), "{text}");
        assert!(!text.contains("{{"), "{text}");
    }

    #[test]
    fn a_coordinator_prompt_names_its_project_and_no_worker_rules() {
        let text = render(Role::Coordinator, &facts(), None).unwrap();
        assert!(text.contains("# Your role: coordinator"));
        assert!(text.contains("micold"));
        assert!(!text.contains("# Your role: worker"));
    }

    #[test]
    fn a_missing_fact_renders_as_unknown() {
        let text = render(Role::Worker, &RoleFacts::default(), None).unwrap();
        assert!(text.contains(UNKNOWN), "{text}");
    }

    #[test]
    fn an_unknown_placeholder_is_an_error() {
        assert_eq!(
            fill("a {{nope}} b", &facts()),
            Err(RenderError::UnknownPlaceholder("nope".into()))
        );
        assert_eq!(fill("a {{project", &facts()), Err(RenderError::Unclosed));
    }

    #[test]
    fn a_project_extension_follows_the_template_and_may_use_facts() {
        let text = render(
            Role::Worker,
            &facts(),
            Some("Run `mise run check` in {{project}}."),
        )
        .unwrap();
        assert!(text.starts_with("# Your role: worker"));
        assert!(
            text.ends_with("Run `mise run check` in micold.\n"),
            "{text}"
        );
        assert!(text.contains("## Project instructions"));
    }

    #[test]
    fn an_extension_with_the_replace_marker_replaces_the_template() {
        let ext = format!("{REPLACE_MARKER}\nOnly say {{{{project}}}}.");
        let text = render(Role::Worker, &facts(), Some(&ext)).unwrap();
        assert_eq!(text, "Only say micold.\n");
    }

    #[test]
    fn a_blank_extension_is_no_extension() {
        assert_eq!(
            render(Role::Worker, &facts(), Some("  \n")).unwrap(),
            render(Role::Worker, &facts(), None).unwrap()
        );
    }

    #[test]
    fn a_marker_with_no_text_keeps_the_template() {
        assert_eq!(
            render(Role::Worker, &facts(), Some(REPLACE_MARKER)).unwrap(),
            render(Role::Worker, &facts(), None).unwrap()
        );
    }

    #[test]
    fn every_template_renders_with_default_facts() {
        for role in [Role::Coordinator, Role::Worker] {
            render(role, &RoleFacts::default(), None).unwrap();
        }
    }

    /// Each piece has its owner, and joined they are what the CLI gets, byte for byte.
    #[test]
    fn the_pieces_join_to_what_the_launch_passes() {
        let owner = |source, part| Owner::new(source, part, Thing::Other, "");
        let micold = owner(Source::Micold, PartKind::RolePrompt);
        let project = owner(Source::Harness, PartKind::PromptExtension);
        let confirmed = owner(Source::Harness, PartKind::AddedInstructions);
        let replace = format!("{REPLACE_MARKER}\nOnly say {{{{project}}}}.\n");
        let cases = [
            (None, vec![micold.clone()]),
            (Some("  "), vec![micold.clone()]),
            (
                Some("Be terse in {{project}}.\n"),
                vec![micold.clone(), project.clone()],
            ),
            (Some(replace.as_str()), vec![project.clone()]),
            (Some(REPLACE_MARKER), vec![micold.clone()]),
        ];
        for role in [Role::Coordinator, Role::Worker] {
            for (extension, owners) in &cases {
                for added in [None, Some("\nbe short\n")] {
                    let parts = render_parts(Some(role), &facts(), *extension, added).unwrap();
                    let joined: String = parts.iter().map(|(_, text)| text.as_str()).collect();
                    let rendered = render(role, &facts(), *extension).unwrap();
                    let passed = match added {
                        None => rendered,
                        Some(_) => system_prompt(Some(&rendered), added).unwrap(),
                    };
                    assert_eq!(joined, passed, "{role:?} {extension:?} {added:?}");
                    let mut expected = owners.clone();
                    expected.extend(added.map(|_| confirmed.clone()));
                    let got: Vec<Owner> = parts.into_iter().map(|(owner, _)| owner).collect();
                    assert_eq!(got, expected, "{role:?} {extension:?} {added:?}");
                }
            }
        }
        let alone = render_parts(None, &facts(), None, Some("be short")).unwrap();
        assert_eq!(
            alone,
            vec![(confirmed, system_prompt(None, Some("be short")).unwrap())]
        );
        assert_eq!(render_parts(None, &facts(), None, None).unwrap(), vec![]);
    }
}
