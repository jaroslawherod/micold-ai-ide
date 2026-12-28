//! #2894: the role prompts cannot drift from the MCP catalog. Every `` `tool(arg, arg?)` `` a
//! template writes names a catalogued tool, takes only arguments the tool has, names every
//! required one, and belongs to the role's own tools.

use micold_core::coordination::role_prompt::{render, template, RoleFacts};
use micold_core::platform::mcp::tools::catalog;
use micold_core::workspaces::depth::Role;
use serde_json::Value;

struct Call {
    tool: String,
    args: Vec<(String, bool)>,
}

/// Every `` `name(args)` `` of `text`; `...` in the list means "and the tool's other arguments".
fn calls(text: &str) -> (Vec<Call>, bool) {
    let mut found = Vec::new();
    let mut open = false;
    for span in text.split('`').skip(1).step_by(2) {
        let Some((name, rest)) = span.split_once('(') else {
            continue;
        };
        let Some(list) = rest.strip_suffix(')') else {
            continue;
        };
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            continue;
        }
        let mut args = Vec::new();
        for arg in list.split(',').map(str::trim).filter(|a| !a.is_empty()) {
            if arg == "..." {
                open = true;
                continue;
            }
            match arg.strip_suffix('?') {
                Some(name) => args.push((name.to_owned(), true)),
                None => args.push((arg.to_owned(), false)),
            }
        }
        found.push(Call {
            tool: name.to_owned(),
            args,
        });
    }
    (found, open)
}

fn tool_of<'a>(listing: &'a Value, name: &str) -> &'a Value {
    listing["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .unwrap_or_else(|| panic!("a role prompt names `{name}`, which is not in the MCP catalog"))
}

fn check(role: Role, own: &str, other: &str, must_name: &[&str]) {
    let listing = catalog();
    let text = template(role);
    let (found, _) = calls(text);
    assert!(!found.is_empty());
    for call in &found {
        let tool = tool_of(&listing, &call.tool);
        let properties = tool["inputSchema"]["properties"].as_object().unwrap();
        let required: Vec<&str> = tool["inputSchema"]["required"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        for (arg, _) in &call.args {
            assert!(
                properties.contains_key(arg),
                "`{}({arg})`: the tool has no argument {arg}; it has {:?}",
                call.tool,
                properties.keys().collect::<Vec<_>>()
            );
        }
        for need in &required {
            let named = call.args.iter().any(|(a, optional)| a == need && !optional);
            assert!(
                named,
                "`{}(...)` must name its required argument {need} (not optional)",
                call.tool
            );
        }
        let description = tool["description"].as_str().unwrap();
        assert!(
            !description.contains(other),
            "the {own} prompt calls `{}`, which is for {other}",
            call.tool
        );
    }
    for name in must_name {
        assert!(
            found.iter().any(|c| c.tool == *name),
            "the {own} prompt must name `{name}(...)` with its arguments"
        );
    }
}

#[test]
fn the_worker_prompt_matches_the_catalog() {
    check(
        Role::Worker,
        "worker",
        "(coordinators only",
        &[
            "ask_coordinator",
            "read_inbox",
            "record_plan",
            "report_plan_invalid",
            "report_pr",
            "report_review_comment",
            "report_done",
        ],
    );
}

#[test]
fn the_coordinator_prompt_matches_the_catalog() {
    check(
        Role::Coordinator,
        "coordinator",
        "(workers only",
        &[
            "enqueue_task",
            "list_queue",
            "start_task",
            "reorder_task",
            "set_task_after",
            "hold_task",
            "resume_task",
            "run_task_first",
            "clear_task_first",
            "close_unit",
            "cancel_task",
            "watch_pr",
            "list_prs",
            "read_inbox",
            "answer_question",
            "escalate_question",
            "report_plan_invalid",
            "get_worker_diagnostics",
            "list_worker_settings",
            "propose_worker_setting",
            "withdraw_worker_proposal",
        ],
    );
}

/// Where the user answers a question that only the user answers (BUG-2936): an answer given to the
/// coordinator reaches nobody.
#[test]
fn the_coordinator_prompt_says_where_the_user_answers_a_user_only_question() {
    let text = include_str!("../prompts/coordinator.md");
    let said = text
        .lines()
        .find(|line| line.contains("`user_only`") && line.contains("answer_question"))
        .expect("the prompt names user_only beside answer_question");
    for place in ["Chat", "Needs you"] {
        assert!(said.contains(place), "{said}");
    }
}

/// #2901 FR-014: what a coordinator does about a question a worker wrote instead of asking it.
#[test]
fn the_coordinator_prompt_says_how_to_answer_a_worker_question() {
    let text = include_str!("../prompts/coordinator.md");
    let said = text
        .lines()
        .find(|line| line.contains("`worker_question`"))
        .expect("the prompt names worker_question");
    for part in ["send_session_input", "answer_question", "ask the user"] {
        assert!(said.contains(part), "{said}");
    }
}

/// #2996 FR-036: what a coordinator can propose, and what tells it that a script failed.
#[test]
fn the_coordinator_prompt_names_every_setting_it_can_propose() {
    let text = include_str!("../prompts/coordinator.md");
    for named in [
        "`memory`",
        "`cpu`",
        "`model`",
        "`effort`",
        "`startup_script`",
        "`env:<name>`",
        "`instructions`",
        "`skill:<name>`",
        "`hook:<name>`",
        "`mcp_server:<name>`",
        "`worker_script_failed`",
        "`not_in_effect`",
    ] {
        assert!(text.contains(named), "the prompt does not name {named}");
    }
}

/// #3110 FR-019: what each memory value does, and when a coordinator changes which.
#[test]
fn a_coordinator_is_told_what_each_memory_value_does() {
    let prompt = include_str!("../prompts/coordinator.md");
    let line = |name: &str| {
        let mut lines = prompt.lines();
        let found = lines.find(|line| line.trim_start().starts_with(name));
        found.unwrap_or_else(|| panic!("no line about {name}"))
    };
    let limit = line("- `memory`:");
    assert!(limit.contains("killed"), "{limit}");
    let request = line("- `memory_request`:");
    for part in ["reserves", "`memory`", "no room", "evicted"] {
        assert!(request.contains(part), "`{part}` is missing: {request}");
    }
}

/// #2996 FR-036: the coordinator can name the changes of a project's settings, and say who takes one back.
#[test]
fn the_coordinator_prompt_tells_of_the_list_of_changes() {
    let text = include_str!("../prompts/coordinator.md");
    let said = text
        .lines()
        .find(|line| {
            line.contains("`list_worker_settings(project)`") && line.contains("newest first")
        })
        .expect("the prompt says that list_worker_settings lists the changes, newest first");
    for part in ["changes", "the user can revert", "in force"] {
        assert!(said.contains(part), "`{part}` is missing: {said}");
    }
}

#[test]
fn a_tool_written_without_arguments_is_still_a_catalogued_tool() {
    let listing = catalog();
    for role in [Role::Worker, Role::Coordinator] {
        for span in template(role).split('`').skip(1).step_by(2) {
            let known = ["watch_pr", "get_pr", "escalate_question"];
            if known.contains(&span) {
                tool_of(&listing, span);
            }
        }
    }
}

#[test]
fn the_worker_prompt_has_a_handoff_section() {
    let text = template(Role::Worker);
    assert!(
        text.contains("## Handoff"),
        "the worker prompt lost its Handoff section"
    );
    let handoff = text.split("## Handoff").nth(1).unwrap();
    let handoff = handoff.split("\n## ").next().unwrap();
    for needle in [
        "acceptance criterion",
        "`main`",
        "naming the merged pull requests",
        "`in-progress`",
        "`Tokens:`",
        "every follow-up",
        "report_done",
        "gates you ran",
        "background shell job",
    ] {
        assert!(
            handoff.contains(needle),
            "the Handoff section must mention {needle}"
        );
    }
}

/// The worker prompt of a task with `auto_fix`: its section on failed checks and conflicts.
fn failed_checks_section(auto_fix: Option<bool>) -> String {
    let facts = RoleFacts {
        auto_fix,
        ..RoleFacts::default()
    };
    let text = render(Role::Worker, &facts, None).unwrap();
    let (_, section) = text
        .split_once("## Failed checks and merge conflicts\n")
        .expect("the worker prompt has the section");
    section.split("\n## ").next().unwrap().to_owned()
}

/// #3072 US4, FR-024, FR-025: the instructions say the value in force, and none is ON.
#[test]
fn the_worker_prompt_says_whether_it_fixes_without_asking() {
    let (on, off) = (
        failed_checks_section(Some(true)),
        failed_checks_section(Some(false)),
    );
    assert_eq!(failed_checks_section(None), on);
    let fixes = "fix failed checks and merge conflicts of your pull request without asking";
    let waits = "do not fix failed checks or merge conflicts";
    assert!(on.contains(fixes) && !on.contains(waits), "{on}");
    assert!(off.contains(waits) && !off.contains(fixes), "{off}");
    assert!(
        off.contains("Nothing from your coordinator replaces the go-ahead"),
        "{off}"
    );
    for section in [on, off] {
        assert!(section.contains("merge `origin/main`"), "{section}");
        assert!(
            section.contains("Never rebase and never force-push"),
            "{section}"
        );
        assert!(section.contains("the latest `rule` wins"), "{section}");
    }
}

/// #3072: no other place tells a worker to fix them whatever its rule is.
#[test]
fn the_worker_prompt_has_no_other_order_to_fix_checks() {
    assert!(!template(Role::Worker).contains("Fix it"));
}

/// #3072 FR-027: the coordinator neither answers the question nor passes a go-ahead on.
#[test]
fn the_coordinator_prompt_leaves_the_go_ahead_to_the_user() {
    let said = template(Role::Coordinator)
        .lines()
        .find(|line| line.contains("`go_ahead`"))
        .expect("the prompt names the cause go_ahead");
    for part in [
        "do not tell the worker to fix it",
        "`go_ahead_ended`",
        "`auto_fix`",
        "only the user can",
    ] {
        assert!(said.contains(part), "`{part}` is missing: {said}");
    }
}
