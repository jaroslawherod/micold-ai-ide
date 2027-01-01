//! #2894: the role prompts cannot drift from the MCP catalog. Every `` `tool(arg, arg?)` `` a
//! template writes names a catalogued tool, takes only arguments the tool has, names every
//! required one, and belongs to the role's own tools.

use micold_core::coordination::role_prompt::{
    render, render_flow, template, RoleFacts, PROGRAM, REPLACE_MARKER, WORKER_TEMPLATE,
};
use micold_core::coordination::task_flow::{PromptForm, WorkerPrompt};
use micold_core::platform::mcp::tools::catalog;
use micold_core::workspaces::depth::Role;
use serde_json::Value;

/// What this repository's own workers read (#3060 FR-019).
const OWN: &str = include_str!("../../../.micold/prompts/worker.md");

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

fn check(text: &str, own: &str, other: &str, must_name: &[&str]) {
    let listing = catalog();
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

/// The one of a task with a flow, the one of a task without, and this repository's own (#3060).
#[test]
fn the_worker_prompts_match_the_catalog() {
    let all = [
        "ask_coordinator",
        "read_inbox",
        "record_plan",
        "report_plan_invalid",
        "report_pr",
        "report_review_comment",
        "report_done",
    ];
    for text in [template(Role::Worker), OWN] {
        check(text, "worker", "(coordinators only", &all);
    }
    let all = [&all[..], &["report_not_ready", "report_hand_off"]].concat();
    check(WORKER_TEMPLATE, "worker", "(coordinators only", &all);
}

/// #3060 FR-019: this repository's workers keep the instructions of before the flows, but for what comes
/// after the merge, which the hand-off of the preset takes over.
#[test]
fn this_repositorys_workers_read_what_they_read_before_the_flows() {
    let own = OWN.strip_prefix(REPLACE_MARKER).expect("it replaces");
    let (before, after) = template(Role::Worker).split_once("## Handoff\n").unwrap();
    let (_, jobs) = after.split_once("Say what is missing.\n\n").unwrap();
    let expected = format!("{before}## Background jobs\n\n{jobs}");
    assert_eq!(own.trim(), expected.trim());
}

/// #3060 FR-018, US2.12: an action is described where the flow's table has it, and nowhere else.
#[test]
fn the_worker_prompt_describes_no_action_of_the_flow() {
    for action in [
        "ready",
        "choose-flow",
        "prepare",
        "write-plan",
        "review-plan",
        "build",
        "check",
        "review",
        "open-pr",
        "on-red",
        "on-changes",
        "on-conflict",
        "hand-off",
    ] {
        assert!(
            !WORKER_TEMPLATE.contains(&format!("`{action}`")),
            "{action}"
        );
    }
    for how in [
        "read and explore",
        "open your pull request",
        "resolve the conflicts",
    ] {
        assert!(!WORKER_TEMPLATE.contains(how), "{how}");
        assert!(
            template(Role::Worker).contains(how),
            "{how}: not today's words"
        );
    }
}

/// #3060 T061: every call of the program has its full path, and the plan waits for the program's word.
#[test]
fn the_worker_prompt_names_the_program_by_its_full_path() {
    let program = "/opt/micold-flow/bin/micold-flow";
    let text = with_a_flow("shop", program);
    assert!(
        text.contains(&format!("Begin with `{program} next`")),
        "{text}"
    );
    assert!(!text.contains("{{"), "{text}");
    for (n, _) in text.match_indices("micold-flow ") {
        assert!(
            text[..n].ends_with("/bin/"),
            "{}",
            &text[n.saturating_sub(40)..n + 20]
        );
    }
    for (said, called) in [
        (
            "wait: report that the task is not ready",
            "report_not_ready(",
        ),
        ("wait: hand in the plan", "record_plan("),
        ("wait: report the pull request", "report_pr("),
        ("action done: hand-off", "report_hand_off("),
        ("stop: ask your coordinator", "ask_coordinator"),
    ] {
        let row = text
            .lines()
            .find(|line| line.starts_with(&format!("| `{said}` |")));
        assert!(
            row.is_some_and(|row| row.contains(called)),
            "{said}: {row:?}"
        );
    }
    for cause in [
        "checks_failed",
        "checks_still_failed",
        "changes_requested",
        "conflict",
        "conflict_not_resolved",
        "behind",
        "plan_invalid",
        "planned",
    ] {
        let row = text
            .lines()
            .find(|line| line.starts_with('|') && line.contains(&format!("`{cause}`")));
        assert!(
            row.is_some_and(|row| row.contains(program)),
            "{cause}: {row:?}"
        );
    }
}

/// #3060: the event of the worker's own report is no return of the flow, and may be read after the new plan.
#[test]
fn the_worker_prompt_acts_once_on_a_plan_that_does_not_hold() {
    let mut lines = WORKER_TEMPLATE.lines();
    let row = lines.find(|line| line.starts_with("| `plan_invalid`"));
    let row = row.expect("the cause has a row");
    assert!(row.contains("`report_plan_invalid`"), "{row}");
    assert!(row.contains("acknowledge"), "{row}");
}

/// #3060, contracts/flow-files.md, *Limits*: the runtime's text leaves the rest to the flow and the project.
#[test]
fn the_worker_prompt_is_at_most_16_kib_once_it_is_filled() {
    let program = format!("/{}/bin/micold-flow", "p".repeat(255));
    let text = with_a_flow(&"n".repeat(255), &program);
    assert!(text.len() <= 16 * 1024, "{} bytes", text.len());
}

/// What the runtime adds around the flow's table and the project's text.
fn with_a_flow(project: &str, program: &str) -> String {
    let facts = RoleFacts {
        rules: None,
        project: Some(project.to_owned()),
        task: Some("0198a7e4-8a5f-7cc3-9d1e-2f3a4b5c6d7e".to_owned()),
        // The longer rule.
        auto_fix: Some(false),
    };
    let own = WorkerPrompt {
        form: PromptForm::Addition,
        text: String::new(),
    };
    assert!(WORKER_TEMPLATE.contains(PROGRAM));
    render_flow(&facts, program, &own, "").unwrap()
}

#[test]
fn the_coordinator_prompt_matches_the_catalog() {
    check(
        template(Role::Coordinator),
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

/// #3229 FR-014: a compaction takes the notes out of the context, so they are read again after it.
#[test]
fn the_coordinator_prompt_says_to_read_the_notes_again_after_a_compaction() {
    let text = include_str!("../prompts/coordinator.md");
    let said = text
        .lines()
        .find(|line| line.contains("`memory.md`") && line.contains("Read all three"))
        .expect("the prompt says when to read the notes");
    for part in [
        "`decisions.md`",
        "`notes/`",
        "when you start or resume",
        "again after your context was compacted",
    ] {
        assert!(said.contains(part), "`{part}` is missing: {said}");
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

/// #3060 FR-030, FR-032: a task without a pull request is Done with the report of its worker, whose hand-off a
/// `close_unit` would cancel.
#[test]
fn a_coordinator_does_not_close_the_unit_of_a_task_that_is_done() {
    let text = include_str!("../prompts/coordinator.md");
    let line = |start: &str| {
        let found = text.lines().find(|line| line.starts_with(start));
        found.unwrap_or_else(|| panic!("no line {start}"))
    };
    let done = line("- done:");
    for part in ["leave the unit alone", "the runtime closes the unit after"] {
        assert!(done.contains(part), "`{part}` is missing: {done}");
    }
    let close = line("- `close_unit(session)`");
    for part in [
        "Do not call it for a task that is Done",
        "cancels the hand-off",
    ] {
        assert!(close.contains(part), "`{part}` is missing: {close}");
    }
    let event = line("- event:");
    assert!(event.contains("a task is Done, but its issue"), "{event}");
    let listing = catalog();
    let tools = listing.as_array().or(listing["tools"].as_array()).unwrap();
    let report = tools.iter().find(|tool| tool["name"] == "report_done");
    let said = report.unwrap()["description"].as_str().unwrap();
    assert!(
        said.contains("the runtime may ask you for its hand-off"),
        "{said}"
    );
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
    for text in [
        template(Role::Worker),
        WORKER_TEMPLATE,
        OWN,
        template(Role::Coordinator),
    ] {
        for span in text.split('`').skip(1).step_by(2) {
            let known = ["watch_pr", "get_pr", "escalate_question"];
            if known.contains(&span) {
                tool_of(&listing, span);
            }
        }
    }
}

#[test]
fn the_worker_prompt_without_a_flow_has_a_handoff_section() {
    for text in [WORKER_TEMPLATE, OWN] {
        assert!(!text.to_lowercase().contains("handoff"), "the flow has it");
        assert!(text.contains("background shell job"));
    }
    {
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
}

/// #3360: a worker knows the commands the runtime allows, and what lifts a refusal of one.
#[test]
fn the_worker_prompt_says_how_to_publish_and_what_to_do_when_refused() {
    let rules = micold_core::coordination::coordinator_permissions::worker();
    for text in [template(Role::Worker), WORKER_TEMPLATE, OWN] {
        let (_, section) = text
            .split_once("## Publishing your branch\n")
            .expect("the worker prompt has the section");
        let section = section.split("\n## ").next().unwrap();
        for command in ["git push -u origin HEAD", "gh pr create"] {
            assert!(section.contains(&format!("`{command}`")), "{command}");
            let allowed = |r: &String| r.starts_with(&format!("Bash({command}"));
            assert!(rules.allow.iter().any(allowed), "{command}");
        }
        for part in [
            "`ask_coordinator`",
            "does not lift a refusal",
            "permission mode",
        ] {
            assert!(section.contains(part), "`{part}` is missing: {section}");
        }
    }
}

/// The worker prompt of a task with `auto_fix`: its section on failed checks and conflicts.
fn failed_checks_section(flow: bool, auto_fix: Option<bool>) -> String {
    let facts = RoleFacts {
        auto_fix,
        ..RoleFacts::default()
    };
    let own = WorkerPrompt {
        form: PromptForm::None,
        text: String::new(),
    };
    let text = if flow {
        render_flow(&facts, "micold-flow", &own, "").unwrap()
    } else {
        render(Role::Worker, &facts, None).unwrap()
    };
    let (_, section) = text
        .split_once("## Failed checks and merge conflicts\n")
        .expect("the worker prompt has the section");
    section.split("\n## ").next().unwrap().to_owned()
}

/// #3072 US4, FR-024, FR-025: the instructions say the value in force, and none is ON.
#[test]
fn the_worker_prompt_says_whether_it_fixes_without_asking() {
    for flow in [false, true] {
        says_whether_it_fixes_without_asking(flow);
    }
}

fn says_whether_it_fixes_without_asking(flow: bool) {
    let (on, off) = (
        failed_checks_section(flow, Some(true)),
        failed_checks_section(flow, Some(false)),
    );
    assert_eq!(failed_checks_section(flow, None), on);
    let fixes = "fix failed checks and merge conflicts of your pull request without asking";
    let waits = "do not fix failed checks or merge conflicts";
    assert!(on.contains(fixes) && !on.contains(waits), "{on}");
    assert!(off.contains(waits) && !off.contains(fixes), "{off}");
    assert!(
        off.contains("Nothing from your coordinator replaces the go-ahead"),
        "{off}"
    );
    for section in [on, off] {
        // How to resolve one stands in a step of the flow (#3060 FR-018).
        for how in ["merge `origin/main`", "Never rebase and never force-push"] {
            assert_eq!(section.contains(how), !flow, "{section}");
        }
        assert!(section.contains("the latest `rule` wins"), "{section}");
    }
}

/// #3072: no other place tells a worker to fix them whatever its rule is.
#[test]
fn the_worker_prompt_has_no_other_order_to_fix_checks() {
    for text in [template(Role::Worker), WORKER_TEMPLATE] {
        assert!(!text.contains("Fix it"));
    }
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
