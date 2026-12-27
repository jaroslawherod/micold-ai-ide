//! The harness additions of a project's workers (#2996, FR-023), on kind with the pinned CLI, as far as a session shows them
//! without a turn of a model (research R12): the CLI here is signed out.

use std::path::Path;
use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::mcp_tools::{binding_files_in, on_daemon};
use serde_json::{json, Value};

use crate::crew::Crew;
use crate::proposals::Tuned;
use crate::rows::STARTS;
use crate::support::{claude_sessions_lock, Api, IDENTITY};

/// How long the CLI may take to load what it was started with.
const LOADED: Duration = Duration::from_secs(60);
const INSTRUCTIONS: &str = "Name the ticket in each commit.";

/// The text of an addition that leaves `mark` in the home of the daemon.
fn leaves(mark: &str) -> String {
    format!("echo here >\"$HOME/{mark}\"")
}

/// T093, US6.1: one confirmed addition of each kind is in the next worker's session: the skill is in the CLI's answer to
/// `initialize`, the hook and the MCP server ran, the instructions are an argument, and the worktree has no file of them.
#[test]
fn a1_a_worker_has_each_confirmed_addition() {
    let Some(cluster) = cluster_or_skip("workers::a1") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    // Takes the project's values away at its end.
    let _tuned = Tuned::with_largest(&api, &cluster, "3Gi");
    let crew = Crew::start(&api, "e2e-a1");
    let command = json!({"type": "command", "command": leaves("added-hook"), "timeout": 20});
    let hook = json!({"hooks": {"SessionStart": [{"hooks": [command]}]}});
    let server = format!("{}; cat >/dev/null", leaves("added-server"));
    let server = json!({"command": "/bin/sh", "args": ["-c", server]});
    let skill = "---\ndescription: How the tests run\n---\nRun them with mise.\n";
    for (setting, value) in [
        ("instructions", INSTRUCTIONS.to_owned()),
        ("skill:run-tests", skill.to_owned()),
        ("hook:begin", hook.to_string()),
        ("mcp_server:db", server.to_string()),
    ] {
        let made = crew.propose(json!({"setting": setting, "value": value}));
        crew.confirm(&made);
    }
    let (unit, daemon) = crew.run_task(&crew.enqueue("one"), STARTS);

    // The file is named after the session.
    let binding = binding_files_in(&cluster, &daemon).remove(0);
    let session = Path::new(&binding)
        .file_stem()
        .and_then(|name| name.to_str());
    let open = json!({"type": "open_transcript", "daemon": daemon, "project": IDENTITY,
        "session": session});
    let known = api.until("the added skill", LOADED, || {
        let opened = api.try_connect()?.ask(open.clone()).ok()?;
        let all = opened["commands"].as_array()?.clone();
        all.into_iter()
            .find(|one| one["name"] == "project-additions:run-tests")
    });
    assert_eq!(known["kind"], "skill", "{known}");
    for mark in ["added-hook", "added-server"] {
        let look = format!("cat \"$HOME/{mark}\" 2>/dev/null");
        api.until(mark, LOADED, || {
            (on_daemon(&cluster, &daemon, &look).trim() == "here").then_some(())
        });
    }
    let arguments = crew.in_worktree(&daemon, "tr '\\0' '\\n' <$p/cmdline");
    let given = arguments.split("--append-system-prompt\n").nth(1);
    let given = given.unwrap_or_else(|| panic!("no instructions: {arguments}"));
    assert!(given.contains(INSTRUCTIONS), "{arguments}");
    let changed = crew.in_worktree(&daemon, "git status --porcelain; echo end");
    assert_eq!(changed.trim(), "end", "the worktree is clean");
    let shown = crew.diagnostics(&unit);
    let settings = shown["settings"].as_array().expect("its settings");
    let all = settings.iter();
    let out: Vec<&Value> = all.filter(|one| one["mark"] == "not_in_effect").collect();
    assert_eq!(out, Vec::<&Value>::new(), "{shown}");
    let has = |name: &str| settings.iter().any(|one| one["setting"] == name);
    assert!(has("skill:run-tests") && has("instructions"), "{shown}");
}
