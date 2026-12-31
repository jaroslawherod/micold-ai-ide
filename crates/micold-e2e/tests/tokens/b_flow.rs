//! Sub-epic B end to end (#2126 M7, T058, FR-021, SC-003, SC-004): two projects of two owners, each
//! mapped to its own token by owner. The fake's private repositories answer git only to a
//! `fake-good*` token, so a clone that works proves the daemon got a token, and the fake's log says
//! which one. Never another project's, never a value in a reply or a process.

use std::collections::BTreeSet;
use std::time::Duration;

use base64::Engine as _;
use micold_e2e::platform::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::support::{cloned_project, ready, Api, DAEMONS};

const ACME: &str = "fake-good-acme-0123456789";
const GLOBEX: &str = "fake-good-globex-9876543210";
const ACME_URL: &str = "https://github.com/acme/lib";
const GLOBEX_URL: &str = "https://github.com/globex/app";
/// How a held token names its project: without the daemon the project's id starts with.
const ACME_PROJECT: &str = "remote:github.com/acme/lib";
const GLOBEX_PROJECT: &str = "remote:github.com/globex/app";

/// The tokens `daemon` holds for this test's two projects. The daemon is the suite's: a token it
/// holds for another test's project is not counted.
fn held(api: &Api, daemon: &str) -> Vec<Value> {
    let mut ws = api.connect();
    let reply = ws
        .ask(json!({"type":"get_held_tokens","daemon":daemon}))
        .expect("get_held_tokens");
    assert_eq!(reply["type"], "held_tokens", "{reply}");
    let mut tokens = reply["tokens"].as_array().expect("tokens").clone();
    tokens.retain(|t| t["project"] == ACME_PROJECT || t["project"] == GLOBEX_PROJECT);
    tokens
}

/// The task sockets `daemon`'s processes name in their environment, for the tasks in `rows` only:
/// the daemon is the suite's, and another test's task may hold its socket.
fn sockets_of(api: &Api, rows: &[Value]) -> BTreeSet<String> {
    const PAIRS: &str = r#"for p in /proc/[0-9]*; do
  e=$(tr '\0' '\n' < $p/environ 2>/dev/null)
  id=$(printf '%s\n' "$e" | sed -n 's/^MICOLD_TASK_ID=//p')
  sock=$(printf '%s\n' "$e" | sed -n 's/^MICOLD_TASK_SOCK=//p')
  [ -n "$id" ] && [ -n "$sock" ] && echo "$id $sock"
done; true"#;
    api.exec_daemon(0, &["sh", "-c", PAIRS])
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter(|(id, _)| rows.iter().any(|r| r["task"] == *id))
        .map(|(_, sock)| sock.to_owned())
        .collect()
}

/// Which of `sockets` are sockets in daemon 0 now, one per line.
fn present(api: &Api, sockets: &BTreeSet<String>) -> String {
    let mut command = vec![
        "sh",
        "-c",
        r#"for s; do [ -S "$s" ] && echo "$s"; done; true"#,
        "sh",
    ];
    command.extend(sockets.iter().map(String::as_str));
    api.exec_daemon(0, &command)
}

/// Every git request for `repo` carried `own` and nothing else, and there were some.
fn only_own(api: &Api, repo: &str, own: &str, at_least: usize) -> usize {
    let tokens = api.git_tokens(repo);
    assert!(
        tokens.len() >= at_least,
        "git asked the fake for {repo} {} times, expected {at_least}\n{}",
        tokens.len(),
        api.diagnostics()
    );
    assert!(
        tokens.iter().all(|t| t == own),
        "{repo} saw a token that is not its own: {tokens:?}\n{}",
        api.diagnostics()
    );
    tokens.len()
}

#[test]
fn each_project_clones_fetches_and_works_with_its_own_token() {
    let Some(cluster) = cluster_or_skip("tokens::b_flow") else {
        return;
    };
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[0];
    api.wait_online(daemon, Duration::from_secs(120));

    for (name, value, owner) in [
        ("acme-token", ACME, "acme"),
        ("globex-token", GLOBEX, "globex"),
    ] {
        api.check(
            ws.ask(json!({"type":"add_github_token","name":name,"value":value,"owner":owner}))
                .expect("add_github_token"),
            name,
        );
    }

    // Clone: the private repositories only open to a token, and each to its own (US7, FR-021).
    let acme = cloned_project(&api, &mut ws, daemon, ACME_URL);
    let globex = cloned_project(&api, &mut ws, daemon, GLOBEX_URL);
    let acme_clone = only_own(&api, "acme/lib", ACME, 1);
    let globex_clone = only_own(&api, "globex/app", GLOBEX, 1);

    // Forgetting a project leaves its clone, and adding it again finds it there: git is not asked.
    // The fetch is proved below, from a terminal.
    api.check(
        ws.ask(json!({"type":"forget_project","daemon":daemon,"project":acme}))
            .expect("forget_project"),
        "forget_project",
    );
    // `cloned_project` reuses a listed project: wait until the forgotten one has left the list, so
    // the next call adds it again.
    api.until(
        "the forgotten project to leave the list",
        Duration::from_secs(60),
        || {
            let reply = api.connect().ask(json!({"type":"subscribe"})).ok()?;
            let rows = reply["snapshot"]["projects"].as_array()?.clone();
            (!rows.iter().any(|p| p["id"] == json!(acme))).then_some(())
        },
    );
    let acme = cloned_project(&api, &mut ws, daemon, ACME_URL);
    only_own(&api, "acme/lib", ACME, acme_clone);
    only_own(&api, "globex/app", GLOBEX, globex_clone);

    // A worktree from an issue (FR-021, #2126 M10): the issue list is read through the orchestrator
    // with acme's own token, and the worktree is made from one of the issues it lists.
    api.check(
        ws.ask(json!({"type":"update_settings","daemon":daemon,"pull_requests":true,"github_issues":true}))
            .expect("update_settings"),
        "update_settings",
    );
    let graphql_before = api.fake_authorizations("/graphql").len();
    let issues = api.check(
        ws.ask(json!({"type":"list_issues","daemon":daemon,"project":acme}))
            .expect("list_issues"),
        "list_issues",
    );
    assert_eq!(issues["type"], "issues", "{issues}");
    let issue = issues["issues"]
        .as_array()
        .and_then(|rows| rows.iter().find(|i| i["number"] == 7))
        .unwrap_or_else(|| panic!("issue #7 listed: {issues}"))
        .clone();
    let reads = api.fake_authorizations("/graphql");
    assert!(
        reads.len() > graphql_before
            && reads[graphql_before..]
                .iter()
                .all(|a| a.contains(ACME) && !a.contains(GLOBEX)),
        "acme's issue read must carry acme's token and no other: {:?}\n{}",
        &reads[graphql_before.min(reads.len())..],
        api.diagnostics()
    );
    let branch = format!("issue-{}-slow-start", issue["number"]);
    // A terminal in each of three locations: the project, the issue's worktree, the other project.
    let worktree = api.check(
        ws.ask(json!({"type":"create_worktree","daemon":daemon,"project":acme,"branch":branch,"from":"new"}))
            .expect("create_worktree"),
        "create_worktree",
    );
    assert_eq!(worktree["type"], "worktree_created", "{worktree}");
    let worktree = worktree["location"]
        .as_str()
        .expect("a location")
        .to_owned();
    let mut sessions = Vec::new();
    for (project, location) in [
        (acme.clone(), format!("{acme}#")),
        (acme.clone(), worktree),
        (globex.clone(), format!("{globex}#")),
    ] {
        let created = api.check(
            ws.ask(json!({"type":"create_session","daemon":daemon,"project":project,"location":location,"kind":"terminal"}))
                .expect("create_session"),
            "create_session",
        );
        assert_eq!(created["type"], "session_created", "{created}");
        sessions.push(
            created["session"]
                .as_str()
                .expect("a session id")
                .to_owned(),
        );
    }

    // Fetch: a terminal of the project runs `git fetch` with its task's token, the only credential
    // it holds. The fake's log grows, and every new request carried the project's own token.
    let before = api.git_tokens("acme/lib").len();
    let opened = api.check(
        ws.ask(json!({"type":"open_terminal","daemon":daemon,"session":sessions[0]}))
            .expect("open_terminal"),
        "open_terminal",
    );
    assert_eq!(opened["type"], "terminal_opened", "{opened}");
    ws.tell(json!({
        "type":"terminal_input","session":sessions[0],"serial":1,
        "data":base64::engine::general_purpose::STANDARD.encode("git fetch origin\n"),
    }))
    .expect("terminal_input");
    api.until(
        "the terminal's git fetch to reach the fake",
        Duration::from_secs(60),
        || (api.git_tokens("acme/lib").len() > before).then_some(()),
    );
    only_own(&api, "acme/lib", ACME, before + 1);
    only_own(&api, "globex/app", GLOBEX, globex_clone);

    // FR-017: the daemon reports three tasks, each with the token of its project, no value.
    let rows = held(&api, daemon);
    let of = |project: &str, name: &str| {
        rows.iter()
            .filter(|r| r["project"] == project && r["name"] == name)
            .count()
    };
    assert_eq!(rows.len(), 3, "three tasks hold a token: {rows:?}");
    assert_eq!(of(ACME_PROJECT, "acme-token"), 2, "{rows:?}");
    assert_eq!(of(GLOBEX_PROJECT, "globex-token"), 1, "{rows:?}");
    only_own(&api, "acme/lib", ACME, acme_clone);

    // SC-003: no reply, log, argv or environment held a value.
    let mut haystacks: Vec<(String, String)> = ws
        .replies()
        .iter()
        .map(|r| ("a client reply".to_owned(), r.clone()))
        .collect();
    haystacks.push(("daemon argv and environment".into(), api.scan_processes(0)));
    for daemon in *DAEMONS {
        haystacks.push((
            format!("{daemon} log"),
            micold_e2e::fleet::daemons::logs(&cluster, daemon, false).expect("log"),
        ));
    }
    haystacks.push((
        "orchestrator log".into(),
        cluster.logs("orchestrator", false).expect("log"),
    ));
    assert!(
        !haystacks[haystacks.len() - 4].1.is_empty(),
        "the process scan reached nothing"
    );
    for (what, text) in &haystacks {
        for value in [ACME, GLOBEX] {
            assert!(!text.contains(value), "{what} holds a token value");
        }
    }

    // SC-004: ending the sessions ends the tasks, and no socket of theirs stays.
    let sockets = sockets_of(&api, &rows);
    assert_eq!(
        sockets.len(),
        3,
        "a socket per task: {sockets:?} for {rows:?}"
    );
    assert_eq!(present(&api, &sockets).lines().count(), 3, "{sockets:?}");
    for session in &sessions {
        api.check(
            ws.ask(json!({"type":"end_session","daemon":daemon,"session":session}))
                .expect("end_session"),
            "end_session",
        );
    }
    api.until(
        "the held tokens to be released",
        Duration::from_secs(60),
        || held(&api, daemon).is_empty().then_some(()),
    );
    assert_eq!(present(&api, &sockets), "", "a task socket is left");
}
