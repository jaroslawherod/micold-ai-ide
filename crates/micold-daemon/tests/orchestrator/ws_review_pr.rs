//! #2061 M5e5 (contracts/review-ws.md *Pull requests*): over `/api/ws` a client lists a pull
//! request's files and marks them reviewed, both read through the daemon's own `gh` (a scripted
//! source here); a pull request's mark is current while it is on the file's change now.
// unix-only: the fixtures run `git` on temporary repositories.
#![cfg(unix)]

use micold_core::github::FakeIssueSource;
use micold_core::pull_request::{
    BranchPrState, BranchPullRequest, CheckStatus, DiffReadFailure, FakePullRequestSource,
};
use serde_json::{json, Value};

use crate::ws_github::{ask, linked_with, Scripted};
use crate::ws_session_control::project_and_root;

/// A pull request changing `src/a.rs` (its added line `line`) and adding `b.txt`.
fn diff(line: &str) -> String {
    format!(
        "diff --git a/src/a.rs b/src/a.rs\n\
index 1111111..2222222 100644\n\
--- a/src/a.rs\n\
+++ b/src/a.rs\n\
@@ -1 +1,2 @@\n\
 keep\n\
+{line}\n\
diff --git a/b.txt b/b.txt\n\
new file mode 100644\n\
index 0000000..3333333\n\
--- /dev/null\n\
+++ b/b.txt\n\
@@ -0,0 +1 @@\n\
+hello\n"
    )
}

fn scripted(prs: FakePullRequestSource) -> Option<Scripted> {
    Some(Scripted {
        issues: FakeIssueSource::new(),
        prs,
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pull_requests_files_are_listed_and_each_way_they_cannot_be_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let prs = FakePullRequestSource::new()
        .with_diff_answer(diff("new"))
        .with_diff_failure(DiffReadFailure::TooLarge);
    let (api, _daemon) = linked_with(dir.path(), scripted(prs), true).await;
    let mut ws = api.client().await;
    let (project, _root) = project_and_root(&mut ws).await;

    let listed = ask(&mut ws, 1, "list_pr_changes", &project, json!({"pr":30})).await;
    assert_eq!(listed["type"], "pr_change_list", "{listed}");
    assert_eq!(listed["total"], 2, "{listed}");
    assert_eq!(listed["omitted"], 0, "{listed}");
    assert_eq!(
        listed["files"][0],
        json!({"path":"b.txt","status":"added","untracked":false,"added":1,"removed":0,
               "binary":false,"large":false}),
        "{listed}"
    );
    assert_eq!(listed["files"][1]["path"], "src/a.rs", "{listed}");

    let large = ask(&mut ws, 2, "list_pr_changes", &project, json!({"pr":30})).await;
    assert_eq!(large["reason"], "pr_too_large", "{large}");
    let zero = ask(&mut ws, 3, "list_pr_changes", &project, json!({"pr":0})).await;
    assert_eq!(zero["reason"], "invalid_input", "{zero}");
    let nowhere = ask(&mut ws, 4, "list_pr_changes", "elsewhere", json!({"pr":30})).await;
    assert_eq!(nowhere["code"], "not_found", "{nowhere}");

    // Pull request status off: refused before `gh` is asked.
    let dir = tempfile::tempdir().unwrap();
    let (api, _daemon) =
        linked_with(dir.path(), scripted(FakePullRequestSource::new()), false).await;
    let mut ws = api.client().await;
    let (project, _root) = project_and_root(&mut ws).await;
    let off = ask(&mut ws, 1, "list_pr_changes", &project, json!({"pr":30})).await;
    assert_eq!(off["reason"], "github_disabled", "{off}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pull_requests_file_is_marked_on_its_change_and_goes_stale_when_the_pull_request_changes()
{
    let dir = tempfile::tempdir().unwrap();
    let prs = FakePullRequestSource::new()
        // set_reviewed reads the ids once and reuses them for `current`.
        .with_diff_answer(diff("new"))
        // get_review: unchanged, then changed, then unreadable.
        .with_diff_answer(diff("new"))
        .with_diff_answer(diff("other"))
        .with_diff_failure(DiffReadFailure::TooLarge)
        // set_reviewed of a file the pull request does not change.
        .with_diff_answer(diff("other"));
    let (api, _daemon) = linked_with(dir.path(), scripted(prs), true).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    // The project root has none: refused before any diff is read (none is scripted for it).
    let on_root = ask(
        &mut ws,
        8,
        "set_reviewed",
        &project,
        json!({"location":root,"path":"src/a.rs","reviewed":true,"pr":30}),
    )
    .await;
    assert_eq!(on_root["reason"], "invalid_input", "{on_root}");
    // The project root has no pull requests (W18): the marks go on a worktree's entry.
    let created = ask(
        &mut ws,
        9,
        "create_worktree",
        &project,
        json!({"branch":"spike","from":"new"}),
    )
    .await;
    let location = created["location"].as_str().unwrap().to_owned();
    let at = |mut extra: Value| {
        extra["location"] = json!(location);
        extra
    };

    let marked = ask(
        &mut ws,
        1,
        "set_reviewed",
        &project,
        at(json!({"path":"src/a.rs","reviewed":true,"pr":30})),
    )
    .await;
    assert_eq!(marked["type"], "review", "{marked}");
    assert_eq!(
        marked["marks"],
        json!([{"path":"src/a.rs","pr":30,"current":true}]),
        "{marked}"
    );
    let read = ask(&mut ws, 2, "get_review", &project, at(json!({}))).await;
    assert_eq!(read["marks"], marked["marks"], "{read}");
    let stale = ask(&mut ws, 3, "get_review", &project, at(json!({}))).await;
    assert_eq!(
        stale["marks"],
        json!([{"path":"src/a.rs","pr":30,"current":false}]),
        "{stale}"
    );
    let unknown = ask(&mut ws, 4, "get_review", &project, at(json!({}))).await;
    assert_eq!(
        unknown["marks"],
        json!([{"path":"src/a.rs","pr":30}]),
        "{unknown}"
    );

    let unchanged = ask(
        &mut ws,
        5,
        "set_reviewed",
        &project,
        at(json!({"path":"c.txt","reviewed":true,"pr":30})),
    )
    .await;
    assert_eq!(unchanged["reason"], "not_changed", "{unchanged}");

    // Unmarking reads no diff: none is scripted for it.
    let unmarked = ask(
        &mut ws,
        6,
        "set_reviewed",
        &project,
        at(json!({"path":"src/a.rs","reviewed":false,"pr":30})),
    )
    .await;
    assert_eq!(unmarked["marks"], json!([]), "{unmarked}");
}

/// Review A round 2: one pull request GitHub refuses leaves the next one's marks read.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_pull_request_leaves_the_next_ones_marks_current() {
    let dir = tempfile::tempdir().unwrap();
    let prs = FakePullRequestSource::new()
        // Marking 30, marking 31, and 31's answer reading 30's marks back.
        .with_diff_answer(diff("new"))
        .with_diff_answer(diff("new"))
        .with_diff_answer(diff("new"))
        // get_review: pull request 30 refused, 31 read.
        .with_diff_failure(DiffReadFailure::TooLarge)
        .with_diff_answer(diff("new"));
    let (api, _daemon) = linked_with(dir.path(), scripted(prs), true).await;
    let mut ws = api.client().await;
    let (project, _root) = project_and_root(&mut ws).await;
    let created = ask(
        &mut ws,
        1,
        "create_worktree",
        &project,
        json!({"branch":"spike","from":"new"}),
    )
    .await;
    let location = created["location"].clone();
    for (id, path, pr) in [(2, "src/a.rs", 30), (3, "b.txt", 31)] {
        let marked = ask(
            &mut ws,
            id,
            "set_reviewed",
            &project,
            json!({"location":location,"path":path,"reviewed":true,"pr":pr}),
        )
        .await;
        assert_eq!(marked["type"], "review", "{marked}");
    }
    let read = ask(
        &mut ws,
        4,
        "get_review",
        &project,
        json!({"location":location}),
    )
    .await;
    let marks = read["marks"].as_array().unwrap();
    assert!(
        marks.contains(&json!({"path":"src/a.rs","pr":30})),
        "{read}"
    );
    assert!(
        marks.contains(&json!({"path":"b.txt","pr":31,"current":true})),
        "{read}"
    );
}

/// `diff`, with its context line's leading space kept (the line continuations of `diff` strip it).
fn readable_diff(line: &str) -> String {
    diff(line).replace("\nkeep\n", "\n keep\n")
}

/// The head commit the scripted pull request is at.
fn head() -> String {
    "ab".repeat(20)
}

/// Pull request `number` of the branch `spike`, as the branch list answers it.
fn branch_pr(number: u64) -> BranchPullRequest {
    BranchPullRequest {
        number,
        title: "Parity".into(),
        url: format!("https://github.com/octo/repo/pull/{number}"),
        state: BranchPrState::Open,
        created_at: "2026-12-03T00:00:00Z".into(),
        base: "main".into(),
        head: head(),
        head_branch: "spike".into(),
        checks: CheckStatus::None,
    }
}

/// A worktree on the branch `spike`: its location.
async fn spike(ws: &mut crate::ws_support::Ws, project: &str) -> Value {
    let created = ask(
        ws,
        90,
        "create_worktree",
        project,
        json!({"branch":"spike","from":"new"}),
    )
    .await;
    created["location"].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pull_requests_file_diff_comes_with_its_head_and_each_way_it_cannot_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let prs = FakePullRequestSource::new()
        // The diff: the head before, the diff, the head after.
        .with_list_answer(vec![branch_pr(30)])
        .with_diff_answer(readable_diff("new"))
        .with_list_answer(vec![branch_pr(30)])
        // A file the pull request does not change: the head, the diff.
        .with_list_answer(vec![branch_pr(30)])
        .with_diff_answer(readable_diff("new"))
        // A pull request that is not the branch's.
        .with_list_answer(vec![]);
    let (api, _daemon) = linked_with(dir.path(), scripted(prs), true).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let location = spike(&mut ws, &project).await;
    let diff_of = |id: u64, extra: Value| {
        let mut extra = extra;
        extra["location"] = location.clone();
        (id, extra)
    };

    let (id, extra) = diff_of(1, json!({"pr":30,"path":"src/a.rs"}));
    let read = ask(&mut ws, id, "pr_file_diff", &project, extra).await;
    assert_eq!(read["type"], "pr_file_diff", "{read}");
    assert_eq!(
        read["pr"],
        json!({"number":30,"title":"Parity","head_branch":"spike","state":"open",
               "head_commit":head()}),
        "{read}"
    );
    let lines = &read["diff"]["hunks"][0]["lines"];
    assert_eq!(lines[1]["kind"], "added", "{read}");
    assert_eq!(lines[1]["text"], "new", "{read}");

    let (id, extra) = diff_of(2, json!({"pr":30,"path":"missing.rs"}));
    let outside = ask(&mut ws, id, "pr_file_diff", &project, extra).await;
    assert_eq!(outside["reason"], "not_in_pr", "{outside}");
    let (id, extra) = diff_of(3, json!({"pr":31,"path":"src/a.rs"}));
    let unknown = ask(&mut ws, id, "pr_file_diff", &project, extra).await;
    assert_eq!(unknown["reason"], "pr_not_found", "{unknown}");

    // Refused before the daemon is asked: none is scripted for these.
    let (id, extra) = diff_of(4, json!({"pr":0,"path":"src/a.rs"}));
    let zero = ask(&mut ws, id, "pr_file_diff", &project, extra).await;
    assert_eq!(zero["reason"], "invalid_input", "{zero}");
    let on_root = ask(
        &mut ws,
        5,
        "pr_file_diff",
        &project,
        json!({"location":root,"pr":30,"path":"src/a.rs"}),
    )
    .await;
    assert_eq!(on_root["reason"], "invalid_input", "{on_root}");
    let nowhere = ask(
        &mut ws,
        6,
        "pr_file_diff",
        &project,
        json!({"location":"elsewhere#","pr":30,"path":"src/a.rs"}),
    )
    .await;
    assert_eq!(nowhere["code"], "not_found", "{nowhere}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pushed_pull_request_while_its_diff_is_read_is_pr_moved() {
    let dir = tempfile::tempdir().unwrap();
    let mut moved = branch_pr(30);
    moved.head = "cd".repeat(20);
    let prs = FakePullRequestSource::new()
        .with_list_answer(vec![branch_pr(30)])
        .with_diff_answer(diff("new"))
        .with_list_answer(vec![moved]);
    let (api, _daemon) = linked_with(dir.path(), scripted(prs), true).await;
    let mut ws = api.client().await;
    let (project, _root) = project_and_root(&mut ws).await;
    let location = spike(&mut ws, &project).await;
    let read = ask(
        &mut ws,
        1,
        "pr_file_diff",
        &project,
        json!({"location":location,"pr":30,"path":"src/a.rs"}),
    )
    .await;
    assert_eq!(read["reason"], "pr_moved", "{read}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_comment_is_anchored_on_a_pull_request_and_its_send_reads_the_pull_request_first() {
    let dir = tempfile::tempdir().unwrap();
    let prs = FakePullRequestSource::new()
        // send_review 30 finds it; 31 is not the branch's.
        .with_list_answer(vec![branch_pr(30)])
        .with_list_answer(vec![]);
    let (api, daemon) = linked_with(dir.path(), scripted(prs), true).await;
    // The send would start a new session of the default CLI; one that is not installed refuses it
    // whatever another test put on PATH (a stand-in `claude` now starts structured, #2225).
    daemon
        .state
        .set_default_ai_cli(micold_core::session::AiCli::Pi)
        .unwrap();
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let location = spike(&mut ws, &project).await;
    let add = |pr: Value| {
        json!({"location":location,"edit":{"kind":"add","path":"src/a.rs","side":"new",
            "start":2,"end":2,"quote":["new"],"text":"why?","pr":pr}})
    };
    let anchor = json!({"number":30,"head_branch":"spike","head_commit":head()});

    let added = ask(&mut ws, 1, "edit_review", &project, add(anchor)).await;
    assert_eq!(added["type"], "review", "{added}");
    assert_eq!(added["comments"][0]["pr"], 30, "{added}");
    assert_eq!(added["comments"][0]["status"], "draft", "{added}");

    // The daemon checks the anchor: a head commit that is not a hash is refused.
    let bad = json!({"number":30,"head_branch":"spike","head_commit":"nothex"});
    let refused = ask(&mut ws, 2, "edit_review", &project, add(bad)).await;
    assert_eq!(refused["reason"], "invalid_input", "{refused}");
    let on_root = ask(
        &mut ws,
        3,
        "edit_review",
        &project,
        json!({"location":root,"edit":{"kind":"add","path":"a.txt","side":"new","start":1,
            "end":1,"quote":["one"],"text":"x","pr":{"number":30,"head_branch":"spike",
            "head_commit":head()}}}),
    )
    .await;
    assert_eq!(on_root["type"], "error", "{on_root}");

    // The pull request is read for the send; no session is running, so the send is refused and
    // the drafts stay.
    let sent = ask(
        &mut ws,
        4,
        "send_review",
        &project,
        json!({"location":location,"pr":30}),
    )
    .await;
    assert_eq!(sent["code"], "refused", "{sent}");
    assert_ne!(sent["reason"], "pr_not_found", "{sent}");
    let unknown = ask(
        &mut ws,
        5,
        "send_review",
        &project,
        json!({"location":location,"pr":31}),
    )
    .await;
    assert_eq!(unknown["reason"], "pr_not_found", "{unknown}");
    let zero = ask(
        &mut ws,
        6,
        "send_review",
        &project,
        json!({"location":location,"pr":0}),
    )
    .await;
    assert_eq!(zero["reason"], "invalid_input", "{zero}");
    let kept = ask(
        &mut ws,
        7,
        "get_review",
        &project,
        json!({"location":location}),
    )
    .await;
    assert_eq!(kept["comments"], added["comments"], "{kept}");
}
