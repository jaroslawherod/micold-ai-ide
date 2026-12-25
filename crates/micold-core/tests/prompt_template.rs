//! The default prompt template (feature 1161): parse, render, and the fixture shared with the
//! dialog and MCP tests (FR-011).

use micold_core::sessions::prompt_template::{PromptTemplate, WorktreeFacts};

use micold_core::sessions::prompt_template::shared_fixture::{
    facts as shared_facts, OUTPUT as SHARED_OUTPUT, TEMPLATE as SHARED_TEMPLATE,
};

fn render(template: &str, facts: &WorktreeFacts) -> Option<String> {
    PromptTemplate::parse(template).unwrap().render(facts)
}

#[test]
fn renders_the_shared_fixture() {
    assert_eq!(
        render(SHARED_TEMPLATE, &shared_facts()).as_deref(),
        Some(SHARED_OUTPUT)
    );
}

#[test]
fn renders_all_six_placeholders() {
    let out = render(
        "{issue}|{issue_title}|{issue_body}|{branch}|{type}|{name}",
        &shared_facts(),
    );
    assert_eq!(
        out.as_deref(),
        Some("42|Crash on save|It crashes. {issue}|fix/42_crash|fix|crash")
    );
}

#[test]
fn missing_value_renders_empty() {
    let out = render("/speckit-autopilot #{issue}", &WorktreeFacts::default());
    assert_eq!(out.as_deref(), Some("/speckit-autopilot #"));
}

#[test]
fn doubled_braces_are_literal() {
    assert_eq!(
        render("{{x}} {{", &WorktreeFacts::default()).as_deref(),
        Some("{x} {")
    );
}

#[test]
fn inserted_body_is_not_expanded_again() {
    let facts = WorktreeFacts {
        issue: "7".into(),
        issue_body: "see {issue}".into(),
        ..WorktreeFacts::default()
    };
    assert_eq!(
        render("{issue_body}", &facts).as_deref(),
        Some("see {issue}")
    );
}

#[test]
fn blank_result_is_none() {
    assert_eq!(render("", &shared_facts()), None);
    assert_eq!(
        render("  \n {issue_title} ", &WorktreeFacts::default()),
        None
    );
}

#[test]
fn unknown_placeholder_is_an_error_with_the_contract_text() {
    let err = PromptTemplate::parse("a {issu} b").unwrap_err();
    assert_eq!(
        err.to_string(),
        "Unknown placeholder {issu}; valid: {issue}, {issue_title}, {issue_body}, {branch}, {type}, {name}"
    );
}

#[test]
fn unbalanced_braces_are_an_error_with_the_contract_text() {
    for bad in ["{", "}", "a {issue", "x } y"] {
        let err = PromptTemplate::parse(bad).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Unbalanced brace in the template; use {{ and }} for literal braces",
            "{bad}"
        );
    }
}

#[test]
fn placeholders_list_matches_the_message_order() {
    assert_eq!(
        PromptTemplate::PLACEHOLDERS,
        [
            "issue",
            "issue_title",
            "issue_body",
            "branch",
            "type",
            "name"
        ]
    );
}

/// #2061 T260: a worktree's own facts come from its directory name, as the daemon's MCP tools and
/// the web's prefill read them; the title and body stay for the caller.
#[test]
fn a_worktree_names_its_issue_type_and_name() {
    use micold_core::workspaces::naming::dir_name_from_branch;
    let branch = "fix/42_crash-on-save";
    let facts = WorktreeFacts::for_worktree(&dir_name_from_branch(branch), branch);
    assert_eq!(facts.issue, "42");
    assert_eq!(facts.type_, "fix");
    assert_eq!(facts.name, "crash on save");
    assert_eq!(facts.branch, branch);
    assert_eq!(
        (facts.issue_title.as_str(), facts.issue_body.as_str()),
        ("", "")
    );
    let plain = WorktreeFacts::for_worktree("spike", "spike");
    assert_eq!((plain.issue.as_str(), plain.type_.as_str()), ("", ""));
}

/// #2277 M3 T030 (FR-016, FR-018): a project's default prompt is refused for the reasons the
/// daemon-wide one is, plus its length, and accepted at the limit.
mod project_prompt {
    use micold_core::sessions::prompt_template::{
        validate_project_prompt, ProjectPromptRefusal, PromptTemplate, MAX_PROJECT_PROMPT_CHARS,
    };

    #[test]
    fn refuses_what_the_daemon_wide_template_refuses_with_its_text() {
        for text in ["Fix {nope}", "a } b", "open { brace", "{issue"] {
            let theirs = PromptTemplate::parse(text).unwrap_err();
            let ours = validate_project_prompt(text).unwrap_err();
            assert_eq!(
                ours,
                ProjectPromptRefusal::Template(theirs.clone()),
                "{text}"
            );
            assert_eq!(ours.to_string(), theirs.to_string(), "{text}");
            let reason = if text.contains("nope") {
                "unknown_placeholder"
            } else {
                "unbalanced_brace"
            };
            assert_eq!(ours.reason(), reason, "{text}");
        }
    }

    #[test]
    fn accepts_at_the_limit_and_refuses_one_over_counting_characters() {
        let at = "é".repeat(MAX_PROJECT_PROMPT_CHARS);
        assert_eq!(validate_project_prompt(&at), Ok(()));
        let over = format!("{at}x");
        let refusal = validate_project_prompt(&over).unwrap_err();
        assert_eq!(refusal, ProjectPromptRefusal::TooLong);
        assert_eq!(refusal.reason(), "too_long");
        assert!(
            refusal
                .to_string()
                .contains(&MAX_PROJECT_PROMPT_CHARS.to_string()),
            "names the limit: {refusal}"
        );
    }

    #[test]
    fn accepts_placeholders_escaped_braces_and_blank_text() {
        assert_eq!(validate_project_prompt("Fix {issue_title} {{ok}}"), Ok(()));
        assert_eq!(validate_project_prompt(""), Ok(()));
    }
}
