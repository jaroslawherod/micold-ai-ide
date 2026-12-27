//! #3008 on kind: the web requests about a daemon's settings, a project's setup command and a
//! worktree's review that no other test of the kind suites makes. The daemon does the work of all
//! but one of them, so what each answer says is what a real daemon in its own container did; the
//! pull request's diff is the fake GitHub's, read by the orchestrator.

use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::ws::Ws;
use serde_json::{json, Value};

use crate::support::{cloned_project, map_project, ready, token_id, Api, DAEMONS, IDENTITY};

/// The branch and the token this test makes.
const NAME: &str = "web-requests";
const TOKEN: &str = "fake-good-web-requests-0123456789";
/// Not a value the fake Jira knows: it is stored and removed, never used.
const JIRA_TOKEN: &str = "web-requests-jira-0123456789";
/// Changes the seeded README and stays running until it is stopped.
const SETUP: &str = "echo a second line >> README.md; echo changed; sleep 600";

/// One request of `kind` to the daemon with `extra`'s fields, its reply not an error.
fn done(api: &Api, ws: &mut Ws, kind: &str, extra: Value) -> Value {
    api.check(send(ws, kind, extra), kind)
}

/// [`done`], the reply an error or not.
fn send(ws: &mut Ws, kind: &str, extra: Value) -> Value {
    let mut request = json!({"type":kind,"daemon":DAEMONS[0]});
    if let (Some(request), Value::Object(extra)) = (request.as_object_mut(), extra) {
        request.extend(extra);
    }
    ws.ask(request).expect(kind)
}

/// The signed-in client, once the daemon is online, and the project every test here works in.
fn opened(api: &Api) -> (Ws, String) {
    let mut ws = api.connect();
    api.wait_online(DAEMONS[0], Duration::from_secs(120));
    let project = cloned_project(api, &mut ws, DAEMONS[0], "https://github.com/octo/repo");
    (ws, project)
}

#[test]
fn a_worktrees_changes_are_made_read_commented_and_marked() {
    let Some(cluster) = cluster_or_skip("tokens::web_requests") else {
        return;
    };
    ready(&cluster);
    let api = Api::open(&cluster);
    let (mut ws, project) = opened(&api);
    let ws = &mut ws;
    // An earlier test's command would run in the new worktree.
    let command = |command: Value| json!({"project":project,"command":command});
    done(&api, ws, "set_project_setup", command(Value::Null));
    let created = done(
        &api,
        ws,
        "create_worktree",
        json!({"project":project,"branch":NAME,"from":"new"}),
    );
    let at = |extra: Value| {
        let mut at = json!({"project":project,"location":created["location"]});
        if let (Some(at), Value::Object(extra)) = (at.as_object_mut(), extra) {
            at.extend(extra);
        }
        at
    };

    // The setup command is read back, runs in the worktree and is stopped there.
    done(&api, ws, "set_project_setup", command(json!(SETUP)));
    let read = done(&api, ws, "get_project_setup", json!({"project":project}));
    assert_eq!(read["command"], SETUP, "{read}");
    done(&api, ws, "run_setup", at(json!({})));
    let state_of = |ws: &mut Ws, wanted: &str| {
        api.until(
            &format!("the setup run to be {wanted}"),
            Duration::from_secs(60),
            || {
                let run = send(ws, "open_setup", at(json!({})));
                let lines = run["lines"].as_array()?;
                (run["run"]["state"] == wanted && lines.contains(&json!("changed"))).then_some(())
            },
        );
    };
    state_of(ws, "running");
    done(&api, ws, "stop_setup", at(json!({})));
    state_of(ws, "stopped");
    done(&api, ws, "set_project_setup", command(Value::Null));

    // What it changed is listed, and its diff read.
    let listed = done(&api, ws, "list_changes", at(json!({})));
    assert_eq!(listed["branch"], NAME, "{listed}");
    assert_eq!(listed["files"][0]["path"], "README.md", "{listed}");
    let diff = done(&api, ws, "file_diff", at(json!({"path":"README.md"})));
    let lines = &diff["diff"]["hunks"][0]["lines"];
    let added = json!({"kind":"added","new":2,"text":"a second line"});
    assert_eq!(lines[1], added, "{diff}");

    // With no comment yet there is nothing to send, so the daemon refuses and starts no session.
    let refused = send(ws, "send_review", at(json!({})));
    assert_eq!(refused["type"], "error", "nothing to send: {refused}");

    // A comment and a mark are kept with the worktree.
    let comment = json!({"kind":"add","path":"README.md","side":"new","start":2,"end":2,
        "quote":["a second line"],"text":"why?"});
    done(&api, ws, "edit_review", at(json!({"edit":comment})));
    done(
        &api,
        ws,
        "set_reviewed",
        at(json!({"path":"README.md","reviewed":true})),
    );
    let review = done(&api, ws, "get_review", at(json!({})));
    assert_eq!(review["comments"][0]["text"], "why?", "{review}");
    assert_eq!(review["comments"][0]["status"], "draft", "{review}");
    let marks = json!([{"path":"README.md","current":true}]);
    assert_eq!(review["marks"], marks, "{review}");

    // One file of a pull request, with the token the project is mapped to.
    done(&api, ws, "update_settings", json!({"pull_requests":true}));
    let tokens = api.check(
        ws.ask(json!({"type":"add_github_token","name":NAME,"value":TOKEN,"owner":NAME}))
            .expect("add_github_token"),
        "add_github_token",
    );
    let token = token_id(&tokens, NAME);
    map_project(ws, IDENTITY, &token);
    let of_pr = done(
        &api,
        ws,
        "pr_file_diff",
        at(json!({"pr":30,"path":"src/z.rs"})),
    );
    assert_eq!(of_pr["pr"]["number"], 30, "{of_pr}");
    assert_eq!(
        of_pr["diff"]["hunks"][0]["lines"][1]["text"], "new",
        "{of_pr}"
    );
    // Removing the token removes the mapping: the project is as a later test expects it.
    api.check(
        ws.ask(json!({"type":"remove_github_token","token":token,"confirm":true}))
            .expect("remove_github_token"),
        "remove_github_token",
    );
}

#[test]
fn a_daemons_label_mapping_and_jira_token_are_kept_and_its_own_github_token_is_retired() {
    let Some(cluster) = cluster_or_skip("tokens::web_requests") else {
        return;
    };
    ready(&cluster);
    let api = Api::open(&cluster);
    let (mut ws, project) = opened(&api);
    let ws = &mut ws;

    let before = done(&api, ws, "get_label_mapping", json!({}));
    let entries = json!([{"label":NAME,"type":"fix"}]);
    done(&api, ws, "set_label_mapping", json!({"entries":entries}));
    let mapping = done(&api, ws, "get_label_mapping", json!({}));
    assert_eq!(mapping["entries"], entries, "{mapping}");
    done(
        &api,
        ws,
        "set_label_mapping",
        json!({"entries":before["entries"]}),
    );

    for (token, saved) in [(json!(JIRA_TOKEN), true), (Value::Null, false)] {
        let token = json!({"project":project,"token":token});
        done(&api, ws, "set_jira_token", token);
        let read = done(&api, ws, "get_jira_token", json!({"project":project}));
        assert_eq!(read["saved"], saved, "{read}");
    }

    // A daemon that is handed the orchestrator's tokens has none of its own.
    for (kind, extra) in [
        ("get_github_tokens", json!({})),
        ("set_github_tokens", json!({"enabled":true})),
        ("set_github_token", json!({"token":TOKEN})),
    ] {
        let refused = send(ws, kind, extra);
        assert_eq!(refused["reason"], "github_tokens_moved", "{refused}");
    }
    for reply in ws.replies() {
        for value in [JIRA_TOKEN, TOKEN] {
            assert!(!reply.contains(value), "a reply held a token: {reply}");
        }
    }
}
