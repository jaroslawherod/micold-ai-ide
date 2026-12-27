//! #2126 M8 T066 (US8, FR-023, FR-026) on kind: a project's Jira settings edited in the
//! orchestrator's registry reach the daemon with the project's next work order, and the daemon
//! applies them. Seen from outside through a Jira read: before the edit the project has no Jira
//! connection (`not_connected`); after the edit and one worktree order it has one and lacks only the
//! token that stays on the daemon (`no_token`). No Jira site is contacted on either answer.

use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::support::{cloned_project, ready, Api, DAEMONS};

const PUBLIC_URL: &str = "https://github.com/olden/repo";
const PUBLIC: &str = "remote:github.com/olden/repo";

#[test]
fn a_jira_edit_reaches_the_daemon_with_the_next_work_order() {
    let Some(cluster) = cluster_or_skip("tokens::settings") else {
        return;
    };
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[1];
    api.wait_online(daemon, Duration::from_secs(120));
    let project = cloned_project(&api, &mut ws, daemon, PUBLIC_URL);
    api.check(
        ws.ask(json!({"type":"update_settings","daemon":daemon,"jira":true}))
            .expect("update_settings"),
        "update_settings",
    );
    let tickets = |ws: &mut micold_e2e::platform::ws::Ws| -> Value {
        ws.ask(json!({"type":"list_tickets","daemon":daemon,"project":project}))
            .expect("list_tickets")
    };
    let before = tickets(&mut ws);
    assert_eq!(before["reason"], "not_connected", "{before}");

    let jira = json!({"connection":{"site":"https://olden.atlassian.net","project_key":"OLD",
        "email":"dev@olden.test"},"base_url":"https://jira.olden.test"});
    let saved = api.check(
        ws.ask(json!({"type":"update_project","project":PUBLIC,"patch":{"jira":jira}}))
            .expect("update_project"),
        "update_project",
    );
    let row = saved["projects"]
        .as_array()
        .and_then(|rows| rows.iter().find(|p| p["identity"] == PUBLIC).cloned())
        .unwrap_or_else(|| panic!("no {PUBLIC}: {saved}"));
    assert_eq!(row["jira"], jira, "{row}");
    // #2279: the saved settings reach the daemon with the ticket list itself, before any order.
    let still = tickets(&mut ws);
    assert_eq!(
        still["reason"], "no_token",
        "the registry's connection is pushed before the read: {still}"
    );

    let made = api.check(
        ws.ask(
            json!({"type":"create_worktree","daemon":daemon,"project":project,
            "branch":"m8-jira-settings","from":"new"}),
        )
        .expect("create_worktree"),
        "create_worktree",
    );
    assert_eq!(made["type"], "worktree_created", "{made}");
    let after = tickets(&mut ws);
    assert_eq!(
        after["reason"],
        "no_token",
        "the order's connection is applied: {after}\n{}",
        api.diagnostics()
    );
}
