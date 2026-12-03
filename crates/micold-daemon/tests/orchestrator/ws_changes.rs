//! #2098 T015 (FR-006, contracts/changes-ws.md): over `/api/ws` a signed-in client reads a
//! location's changed files and one file's diff through the orchestrator, and each way the read
//! cannot be answered is refused with a code or reason the client translates.
// unix-only: the fixtures run `git` on temporary repositories.
#![cfg(unix)]

use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::{git, init_repo};
use crate::ws_session_control::project_and_root;
use crate::ws_support::{Api, Ws};

/// A repository with a commit, a worktree `alpha` holding a new file and a changed `a.txt`, and
/// an untracked file at the root; linked as daemon `d1`.
async fn linked(dir: &std::path::Path) -> (Api, crate::linked_daemon::Daemon) {
    init_repo(dir);
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", "second"]);
    std::fs::write(dir.join("loose.txt"), "z\n").unwrap();
    let api = Api::start().await;
    let daemon = api.daemon("d1", catalog(dir, vec![])).await;
    (api, daemon)
}

/// Creates the worktree `alpha` through the API and gives it a new file and a changed `a.txt`;
/// its location id and directory.
async fn alpha(ws: &mut Ws, project: &str) -> (String, std::path::PathBuf) {
    let created = ask(
        ws,
        50,
        "create_worktree",
        project,
        json!({"branch":"alpha","from":"new"}),
    )
    .await;
    let location = created["location"].as_str().expect("a location").to_owned();
    let root = std::path::PathBuf::from(project.rsplit_once(':').unwrap().1);
    let out = std::process::Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .current_dir(&root)
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let dir = text
        .lines()
        .filter_map(|l| l.strip_prefix("worktree "))
        .find(|p| p.ends_with("alpha"))
        .map(std::path::PathBuf::from)
        .expect("alpha's directory");
    std::fs::write(dir.join("new.txt"), "x\ny\n").unwrap();
    std::fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
    (location, dir)
}

async fn ask(ws: &mut Ws, id: u64, kind: &str, project: &str, extra: Value) -> Value {
    let mut request = json!({"id":id,"type":kind,"daemon":"d1","project":project});
    if let (Some(request), Some(extra)) = (request.as_object_mut(), extra.as_object()) {
        request.extend(extra.clone());
    }
    ws.ask(request).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worktrees_and_the_roots_changes_and_one_diff_are_relayed() {
    let dir = tempfile::tempdir().unwrap();
    let (api, _daemon) = linked(dir.path()).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let (alpha, _dir) = alpha(&mut ws, &project).await;

    let listed = ask(
        &mut ws,
        1,
        "list_changes",
        &project,
        json!({"location":alpha}),
    )
    .await;
    assert_eq!(listed["type"], "change_list", "{listed}");
    assert_eq!(listed["branch"], "alpha", "{listed}");
    assert_eq!(listed["base"]["kind"], "merge_base", "{listed}");
    assert_eq!(listed["total"], 2, "{listed}");
    assert_eq!(listed["omitted"], 0, "{listed}");
    let paths: Vec<&str> = listed["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["a.txt", "new.txt"], "{listed}");
    assert_eq!(listed["files"][1]["untracked"], true, "{listed}");
    assert_eq!(listed["files"][1]["status"], "added", "{listed}");

    let diff = ask(
        &mut ws,
        2,
        "file_diff",
        &project,
        json!({"location":alpha,"path":"a.txt"}),
    )
    .await;
    assert_eq!(diff["type"], "file_diff", "{diff}");
    assert_eq!(diff["diff"]["kind"], "text", "{diff}");
    let lines = &diff["diff"]["hunks"][0]["lines"];
    assert_eq!(
        lines[1],
        json!({"kind":"added","new":2,"text":"two"}),
        "{diff}"
    );

    // The empty directory is the project root.
    let root_list = ask(
        &mut ws,
        3,
        "list_changes",
        &project,
        json!({"location":root}),
    )
    .await;
    assert_eq!(root_list["type"], "change_list", "{root_list}");
    assert_eq!(root_list["base"], json!({"kind":"head"}), "{root_list}");
    assert_eq!(root_list["files"][0]["path"], "loose.txt", "{root_list}");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_way_a_read_cannot_be_answered_is_refused_with_its_code_or_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (api, daemon) = linked(dir.path()).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let (alpha, alpha_dir) = alpha(&mut ws, &project).await;

    let unknown = ask(
        &mut ws,
        1,
        "list_changes",
        &project,
        json!({"location":format!("{project}#nowhere")}),
    )
    .await;
    assert_eq!(unknown["code"], "not_found", "{unknown}");
    let foreign = ask(
        &mut ws,
        2,
        "list_changes",
        &project,
        json!({"location":"other#"}),
    )
    .await;
    assert_eq!(foreign["code"], "not_found", "{foreign}");
    let no_project = ask(
        &mut ws,
        3,
        "list_changes",
        "elsewhere",
        json!({"location":"elsewhere#"}),
    )
    .await;
    assert_eq!(no_project["code"], "not_found", "{no_project}");

    for (id, path) in [(4, "../escape"), (5, "/etc/passwd")] {
        let bad = ask(
            &mut ws,
            id,
            "file_diff",
            &project,
            json!({"location":alpha,"path":path}),
        )
        .await;
        assert_eq!(bad["reason"], "invalid_path", "{bad}");
    }

    // The worktree's directory is removed behind the catalog's back.
    std::fs::remove_dir_all(alpha_dir).unwrap();
    let gone = ask(
        &mut ws,
        6,
        "list_changes",
        &project,
        json!({"location":alpha}),
    )
    .await;
    assert_eq!(gone["reason"], "worktree_dir_gone", "{gone}");

    // The project root stops being a repository: its `.git` is moved away.
    std::fs::rename(dir.path().join(".git"), dir.path().join("moved.git")).unwrap();
    let not_repo = ask(
        &mut ws,
        7,
        "list_changes",
        &project,
        json!({"location":root}),
    )
    .await;
    assert_eq!(not_repo["reason"], "not_a_repository", "{not_repo}");

    // Once the link drops, the registry marks the daemon offline (not at the same instant).
    daemon.drop_link();
    let mut offline = Value::Null;
    for id in 8..108 {
        offline = ask(
            &mut ws,
            id,
            "list_changes",
            &project,
            json!({"location":alpha}),
        )
        .await;
        if offline["code"] == "daemon_unreachable" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(offline["code"], "daemon_unreachable", "{offline}");
}
