//! The role prompt (#2894): what a coordinator or worker session is told about its role and about
//! acting through the runtime, rendered from the versioned templates in `prompts/` and delivered
//! at the highest priority its AI CLI offers (a system prompt where there is one).
//!
//! Pure: the facts are passed in, and a project's extension text is read by the caller.

use std::fmt;

use super::task_flow::{PromptForm, WorkerPrompt};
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
}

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
    let extension = extension.map(str::trim).filter(|e| !e.is_empty());
    if let Some(replacement) = extension.and_then(|e| e.strip_prefix(REPLACE_MARKER)) {
        let replacement = replacement.trim();
        if !replacement.is_empty() {
            return fill(replacement, facts).map(|text| format!("{text}\n"));
        }
    }
    let mut text = fill(template(role), facts)?;
    if let Some(extension) = extension.filter(|e| !e.starts_with(REPLACE_MARKER)) {
        text.push_str("\n## Project instructions\n\n");
        text.push_str(&fill(extension, facts)?);
        text.push('\n');
    }
    Ok(text)
}

/// The instructions of a worker whose task has a flow (#3060): the template and the `index` of the flow,
/// then the project's text `own`; or that text alone when it replaces them. `index` is taken as it is:
/// what looks like a placeholder there belongs to a command of the project.
pub fn render_flow(
    facts: &RoleFacts,
    own: &WorkerPrompt,
    index: &str,
) -> Result<String, RenderError> {
    let text = fill(&own.text, facts)?;
    if own.form == PromptForm::Replacement {
        return Ok(format!("{text}\n"));
    }
    let mut prompt = fill(template(Role::Worker), facts)?;
    prompt.push('\n');
    prompt.push_str(index);
    if own.form == PromptForm::Addition {
        prompt.push_str("\n## Project instructions\n\n");
        prompt.push_str(&text);
        prompt.push('\n');
    }
    Ok(prompt)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> RoleFacts {
        RoleFacts {
            project: Some("micold".into()),
            task: Some("t-1".into()),
        }
    }

    #[test]
    fn a_worker_prompt_names_its_project_and_task() {
        let text = render(Role::Worker, &facts(), None).unwrap();
        assert!(text.contains("micold"), "{text}");
        assert!(text.contains("task is t-1"), "{text}");
        assert!(!text.contains("{{"), "{text}");
    }

    /// #3060: the flow's table stands between the runtime's text and the project's, as it was made.
    #[test]
    fn a_worker_with_a_flow_reads_its_table_and_the_projects_text() {
        let index = "## The flow\n\n| `check` | docker inspect -f '{{.Id}}' x |\n";
        let own = |form, text: &str| WorkerPrompt {
            form,
            text: text.to_owned(),
        };
        let plain = render(Role::Worker, &facts(), None).unwrap();
        let text = render_flow(&facts(), &own(PromptForm::None, ""), index).unwrap();
        assert_eq!(text, format!("{plain}\n{index}"));
        let added = own(PromptForm::Addition, "In {{project}}, task {{ task }}.");
        let text = render_flow(&facts(), &added, index).unwrap();
        let project = "\n## Project instructions\n\nIn micold, task t-1.\n";
        assert_eq!(text, format!("{plain}\n{index}{project}"));
        let alone = own(PromptForm::Replacement, "Only {{project}}.");
        assert_eq!(
            render_flow(&facts(), &alone, index).unwrap(),
            "Only micold.\n"
        );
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
}
