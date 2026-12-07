//! A token scoped to one repository, end to end (#1147, #1002 quickstart Part C): the project
//! `scoped/mine` is mapped (by owner) to `fake-good-only-scoped.mine`, which the fake GitHub opens
//! for that repository alone. A terminal of the project commits, pushes and pulls over HTTPS; git on
//! the other private repository `scoped/other` is refused; and once the token is removed, the same
//! terminal's push fails with the reason the daemon's credential helper gives.

use std::time::Duration;

use base64::Engine as _;
use micold_e2e::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::support::{cloned_project, ready, token_id, Api, DAEMONS};

const SCOPED: &str = "fake-good-only-scoped.mine";
const URL: &str = "https://github.com/scoped/mine";
const OTHER_URL: &str = "https://github.com/scoped/other";
/// Where the terminal's commands write their results: the daemon's own `/tmp`.
const OUT: &str = "/tmp/scoped-token.out";

/// Runs `script` in the terminal of `session`, then waits for the line `done <marker>` in `OUT`
/// and returns everything the script wrote there.
fn run(api: &Api, ws: &mut micold_e2e::ws::Ws, session: &str, serial: u64, script: &str) -> String {
    let marker = format!("done-{serial}");
    let line = format!("{{ {script}\necho {marker}; }} >>{OUT} 2>&1\n");
    ws.tell(json!({
        "type":"terminal_input","session":session,"serial":serial,
        "data":base64::engine::general_purpose::STANDARD.encode(line),
    }))
    .expect("terminal_input");
    api.until(
        &format!("the terminal to finish {marker}"),
        Duration::from_secs(90),
        || {
            let out = api.exec_daemon(0, &["sh", "-c", &format!("cat {OUT} 2>/dev/null")]);
            out.contains(&marker).then_some(out)
        },
    )
}

fn pushes_of(api: &Api, repo: &str) -> Vec<Value> {
    api.fake_pushes()
        .into_iter()
        .filter(|p| p["repo"] == repo)
        .collect()
}

#[test]
fn a_repository_scoped_token_works_for_its_repository_only() {
    let Some(cluster) = cluster_or_skip("tokens::scoped") else {
        return;
    };
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[0];
    api.wait_online(daemon, Duration::from_secs(120));

    let added = api.check(
        ws.ask(json!({"type":"add_github_token","name":"scoped-token","value":SCOPED,"owner":"scoped"}))
            .expect("add_github_token"),
        "add_github_token",
    );
    let project = cloned_project(&api, &mut ws, daemon, URL);
    // The clone itself is the token's first proof: the repository is private.
    assert!(
        api.git_tokens("scoped/mine").iter().all(|t| t == SCOPED),
        "{}",
        api.diagnostics()
    );
    let created = api.check(
        ws.ask(json!({"type":"create_session","daemon":daemon,"project":project,"location":format!("{project}#"),"kind":"terminal"}))
            .expect("create_session"),
        "create_session",
    );
    let session = created["session"]
        .as_str()
        .expect("a session id")
        .to_owned();
    api.check(
        ws.ask(json!({"type":"open_terminal","daemon":daemon,"session":session}))
            .expect("open_terminal"),
        "open_terminal",
    );

    // Steps 5 and 12: commit, push and pull over HTTPS succeed, and the fake saw the scoped token.
    let out = run(
        &api,
        &mut ws,
        &session,
        1,
        "git -c user.name=t -c user.email=t@example.com commit -q --allow-empty -m scoped \
         && git push -q origin HEAD:refs/heads/scoped-1147; echo push=$?; \
         git pull -q --no-rebase origin main; echo pull=$?",
    );
    assert!(out.contains("push=0") && out.contains("pull=0"), "{out}");
    let pushed = pushes_of(&api, "scoped/mine");
    assert_eq!(pushed.len(), 1, "{pushed:?}\n{}", api.diagnostics());
    assert_eq!(pushed[0]["ref"], "refs/heads/scoped-1147");
    assert_eq!(pushed[0]["token"], SCOPED);

    // Step 6 (US2-2): the token is refused on another private repository, which exists.
    let out = run(
        &api,
        &mut ws,
        &session,
        2,
        &format!("git ls-remote {OTHER_URL}; echo other=$?"),
    );
    assert!(
        !out.contains("other=0") && out.contains("other="),
        "git read another repository with the scoped token: {out}"
    );
    assert!(
        api.git_tokens("scoped/other").iter().all(|t| t == SCOPED),
        "only the scoped token was ever offered for it"
    );
    assert!(pushes_of(&api, "scoped/other").is_empty());

    // Step 8 (US3-1, FR-010): the token is removed; the terminal's next push fails and git says why.
    let id = token_id(&added, "scoped-token");
    api.check(
        ws.ask(json!({"type":"remove_github_token","token":id,"confirm":true}))
            .expect("remove_github_token"),
        "remove_github_token",
    );
    let out = run(
        &api,
        &mut ws,
        &session,
        3,
        "git -c user.name=t -c user.email=t@example.com commit -q --allow-empty -m after \
         && git push -q origin HEAD:refs/heads/scoped-1147-after; echo after=$?",
    );
    assert!(
        out.contains("after=") && !out.contains("after=0"),
        "a push after the token was removed succeeded: {out}"
    );
    assert!(
        out.contains("no GitHub token for this task") && out.contains("was removed"),
        "git does not say the token was removed: {out}"
    );
    assert_eq!(pushes_of(&api, "scoped/mine").len(), 1, "no second push");
    assert!(!out.contains(SCOPED), "the value is never printed");

    api.check(
        ws.ask(json!({"type":"end_session","daemon":daemon,"session":session}))
            .expect("end_session"),
        "end_session",
    );
}
