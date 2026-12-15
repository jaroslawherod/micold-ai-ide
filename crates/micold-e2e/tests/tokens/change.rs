//! A running session uses the token its project maps now (#2614). The project is mapped to one
//! token, a session runs, and the settings change under it: another token is mapped by the
//! settings page's request, the mapped token's value is replaced. The session's own environment,
//! run through `git ls-remote` of the project's private repository, reaches the fake GitHub with
//! the new token each time, with no restart of the session.

use std::time::Duration;

use micold_e2e::env::cluster_or_skip;
use micold_e2e::ws::Ws;
use serde_json::json;

use crate::relay::{binding_files, default_location, session_environments, start_session, Ending};
use crate::resume::git_token_of_session;
use crate::support::{
    claude_sessions_lock, cloned_project, forget_tokens_of, ok, ready, token_id, Api, DAEMONS,
};

const FIRST: &str = "fake-good-initech-first-0123456789";
const SECOND: &str = "fake-good-initech-second-9876543210";
const REPLACED: &str = "fake-good-initech-replaced-5555555555";
const URL: &str = "https://github.com/initech/core";
const IDENTITY: &str = "remote:github.com/initech/core";

/// Maps the project to `token` by the settings page's request.
fn map(ws: &mut Ws, token: &str) {
    let mapped = ok(
        ws.ask(json!({"type":"update_project","project":IDENTITY,"patch":{"token":token}}))
            .expect("update_project"),
        "update_project",
    );
    assert_eq!(mapped["type"], "project_registry", "{mapped}");
}

#[test]
fn a_running_session_uses_the_token_its_project_maps_now() {
    let Some(cluster) = cluster_or_skip("tokens::change") else {
        return;
    };
    let _alone = claude_sessions_lock();
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[0];
    api.wait_online(daemon, Duration::from_secs(120));
    forget_tokens_of(&api, &mut ws, "initech");
    let mut add = |name: &str, value: &str| {
        ok(
            ws.ask(json!({"type":"add_github_token","name":name,"value":value,"owner":"initech"}))
                .expect("add_github_token"),
            "add_github_token",
        )
    };
    add("initech-first", FIRST);
    let list = add("initech-second", SECOND);
    let (first, second) = (
        token_id(&list, "initech-first"),
        token_id(&list, "initech-second"),
    );
    let project = cloned_project(&api, &mut ws, daemon, URL);
    // Two tokens fit the owner: the mapping says which the project uses.
    map(&mut ws, &first);
    let location = default_location(&api, &project);
    let session = start_session(&mut ws, daemon, &project, &location);
    let _ending = Ending {
        api: &api,
        daemon,
        sessions: vec![session],
    };
    api.until("the session's AI CLI", Duration::from_secs(60), || {
        (!binding_files(&cluster).is_empty()).then_some(())
    });
    assert!(
        session_environments(&cluster).contains("MICOLD_TASK_SOCK="),
        "a session started by the orchestrator has its task socket"
    );
    assert_eq!(git_token_of_session(&api, &cluster), FIRST);

    // Another token mapped, as the settings page does: the session's next git command uses it.
    map(&mut ws, &second);
    let used = api.until(
        "the session to use the new token",
        Duration::from_secs(30),
        || Some(git_token_of_session(&api, &cluster)).filter(|t| t == SECOND),
    );
    assert_eq!(used, SECOND);

    // The mapped token's value replaced.
    ok(
        ws.ask(
            json!({"type":"replace_github_token","token":second,"value":REPLACED,
            "owner":"initech"}),
        )
        .expect("replace_github_token"),
        "replace_github_token",
    );
    api.until(
        "the session to use the replaced value",
        Duration::from_secs(30),
        || Some(git_token_of_session(&api, &cluster)).filter(|t| t == REPLACED),
    );
}
