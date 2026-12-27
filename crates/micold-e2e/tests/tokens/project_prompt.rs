//! #2277 M3 T032 (US4, FR-016, FR-017, SC-006) on kind: a default prompt set for a project in the
//! orchestrator's registry is the prompt its next new session is prefilled with, in place of the
//! daemon-wide default; one the orchestrator refuses is not stored and changes nothing; cleared, the
//! daemon-wide default applies again. Seen as the web client sees it, through
//! `render_prompt_template` for the project's root location.

use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::ws::Ws;
use serde_json::{json, Value};

use crate::support::{cloned_project, ready, Api, DAEMONS};

const URL: &str = "https://github.com/olden/repo";
const IDENTITY: &str = "remote:github.com/olden/repo";
const DAEMON_TEMPLATE: &str = "Daemon default: {issue_title}";
const PROJECT_PROMPT: &str = "Project default: {issue_title}";

/// The text a new session of `project` is prefilled with, for issue title `Crash`.
fn prefilled(api: &Api, ws: &mut Ws, daemon: &str, project: &str) -> Option<String> {
    let reply = api.check(
        ws.ask(
            json!({"type":"render_prompt_template","daemon":daemon,"project":project,
            "location":format!("{project}#"),"issue_title":"Crash"}),
        )
        .expect("render_prompt_template"),
        "render_prompt_template",
    );
    assert_eq!(reply["type"], "rendered_prompt", "{reply}");
    reply["text"].as_str().map(str::to_owned)
}

fn set_prompt(ws: &mut Ws, prompt: Value) -> Value {
    ws.ask(json!({"type":"update_project","project":IDENTITY,"patch":{"default_prompt":prompt}}))
        .expect("update_project")
}

#[test]
fn a_project_default_prompt_is_what_its_next_session_is_prefilled_with() {
    let Some(cluster) = cluster_or_skip("tokens::project_prompt") else {
        return;
    };
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[0];
    api.wait_online(daemon, Duration::from_secs(120));
    let project = cloned_project(&api, &mut ws, daemon, URL);
    api.check(
        ws.ask(json!({"type":"update_settings","daemon":daemon,
            "default_prompt_template":DAEMON_TEMPLATE}))
            .expect("update_settings"),
        "update_settings",
    );
    assert_eq!(
        prefilled(&api, &mut ws, daemon, &project).as_deref(),
        Some("Daemon default: Crash"),
        "no project prompt: the daemon-wide default"
    );

    let saved = api.check(set_prompt(&mut ws, json!(PROJECT_PROMPT)), "update_project");
    let row = saved["projects"]
        .as_array()
        .and_then(|rows| rows.iter().find(|p| p["identity"] == IDENTITY).cloned())
        .unwrap_or_else(|| panic!("no {IDENTITY}: {saved}"));
    assert_eq!(row["default_prompt"], PROJECT_PROMPT, "{row}");
    assert_eq!(
        prefilled(&api, &mut ws, daemon, &project).as_deref(),
        Some("Project default: Crash"),
        "SC-006: the project's prompt is the prefill\n{}",
        api.diagnostics()
    );

    // Refused: nothing is stored, the prefill is unchanged.
    let refused = set_prompt(&mut ws, json!("Fix {nope}"));
    assert_eq!(refused["type"], "error", "{refused}");
    assert_eq!(refused["reason"], "unknown_placeholder", "{refused}");
    assert_eq!(
        prefilled(&api, &mut ws, daemon, &project).as_deref(),
        Some("Project default: Crash")
    );

    // Cleared: the daemon-wide default again.
    api.check(set_prompt(&mut ws, Value::Null), "update_project");
    assert_eq!(
        prefilled(&api, &mut ws, daemon, &project).as_deref(),
        Some("Daemon default: Crash")
    );
}
