//! US1 scenarios 1 and 2 and US5 scenario 1 (T003): on a project with a token and an author, a worker
//! `start_task` started passes `gh auth status`, commits and merges as the project's author and
//! pushes its branch, with no setup in the session; the audit log names the token, the project and
//! the coordinator that started it.
//!
//! Every check runs before any is judged, so one run says which part of the access works.

use std::time::Duration;

use micold_e2e::cluster::Cluster;
use micold_e2e::env::cluster_or_skip;
use micold_e2e::mcp_tools::in_container;
use serde_json::json;

use crate::gh;
use crate::rig::{clone_on_both, end_workers, start_worker, Running, Worker};
use crate::session::{enqueue, handed, run_in, set_author, set_token, stamp, AUTHOR};
use crate::support::{claude_sessions_lock, Api, IDENTITY};

/// Moves the base branch as another contributor would: a commit pushed to the fake's `main`.
fn move_the_base(cluster: &Cluster, container: &str, stamp: u64) {
    let script = format!(
        "d=$(mktemp -d) && cd \"$d\" && \
         git clone -q http://x-access-token:fake-good-contributor@fake-github:8080/octo/repo.git w && cd w && \
         echo {stamp} >base-{stamp}.txt && git add . && \
         git -c user.name=other -c user.email=other@example.org commit -qm 'base {stamp}' && \
         git push -q origin HEAD:main && echo moved"
    );
    let moved = in_container(cluster, container, &script);
    assert_eq!(moved.trim(), "moved", "the base branch was not moved");
}

/// What of the worker's access does not work, one line each; empty when all of it does.
pub(crate) fn missing_access(
    api: &Api,
    cluster: &Cluster,
    worker: &Worker,
    token: &str,
) -> Vec<String> {
    let stamp = stamp();
    let mut failed = Vec::new();
    let mut check = |what: &str, line: &str, expected: &dyn Fn(&str) -> bool| {
        let (succeeded, printed) = run_in(cluster, worker, line);
        if !(succeeded && expected(&printed)) {
            failed.push(format!("{what}: `{line}` printed {printed:?}"));
        }
        printed
    };
    let author = format!("{0} <{1}>|{0} <{1}>", AUTHOR.0, AUTHOR.1);
    const LAST: &str = "git log -1 --format='%an <%ae>|%cn <%ce>'";

    // A clone's origin here is the fake's own address, which `gh` takes for a GitHub Enterprise host,
    // where it does not read `GH_TOKEN`. A project's origin is github.com, so the host is named; the
    // token still comes from the session's shim alone.
    check(
        "gh is not signed in",
        "GH_HOST=github.com gh auth status",
        &|_| true,
    );
    check(
        "gh cannot read the repository",
        "GH_HOST=github.com gh api repos/octo/repo --jq .full_name",
        &|p| p == "octo/repo",
    );
    check(
        "the commit is not the project's author's",
        &format!(
            "echo {stamp} >work-{stamp}.txt && git add . && git commit -qm 'work {stamp}' && {LAST}"
        ),
        &|p| p == author,
    );
    move_the_base(cluster, &worker.container, stamp);
    check(
        "the merge is not the project's author's",
        &format!(
            "git fetch -q origin && git merge -q --no-edit origin/main && \
             git log -1 --format=%P | grep -q ' ' && test -f base-{stamp}.txt && {LAST}"
        ),
        &|p| p == author,
    );
    let pushed = check(
        "the branch was not pushed",
        "git push -q origin HEAD && echo \"$(git rev-parse --abbrev-ref HEAD) $(git rev-parse HEAD)\"",
        &|_| true,
    );
    let recorded = api.fake_control("/__pushes", None);
    let (branch, commit) = pushed.split_once(' ').unwrap_or_default();
    let with_its_token = recorded.as_array().is_some_and(|rows| {
        rows.iter().any(|p| {
            p["repo"] == json!("octo/repo")
                && p["ref"] == json!(format!("refs/heads/{branch}"))
                && p["commit"] == json!(commit)
                && p["token"] == json!(token)
        })
    });
    if !with_its_token {
        failed.push("GitHub recorded no push of the branch with the project's token".to_owned());
    }
    failed
}

#[test]
fn a_worker_commits_merges_pushes_and_uses_gh_with_no_setup() {
    let Some(cluster) = cluster_or_skip("access::worker") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    gh::reaches_the_fake(&cluster);
    clone_on_both(&api);
    let stamp = stamp();
    let (name, value) = (
        format!("access-{stamp}"),
        format!("fake-good-access-{stamp}"),
    );
    set_token(&api, &name, &value);
    set_author(&api, Some(AUTHOR));

    let coordinator = Running::start(&cluster, &api, &format!("access-{stamp}"), &[IDENTITY]);
    let task = enqueue(&coordinator, &format!("access {stamp}"));
    let before = handed(&cluster).len();
    let worker = start_worker(&cluster, &api, &coordinator, &task);

    let mut failed = missing_access(&api, &cluster, &worker, &value);
    let entries = handed(&cluster).split_off(before);
    let expected = (
        format!("coordinator:{}", coordinator.made.id),
        name,
        IDENTITY.to_owned(),
    );
    if !entries.contains(&expected) {
        failed.push(format!(
            "the audit log has no hand-over {expected:?}: {entries:?}"
        ));
    }
    end_workers(&coordinator, &[worker.unit]);
    assert!(
        failed.is_empty(),
        "{} of the worker's checks failed:\n{}\n{}",
        failed.len(),
        failed.join("\n"),
        api.diagnostics()
    );
}
