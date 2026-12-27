//! US4 (T047, T057): a coordinator finds, reads, files and comments on its project's GitHub issues
//! through the orchestrator's tools, with no token in its session. What it writes is on the fake
//! GitHub only after a user allowed its session to write to that repository: one allow covers the
//! session's later writes there, and no other repository or session (D29). Its own commits have the
//! runtime's author, and all of it holds after the orchestrator and its daemon restarted.

use std::sync::mpsc;
use std::time::Duration;

use micold_e2e::fleet::cluster::Cluster;
use micold_e2e::platform::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::restart::{resumed, seed};
use crate::rig::{bindings, clone_on_both, refusal, Running, Worker, SECOND_IDENTITY};
use crate::session::{alone, audited, run_in, set_author, set_token, stamp, AUTHOR};
use crate::support::{ready, restart_daemon, tools_in, Api, IDENTITY};

const REPO: &str = "octo/repo";
/// The author of a commit in a coordinator's state area (`state_area.rs`), as `log -1` prints it.
const RUNTIME: &str = "micold coordinator runtime <coordinator-runtime@micold.invalid>";

/// What the user does with the prompt a tool call opens.
#[derive(Clone, Copy)]
enum User {
    Allows,
    Declines,
    LeavesIt,
}

/// The prompt that shows every text of `shown`, once an open client is sent it; `None` when the call
/// ended first. A request a second keeps the socket's answers coming, so the wait always ends.
fn prompt_with(api: &Api, shown: &[&str], ended: &mpsc::Receiver<()>) -> Option<Value> {
    let mut client = api.connect();
    loop {
        client
            .tell(json!({"type":"list_daemons"}))
            .expect("a request");
        loop {
            let text = client.read_text().expect("the client's socket");
            let message: Value = serde_json::from_str(&text).unwrap_or_default();
            let found = message["items"].as_array().and_then(|items| {
                items.iter().find(|p| {
                    let text = p.to_string();
                    shown.iter().all(|s| text.contains(s))
                })
            });
            match found {
                Some(prompt) if message["type"] == json!("confirmations") => {
                    return Some(prompt.clone())
                }
                _ if !message["id"].is_null() => break,
                _ => {}
            }
        }
        if ended.recv_timeout(Duration::from_secs(1)) != Err(mpsc::RecvTimeoutError::Timeout) {
            return None;
        }
    }
}

/// Answers `prompt` as the user.
fn answer(api: &Api, prompt: &Value, allow: bool) {
    let reply = api
        .connect()
        .ask(
            json!({"type":"answer_confirmation","daemon":prompt["daemon"],
            "prompt":prompt["id"],"allow":allow}),
        )
        .expect("answer_confirmation");
    assert_ne!(reply["type"], "error", "answer_confirmation: {reply}");
}

/// Calls `tool` and does what `user` does with a prompt that shows every text of `shown`. The whole
/// result, and that prompt; `None` when the call ended without one.
fn with_a_user_watching(
    api: &Api,
    coordinator: &Running<'_>,
    tool: &str,
    arguments: &Value,
    shown: &[&str],
    user: User,
) -> (Value, Option<Value>) {
    // A client is open for as long as the call waits, and subscribed as the web client is: the
    // orchestrator holds a daemon's prompts only for subscribers, and with none there is nobody to
    // ask. The reply comes once it reads the daemons.
    let mut window = api.connect();
    let subscribed = window.ask(json!({"type":"subscribe"})).expect("subscribe");
    assert_eq!(subscribed["type"], "subscribed", "{subscribed}");
    let (done, ended) = mpsc::channel();
    std::thread::scope(|scope| {
        let asked = scope.spawn(move || {
            let prompt = prompt_with(api, shown, &ended)?;
            match user {
                User::Allows => answer(api, &prompt, true),
                User::Declines => answer(api, &prompt, false),
                User::LeavesIt => {}
            }
            Some(prompt)
        });
        let result = coordinator.tools.result(tool, arguments.clone());
        let _ = done.send(());
        (result, asked.join().expect("the user's client"))
    })
}

/// [`with_a_user_watching`] of a call that has to ask.
fn with_the_user(
    api: &Api,
    coordinator: &Running<'_>,
    tool: &str,
    arguments: &Value,
    shown: &[&str],
    user: User,
) -> (Value, Value) {
    let (result, prompt) = with_a_user_watching(api, coordinator, tool, arguments, shown, user);
    let prompt = prompt.unwrap_or_else(|| {
        panic!("{tool} opened no prompt that shows {shown:?}; it answered {result}")
    });
    (result, prompt)
}

/// A write that the session's earlier allow covers: it is sent, and the open client is shown no
/// prompt that names `text`. A prompt is declined, so the call ends.
fn unasked(
    api: &Api,
    coordinator: &Running<'_>,
    tool: &str,
    arguments: &Value,
    text: &str,
) -> Value {
    let (result, prompt) =
        with_a_user_watching(api, coordinator, tool, arguments, &[text], User::Declines);
    assert!(prompt.is_none(), "{tool} asked again: {prompt:?}");
    assert_eq!(result["isError"], json!(false), "{tool}: {result}");
    result["structuredContent"].clone()
}

/// The number of issues on the fake with `title`, and of comments with this `body`.
fn on_github(api: &Api, title: &str, body: &str) -> (usize, usize) {
    let count = |path: &str, key: &str, text: &str| {
        let rows = api.fake_control(path, None);
        rows.as_array().map_or(0, |rows| {
            rows.iter().filter(|r| r[key] == json!(text)).count()
        })
    };
    (
        count("/__issues", "title", title),
        count("/__comments", "body", body),
    )
}

fn numbers(listing: &Value) -> Vec<u64> {
    let rows = listing["issues"].as_array().cloned().unwrap_or_default();
    rows.iter().filter_map(|i| i["number"].as_u64()).collect()
}

fn outcome(result: &Value) -> &Value {
    &result["structuredContent"]["error"]["confirmation"]["outcome"]
}

/// The coordinator's session as [`run_in`] and [`seed`] name one.
fn own_session<'a>(cluster: &Cluster, api: &'a Api, name: &str) -> (Running<'a>, Worker) {
    let before = bindings(cluster);
    let coordinator = Running::start(cluster, api, name, &[IDENTITY]);
    let (daemon, binding) = bindings(cluster)
        .into_iter()
        .find(|b| !before.contains(b))
        .expect("the coordinator's binding file");
    let session = Worker {
        unit: coordinator.made.id.clone(),
        daemon,
        binding,
    };
    (coordinator, session)
}

#[test]
fn a_coordinator_finds_reads_files_and_comments_once_the_user_allows_it() {
    let Some(cluster) = cluster_or_skip("access::issues") else {
        return;
    };
    let _alone = alone();
    ready(&cluster);
    let api = Api::open(&cluster);
    clone_on_both(&api);
    let stamp = stamp();
    let name = format!("issues-{stamp}");
    set_token(&api, &name, &format!("fake-good-{name}"));
    set_author(&api, Some(AUTHOR));
    let (title, body) = (format!("Zebra {stamp}"), format!("It eats grass {stamp}"));
    let number = 5_000_000 + stamp % 1_000_000;
    api.fake_control(
        "/__issue",
        Some(&json!({"repo":REPO,"number":number,"title":title,"body":body,"labels":["animal"]})),
    );
    let coordinator = Running::start(&cluster, &api, &name, &[IDENTITY]);
    let tools = &coordinator.tools;

    let all = tools.call("list_issues", json!({"project":"repo"}));
    assert_eq!(all["repository"], json!("repo"), "{all}");
    assert!(numbers(&all).contains(&number), "{all}");
    assert!(all["complete"] == json!(true) && all["total_open"].as_u64() > Some(1));
    let found = tools.call(
        "list_issues",
        json!({"project":"repo","search":stamp.to_string()}),
    );
    assert_eq!(numbers(&found), [number], "{found}");
    assert_eq!(found["issues"][0]["title"], json!(title), "{found}");

    let read = tools.call("get_issue", json!({"project":"repo","number":number}));
    assert_eq!(
        [
            &read["title"],
            &read["body"],
            &read["state"],
            &read["labels"]
        ],
        [
            &json!(title),
            &json!(body),
            &json!("open"),
            &json!(["animal"])
        ],
        "{read}"
    );
    assert_eq!(read["comments"], json!([]), "{read}");

    // A filing: declined, then left alone and declined late, then allowed.
    let filed_title = format!("Giraffe {stamp}");
    let draft = json!({"project":"repo","title":filed_title,"body":"Too tall for the door"});
    let shown = ["repo", filed_title.as_str(), "Too tall for the door"];
    let ask = |user| with_the_user(&api, &coordinator, "create_issue", &draft, &shown, user);
    let filings = || on_github(&api, &filed_title, "").0;
    let (declined, _) = ask(User::Declines);
    assert_eq!(outcome(&declined), "declined", "{declined}");
    let (pending, prompt) = ask(User::LeavesIt);
    assert_eq!(outcome(&pending), "pending", "{pending}");
    assert_eq!(filings(), 0, "filed without an allow");
    answer(&api, &prompt, false);
    let mut late = draft.clone();
    late["confirmation_id"] = pending["structuredContent"]["error"]["confirmation"]["id"].clone();
    let late = tools.result("create_issue", late);
    assert_eq!(outcome(&late), "declined", "{late}");
    assert_eq!(filings(), 0, "filed after a late decline");
    let (allowed, _) = ask(User::Allows);
    assert_eq!(allowed["isError"], json!(false), "{allowed}");
    assert_eq!(filings(), 1, "filed once");
    let filed = allowed["structuredContent"]["number"]
        .as_u64()
        .unwrap_or_else(|| panic!("no number: {allowed}"));
    let url = allowed["structuredContent"]["url"].to_string();
    assert!(url.contains(&format!("{REPO}/issues/{filed}")), "{allowed}");

    // A comment on the issue just filed: the allow covers it.
    let comment = format!("Raise the door {stamp}");
    let draft = json!({"project":"repo","number":filed,"body":comment});
    unasked(&api, &coordinator, "comment_on_issue", &draft, &comment);
    assert_eq!(on_github(&api, "", &comment).1, 1, "the comment");
    let read = tools.call("get_issue", json!({"project":"repo","number":filed}));
    assert_eq!(read["comments"][0]["body"], json!(comment), "{read}");
    assert_eq!(read["comments_total"], json!(1), "{read}");

    // A project outside the selection: refused, and GitHub is not asked.
    let before = api.fake_rows().len();
    for (tool, arguments) in [
        ("list_issues", json!({"project":"second"})),
        ("get_issue", json!({"project":"second","number":1})),
        (
            "create_issue",
            json!({"project":"second","title":"t","body":"b"}),
        ),
        (
            "comment_on_issue",
            json!({"project":"second","number":1,"body":"b"}),
        ),
    ] {
        let refused = tools.result(tool, arguments);
        assert_eq!(
            refusal(&refused).0,
            "project_not_assigned",
            "{tool}: {refused}"
        );
    }
    let asked = api.fake_rows().split_off(before);
    let about: Vec<&Value> = asked
        .iter()
        .filter(|r| {
            r["path"]
                .as_str()
                .is_some_and(|p| p.contains("octo/second/issues"))
        })
        .collect();
    assert!(
        about.is_empty(),
        "{SECOND_IDENTITY} was asked about: {about:?}"
    );

    let actor = format!("coordinator:{}", coordinator.made.id);
    for action in ["issue.created", "issue.commented"] {
        let entries: Vec<_> = audited(&cluster, action)
            .into_iter()
            .filter(|(who, token, detail)| {
                *who == actor
                    && format!("{token} {detail}").contains(&name)
                    && detail.contains(&filed.to_string())
            })
            .collect();
        assert_eq!(entries.len(), 1, "{action}: {entries:?}");
    }
}

#[test]
fn an_allow_covers_one_session_and_one_repository() {
    let Some(cluster) = cluster_or_skip("access::issues") else {
        return;
    };
    let _alone = alone();
    ready(&cluster);
    let api = Api::open(&cluster);
    clone_on_both(&api);
    let stamp = stamp();
    let name = format!("allow-{stamp}");
    set_token(&api, &name, &format!("fake-good-{name}"));
    set_author(&api, Some(AUTHOR));
    let title = format!("Heron {stamp}");
    let number = 6_000_000 + stamp % 1_000_000;
    api.fake_control(
        "/__issue",
        Some(&json!({"repo":REPO,"number":number,"title":title,"body":"It fishes","labels":[]})),
    );
    let first = Running::start(&cluster, &api, &name, &[IDENTITY, SECOND_IDENTITY]);
    let number_text = number.to_string();
    let on = |text: &str| on_github(&api, text, text);

    // The session's first write is a comment: declined, left alone and declined late, then allowed.
    let comment = format!("By the lake {stamp}");
    let draft = json!({"project":"repo","number":number,"body":comment});
    let shown = [number_text.as_str(), title.as_str(), comment.as_str()];
    let ask = |user| with_the_user(&api, &first, "comment_on_issue", &draft, &shown, user);
    let (declined, _) = ask(User::Declines);
    assert_eq!(outcome(&declined), "declined", "{declined}");
    let (pending, prompt) = ask(User::LeavesIt);
    assert_eq!(outcome(&pending), "pending", "{pending}");
    answer(&api, &prompt, false);
    assert_eq!(on(&comment), (0, 0), "commented without an allow");
    let (allowed, _) = ask(User::Allows);
    assert_eq!(allowed["isError"], json!(false), "{allowed}");
    assert_eq!(on(&comment), (0, 1), "commented once");

    // The same session, the same repository: a filing asks nothing.
    let covered = format!("Covered {stamp}");
    let filing = |project: &str, title: &str| json!({"project":project,"title":title,"body":title});
    unasked(
        &api,
        &first,
        "create_issue",
        &filing("repo", &covered),
        &covered,
    );
    assert_eq!(on(&covered), (1, 0), "the filing under the approval");

    // Another repository, and another coordinator's session on the same one, ask.
    let elsewhere = format!("Elsewhere {stamp}");
    let (declined, _) = with_the_user(
        &api,
        &first,
        "create_issue",
        &filing("second", &elsewhere),
        &["second", &elsewhere],
        User::Declines,
    );
    assert_eq!(outcome(&declined), "declined", "{declined}");
    let second = Running::start(&cluster, &api, &format!("other-{stamp}"), &[IDENTITY]);
    let stranger = format!("Stranger {stamp}");
    let (declined, _) = with_the_user(
        &api,
        &second,
        "create_issue",
        &filing("repo", &stranger),
        &["repo", &stranger],
        User::Declines,
    );
    assert_eq!(outcome(&declined), "declined", "{declined}");
    assert_eq!((on(&elsewhere), on(&stranger)), ((0, 0), (0, 0)));
}

#[test]
fn a_coordinators_commits_and_issue_tools_outlive_a_restart() {
    let Some(cluster) = cluster_or_skip("access::issues") else {
        return;
    };
    let _alone = alone();
    ready(&cluster);
    let api = Api::open(&cluster);
    clone_on_both(&api);
    let stamp = stamp();
    set_token(
        &api,
        &format!("area-{stamp}"),
        &format!("fake-good-area-{stamp}"),
    );
    // A project's author, which the coordinator's own commits must not have.
    set_author(&api, Some(AUTHOR));
    let (coordinator, session) = own_session(&cluster, &api, &format!("area-{stamp}"));

    let title = format!("Before the restart {stamp}");
    let (filed, _) = with_the_user(
        &api,
        &coordinator,
        "create_issue",
        &json!({"project":"repo","title":title,"body":"Not here yet"}),
        &[&title, "Not here yet"],
        User::Allows,
    );
    assert_eq!(filed["isError"], json!(false), "{filed}");

    let commit = "git commit --allow-empty -qm own && git log -1 --format='%an <%ae>|%cn <%ce>'";
    let as_the_runtime = (true, format!("{RUNTIME}|{RUNTIME}"));
    let before = run_in(&cluster, &session, commit);
    let (_, at) = run_in(&cluster, &session, "pwd -P");
    seed(&api, &session);
    // The approval is the orchestrator's: both processes that serve the tools start anew.
    cluster
        .restart_orchestrator()
        .expect("restart the orchestrator container");
    api.wait_online(&session.daemon, Duration::from_secs(180));
    restart_daemon(&api, &session.daemon);
    api.wait_online(&session.daemon, Duration::from_secs(180));
    let again = resumed(&api, &session, &at);
    let after = run_in(&cluster, &again, commit);
    assert_eq!(
        (before, after),
        (as_the_runtime.clone(), as_the_runtime),
        "the author of the coordinator's own commit, before and after the restart"
    );

    let (tools, forward) = tools_in(&cluster, &api, &again.daemon, &again.binding);
    let resumed = coordinator.with_tools(tools, forward);
    let listed = resumed.tools.call("list_issues", json!({"project":"repo"}));
    assert!(!numbers(&listed).is_empty(), "{listed}");
    let title = format!("After the restart {stamp}");
    let draft = json!({"project":"repo","title":title,"body":"Still here"});
    let filed = unasked(&api, &resumed, "create_issue", &draft, &title);
    let number = &filed["number"];
    let comment = format!("And commenting {stamp}");
    let draft = json!({"project":"repo","number":number,"body":comment});
    unasked(&api, &resumed, "comment_on_issue", &draft, &comment);
    assert_eq!(on_github(&api, &title, &comment), (1, 1));
    let read = resumed
        .tools
        .call("get_issue", json!({"project":"repo","number":number}));
    assert_eq!(read["comments"][0]["body"], json!(comment), "{read}");
}
